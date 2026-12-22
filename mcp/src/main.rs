//! Tabi · servidor MCP sobre DuckDB (F4). Expone los modelos Gold por stdio.
//! Se corre desde la raíz del repo: `cargo run -p mcp`.

mod itinerario;

use std::{error::Error, fs};

use duckdb::{types::Value as Dato, AccessMode, Config, Connection, ToSql};
use rmcp::{
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig},
    schemars::{self, JsonSchema},
    tool, tool_handler, tool_router,
    transport::stdio,
    ServerHandler, ServiceExt,
};
use serde::Deserialize;
use serde_json::{json, Map, Value};

const DUCKDB_PATH: &str = "data/tabi.duckdb";
const MANIFEST: &str = "dbt/target/manifest.json";
/// Tope de lugares en spots_por_obra y de vecinos en vecinos_de_un_spot.
const TOPE: usize = 10;

const FALTA_SPOT: &str = "vecinos_de_un_spot necesita un spot_id real, de los que devuelve spots_por_obra. Para armar un viaje se usa armar_itinerario.";

const FALTA_FECHA: &str =
    "falta la fecha o el mes: preguntárselos al usuario antes de dar datos del clima.";
/// Km desde las coordenadas pedidas hasta los que se acepta la zona más cercana. Es un supuesto.
const ZONA_KM: f64 = 20.0;

type Resultado<T> = Result<T, Box<dyn Error>>;

#[derive(Deserialize, JsonSchema)]
struct BuscarObra {
    /// Solo el título, en romaji, inglés o japonés, sin temporada ni arco.
    texto: String,
}

#[derive(Deserialize, JsonSchema)]
struct Obra {
    /// Id de la obra en AniList. Hay que pasar este o bangumi_id.
    #[serde(default)]
    #[schemars(with = "i64", skip_serializing_if = "Option::is_none")]
    anilist_id: Option<i64>,
    /// Id de la obra en Bangumi. Hay que pasar este o anilist_id.
    #[serde(default)]
    #[schemars(with = "i64", skip_serializing_if = "Option::is_none")]
    bangumi_id: Option<i64>,
}

#[derive(Deserialize, JsonSchema)]
struct SpotsDeObra {
    #[serde(flatten)]
    obra: Obra,
    /// Zona (celda H3 de resolución 7) para traer solo sus lugares, con detalle.
    #[serde(default)]
    #[schemars(with = "String", skip_serializing_if = "Option::is_none")]
    h3_res7: Option<String>,
    /// Parte del nombre de un lugar, tal como viene en los datos, para buscarlo.
    #[serde(default)]
    #[schemars(with = "String", skip_serializing_if = "Option::is_none")]
    nombre: Option<String>,
    /// true para sumar episodio, segundo de la escena e imagen.
    #[serde(default)]
    #[schemars(with = "bool", skip_serializing_if = "Option::is_none")]
    detalle: Option<bool>,
}

#[derive(Deserialize, JsonSchema)]
struct Spot {
    /// Id del spot, tal como lo devuelve spots_por_obra.
    // Acepta cualquier cosa para poder contestar qué hacer, en vez de un error de formato.
    #[schemars(with = "String")]
    spot_id: Option<Value>,
}

#[derive(Deserialize, JsonSchema)]
struct Clima {
    /// Celda H3 de resolución 7, tal como la devuelven las otras tools. Hay que pasar esta o las coordenadas.
    #[serde(default)]
    #[schemars(with = "String", skip_serializing_if = "Option::is_none")]
    h3_res7: Option<String>,
    /// Latitud del lugar, si no hay h3_res7. Por ejemplo, la de una ciudad.
    #[serde(default)]
    #[schemars(with = "f64", skip_serializing_if = "Option::is_none")]
    latitud: Option<f64>,
    /// Longitud del lugar, si no hay h3_res7.
    #[serde(default)]
    #[schemars(with = "f64", skip_serializing_if = "Option::is_none")]
    longitud: Option<f64>,
    /// AAAA-MM-DD si es un viaje con fecha. MM-DD, sin año, si pregunta en general cómo es una época.
    #[serde(default)]
    #[schemars(with = "String", skip_serializing_if = "Option::is_none")]
    fecha: Option<String>,
    /// Mes, de 1 a 12, solo si no hay ningún día. Una fiesta de día fijo tiene día: va en fecha.
    #[serde(default)]
    #[schemars(with = "i64", skip_serializing_if = "Option::is_none")]
    mes: Option<i64>,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
enum Tema {
    ZonaResidencial,
    Santuario,
    Tren,
    LugaresCambiados,
    Estafas,
    Emergencias,
}

#[derive(Deserialize, JsonSchema)]
struct Consejos {
    /// Tipo de lugar (zona_residencial, santuario, tren) o tema (lugares_cambiados, estafas, emergencias).
    tema: Tema,
}

struct Tabi;

#[tool_router]
impl Tabi {
    #[tool(
        description = "Describe los modelos de datos disponibles, con sus columnas. Usar para entender qué significa cada campo.",
        annotations(read_only_hint = true)
    )]
    async fn describir_datos(&self) -> CallToolResult {
        responder(describir_datos())
    }

    #[tool(
        description = "Busca obras de anime por título (romaji, inglés o japonés) y devuelve sus ids. Usar primero, para obtener el id que piden las otras tools.",
        annotations(read_only_hint = true)
    )]
    async fn buscar_obra(&self, Parameters(p): Parameters<BuscarObra>) -> CallToolResult {
        responder(buscar_obra(&p.texto))
    }

    #[tool(
        description = "Lista lugares reales de una obra: cantidad total y hasta 10 lugares, primero los de las zonas con más. Para encontrar uno puntual, pasar nombre. Para escena e imagen, pasar h3_res7 (una zona) o detalle=true. Cada lugar trae su atribucion (autor y link), que hay que citar al mostrarlo.",
        annotations(read_only_hint = true)
    )]
    async fn spots_por_obra(&self, Parameters(p): Parameters<SpotsDeObra>) -> CallToolResult {
        responder(spots_por_obra(&p))
    }

    #[tool(
        description = "Lista las zonas con lugares de una obra, de más a menos lugares de esa obra. Usar para armar días caminables.",
        annotations(read_only_hint = true)
    )]
    async fn zonas_de_obra(&self, Parameters(p): Parameters<Obra>) -> CallToolResult {
        responder(zonas_de_obra(&p))
    }

    #[tool(
        description = "Solo para consultar los vecinos de un spot puntual que pidió el usuario: los 10 más cercanos, con distancia y minutos a pie. No usar para armar ni modificar itinerarios: armar_itinerario y replanificar ya calculan los traslados. Son estimaciones en línea recta, no rutas por calles: hay que aclararlo.",
        annotations(read_only_hint = true)
    )]
    async fn vecinos_de_un_spot(&self, Parameters(p): Parameters<Spot>) -> CallToolResult {
        let spot_id = p.spot_id.as_ref().and_then(Value::as_str);
        responder(vecinos_de_un_spot(spot_id.unwrap_or_default()))
    }

    #[tool(
        description = "Clima de una zona o ciudad en una fecha o un mes. tipo dice qué es: pronostico, o historico (promedio de los últimos años, si la fecha no está en el pronóstico o solo hay mes). Sin fecha ni mes no llamarla: preguntar.",
        annotations(read_only_hint = true)
    )]
    async fn clima_zona(&self, Parameters(p): Parameters<Clima>) -> CallToolResult {
        responder(clima_zona(&p))
    }

    #[tool(
        description = "Devuelve consejos de etiqueta para un tipo de lugar, o de estafas o emergencias. Citar la fuente. Las filas con es_ejemplo en true son de muestra: hay que aclararlo.",
        annotations(read_only_hint = true)
    )]
    async fn consejos(&self, Parameters(p): Parameters<Consejos>) -> CallToolResult {
        responder(consejos(p.tema))
    }

    #[tool(
        description = "Arma y guarda un itinerario nuevo (versión 1) por día, con paradas ordenadas, minutos a pie estimados y km entre días. Cada parada agrupa escenas cercanas. Marca como excursion los días lejos del anterior: hay que avisarlo. Cada día ya trae en etiqueta los consejos de sus paradas: no llamar a consejos para eso; si es_ejemplo es true, aclarar que son de muestra. Necesita las obras, la cantidad de días y el ritmo."
    )]
    async fn armar_itinerario(
        &self,
        Parameters(p): Parameters<itinerario::Armar>,
    ) -> CallToolResult {
        responder(itinerario::armar(&p))
    }

    #[tool(
        description = "Cambia un itinerario guardado: cancela un día, quita una parada o un spot, o suma una obra (en un día nuevo al final). Usar quitar_parada cuando el usuario quiere sacar una parada o dejar de ir a un lugar: saca todas sus escenas en una sola llamada. Usar quitar_spot solo cuando quiere sacar una escena puntual y seguir pasando por el resto de la parada. Guarda una versión nueva y devuelve el diff contra la anterior y un resumen de la versión nueva completa: días, paradas de cada día, minutos a pie y excursiones. Con eso alcanza para responder: no llamar a ver_itinerario después de un cambio."
    )]
    async fn replanificar(
        &self,
        Parameters(p): Parameters<itinerario::Replanificar>,
    ) -> CallToolResult {
        responder(itinerario::replanificar(&p))
    }

    #[tool(
        description = "Muestra una versión guardada de un itinerario: días, paradas, minutos a pie estimados y clima de cada día si hay pronóstico.",
        annotations(read_only_hint = true)
    )]
    async fn ver_itinerario(&self, Parameters(p): Parameters<itinerario::Ver>) -> CallToolResult {
        responder(itinerario::ver(&p))
    }
}

#[tool_handler(router = Self::tool_router())]
impl ServerHandler for Tabi {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("tabi-mcp", env!("CARGO_PKG_VERSION")))
            .with_instructions(
                "Lugares reales de anime en Japón. Citar siempre fuente y atribucion. \
                 Lo que no está en las respuestas se informa como sin dato.",
            )
    }
}

#[tokio::main]
async fn main() -> Resultado<()> {
    Tabi.serve(stdio()).await?.waiting().await?;
    Ok(())
}

/// Los errores vuelven como resultado de la tool, para que el agente pueda leerlos.
fn responder(resultado: Resultado<Value>) -> CallToolResult {
    match resultado {
        Ok(valor) => CallToolResult::structured(valor),
        Err(e) => CallToolResult::error(vec![ContentBlock::text(e.to_string())]),
    }
}

fn describir_datos() -> Resultado<Value> {
    let texto = fs::read_to_string(MANIFEST)
        .map_err(|e| format!("no se pudo leer {MANIFEST} (¿falta correr dbt build?): {e}"))?;
    let manifest: Value = serde_json::from_str(&texto)?;
    let nodos = manifest["nodes"]
        .as_object()
        .ok_or("manifest.json sin nodes")?;
    let modelos: Vec<Value> = nodos
        .values()
        .filter(|n| n["resource_type"] == "model" && n["fqn"][1] == "gold")
        .map(|n| {
            let columnas: Vec<Value> = n["columns"]
                .as_object()
                .into_iter()
                .flat_map(|c| c.values())
                .map(|c| json!({"nombre": c["name"], "descripcion": c["description"]}))
                .collect();
            json!({"nombre": n["name"], "descripcion": n["description"], "columnas": columnas})
        })
        .collect();
    Ok(json!({"fuente": "anilist, anitabi, open-meteo", "modelos": modelos}))
}

fn buscar_obra(texto: &str) -> Resultado<Value> {
    let texto = texto.trim();
    if texto.is_empty() {
        return Err("texto vacío: hay que pasar parte de un título".into());
    }
    let mut obras = obras_por_titulo(texto)?;
    if obras.is_empty() {
        // Los títulos de AniList no dicen "temporada 2" en español: se prueba sin esa parte.
        let sin_temporada = consultar(
            r"select trim(regexp_replace(?, '(?i)[\s,(]*(temporada|season|t)\s*\d+\)?|\s*\d+(st|nd|rd|th|ra|da|ª|a)\s+(season|temporada)', '', 'g')) as texto",
            &[&texto],
        )?;
        let sin_temporada = sin_temporada[0]["texto"].as_str().unwrap_or_default();
        if sin_temporada != texto {
            obras = obras_por_titulo(sin_temporada)?;
        }
    }
    if obras.is_empty() {
        return obra_no_encontrada(texto);
    }
    Ok(json!({"fuente": "anilist", "obras": obras}))
}

fn obras_por_titulo(texto: &str) -> Resultado<Vec<Value>> {
    // Compara sin signos ni espacios, para que "Steins Gate" encuentre "Steins;Gate".
    consultar(
        r"with obras as (
             select *, regexp_replace(
                 strip_accents(lower(concat_ws(
                     chr(10), titulo_romaji, titulo_ingles, titulo_japones,
                     array_to_string(sinonimos, chr(10))
                 ))),
                 '[^\p{L}\p{N}\n]', '', 'g'
             ) as titulos
             from main_gold.gold_obras
         ),
         buscado as (
             select regexp_replace(strip_accents(lower(?)), '[^\p{L}\p{N}]', '', 'g') as texto
         )
         select anilist_id, bangumi_id, titulo_romaji, titulo_ingles, titulo_japones, temporada,
                episodios, anio, estudios, generos, cantidad_spots
         from obras, buscado
         where texto != '' and contains(titulos, texto)
         order by titulo_romaji",
        &[&texto],
    )
}

/// El agente registra el pedido a partir de `no_encontrada`.
fn obra_no_encontrada(texto: &str) -> Resultado<Value> {
    let disponibles: Vec<Value> = consultar(
        "select coalesce(titulo_ingles, titulo_romaji) as titulo from main_gold.gold_obras
         where cantidad_spots > 0 order by cantidad_spots desc, titulo",
        &[],
    )?
    .into_iter()
    .map(|mut o| o["titulo"].take())
    .collect();
    Ok(json!({
        "fuente": "anilist",
        "obras": [],
        "no_encontrada": texto,
        "disponibles": disponibles,
        "aclaracion": "Si es una de las disponibles con otro nombre, buscarla con ese título. Si no, no reintentar: decir que todavía no está cargada, nombrar 3 o 4 de las disponibles y ofrecer armar el viaje con alguna. No decir que se parecen a la pedida: es sin dato.",
    }))
}

/// Busca la obra por cualquiera de sus ids. Si vienen los dos, tienen que coincidir.
fn obtener_obra(p: &Obra) -> Resultado<(Value, i64)> {
    if p.anilist_id.is_none() && p.bangumi_id.is_none() {
        return Err("hay que pasar anilist_id o bangumi_id".into());
    }
    let obra = consultar(
        "select anilist_id, bangumi_id, titulo_romaji, temporada from main_gold.gold_obras
         where anilist_id = coalesce(?, anilist_id)
           and bangumi_id is not distinct from coalesce(?, bangumi_id)",
        &[&p.anilist_id, &p.bangumi_id],
    )?
    .pop()
    .ok_or("no hay ninguna obra con ese id: usar buscar_obra")?;
    let bangumi_id = obra["bangumi_id"]
        .as_i64()
        .ok_or("la obra no tiene bangumi_id confirmado: lugares sin dato")?;
    Ok((obra, bangumi_id))
}

fn spots_por_obra(p: &SpotsDeObra) -> Resultado<Value> {
    let (obra, bangumi_id) = obtener_obra(&p.obra)?;
    let zona = p.h3_res7.as_deref().filter(|z| !z.trim().is_empty());
    let nombre = p.nombre.as_deref().map(str::trim).unwrap_or_default();
    let detalle = if zona.is_some() || p.detalle == Some(true) {
        "episodio, segundo_escena, imagen_url,"
    } else {
        ""
    };
    let mut spots = consultar(
        &format!(
            "select spot_id, nombre, latitud, longitud, {detalle} h3_res7, origen, link_atribucion
             from main_gold.gold_spots
             where bangumi_id = ? and h3_res7 = coalesce(?, h3_res7)
               and contains(lower(coalesce(nombre, '')), lower(?))
             order by count(*) over (partition by h3_res7) desc, h3_res7, spot_id"
        ),
        &[&bangumi_id, &zona, &nombre],
    )?;
    let cantidad = spots.len();
    spots.truncate(TOPE);
    Ok(
        json!({"fuente": "anitabi", "obra": obra, "cantidad": cantidad, "mostrados": spots.len(), "spots": spots}),
    )
}

fn zonas_de_obra(p: &Obra) -> Resultado<Value> {
    let (obra, bangumi_id) = obtener_obra(p)?;
    let zonas = consultar(
        "select z.h3_res7, count(*) as spots_de_la_obra, z.cantidad_spots as spots_totales,
                z.obras, z.centroide_latitud, z.centroide_longitud
         from main_gold.gold_clusters_zona as z
         inner join main_gold.gold_spots as s on s.h3_res7 = z.h3_res7
         where s.bangumi_id = ?
         group by all
         order by spots_de_la_obra desc, z.h3_res7",
        &[&bangumi_id],
    )?;
    Ok(json!({"fuente": "anitabi", "obra": obra, "cantidad": zonas.len(), "zonas": zonas}))
}

fn vecinos_de_un_spot(spot_id: &str) -> Resultado<Value> {
    let origen = consultar(
        "select spot_id, nombre, latitud, longitud, origen, link_atribucion
         from main_gold.gold_spots where spot_id = ?",
        &[&spot_id],
    )?
    .pop()
    .ok_or(FALTA_SPOT)?;
    // Cada par está una sola vez en gold_traslados: el spot puede ser a o b.
    let mut vecinos = consultar(
        "select s.spot_id, s.nombre, s.bangumi_id, s.latitud, s.longitud,
                round(t.distancia_m) as distancia_m,
                round(t.tiempo_a_pie_min, 1) as tiempo_a_pie_min,
                t.metodo, s.origen, s.link_atribucion
         from main_gold.gold_traslados as t
         inner join main_gold.gold_spots as s
             on s.spot_id = if(t.spot_id_a = $1, t.spot_id_b, t.spot_id_a)
         where $1 in (t.spot_id_a, t.spot_id_b)
         order by t.distancia_m, s.spot_id",
        &[&spot_id],
    )?;
    let cantidad = vecinos.len();
    vecinos.truncate(TOPE);
    Ok(json!({
        "fuente": "anitabi",
        "aclaracion": "Distancia en línea recta y minutos a pie estimados con velocidad y desvío supuestos. No es una ruta por calles.",
        "desde": origen,
        "cantidad": cantidad,
        "mostrados": vecinos.len(),
        "vecinos": vecinos,
    }))
}

fn clima_zona(p: &Clima) -> Resultado<Value> {
    let fecha = p.fecha.as_deref().map(str::trim).filter(|f| !f.is_empty());
    if fecha.is_none() && p.mes.is_none() {
        return Err(FALTA_FECHA.into());
    }
    let (h3_res7, km) = zona_de(p)?;
    let mut salida = match (fecha, p.mes) {
        (Some(fecha), _) => clima_de_fecha(&h3_res7, fecha)?,
        (None, mes) => historico(
            "select mes, temperatura_max_promedio_c, temperatura_min_promedio_c,
                    dias_con_lluvia_pct, dias_con_nieve_pct, anios_usados
             from main_gold.gold_clima_historico_mes
             where h3_res7 = ? and mes = ?",
            &[&h3_res7, &mes],
        )?,
    };
    salida["fuente"] = "open-meteo".into();
    salida["h3_res7"] = h3_res7.into();
    if let Some(km) = km {
        salida["km_hasta_la_zona"] = itinerario::redondear(km).into();
    }
    Ok(salida)
}

/// Zona pedida o, si vienen coordenadas, la más cercana con lugares y a cuántos km queda.
fn zona_de(p: &Clima) -> Resultado<(String, Option<f64>)> {
    if let Some(zona) = p.h3_res7.as_deref().filter(|z| !z.trim().is_empty()) {
        return Ok((zona.trim().into(), None));
    }
    let (Some(latitud), Some(longitud)) = (p.latitud, p.longitud) else {
        return Err("hay que pasar h3_res7, o latitud y longitud".into());
    };
    let zonas = consultar(
        "select h3_res7, centroide_latitud, centroide_longitud from main_gold.gold_clusters_zona",
        &[],
    )?;
    zonas
        .iter()
        .filter_map(|z| {
            let centro = (
                z["centroide_latitud"].as_f64()?,
                z["centroide_longitud"].as_f64()?,
            );
            let km = itinerario::km((latitud, longitud), centro);
            Some((z["h3_res7"].as_str()?.to_owned(), km))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|(_, km)| *km <= ZONA_KM)
        .map(|(zona, km)| (zona, Some(km)))
        .ok_or_else(|| {
            format!("sin dato: no hay zonas con lugares a menos de {ZONA_KM} km de ese punto")
                .into()
        })
}

/// Pronóstico si la fecha está en el último bajado; si no, o si viene sin año, histórico.
fn clima_de_fecha(h3_res7: &str, fecha: &str) -> Resultado<Value> {
    // 2024 es bisiesto: así 02-29 también es válida sin año.
    let completa = if fecha.len() == 5 {
        format!("2024-{fecha}")
    } else {
        fecha.to_owned()
    };
    let valida = consultar(
        "select strftime(try_cast(? as date), '%Y-%m-%d') as fecha",
        &[&completa],
    )?;
    if valida[0]["fecha"] != completa.as_str() {
        return Err("fecha inválida: va como AAAA-MM-DD, o MM-DD sin año".into());
    }
    let semana = historico(
        "select desde, hasta, temperatura_max_promedio_c, temperatura_min_promedio_c,
                dias_con_lluvia_pct, dias_con_nieve_pct, anios_usados
         from main_gold.gold_clima_historico
         where h3_res7 = ? and ? between desde and hasta",
        &[&h3_res7, &&completa[5..]],
    );
    if completa == fecha {
        let pronostico = consultar(
            "select fecha::varchar as fecha, temperatura_max_c, temperatura_min_c,
                    probabilidad_lluvia_pct, fecha_carga::varchar as fecha_carga_utc
             from main_gold.gold_clima_zona
             where h3_res7 = ? and fecha = ?::date",
            &[&h3_res7, &completa],
        )?;
        if let Some(dia) = pronostico.into_iter().next() {
            let mut salida = json!({"tipo": "pronostico", "clima": dia});
            // Sin este campo, el modelo puede leer la falta de nieve como que no va a nevar.
            salida["clima"]["nieve"] = "sin dato en el pronóstico".into();
            if let Ok(semana) = &semana {
                let clima = &semana["clima"];
                salida["clima"]["nieve_historica"] = json!({
                    "aclaracion": "Promedio histórico de esa semana, no pronóstico. Si preguntan por nieve, decir que el pronóstico no trae ese dato y dar este porcentaje. No concluir si va a nevar o no.",
                    "desde": clima["desde"],
                    "hasta": clima["hasta"],
                    "dias_con_nieve_pct": clima["dias_con_nieve_pct"],
                    "anios_usados": clima["anios_usados"],
                });
            }
            return Ok(salida);
        }
    }
    semana
}

fn historico(sql: &str, parametros: &[&dyn ToSql]) -> Resultado<Value> {
    let clima = consultar(sql, parametros)?
        .pop()
        .ok_or("sin dato: no hay clima histórico para esa zona y ese período")?;
    Ok(json!({
        "tipo": "historico",
        "aclaracion": format!(
            "Promedio de los últimos {} años, no es un pronóstico: hay que decirlo.",
            clima["anios_usados"]
        ),
        "clima": clima,
    }))
}

fn consejos(tema: Tema) -> Resultado<Value> {
    const ETIQUETA: &str = "select tipo_regla, regla, fuente, fecha_relevamiento, es_ejemplo
         from main_gold.gold_etiqueta where tipo_lugar = ? order by regla_id";
    const SEGURIDAD: &str = "select tema, recomendacion, fuente, fecha_relevamiento, es_ejemplo
         from main_gold.gold_seguridad where categoria = ? order by consejo_id";
    let (sql, valor) = match tema {
        Tema::ZonaResidencial => (ETIQUETA, "zona_residencial"),
        Tema::Santuario => (ETIQUETA, "santuario_templo"),
        Tema::Tren => (ETIQUETA, "tren"),
        Tema::LugaresCambiados => (ETIQUETA, "general"),
        Tema::Estafas => (SEGURIDAD, "estafas"),
        Tema::Emergencias => (SEGURIDAD, "seguridad"),
    };
    let consejos = consultar(sql, &[&valor])?;
    if consejos.is_empty() {
        return Err("sin dato: no hay consejos cargados para ese tema".into());
    }
    let mut salida = json!({"cantidad": consejos.len(), "consejos": consejos});
    if consejos.iter().any(|c| c["es_ejemplo"] == true) {
        salida["aclaracion"] =
            "Las filas con es_ejemplo en true son de ejemplo, no datos relevados. Decirlo siempre en la respuesta, aunque no se muestren."
                .into();
    }
    Ok(salida)
}

/// Corre una consulta y devuelve cada fila como objeto JSON. Abre la base en cada
/// llamada para no dejarla tomada mientras dbt necesita escribir.
fn consultar(sql: &str, parametros: &[&dyn ToSql]) -> Resultado<Vec<Value>> {
    let ruta = std::env::var("DUCKDB_PATH").unwrap_or_else(|_| DUCKDB_PATH.into());
    let solo_lectura = Config::default().access_mode(AccessMode::ReadOnly)?;
    filas(
        &Connection::open_with_flags(ruta, solo_lectura)?,
        sql,
        parametros,
    )
}

/// Cada fila como objeto JSON. El autor y el link de un spot van juntos en `atribucion`.
fn filas(base: &Connection, sql: &str, parametros: &[&dyn ToSql]) -> Resultado<Vec<Value>> {
    let mut consulta = base.prepare(sql)?;
    let mut filas = consulta.query(parametros)?;
    let columnas = filas
        .as_ref()
        .ok_or("consulta sin resultado")?
        .column_names();

    let mut salida = Vec::new();
    while let Some(fila) = filas.next()? {
        let mut objeto = Map::new();
        for (i, columna) in columnas.iter().enumerate() {
            objeto.insert(columna.clone(), a_json(fila.get(i)?)?);
        }
        if let (Some(autor), Some(link)) =
            (objeto.remove("origen"), objeto.remove("link_atribucion"))
        {
            objeto.insert("atribucion".into(), json!({"autor": autor, "link": link}));
        }
        salida.push(Value::Object(objeto));
    }
    Ok(salida)
}

fn a_json(dato: Dato) -> Resultado<Value> {
    Ok(match dato {
        Dato::Null => Value::Null,
        Dato::Boolean(b) => b.into(),
        Dato::Int(n) => n.into(),
        Dato::BigInt(n) => n.into(),
        Dato::Double(n) => n.into(),
        Dato::Text(t) => t.into(),
        Dato::List(l) => l.into_iter().map(a_json).collect::<Resultado<Value>>()?,
        otro => return Err(format!("tipo de dato no soportado: {otro:?}").into()),
    })
}
