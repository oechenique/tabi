//! Tabi · ingesta: binario que baja las fuentes a Landing (F1).
//! Se corre desde la raíz del repo: `cargo run -p ingest -- <anilist|anitabi|openmeteo|openmeteo-historico>`.

use std::{collections::HashSet, error::Error, fs, thread, time::Duration};

const ANILIST_URL: &str = "https://graphql.anilist.co";
const ANILIST_LANDING: &str = "data/landing/anilist";

const ANITABI_URL: &str = "https://api.anitabi.cn/bangumi";
const ANITABI_LANDING: &str = "data/landing/anitabi";
const MAPEO: &str = "dbt/seeds_core/mapeo_obras.csv";
const OPENMETEO_URL: &str = "https://api.open-meteo.com/v1/forecast";
const OPENMETEO_LANDING: &str = "data/landing/openmeteo";
const HISTORICO_URL: &str = "https://archive-api.open-meteo.com/v1/archive";
const HISTORICO_LANDING: &str = "data/landing/openmeteo_historico";
/// Años completos que se bajan si no está HISTORICO_PERIODO. Es fijo a propósito: el cambio de
/// año no tiene que forzar una bajada nueva.
const HISTORICO_PERIODO: &str = "2016-2025";
/// Esperas de un minuto por celda si Open-Meteo corta por límite de uso. Alcanza para el de una hora.
const HISTORICO_ESPERAS: u32 = 65;
const DUCKDB_PATH: &str = "data/tabi.duckdb";
const USER_AGENT: &str = "tabi-ingest/0.1 (+https://github.com/oechenique/tabi)";

const QUERY: &str = "query ($id: Int) { Media(id: $id, type: ANIME) { \
    id title { romaji english native } synonyms episodes seasonYear startDate { year } \
    genres studios(isMain: true) { nodes { id name } } } }";

fn main() -> Result<(), Box<dyn Error>> {
    match dotenvy::dotenv() {
        Err(e) if !e.not_found() => return Err(format!("no se pudo leer .env: {e}").into()),
        _ => {}
    }
    match std::env::args().nth(1).as_deref() {
        Some("anilist") => anilist(),
        Some("anitabi") => anitabi(),
        Some("openmeteo") => openmeteo(),
        Some("openmeteo-historico") => openmeteo_historico(),
        _ => Err("uso: ingest <anilist|anitabi|openmeteo|openmeteo-historico>".into()),
    }
}

fn fecha_carga() -> String {
    chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string()
}

/// Baja los datos de cada obra del mapeo.
fn anilist() -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(ANILIST_LANDING)?;
    let mapeo = fs::read_to_string(MAPEO)?;
    let ids = mapeo
        .lines()
        .skip(1)
        .filter_map(|f| f.split(',').next()?.trim().parse::<u32>().ok());
    let mut obras = 0;
    for id in ids {
        println!("AniList: bajando id {id}");
        let pedido = format!(r#"{{"query":"{QUERY}","variables":{{"id":{id}}}}}"#);
        let crudo = ureq::post(ANILIST_URL)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .send(pedido)?
            .body_mut()
            .read_to_vec()?;

        let fecha = fecha_carga();
        let ruta = format!("{ANILIST_LANDING}/{id}_{fecha}.json");
        fs::write(&ruta, crudo)?;
        println!("  guardado en {ruta}");
        obras += 1;
        // Como máximo una request por segundo.
        thread::sleep(Duration::from_secs(1));
    }
    println!("Listo: {obras} obras");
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

/// Baja el pronóstico diario de cada celda H3 de resolución 5 con spots.
/// Si una celda falla, la loguea y sigue.
fn openmeteo() -> Result<(), Box<dyn Error>> {
    let celdas = celdas_con_spots()?;
    fs::create_dir_all(OPENMETEO_LANDING)?;
    println!("Open-Meteo: {} celdas", celdas.len());
    for (celda, latitud, longitud) in &celdas {
        match bajar_pronostico(celda, *latitud, *longitud) {
            Ok(ruta) => println!("  guardado en {ruta}"),
            Err(e) => println!("  ERROR en {celda}: {e}"),
        }
        // Como máximo una request por segundo.
        thread::sleep(Duration::from_secs(1));
    }
    Ok(())
}

/// Lee de Gold las celdas H3 de resolución 5 con spots: (celda, latitud, longitud del centroide).
/// Primero las que tienen más, por si el límite de uso de Open-Meteo corta la bajada.
fn celdas_con_spots() -> Result<Vec<(String, f64, f64)>, Box<dyn Error>> {
    let ruta = std::env::var("DUCKDB_PATH").unwrap_or_else(|_| DUCKDB_PATH.into());
    let solo_lectura = duckdb::Config::default().access_mode(duckdb::AccessMode::ReadOnly)?;
    let base = duckdb::Connection::open_with_flags(ruta, solo_lectura)?;
    base.execute_batch("INSTALL h3 FROM community; LOAD h3;")?;
    let mut consulta = base.prepare(
        "select celda, h3_cell_to_lat(celda), h3_cell_to_lng(celda) \
         from (select h3_cell_to_parent(h3_res7, 5) as celda, count(*) as spots \
               from main_gold.gold_spots group by all) \
         order by spots desc, celda",
    )?;
    let celdas = consulta
        .query_map([], |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)))?
        .collect::<Result<_, _>>()?;
    Ok(celdas)
}

/// Guarda la respuesta cruda y devuelve la ruta del archivo.
fn bajar_pronostico(celda: &str, latitud: f64, longitud: f64) -> Result<String, Box<dyn Error>> {
    let crudo = ureq::get(OPENMETEO_URL)
        .query("latitude", latitud.to_string())
        .query("longitude", longitud.to_string())
        .query(
            "daily",
            "temperature_2m_max,temperature_2m_min,precipitation_probability_max",
        )
        .query("timezone", "Asia/Tokyo")
        .header("User-Agent", USER_AGENT)
        .config()
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .call()?
        .body_mut()
        .read_to_vec()?;

    let ruta = format!("{OPENMETEO_LANDING}/{celda}_{}.json", fecha_carga());
    fs::write(&ruta, crudo)?;
    Ok(ruta)
}

/// Primer y último día del período configurado, que se escribe como AAAA-AAAA.
fn periodo_historico() -> Result<(String, String), Box<dyn Error>> {
    let periodo = match std::env::var("HISTORICO_PERIODO") {
        Ok(v) if !v.trim().is_empty() => v.trim().to_string(),
        _ => HISTORICO_PERIODO.to_string(),
    };
    let anio = |texto: &str| texto.parse::<u16>().ok().filter(|_| texto.len() == 4);
    match periodo
        .split_once('-')
        .and_then(|(desde, hasta)| anio(desde).zip(anio(hasta)))
    {
        Some((desde, hasta)) if desde <= hasta => {
            Ok((format!("{desde}-01-01"), format!("{hasta}-12-31")))
        }
        _ => Err(format!(
            "HISTORICO_PERIODO tiene que ser AAAA-AAAA, por ejemplo {HISTORICO_PERIODO}: llegó {periodo}"
        )
        .into()),
    }
}

/// Celdas que ya tienen en Landing un archivo de este período. Mira las fechas de adentro, porque
/// el nombre solo dice cuándo se bajó.
fn celdas_bajadas(desde: &str, hasta: &str) -> Result<HashSet<String>, Box<dyn Error>> {
    let mut celdas = HashSet::new();
    for archivo in fs::read_dir(HISTORICO_LANDING)? {
        let archivo = archivo?;
        let nombre = archivo.file_name().to_string_lossy().into_owned();
        let Some((celda, _)) = nombre.split_once('_') else {
            continue;
        };
        let datos: serde_json::Value =
            serde_json::from_slice(&fs::read(archivo.path())?).unwrap_or_default();
        let dias = datos["daily"]["time"].as_array();
        if dias.is_some_and(|d| {
            d.first().is_some_and(|f| f == desde) && d.last().is_some_and(|f| f == hasta)
        }) {
            celdas.insert(celda.to_string());
        }
    }
    Ok(celdas)
}

/// Baja el clima diario del período configurado de cada celda H3 de resolución 5 con spots.
/// Saltea las celdas que ya lo tienen, así se puede retomar una corrida cortada.
fn openmeteo_historico() -> Result<(), Box<dyn Error>> {
    let (desde, hasta) = periodo_historico()?;
    let celdas = celdas_con_spots()?;
    fs::create_dir_all(HISTORICO_LANDING)?;
    let ya_bajadas = celdas_bajadas(&desde, &hasta)?;
    println!(
        "Open-Meteo histórico, {desde} a {hasta}: {} celdas, {} sin bajar",
        celdas.len(),
        celdas.iter().filter(|c| !ya_bajadas.contains(&c.0)).count()
    );
    let mut fallidas = 0;
    for (celda, latitud, longitud) in &celdas {
        if ya_bajadas.contains(celda) {
            println!("  {celda}: ya bajada, se saltea");
            continue;
        }
        match bajar_historico(celda, *latitud, *longitud, &desde, &hasta) {
            Ok(ruta) => println!("  guardado en {ruta}"),
            Err(e) => {
                println!("  ERROR en {celda}: {e}");
                fallidas += 1;
            }
        }
        // Como máximo una request por segundo.
        thread::sleep(Duration::from_secs(1));
    }
    if fallidas > 0 {
        return Err(format!("{fallidas} celdas sin bajar: volver a correr el comando").into());
    }
    Ok(())
}

/// Guarda la respuesta cruda y devuelve la ruta del archivo. Open-Meteo cuenta un pedido de
/// 10 años como cientos de llamadas: si corta con 429, espera y reintenta la misma celda.
fn bajar_historico(
    celda: &str,
    latitud: f64,
    longitud: f64,
    desde: &str,
    hasta: &str,
) -> Result<String, Box<dyn Error>> {
    for _ in 0..=HISTORICO_ESPERAS {
        let mut respuesta = ureq::get(HISTORICO_URL)
            .query("latitude", latitud.to_string())
            .query("longitude", longitud.to_string())
            .query("start_date", desde)
            .query("end_date", hasta)
            .query(
                "daily",
                "temperature_2m_max,temperature_2m_min,precipitation_sum,snowfall_sum",
            )
            .query("timezone", "Asia/Tokyo")
            .header("User-Agent", USER_AGENT)
            .config()
            .timeout_global(Some(Duration::from_secs(60)))
            .http_status_as_error(false)
            .build()
            .call()?;
        let estado = respuesta.status().as_u16();
        let crudo = respuesta.body_mut().read_to_vec()?;
        if estado == 200 {
            let ruta = format!("{HISTORICO_LANDING}/{celda}_{}.json", fecha_carga());
            fs::write(&ruta, crudo)?;
            return Ok(ruta);
        }
        let motivo = String::from_utf8_lossy(&crudo).into_owned();
        // El límite diario no se libera esperando.
        if estado != 429 || motivo.contains("Daily") {
            return Err(format!("HTTP {estado}: {motivo}").into());
        }
        println!("  {celda}: límite de uso, espera 60 s ({motivo})");
        thread::sleep(Duration::from_secs(60));
    }
    Err("sigue el límite de uso después de esperar".into())
}
