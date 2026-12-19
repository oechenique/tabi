//! Tabi · ingesta: binario que baja las fuentes a Landing (F1).
//! Se corre desde la raíz del repo: `cargo run -p ingest -- <anilist|anitabi>`.

use std::{error::Error, fs, thread, time::Duration};

const ANILIST_URL: &str = "https://graphql.anilist.co";
const ANILIST_LANDING: &str = "data/landing/anilist";

const ANITABI_URL: &str = "https://api.anitabi.cn/bangumi";
const ANITABI_LANDING: &str = "data/landing/anitabi";
const MAPEO: &str = "public_samples/seeds/mapeo_obras.csv";
const USER_AGENT: &str = "tabi-ingest/0.1 (+https://github.com/oechenique/tabi)";

/// Obras de prueba: (id de AniList, nombre para el archivo).
const OBRAS: [(u32, &str); 3] = [
    (21519, "your_name"),
    (170, "slam_dunk"),
    (98444, "yuru_camp"),
];

const QUERY: &str = "query ($id: Int) { Media(id: $id, type: ANIME) { \
    id title { romaji english native } seasonYear startDate { year } \
    genres studios(isMain: true) { nodes { id name } } } }";

fn main() -> Result<(), Box<dyn Error>> {
    match std::env::args().nth(1).as_deref() {
        Some("anilist") => anilist(),
        Some("anitabi") => anitabi(),
        _ => Err("uso: ingest <anilist|anitabi>".into()),
    }
}

fn fecha_carga() -> String {
    chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string()
}

fn anilist() -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(ANILIST_LANDING)?;
    for (id, nombre) in OBRAS {
        println!("AniList: bajando {nombre} (id {id})");
        let pedido = format!(r#"{{"query":"{QUERY}","variables":{{"id":{id}}}}}"#);
        let crudo = ureq::post(ANILIST_URL)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .send(pedido)?
            .body_mut()
            .read_to_vec()?;

        let fecha = fecha_carga();
        let ruta = format!("{ANILIST_LANDING}/{nombre}_{id}_{fecha}.json");
        fs::write(&ruta, crudo)?;
        println!("  guardado en {ruta}");
    }
    println!("Listo: {} obras", OBRAS.len());
    Ok(())
}

/// Baja los spots de cada obra del mapeo. Si una obra falla, la loguea y sigue.
fn anitabi() -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(ANITABI_LANDING)?;
    let mapeo = fs::read_to_string(MAPEO)?;
    for fila in mapeo.lines().skip(1).filter(|f| !f.trim().is_empty()) {
        // Columnas: anilist_id, bangumi_id, titulo_romaji, fuente_bangumi_id
        let mut columnas = fila.split(',');
        let anilist_id = columnas.next().unwrap_or_default();
        let bangumi_id = columnas.next().unwrap_or_default().trim();
        if bangumi_id.is_empty() {
            println!("Anitabi: AniList {anilist_id} sin bangumi_id (sin dato), se saltea");
            continue;
        }
        println!("Anitabi: bajando bangumi_id {bangumi_id}");
        match bajar_spots(bangumi_id) {
            Ok(0) => println!("  AVISO: 0 spots"),
            Ok(n) => println!("  {n} spots"),
            Err(e) => println!("  ERROR: {e}"),
        }
        // Como máximo una request por segundo.
        thread::sleep(Duration::from_secs(1));
    }
    Ok(())
}

/// Guarda la respuesta cruda y devuelve la cantidad de spots.
fn bajar_spots(bangumi_id: &str) -> Result<usize, Box<dyn Error>> {
    let crudo = ureq::get(format!("{ANITABI_URL}/{bangumi_id}/points/detail"))
        .header("User-Agent", USER_AGENT)
        .config()
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .call()?
        .body_mut()
        .read_to_vec()?;
    let spots: Vec<serde_json::Value> = serde_json::from_slice(&crudo)?;

    let ruta = format!("{ANITABI_LANDING}/{bangumi_id}_{}.json", fecha_carga());
    fs::write(&ruta, crudo)?;
    println!("  guardado en {ruta}");
    Ok(spots.len())
}
