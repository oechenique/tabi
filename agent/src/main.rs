//! Tabi · agente por terminal (F5a): rig + OpenRouter, con las tools del servidor MCP.
//! Se corre desde la raíz del repo: `cargo build -p mcp && cargo run -p agent`.

mod content;

use std::{
    env,
    error::Error,
    fs,
    io::{self, Write},
    path::PathBuf,
};

use rig::{
    agent::{
        hook::{DispatchAction, DispatchEvent},
        AgentHook, HookContext,
    },
    completion::Message,
    providers::openrouter,
    tool::{
        rmcp::{client_config, McpConnection},
        DynamicTool,
    },
    Agent, AgentBuilder,
};
use rmcp::{transport::TokioChildProcess, ServiceExt};
use tokio::process::Command;

const PROMPT: &str = "prompts/system.md";
const SALIR: &str = "/salir";
/// Tope de llamadas al modelo por pregunta, para que no quede en un bucle de tools.
const MAX_LLAMADAS: usize = 10;
/// Tope de tokens por respuesta si no está MAX_OUTPUT_TOKENS. Sin tope, OpenRouter
/// exige saldo para el máximo del modelo.
const MAX_OUTPUT_TOKENS: u64 = 1500;

type Resultado<T> = Result<T, Box<dyn Error>>;

/// Muestra en gris cada tool que llama el agente.
struct MostrarTools;

impl AgentHook for MostrarTools {
    async fn on_dispatch(&self, _ctx: &HookContext, evento: DispatchEvent<'_>) -> DispatchAction {
        if let Some(tool) = evento.tool_name() {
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
    match dotenvy::dotenv() {
        Err(e) if !e.not_found() => return Err(format!("no se pudo leer .env: {e}").into()),
        _ => {}
    }
    let (Some(clave), Some(modelo)) = (variable("OPENROUTER_API_KEY"), variable("LLM_MODEL"))
    else {
        std::process::exit(1);
    };

    let ruta = content::resolve(PROMPT)
        .ok_or_else(|| format!("no está {PROMPT} en private/ ni en public_samples/"))?;
    let agente = AgentBuilder::new(openrouter::new(clave).chat(&modelo))
        .preamble(fs::read_to_string(&ruta)?)
        .dynamic_tools(tools_mcp().await?)
        .default_max_turns(MAX_LLAMADAS)
        .max_tokens(limite("MAX_OUTPUT_TOKENS", MAX_OUTPUT_TOKENS)?)
        .add_hook(MostrarTools)
        .build();

    println!("Tabi · escribí tu pregunta, o {SALIR} para terminar.");
    gris(&format!("modelo: {modelo} · prompt: {}", ruta.display()));
    chat(&agente).await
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

/// Levanta el servidor MCP de Tabi por stdio y devuelve sus tools. Cada tool
/// mantiene viva la conexión.
async fn tools_mcp() -> Resultado<Vec<DynamicTool>> {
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
    McpConnection::new(cliente)
        .tools()
        .await?
        .into_iter()
        .map(|tool| Ok(DynamicTool::try_from(tool)?))
        .collect()
}

/// El servidor MCP se compila en la misma carpeta que este binario.
fn ruta_servidor() -> io::Result<PathBuf> {
    Ok(env::current_exe()?.with_file_name(format!("mcp{}", env::consts::EXE_SUFFIX)))
}

async fn chat(agente: &Agent) -> Resultado<()> {
    let mut historial: Vec<Message> = Vec::new();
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
            pregunta => match agente.chat(pregunta, &mut historial).await {
                Ok(respuesta) => {
                    println!("\ntabi> {}", respuesta.output());
                    let uso = respuesta.usage();
                    gris(&format!(
                        "tokens: {} de entrada, {} de salida",
                        o_sin_dato(uso.input_tokens),
                        o_sin_dato(uso.output_tokens)
                    ));
                }
                Err(e) => eprintln!("\nERROR: {e}"),
            },
        }
    }
}

fn o_sin_dato(tokens: Option<u64>) -> String {
    tokens.map_or_else(|| "sin dato".into(), |n| n.to_string())
}

fn gris(texto: &str) {
    println!("\x1b[90m{texto}\x1b[0m");
}
