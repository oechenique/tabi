//! Levanta el servidor MCP por stdio y llama cada tool una vez con Your Name.
//! Se corre desde la raíz del repo: `cargo build -p mcp && cargo run -p mcp --example probar_tools`.

use std::error::Error;

use rmcp::{
    model::CallToolRequestParams,
    service::{RoleClient, RunningService},
    transport::TokioChildProcess,
    ServiceExt,
};
use serde_json::{json, Value};
use tokio::process::Command;

type Cliente = RunningService<RoleClient, ()>;

async fn llamar(
    cliente: &Cliente,
    tool: &'static str,
    args: Value,
) -> Result<Value, Box<dyn Error>> {
    let args = args.as_object().cloned().unwrap_or_default();
    let respuesta = cliente
        .call_tool(CallToolRequestParams::new(tool).with_arguments(args))
        .await?;
    if respuesta.is_error == Some(true) {
        return Err(format!("{tool}: {:?}", respuesta.content).into());
    }
    let valor = respuesta.structured_content.ok_or("respuesta vacía")?;
    println!("{tool} · fuente: {}", valor["fuente"]);
    Ok(valor)
}

fn cantidad(valor: &Value) -> usize {
    valor.as_array().map_or(0, Vec::len)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    // El ejemplo queda en target/<perfil>/examples; el servidor, una carpeta más arriba.
    let servidor = std::env::current_exe()?
        .parent()
        .and_then(|p| p.parent())
        .ok_or("no se encontró la carpeta target")?
        .join(format!("mcp{}", std::env::consts::EXE_SUFFIX));
    let cliente = ().serve(TokioChildProcess::new(Command::new(servidor))?).await?;

    let datos = llamar(&cliente, "describir_datos", json!({})).await?;
    for m in datos["modelos"].as_array().into_iter().flatten() {
        println!("  {}: {} columnas", m["nombre"], cantidad(&m["columnas"]));
    }

    let obras = llamar(&cliente, "buscar_obra", json!({"texto": "your name"})).await?;
    let obra = &obras["obras"][0];
    println!("  {} resultado(s): {obra}", cantidad(&obras["obras"]));

    let id = json!({"anilist_id": obra["anilist_id"]});
    let spots = llamar(&cliente, "spots_por_obra", id.clone()).await?;
    println!(
        "  {} spots; el primero: {}",
        spots["cantidad"], spots["spots"][0]
    );

    let zonas = llamar(&cliente, "zonas_de_obra", id).await?;
    let zona = &zonas["zonas"][0];
    println!("  {} zonas; la primera: {zona}", zonas["cantidad"]);

    let spot_id = json!({"spot_id": spots["spots"][0]["spot_id"]});
    let traslados = llamar(&cliente, "traslados_desde", spot_id).await?;
    println!("  {}", traslados["aclaracion"]);
    println!(
        "  {} vecinos; el más cercano: {}",
        traslados["cantidad"], traslados["vecinos"][0]
    );

    let clima = llamar(&cliente, "clima_zona", json!({"h3_res7": zona["h3_res7"]})).await?;
    println!(
        "  {} días; el primero: {}",
        cantidad(&clima["pronostico"]),
        clima["pronostico"][0]
    );

    cliente.cancel().await?;
    Ok(())
}
