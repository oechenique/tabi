//! Tabi · ingesta: binario que baja las fuentes a Landing (F1).
//! Se corre desde la raíz del repo: `cargo run -p ingest`.

use std::{error::Error, fs};

const ANILIST_URL: &str = "https://graphql.anilist.co";
const LANDING: &str = "data/landing/anilist";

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
    fs::create_dir_all(LANDING)?;
    for (id, nombre) in OBRAS {
        println!("AniList: bajando {nombre} (id {id})");
        let pedido = format!(r#"{{"query":"{QUERY}","variables":{{"id":{id}}}}}"#);
        let crudo = ureq::post(ANILIST_URL)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .send(pedido)?
            .body_mut()
            .read_to_vec()?;

        let fecha = chrono::Utc::now().format("%Y%m%dT%H%M%SZ");
        let ruta = format!("{LANDING}/{nombre}_{id}_{fecha}.json");
        fs::write(&ruta, crudo)?;
        println!("  guardado en {ruta}");
    }
    println!("Listo: {} obras", OBRAS.len());
    Ok(())
}
