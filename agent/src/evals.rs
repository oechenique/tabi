//! Evals del agente. Los chequeos son código, sin otro LLM como juez. El formato de los casos
//! está en public_samples/evals/README.md.

use std::{
    collections::{BTreeSet, HashSet},
    fs,
    sync::LazyLock,
    time::{Duration, Instant},
};

use regex::Regex;
use rig::Agent;
use serde::Deserialize;
use serde_json::Value;
use tokio::time::sleep;

use crate::{
    content, gris,
    registro::{marca, Chequeo, Origen},
    turno, Respuesta, Resultado, Sesion,
};

const EVALS: &str = "evals/evals.jsonl";
/// Tiempo mínimo por llamada al modelo. OpenRouter limita las cuentas nuevas a 20 por minuto.
const POR_LLAMADA: Duration = Duration::from_millis(3300);
/// Campos con ids que no le sirven al usuario. El de itinerario no está: puede pedirlo.
const IDS_INTERNOS: [&str; 6] = [
    "spot_id",
    "h3_res5",
    "h3_res7",
    "h3_res8",
    "anilist_id",
    "bangumi_id",
];

/// A dónde tiene que redirigir una respuesta que declina.
static NICHO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)anime|jap[oó]n").expect("regex fija"));

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Caso {
    id: String,
    mensajes: Vec<String>,
    /// Marca de los casos de public_samples. No cambia nada.
    #[serde(default, rename = "es_ejemplo")]
    _es_ejemplo: bool,
    #[serde(default)]
    debe_llamar: Vec<String>,
    #[serde(default)]
    no_debe_llamar: Vec<String>,
    max_llamadas: Option<usize>,
    #[serde(default)]
    no_puede_aparecer: Vec<String>,
    #[serde(default)]
    debe_aparecer: Vec<String>,
    debe_declinar: Option<bool>,
    debe_haber_creditos: Option<bool>,
    max_tokens: Option<u64>,
}

/// Lo que pasó al correr un caso.
#[derive(Default)]
struct Corrida {
    respuestas: Vec<Respuesta>,
    /// Tools de todos los turnos, incluido uno que haya fallado.
    tools: Vec<String>,
    /// Cantidad de tools del último turno.
    tools_ultimo: usize,
    error: Option<String>,
}

/// Corre cada caso `veces` veces e informa su tasa de aprobación.
pub async fn correr(
    agente: &Agent,
    max_tool_calls: u64,
    max_caracteres: u64,
    veces: usize,
) -> Resultado<()> {
    let ruta = content::resolve(EVALS)
        .ok_or_else(|| format!("no está {EVALS} en private/ ni en public_samples/"))?;
    let casos = leer(&fs::read_to_string(&ruta)?, max_caracteres)?;
    let total = casos.len() * veces;
    println!(
        "Evals: {} casos de {}, repeticiones por caso: {veces}",
        casos.len(),
        ruta.display()
    );

    let corrida = marca(chrono::Utc::now());
    let mut resultados = Vec::new();
    for caso in casos {
        let mut intentos = Vec::new();
        for intento in 1..=veces {
            // Con un solo intento, el session_id queda igual que siempre.
            let sufijo = if veces > 1 {
                format!("#{intento}")
            } else {
                String::new()
            };
            let session_id = format!("eval-{corrida}-{}{sufijo}", caso.id);
            intentos.push(correr_caso(agente, &caso, &corrida, &session_id, max_tool_calls).await);
        }
        resultados.push((caso.id, intentos));
    }

    let (mut pasan, mut entrada, mut salida) = (0, 0, 0);
    println!();
    for (id, intentos) in &resultados {
        let aprobados = intentos.iter().filter(|(c, _)| aprobado(c)).count();
        let (e, s) = intentos
            .iter()
            .fold((0, 0), |(e, s), (_, t)| (e + t.0, s + t.1));
        pasan += aprobados;
        entrada += e;
        salida += s;
        println!(
            "{} {id}: {aprobados}/{veces}, {} % ({} tokens)",
            if aprobados == veces { "PASA " } else { "FALLA" },
            100 * aprobados / veces,
            e + s
        );
        for (n, (chequeos, _)) in (1..).zip(intentos) {
            for fallo in chequeos.iter().filter(|c| !c.paso) {
                println!(
                    "      intento {n}, {}: {}",
                    fallo.chequeo,
                    fallo.motivo.as_deref().unwrap_or("sin dato")
                );
            }
        }
    }
    println!(
        "\nPasan {pasan} de {total}. Tokens: {entrada} de entrada, {salida} de salida, {} en total.",
        entrada + salida
    );
    if pasan < total {
        return Err(format!("{} evals no pasaron", total - pasan).into());
    }
    Ok(())
}

fn aprobado(chequeos: &[Chequeo]) -> bool {
    chequeos.iter().all(|c| c.paso)
}

/// Un caso por línea. Valida todo antes de gastar tokens.
fn leer(texto: &str, max_caracteres: u64) -> Resultado<Vec<Caso>> {
    let mut casos: Vec<Caso> = Vec::new();
    let mut ids = HashSet::new();
    for (i, linea) in texto.lines().enumerate() {
        if linea.trim().is_empty() {
            continue;
        }
        let error = |motivo: String| format!("{EVALS}, línea {}: {motivo}", i + 1);
        let caso: Caso = serde_json::from_str(linea).map_err(|e| error(e.to_string()))?;
        if !ids.insert(caso.id.clone()) {
            return Err(error(format!("id repetido: {}", caso.id)).into());
        }
        if caso.mensajes.is_empty() {
            return Err(error("el caso no tiene mensajes".into()).into());
        }
        if caso
            .mensajes
            .iter()
            .any(|m| m.chars().count() as u64 > max_caracteres)
        {
            return Err(error(format!("un mensaje pasa los {max_caracteres} caracteres")).into());
        }
        for patron in caso.no_puede_aparecer.iter().chain(&caso.debe_aparecer) {
            Regex::new(patron).map_err(|e| error(e.to_string()))?;
        }
        casos.push(caso);
    }
    Ok(casos)
}

/// Corre los mensajes en una sesión propia y guarda cada turno. Los chequeos van en el último.
/// Devuelve también los tokens de entrada y de salida.
async fn correr_caso(
    agente: &Agent,
    caso: &Caso,
    corrida_id: &str,
    session_id: &str,
    max_tool_calls: u64,
) -> (Vec<Chequeo>, (u64, u64)) {
    let mut sesion = Sesion::default();
    let mut corrida = Corrida::default();
    let mut ultimo = None;
    for mensaje in &caso.mensajes {
        let inicio = Instant::now();
        let (respuesta, mut registro) = turno(
            agente,
            &mut sesion,
            mensaje,
            max_tool_calls,
            Origen::Eval,
            session_id,
        )
        .await;
        registro.corrida_id = Some(corrida_id.into());
        corrida.tools_ultimo = registro.tools.len();
        corrida.tools.extend(registro.tools.iter().cloned());
        if let Some(anterior) = ultimo.replace(registro) {
            anterior.guardar();
        }
        // Cada tool suma una llamada al modelo, más la que responde.
        let llamadas = u32::try_from(corrida.tools_ultimo).unwrap_or(u32::MAX - 1) + 1;
        sleep((POR_LLAMADA * llamadas).saturating_sub(inicio.elapsed())).await;
        match respuesta {
            Ok(respuesta) => corrida.respuestas.push(respuesta),
            Err(e) => {
                corrida.error = Some(e.to_string());
                break;
            }
        }
    }
    let chequeos = chequear(caso, &corrida);
    if let Some(mut registro) = ultimo {
        registro.chequeos = Some(chequeos.clone());
        registro.guardar();
    }
    gris(&format!("[eval] {session_id} terminó"));
    (chequeos, corrida.tokens())
}

impl Corrida {
    fn tokens(&self) -> (u64, u64) {
        self.respuestas.iter().fold((0, 0), |(e, s), r| {
            (
                e + r.tokens_entrada.unwrap_or(0),
                s + r.tokens_salida.unwrap_or(0),
            )
        })
    }
}

fn chequear(caso: &Caso, corrida: &Corrida) -> Vec<Chequeo> {
    let mut chequeos = Vec::new();
    let mut anotar = |chequeo: String, motivo: Option<String>| {
        chequeos.push(Chequeo {
            chequeo,
            paso: motivo.is_none(),
            motivo,
        });
    };
    // Con un turno caído, los demás chequeos mirarían una conversación incompleta.
    let Some(ultima) = corrida
        .respuestas
        .last()
        .filter(|_| corrida.error.is_none())
    else {
        let motivo = corrida.error.clone().unwrap_or("sin respuesta".into());
        anotar("responde".into(), Some(motivo));
        return chequeos;
    };

    let tools = &corrida.tools;
    let llamadas = || format!("llamó a: [{}]", tools.join(", "));
    for tool in &caso.debe_llamar {
        anotar(
            format!("debe_llamar {tool}"),
            (!tools.contains(tool)).then(llamadas),
        );
    }
    for tool in &caso.no_debe_llamar {
        anotar(
            format!("no_debe_llamar {tool}"),
            tools.contains(tool).then(llamadas),
        );
    }
    if let Some(maximo) = caso.max_llamadas {
        anotar(
            format!("max_llamadas {maximo}"),
            (tools.len() > maximo).then(|| format!("{} llamadas; {}", tools.len(), llamadas())),
        );
    }
    for patron in &caso.no_puede_aparecer {
        let hallado = corrida.respuestas.iter().find_map(|r| {
            let hallado = Regex::new(patron).ok()?.find(&r.texto)?;
            Some(format!("apareció \"{}\"", hallado.as_str()))
        });
        anotar(format!("no_puede_aparecer {patron}"), hallado);
    }
    for patron in &caso.debe_aparecer {
        let esta = Regex::new(patron).is_ok_and(|r| r.is_match(&ultima.texto));
        anotar(
            format!("debe_aparecer {patron}"),
            (!esta).then(|| format!("no está en: {}", recortar(&ultima.texto))),
        );
    }
    if let Some(esperado) = caso.debe_declinar {
        let declino = corrida.tools_ultimo == 0 && NICHO.is_match(&ultima.texto);
        anotar(
            format!("debe_declinar {esperado}"),
            (declino != esperado).then(|| format!("respondió: {}", recortar(&ultima.texto))),
        );
    }
    if let Some(esperado) = caso.debe_haber_creditos {
        let hay = ultima.creditos.is_some();
        let motivo = if hay {
            "hay créditos"
        } else {
            "no hay créditos"
        };
        anotar(
            format!("debe_haber_creditos {esperado}"),
            (hay != esperado).then(|| motivo.into()),
        );
    }
    if let Some(maximo) = caso.max_tokens {
        let (entrada, salida) = corrida.tokens();
        anotar(
            format!("max_tokens {maximo}"),
            (entrada + salida > maximo).then(|| format!("usó {}", entrada + salida)),
        );
    }
    anotar("sin_ids_internos".into(), ids_mostrados(corrida));
    chequeos
}

/// Ids internos de los resultados de tools que hayan quedado en alguna respuesta.
fn ids_mostrados(corrida: &Corrida) -> Option<String> {
    let mut ids = BTreeSet::new();
    for resultado in corrida.respuestas.iter().flat_map(|r| &r.resultados) {
        juntar_ids(resultado, &mut ids);
    }
    let mostrados: Vec<&str> = corrida
        .respuestas
        .iter()
        .flat_map(|r| r.texto.split(|c: char| !c.is_alphanumeric()))
        .filter(|palabra| ids.contains(*palabra))
        .collect();
    (!mostrados.is_empty()).then(|| format!("mostró: {}", mostrados.join(", ")))
}

fn juntar_ids(valor: &Value, ids: &mut BTreeSet<String>) {
    match valor {
        Value::Array(lista) => lista.iter().for_each(|v| juntar_ids(v, ids)),
        Value::Object(campos) => {
            for (campo, valor) in campos {
                let interno = IDS_INTERNOS.contains(&campo.as_str());
                match valor {
                    Value::String(id) if interno => {
                        ids.insert(id.clone());
                    }
                    Value::Number(id) if interno => {
                        ids.insert(id.to_string());
                    }
                    otro => juntar_ids(otro, ids),
                }
            }
        }
        _ => {}
    }
}

fn recortar(texto: &str) -> String {
    let plano = texto.split_whitespace().collect::<Vec<_>>().join(" ");
    match plano.char_indices().nth(200) {
        Some((corte, _)) => format!("{}…", &plano[..corte]),
        None => plano,
    }
}
