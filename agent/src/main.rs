//! Tabi · agente (rig, con OpenRouter u OpenAI) con las tools del servidor MCP, por terminal o por API web.
//! Se corre desde la raíz del repo: `cargo build -p mcp && cargo run -p agent`.
//! Con el subcomando `serve` levanta la API: `cargo run -p agent -- serve`.
//! Con `eval` corre las evals: `cargo run -p agent -- eval`. Con `eval --veces N`, cada caso
//! se corre N veces.

mod api;
mod content;
mod evals;
mod geojson;
mod registro;

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    error::Error,
    fs,
    io::{self, Write},
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::Instant,
};

use registro::{Origen, Proveedor, Turno};
use rig::{
    agent::{
        hook::{DispatchAction, DispatchEvent},
        AgentHook, HookContext,
    },
    completion::{
        message::{ToolResultContent, UserContent},
        Message,
    },
    error::{ErrorKind, ErrorReport},
    providers::{
        openai::OpenAI,
        openrouter::{
            self,
            extension::{DataCollection, OpenRouterOptions, ProviderPreferences},
        },
    },
    tool::{
        rmcp::{client_config, McpConnection},
        DynamicTool,
    },
    Agent, AgentBuilder,
};
use rmcp::{transport::TokioChildProcess, ServiceExt};
use serde_json::Value;
use tokio::process::Command;

const PROMPT: &str = "prompts/system.md";
const SALIR: &str = "/salir";
const SERVE: &str = "serve";
const EVAL: &str = "eval";
const VECES: &str = "--veces";
/// Elementos de cada lista que se guardan en el historial.
const ELEMENTOS_HISTORIAL: usize = 3;

// Valores por defecto de los límites que se configuran en .env.
/// Tokens de salida por llamada. Sin tope, OpenRouter exige saldo para el máximo del modelo.
/// 3000 es lo que necesita un itinerario de varios días: con 1500 la respuesta salía cortada.
const MAX_OUTPUT_TOKENS: u64 = 3000;
/// Llamadas a tools por pregunta.
const MAX_TOOL_CALLS: u64 = 8;
/// Largo de cada mensaje del usuario.
const MENSAJE_MAX_CARACTERES: u64 = 1000;
/// Tokens que se le piden al modelo como máximo cuando declina una consulta fuera de tema.
const OFFTOPIC_MAX_TOKENS: u64 = 80;

type Resultado<T> = Result<T, Box<dyn Error + Send + Sync>>;

/// Reglas que dependen del programa: van con cualquier prompt de sistema.
const REGLAS: &str = "
- Escribí el nombre de cada lugar tal como viene en los datos, seguido de su spot_id entre corchetes, con la forma: nombre [spot_id]. Un id por corchete. Usá solo ids que hayan devuelto las herramientas. El programa los saca antes de mostrar la respuesta.
- No escribas autores ni links de atribución: el programa agrega los créditos al final.
- Todavía no hay datos de costos ni de precios: ante cualquier pregunta de costos, respondé sin dato, sin estimar.
- Para armar, cambiar o comparar itinerarios usá las herramientas, y contá el diff tal como lo devuelven.
- Si un día viene marcado como excursion, avisalo siempre: está lejos del día anterior, a tantos km en línea recta, y el tiempo de tren es sin dato.
- En cada escena mostrá episodio, minuto y temporada, si vienen.
- Qué episodios tiene un arco es sin dato: no los deduzcas ni des ejemplos. Si piden un arco sin decir episodios, no armes: decí que no los tenés confirmados y preguntá si va la temporada completa o qué episodios.";

/// El agente de rig, con el proveedor y el modelo que se guardan en cada turno.
struct Agente {
    rig: Agent,
    proveedor: Proveedor,
    modelo: String,
}

/// Spots que devolvieron las tools, por spot_id.
type Spots = BTreeMap<String, Spot>;

struct Spot {
    nombre: String,
    autor: String,
    link: String,
}

/// Lo que se recuerda de una conversación.
#[derive(Default)]
struct Sesion {
    historial: Vec<Message>,
    conocidos: Spots,
}

struct Respuesta {
    texto: String,
    /// Bloque de créditos, si hay lugares que acreditar.
    creditos: Option<String>,
    /// Resultados de las tools de este turno, completos.
    resultados: Vec<Value>,
    tokens_entrada: Option<u64>,
    tokens_salida: Option<u64>,
}

/// Muestra en gris cada tool que llama el agente y corta las que pasan el tope.
/// Se crea uno por pregunta.
struct ControlTools {
    /// Nombres de las tools llamadas, en orden. No incluye las que se cortaron.
    llamadas: Arc<Mutex<Vec<String>>>,
    tope: u64,
}

impl AgentHook for ControlTools {
    async fn on_dispatch(&self, _ctx: &HookContext, evento: DispatchEvent<'_>) -> DispatchAction {
        if let Some(tool) = evento.tool_name() {
            let mut llamadas = self.llamadas.lock().unwrap_or_else(PoisonError::into_inner);
            if llamadas.len() as u64 >= self.tope {
                gris(&format!("[tool] {tool} no se llamó: tope de {}", self.tope));
                return DispatchAction::Deny(ErrorReport::new(
                    ErrorKind::Denied,
                    "Tope de llamadas a tools alcanzado: respondé con los datos que ya tenés.",
                ));
            }
            llamadas.push(tool.to_string());
            gris(&format!(
                "[tool] {tool} {}",
                evento.tool_args().unwrap_or_default()
            ));
        }
        DispatchAction::Proceed
    }
}

#[tokio::main]
async fn main() -> Resultado<()> {
    let argumentos: Vec<String> = env::args().skip(1).collect();
    let mut veces = 1;
    let modo = match argumentos.as_slice() {
        [] => Origen::Terminal,
        [uno] if uno == SERVE => Origen::Api,
        [uno] if uno == EVAL => Origen::Eval,
        [uno, opcion, n] if uno == EVAL && opcion == VECES => {
            veces = n
                .parse()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| format!("{VECES} tiene que ser un número entero mayor que 0"))?;
            Origen::Eval
        }
        _ => return Err(format!("uso: agent [{SERVE} | {EVAL} [{VECES} N]]").into()),
    };
    match dotenvy::dotenv() {
        Err(e) if !e.not_found() => return Err(format!("no se pudo leer .env: {e}").into()),
        _ => {}
    }
    let proveedor = proveedor()?;
    let (Some(clave), Some(modelo)) = (variable(proveedor.clave()), variable("LLM_MODEL")) else {
        std::process::exit(1);
    };

    let ruta = content::resolve(PROMPT)
        .ok_or_else(|| format!("no está {PROMPT} en private/ ni en public_samples/"))?;
    let prompt = format!(
        "{}{REGLAS}\n- Si declinás una consulta fuera de tema, la respuesta completa no puede pasar de {} tokens.\n",
        fs::read_to_string(&ruta)?.trim_end(),
        limite("OFFTOPIC_MAX_TOKENS", OFFTOPIC_MAX_TOKENS)?
    );
    let max_tool_calls = limite("MAX_TOOL_CALLS", MAX_TOOL_CALLS)?;
    let max_caracteres = limite("MENSAJE_MAX_CARACTERES", MENSAJE_MAX_CARACTERES)?;
    let base = match proveedor {
        Proveedor::Openrouter => {
            let preferencias = ProviderPreferences::new().data_collection(data_collection()?);
            AgentBuilder::new(openrouter::new(clave).chat(&modelo))
                .provider_option(OpenRouterOptions::new().provider(preferencias))
        }
        // Responses y no Chat Completions: ahí GPT-6 no acepta tools si razona.
        Proveedor::Openai => AgentBuilder::new(OpenAI::new(clave).responses(&modelo)),
    };

    let mcp = conectar_mcp().await?;
    let rig = base
        .preamble(prompt)
        .dynamic_tools(tools_mcp(&mcp).await?)
        // Una llamada al modelo por tool, más una si se pasa del tope y otra para responder.
        .default_max_turns(usize::try_from(max_tool_calls)?.saturating_add(2))
        .max_tokens(limite("MAX_OUTPUT_TOKENS", MAX_OUTPUT_TOKENS)?)
        .build();

    gris(&format!(
        "proveedor: {} · modelo: {modelo} · prompt: {}",
        proveedor.nombre(),
        ruta.display()
    ));
    let agente = Agente {
        rig,
        proveedor,
        modelo,
    };
    match modo {
        Origen::Api => api::servir(agente, mcp, max_tool_calls, max_caracteres).await,
        Origen::Eval => evals::correr(&agente, max_tool_calls, max_caracteres, veces).await,
        Origen::Terminal => {
            println!("Tabi · escribí tu pregunta, o {SALIR} para terminar.");
            chat(&agente, max_tool_calls, max_caracteres).await
        }
    }
}

/// Lee una variable de entorno. Si falta o está vacía, avisa y devuelve `None`.
fn variable(nombre: &str) -> Option<String> {
    let valor = env::var(nombre).ok().filter(|v| !v.trim().is_empty());
    if valor.is_none() {
        eprintln!("Falta {nombre}: completala en .env (ver .env.example).");
    }
    valor
}

/// Lee un límite numérico del entorno. Si falta o está vacío, usa el valor por defecto.
fn limite(nombre: &str, por_defecto: u64) -> Resultado<u64> {
    match env::var(nombre) {
        Ok(v) if !v.trim().is_empty() => match v.trim().parse() {
            Ok(n) if n > 0 => Ok(n),
            _ => Err(format!("{nombre} tiene que ser un número entero mayor que 0").into()),
        },
        _ => Ok(por_defecto),
    }
}

/// Proveedor del LLM. Por defecto, OpenRouter.
fn proveedor() -> Resultado<Proveedor> {
    let valor = env::var("LLM_PROVIDER").unwrap_or_default();
    match valor.trim() {
        "" | "openrouter" => Ok(Proveedor::Openrouter),
        "openai" => Ok(Proveedor::Openai),
        _ => Err("LLM_PROVIDER tiene que ser openrouter u openai".into()),
    }
}

/// Si OpenRouter puede usar proveedores que guardan los datos. Por defecto, no.
fn data_collection() -> Resultado<DataCollection> {
    let valor = env::var("OPENROUTER_DATA_COLLECTION").unwrap_or_default();
    match valor.trim() {
        "" | "deny" => Ok(DataCollection::Deny),
        "allow" => Ok(DataCollection::Allow),
        _ => Err("OPENROUTER_DATA_COLLECTION tiene que ser deny o allow".into()),
    }
}

/// Levanta el servidor MCP de Tabi por stdio.
async fn conectar_mcp() -> Resultado<McpConnection> {
    let servidor = ruta_servidor()?;
    let proceso = TokioChildProcess::new(Command::new(&servidor)).map_err(|e| {
        format!(
            "no se pudo levantar {} (¿falta cargo build -p mcp?): {e}",
            servidor.display()
        )
    })?;
    let cliente = client_config("tabi-agent", env!("CARGO_PKG_VERSION"))
        .serve(proceso)
        .await?;
    Ok(McpConnection::new(cliente))
}

async fn tools_mcp(mcp: &McpConnection) -> Resultado<Vec<DynamicTool>> {
    mcp.tools()
        .await?
        .into_iter()
        .map(|tool| Ok(DynamicTool::try_from(tool)?))
        .collect()
}

/// El servidor MCP se compila en la misma carpeta que este binario.
fn ruta_servidor() -> io::Result<PathBuf> {
    Ok(env::current_exe()?.with_file_name(format!("mcp{}", env::consts::EXE_SUFFIX)))
}

async fn chat(agente: &Agente, max_tool_calls: u64, max_caracteres: u64) -> Resultado<()> {
    let mut sesion = Sesion::default();
    let session_id = format!("terminal-{}", registro::marca(chrono::Utc::now()));
    loop {
        print!("\nvos> ");
        io::stdout().flush()?;
        let mut linea = String::new();
        if io::stdin().read_line(&mut linea)? == 0 {
            return Ok(());
        }
        match linea.trim() {
            "" => continue,
            SALIR => return Ok(()),
            pregunta if pregunta.chars().count() as u64 > max_caracteres => {
                eprintln!("\nEl mensaje pasa los {max_caracteres} caracteres: acortalo.");
            }
            pregunta => {
                let (respuesta, registro) = turno(
                    agente,
                    &mut sesion,
                    pregunta,
                    max_tool_calls,
                    Origen::Terminal,
                    &session_id,
                )
                .await;
                registro.guardar();
                match respuesta {
                    Ok(respuesta) => {
                        println!("\ntabi> {}", respuesta.texto);
                        if let Some(creditos) = &respuesta.creditos {
                            println!("\n{creditos}");
                        }
                        respuesta.mostrar_tokens();
                    }
                    Err(e) => eprintln!("\nERROR: {e}"),
                }
            }
        }
    }
}

/// Un turno de la conversación, igual para la terminal, la API y las evals. Devuelve también
/// su registro, sin guardar: las evals le suman los chequeos.
async fn turno(
    agente: &Agente,
    sesion: &mut Sesion,
    pregunta: &str,
    max_tool_calls: u64,
    origen: Origen,
    session_id: &str,
) -> (Resultado<Respuesta>, Turno) {
    let (inicio, reloj) = (chrono::Utc::now(), Instant::now());
    let llamadas = Arc::default();
    let respuesta = preguntar(&agente.rig, sesion, pregunta, max_tool_calls, &llamadas).await;
    let tools = llamadas
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let ok = respuesta.as_ref().ok();
    let registro = Turno {
        timestamp: inicio.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        session_id: session_id.into(),
        origen,
        proveedor: agente.proveedor,
        modelo: agente.modelo.clone(),
        corrida_id: None,
        tools,
        tokens_entrada: ok.and_then(|r| r.tokens_entrada),
        tokens_salida: ok.and_then(|r| r.tokens_salida),
        latencia_ms: reloj.elapsed().as_millis() as u64,
        error: respuesta.as_ref().err().map(ToString::to_string),
        chequeos: None,
    };
    if let Some(respuesta) = ok {
        registro.guardar_pedidas(&obras_no_encontradas(&respuesta.resultados));
    }
    (respuesta, registro)
}

/// Títulos que buscar_obra no encontró, sin repetir por mayúsculas.
fn obras_no_encontradas(resultados: &[Value]) -> BTreeSet<String> {
    resultados
        .iter()
        .filter_map(|r| r["no_encontrada"].as_str())
        .map(str::to_lowercase)
        .collect()
}

/// Si falla, la sesión no cambia.
async fn preguntar(
    agente: &Agent,
    sesion: &mut Sesion,
    pregunta: &str,
    max_tool_calls: u64,
    llamadas: &Arc<Mutex<Vec<String>>>,
) -> Resultado<Respuesta> {
    // Va en cada turno, y no en el prompt, porque la API puede quedar levantada varios días.
    let hoy = chrono::Local::now().format("%Y-%m-%d");
    let pregunta =
        format!("{pregunta}\n\n(Hoy es {hoy}. Usalo para resolver fechas como \"mañana\".)");
    let respuesta = agente
        .prompt(pregunta)
        .history(sesion.historial.iter().cloned())
        .add_hook(ControlTools {
            llamadas: llamadas.clone(),
            tope: max_tool_calls,
        })
        .await?;
    let resultados = resultados_de(respuesta.messages());
    let mut del_turno = Spots::new();
    for valor in &resultados {
        juntar_spots(valor, &mut del_turno);
    }
    sesion
        .historial
        .extend(respuesta.messages().iter().cloned().map(resumir_mensaje));
    let (texto, creditos) = con_creditos(respuesta.output(), del_turno, &mut sesion.conocidos);
    let uso = respuesta.usage();
    Ok(Respuesta {
        texto,
        creditos,
        resultados,
        tokens_entrada: uso.input_tokens,
        tokens_salida: uso.output_tokens,
    })
}

impl Respuesta {
    fn mostrar_tokens(&self) {
        gris(&format!(
            "tokens: {} de entrada, {} de salida",
            o_sin_dato(self.tokens_entrada),
            o_sin_dato(self.tokens_salida)
        ));
    }
}

/// JSON de un resultado de tool, si lo es.
fn json_de(dato: &ToolResultContent) -> Option<Value> {
    match dato {
        ToolResultContent::Json { value } => Some(value.clone()),
        ToolResultContent::Text(t) => serde_json::from_str(&t.text).ok(),
        ToolResultContent::Image(_) => None,
    }
}

/// Resultados de las tools en estos mensajes.
fn resultados_de(mensajes: &[Message]) -> Vec<Value> {
    let mut resultados = Vec::new();
    for mensaje in mensajes {
        let Message::User { content } = mensaje else {
            continue;
        };
        for parte in content {
            if let UserContent::ToolResult(resultado) = parte {
                resultados.extend(resultado.content.iter().filter_map(json_de));
            }
        }
    }
    resultados
}

fn juntar_spots(valor: &Value, spots: &mut Spots) {
    match valor {
        Value::Array(lista) => lista.iter().for_each(|v| juntar_spots(v, spots)),
        Value::Object(campos) => {
            if let (Some(id), Some(atribucion)) = (
                campos.get("spot_id").and_then(Value::as_str),
                campos.get("atribucion"),
            ) {
                let texto = |v: &Value| v.as_str().unwrap_or("sin dato").to_string();
                let nombre = campos.get("nombre").and_then(Value::as_str);
                let spot = Spot {
                    nombre: nombre.unwrap_or_default().into(),
                    autor: texto(&atribucion["autor"]),
                    link: texto(&atribucion["link"]),
                };
                spots.insert(id.into(), spot);
            }
            campos.values().for_each(|v| juntar_spots(v, spots));
        }
        _ => {}
    }
}

/// Saca los ids de la respuesta y arma aparte los créditos de los spots que menciona, por
/// id o por nombre. Si no se reconoce ninguno pero las tools devolvieron spots en este
/// turno, acredita a todos esos: es preferible acreditar de más.
fn con_creditos(
    mut texto: String,
    del_turno: Spots,
    conocidos: &mut Spots,
) -> (String, Option<String>) {
    let ids_del_turno: Vec<String> = del_turno.keys().cloned().collect();
    conocidos.extend(del_turno);

    let mut mencionados: Vec<&Spot> = Vec::new();
    for (id, spot) in conocidos.iter() {
        let marca = format!("[{id}]");
        if texto.contains(&marca) || (!spot.nombre.is_empty() && texto.contains(&spot.nombre)) {
            mencionados.push(spot);
        }
        texto = texto.replace(&format!(" {marca}"), "").replace(&marca, "");
    }
    if mencionados.is_empty() {
        mencionados = ids_del_turno
            .iter()
            .filter_map(|id| conocidos.get(id))
            .collect();
    }

    let mut creditos: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for spot in mencionados {
        let links = creditos.entry(&spot.autor).or_default();
        if !links.contains(&spot.link.as_str()) {
            links.push(&spot.link);
        }
    }
    if creditos.is_empty() {
        return (texto, None);
    }
    let mut bloque = String::from("Créditos de los lugares:");
    for (autor, links) in creditos {
        bloque.push_str(&format!("\n- {autor}: {}", links.join(" , ")));
    }
    (texto, Some(bloque))
}

/// Achica los resultados de tools de un mensaje antes de guardarlo en el historial.
fn resumir_mensaje(mut mensaje: Message) -> Message {
    if let Message::User { content } = &mut mensaje {
        for parte in content {
            let UserContent::ToolResult(resultado) = parte else {
                continue;
            };
            for dato in &mut resultado.content {
                if let Some(completo) = json_de(dato) {
                    *dato = ToolResultContent::text(resumir(completo).to_string());
                }
            }
        }
    }
    mensaje
}

/// Deja los primeros elementos de cada lista y anota cuántos se omitieron.
fn resumir(valor: Value) -> Value {
    match valor {
        Value::Array(lista) => {
            let omitidos = lista.len().saturating_sub(ELEMENTOS_HISTORIAL);
            let mut corta: Vec<Value> = lista
                .into_iter()
                .take(ELEMENTOS_HISTORIAL)
                .map(resumir)
                .collect();
            if omitidos > 0 {
                corta.push(format!("{omitidos} más: volver a llamar la tool").into());
            }
            corta.into()
        }
        Value::Object(campos) => campos.into_iter().map(|(k, v)| (k, resumir(v))).collect(),
        otro => otro,
    }
}

fn o_sin_dato(tokens: Option<u64>) -> String {
    tokens.map_or_else(|| "sin dato".into(), |n| n.to_string())
}

fn gris(texto: &str) {
    println!("\x1b[90m{texto}\x1b[0m");
}
