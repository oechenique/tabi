//! Levanta el servidor MCP por stdio y llama cada tool una vez con Your Name.
//! Los itinerarios de prueba van a una base temporal, que se borra al final.
//! Se corre desde la raíz del repo: `cargo build -p mcp && cargo run -p mcp --example probar_tools -- <fecha con pronóstico>`.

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

fn mostrar_dias(version: &Value) {
    println!(
        "  versión {}: {} min a pie",
        version["version"], version["minutos_a_pie"]
    );
    for dia in version["dias"].as_array().into_iter().flatten() {
        println!(
            "  día {}: km desde el anterior {}, excursión {}",
            dia["dia"], dia["km_desde_dia_anterior"], dia["excursion"]
        );
        println!(
            "  día {} ({}), {} min, clima: {}",
            dia["dia"], dia["fecha"], dia["minutos_a_pie"], dia["clima"]
        );
        for p in dia["paradas"].as_array().into_iter().flatten() {
            println!(
                "    +{} min {}: {} escenas",
                p["minutos_desde_anterior"],
                p["nombre"],
                cantidad(&p["escenas"])
            );
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    // El ejemplo queda en target/<perfil>/examples; el servidor, una carpeta más arriba.
    let servidor = std::env::current_exe()?
        .parent()
        .and_then(|p| p.parent())
        .ok_or("no se encontró la carpeta target")?
        .join(format!("mcp{}", std::env::consts::EXE_SUFFIX));
    let base = std::env::temp_dir().join(format!("tabi_prueba_{}.duckdb", std::process::id()));
    let mut comando = Command::new(servidor);
    comando.env("TABI_APP_DUCKDB_PATH", &base);
    let cliente = ().serve(TokioChildProcess::new(comando)?).await?;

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
    let traslados = llamar(&cliente, "vecinos_de_un_spot", spot_id).await?;
    println!("  {}", traslados["aclaracion"]);
    println!(
        "  {} vecinos; el más cercano: {}",
        traslados["cantidad"], traslados["vecinos"][0]
    );

    let hoy = json!({"h3_res7": zona["h3_res7"], "fecha": std::env::args().nth(1).ok_or("falta una fecha con pronóstico, AAAA-MM-DD")?});
    let clima = llamar(&cliente, "clima_zona", hoy).await?;
    println!("  {clima}");
    // Tokio: fecha lejana, época sin año y mes.
    for cuando in [
        json!({"fecha": "2030-04-22"}),
        json!({"fecha": "12-25"}),
        json!({"mes": 4}),
    ] {
        let mut pedido = json!({"latitud": 35.6812, "longitud": 139.7671});
        for (campo, valor) in cuando.as_object().into_iter().flatten() {
            pedido[campo] = valor.clone();
        }
        println!("  {}", llamar(&cliente, "clima_zona", pedido).await?);
    }

    let pedido = json!({
        "anilist_ids": [obra["anilist_id"]], "dias": 2, "ritmo": "normal",
        "fecha_inicio": clima["clima"]["fecha"],
    });
    let v1 = llamar(&cliente, "armar_itinerario", pedido).await?;
    mostrar_dias(&v1);

    let id = &v1["itinerario_id"];
    let spot = &v1["dias"][0]["paradas"][1]["escenas"][0]["spot_id"];
    for evento in [
        json!({"itinerario_id": id, "evento": "cancelar_dia", "dia": 2}),
        json!({"itinerario_id": id, "evento": "sumar_obra", "anilist_id": 98444}),
        json!({"itinerario_id": id, "evento": "quitar_spot", "spot_id": spot}),
    ] {
        let cambio = llamar(&cliente, "replanificar", evento).await?;
        let diff = &cambio["diff"];
        println!("  resumen: {}", cambio["resumen"]);
        println!(
            "  v{} {}: entran {}, salen {}, minutos {} -> {} ({}), km entre días {} -> {} ({})",
            cambio["version"],
            cambio["cambio"]["evento"],
            diff["escenas_que_entran"],
            diff["escenas_que_salen"],
            diff["minutos_a_pie_antes"],
            diff["minutos_a_pie_ahora"],
            diff["diferencia_minutos_a_pie"],
            diff["km_entre_dias_antes"],
            diff["km_entre_dias_ahora"],
            diff["diferencia_km_entre_dias"]
        );
    }
    mostrar_dias(&llamar(&cliente, "ver_itinerario", json!({"itinerario_id": id})).await?);

    cliente.cancel().await?;
    std::fs::remove_file(base)?;
    Ok(())
}
