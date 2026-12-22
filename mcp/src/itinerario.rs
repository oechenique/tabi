//! Itinerarios versionados. El plan y el diff los arma este código, no el LLM.
//! El estado va en una base propia, con escritura; la de dbt sigue en solo lectura.

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    env,
    sync::{Mutex, PoisonError},
};

use duckdb::{params, Connection};
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{consultar, filas, obtener_obra, Obra, Resultado};

const APP_DUCKDB_PATH: &str = "data/tabi_app.duckdb";
const ACLARACION: &str = "Minutos a pie estimados en línea recta, con velocidad y desvío supuestos. No incluyen los viajes entre días. Los km entre días son en línea recta entre los centros de sus paradas. Paradas y minutos por día son un criterio del ritmo, no un dato. Cada parada agrupa escenas cercanas; lo que se camina entre ellas no está contado. Episodio, minuto y temporada de cada escena vienen solo si la fuente los tiene: si faltan y preguntan, son sin dato.";

/// DuckDB admite un solo escritor: las tools usan la base de a una por vez.
static TURNO: Mutex<()> = Mutex::new(());

const TABLAS: &str = "
create table if not exists itinerarios_versiones (
    itinerario_id bigint,
    version bigint,
    evento varchar not null,
    ritmo varchar not null,
    paradas_por_dia bigint not null,
    obras varchar not null,
    creado_utc timestamp not null,
    primary key (itinerario_id, version)
);
create table if not exists itinerarios_paradas (
    itinerario_id bigint,
    version bigint,
    dia bigint,
    orden bigint,
    fecha varchar,
    spot_id varchar not null,
    nombre varchar,
    h3_res7 varchar not null,
    bangumi_id bigint not null,
    autor varchar,
    link varchar,
    minutos_desde_anterior double,
    primary key (itinerario_id, version, dia, orden)
);
alter table itinerarios_versiones add column if not exists minutos_max double;
alter table itinerarios_paradas add column if not exists latitud double;
alter table itinerarios_paradas add column if not exists longitud double;
alter table itinerarios_paradas add column if not exists prioridad bigint;
alter table itinerarios_paradas add column if not exists segundo_escena bigint;
alter table itinerarios_paradas add column if not exists episodio varchar;
alter table itinerarios_paradas add column if not exists temporada bigint;
-- Escenas de cada parada además de la principal, que está en itinerarios_paradas.
create table if not exists itinerarios_escenas (
    itinerario_id bigint,
    version bigint,
    dia bigint,
    orden bigint,
    escena bigint,
    spot_id varchar not null,
    nombre varchar,
    h3_res7 varchar not null,
    bangumi_id bigint not null,
    autor varchar,
    link varchar,
    latitud double,
    longitud double,
    prioridad bigint,
    segundo_escena bigint,
    primary key (itinerario_id, version, dia, orden, escena)
);
alter table itinerarios_escenas add column if not exists episodio varchar;
alter table itinerarios_escenas add column if not exists temporada bigint;";

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
pub enum Ritmo {
    Tranqui,
    Normal,
    Intenso,
}

/// Topes de un día según el ritmo. Son un criterio configurable, no un dato.
/// Ver docs/adr/0009-criterio-itinerario.md.
#[derive(Clone, Copy)]
struct Criterio {
    paradas: usize,
    minutos: f64,
}

impl Ritmo {
    fn criterio(self) -> Resultado<(&'static str, Criterio)> {
        let (nombre, paradas, minutos) = match self {
            Self::Tranqui => (
                "tranqui",
                positivo("PARADAS_TRANQUI", 4)?,
                positivo("MINUTOS_TRANQUI", 60)?,
            ),
            Self::Normal => (
                "normal",
                positivo("PARADAS_NORMAL", 6)?,
                positivo("MINUTOS_NORMAL", 120)?,
            ),
            Self::Intenso => (
                "intenso",
                positivo("PARADAS_INTENSO", 9)?,
                positivo("MINUTOS_INTENSO", 180)?,
            ),
        };
        Ok((
            nombre,
            Criterio {
                paradas: paradas as usize,
                minutos: f64::from(minutos),
            },
        ))
    }
}

/// Lee un entero mayor que 0 del entorno. Si falta o está vacío, usa el valor por defecto.
fn positivo(variable: &str, por_defecto: u32) -> Resultado<u32> {
    match env::var(variable) {
        Ok(v) if !v.trim().is_empty() => match v.trim().parse() {
            Ok(n) if n > 0 => Ok(n),
            _ => Err(format!("{variable} tiene que ser un entero mayor que 0").into()),
        },
        _ => Ok(por_defecto),
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct Armar {
    /// Ids de AniList de las obras, tal como los devuelve buscar_obra.
    anilist_ids: Vec<i64>,
    /// Cantidad de días.
    dias: i64,
    /// Ritmo del viaje: define cuántas paradas y minutos a pie por día.
    ritmo: Ritmo,
    /// Fecha del primer día, AAAA-MM-DD. Pasarla solo si el usuario la dijo; sin fecha no hay clima.
    #[serde(default)]
    #[schemars(with = "String", skip_serializing_if = "Option::is_none")]
    fecha_inicio: Option<String>,
    /// Primer episodio, solo si el usuario dijo el número. Va con una sola obra.
    #[serde(default)]
    #[schemars(with = "i64", skip_serializing_if = "Option::is_none")]
    episodio_desde: Option<i64>,
    /// Último episodio, inclusive.
    #[serde(default)]
    #[schemars(with = "i64", skip_serializing_if = "Option::is_none")]
    episodio_hasta: Option<i64>,
}

/// Episodios que entran, con los dos extremos incluidos. Nulo es sin límite.
#[derive(Clone, Copy, Default)]
struct Episodios {
    desde: Option<i64>,
    hasta: Option<i64>,
}

impl Episodios {
    fn hay_rango(self) -> bool {
        self.desde.is_some() || self.hasta.is_some()
    }
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
pub enum Evento {
    CancelarDia,
    QuitarParada,
    QuitarSpot,
    SumarObra,
}

#[derive(Deserialize, JsonSchema)]
pub struct Replanificar {
    /// Id del itinerario. Se parte de su última versión.
    itinerario_id: i64,
    /// Qué cambia. quitar_parada saca una parada con todas sus escenas; quitar_spot, una sola
    /// escena. sumar_obra agrega un día al final para esa obra.
    evento: Evento,
    /// Número de día. Para cancelar_dia y quitar_parada.
    #[serde(default)]
    #[schemars(with = "i64", skip_serializing_if = "Option::is_none")]
    dia: Option<i64>,
    /// Número de parada dentro del día, desde 1. Solo para quitar_parada.
    #[serde(default)]
    #[schemars(with = "i64", skip_serializing_if = "Option::is_none")]
    parada: Option<i64>,
    /// Id del spot. Solo para quitar_spot.
    #[serde(default)]
    #[schemars(with = "String", skip_serializing_if = "Option::is_none")]
    spot_id: Option<String>,
    /// Id de AniList de la obra. Solo para sumar_obra.
    #[serde(default)]
    #[schemars(with = "i64", skip_serializing_if = "Option::is_none")]
    anilist_id: Option<i64>,
}

#[derive(Deserialize, JsonSchema)]
pub struct Ver {
    /// Id del itinerario.
    itinerario_id: i64,
    /// Número de versión. Si no se pasa, la última.
    #[serde(default)]
    #[schemars(with = "i64", skip_serializing_if = "Option::is_none")]
    version: Option<i64>,
}

#[derive(Clone)]
struct Lugar {
    spot_id: String,
    nombre: Option<String>,
    h3_res7: String,
    bangumi_id: i64,
    autor: Option<String>,
    link: Option<String>,
    /// Nulas en itinerarios guardados antes de que se registraran.
    latitud: Option<f64>,
    longitud: Option<f64>,
    /// De 1 (la más alta) a 3 si es imperdible.
    prioridad: Option<i64>,
    segundo_escena: Option<i64>,
    /// Texto, porque también puede ser un opening o un ending.
    episodio: Option<String>,
    temporada: Option<i64>,
}

impl Lugar {
    fn a_json(&self) -> Value {
        let mut lugar = json!({
            "spot_id": self.spot_id,
            "nombre": self.nombre,
            "atribucion": {"autor": self.autor, "link": self.link},
        });
        if self.prioridad.is_some() {
            lugar["imperdible"] = true.into();
        }
        // Sin dato no se manda el campo, para no gastar tokens: lo dice ACLARACION.
        if let Some(episodio) = &self.episodio {
            lugar["episodio"] = episodio.as_str().into();
        }
        if let Some(s) = self.segundo_escena {
            lugar["minuto"] = format!("{}:{:02}", s / 60, s % 60).into();
        }
        if let Some(temporada) = self.temporada {
            lugar["temporada"] = temporada.into();
        }
        lugar
    }
}

/// Escenas cercanas que se visitan juntas.
#[derive(Clone)]
struct Parada {
    /// Escena principal: le da nombre y ubicación a la parada.
    lugar: Lugar,
    otras: Vec<Lugar>,
    /// Nulo en la primera parada del día y si gold_traslados no tiene el par.
    minutos: Option<f64>,
}

impl Parada {
    /// La escena principal es el imperdible de mayor prioridad; si no hay, la de mayor
    /// segundo_escena; si no hay dato, la primera. Nulo si no hay escenas.
    fn nueva(mut escenas: Vec<Lugar>) -> Option<Self> {
        let (principal, _) = escenas
            .iter()
            .enumerate()
            .min_by_key(|(_, l)| (l.prioridad.unwrap_or(i64::MAX), Reverse(l.segundo_escena)))?;
        Some(Self {
            lugar: escenas.remove(principal),
            otras: escenas,
            minutos: None,
        })
    }

    /// Todas las escenas, con la principal primero.
    fn escenas(&self) -> impl Iterator<Item = &Lugar> {
        std::iter::once(&self.lugar).chain(&self.otras)
    }
}

#[derive(Clone)]
struct Dia {
    numero: i64,
    fecha: Option<String>,
    paradas: Vec<Parada>,
}

struct Version {
    itinerario_id: i64,
    version: i64,
    ritmo: String,
    criterio: Criterio,
    /// Ids de Bangumi.
    obras: Vec<i64>,
    dias: Vec<Dia>,
}

/// Minutos a pie entre pares de spots, en los dos sentidos.
struct Traslados(HashMap<String, HashMap<String, f64>>);

impl Traslados {
    /// Solo los pares entre lugares de estas obras: con todo el catálogo son decenas de miles.
    fn leer(obras: &[i64]) -> Resultado<Self> {
        let mut pares: HashMap<String, HashMap<String, f64>> = HashMap::new();
        for fila in consultar(
            "with lugares as (
                 select spot_id from main_gold.gold_spots
                 where list_contains(from_json(?, '[\"BIGINT\"]'), bangumi_id)
             )
             select spot_id_a, spot_id_b, tiempo_a_pie_min from main_gold.gold_traslados
             where spot_id_a in (from lugares) and spot_id_b in (from lugares)",
            &[&serde_json::to_string(obras)?],
        )? {
            let (a, b) = (texto(&fila, "spot_id_a")?, texto(&fila, "spot_id_b")?);
            let minutos = fila["tiempo_a_pie_min"]
                .as_f64()
                .ok_or("traslado sin minutos")?;
            pares
                .entry(a.clone())
                .or_default()
                .insert(b.clone(), minutos);
            pares.entry(b).or_default().insert(a, minutos);
        }
        Ok(Self(pares))
    }

    fn minutos(&self, a: &Lugar, b: &Lugar) -> Option<f64> {
        self.0.get(&a.spot_id)?.get(&b.spot_id).copied()
    }
}

pub fn armar(p: &Armar) -> Resultado<Value> {
    if p.anilist_ids.is_empty() {
        return Err("hay que pasar al menos una obra".into());
    }
    if p.dias < 1 {
        return Err("dias tiene que ser 1 o más".into());
    }
    let (ritmo, criterio) = p.ritmo.criterio()?;
    let mut obras = Vec::new();
    for id in &p.anilist_ids {
        let bangumi_id = bangumi_id(*id)?;
        if !obras.contains(&bangumi_id) {
            obras.push(bangumi_id);
        }
    }
    let episodios = Episodios {
        desde: p.episodio_desde,
        hasta: p.episodio_hasta,
    };
    if episodios.hay_rango() && obras.len() > 1 {
        return Err("el rango de episodios va con una sola obra".into());
    }
    if let (Some(desde), Some(hasta)) = (episodios.desde, episodios.hasta) {
        if desde > hasta {
            return Err("episodio_desde no puede ser mayor que episodio_hasta".into());
        }
    }
    let fecha = p.fecha_inicio.as_deref().filter(|f| !f.trim().is_empty());
    let dias = planificar(
        &obras,
        p.dias,
        criterio,
        1,
        fecha,
        &HashSet::new(),
        episodios,
    )?;

    let _turno = TURNO.lock().unwrap_or_else(PoisonError::into_inner);
    let mut base = abrir()?;
    let itinerario_id = filas(
        &base,
        "select coalesce(max(itinerario_id), 0) + 1 as id from itinerarios_versiones",
        &[],
    )?[0]["id"]
        .as_i64()
        .ok_or("no se pudo generar el id")?;
    let version = Version {
        itinerario_id,
        version: 1,
        ritmo: ritmo.into(),
        criterio,
        obras,
        dias,
    };
    let mut evento = json!({"evento": "armar"});
    if episodios.hay_rango() {
        evento["episodio_desde"] = episodios.desde.into();
        evento["episodio_hasta"] = episodios.hasta.into();
    }
    guardar(&mut base, &version, &evento)?;

    let mut salida = version.a_json()?;
    if episodios.hay_rango() {
        salida["episodios"] = json!({
            "desde": episodios.desde,
            "hasta": episodios.hasta,
            "aclaracion": "Solo entran escenas con número de episodio en la fuente: openings, endings y escenas sin ese dato quedan afuera.",
        });
    }
    if (version.dias.len() as i64) < p.dias {
        salida["aviso"] = "No hay lugares para más días: se armaron menos de los pedidos.".into();
    }
    let sin_lugar = version.obras_sin_paradas();
    if !sin_lugar.is_empty() {
        salida["obras_sin_paradas"] = titulos(&sin_lugar)?;
    }
    Ok(salida)
}

pub fn replanificar(p: &Replanificar) -> Resultado<Value> {
    let _turno = TURNO.lock().unwrap_or_else(PoisonError::into_inner);
    let mut base = abrir()?;
    let anterior = leer(&base, p.itinerario_id, None)?;
    let mut dias = anterior.dias.clone();
    let mut obras = anterior.obras.clone();

    let evento = match p.evento {
        Evento::CancelarDia => {
            let numero = p.dia.ok_or("cancelar_dia necesita dia")?;
            dias.retain(|d| d.numero != numero);
            if dias.len() == anterior.dias.len() {
                return Err(format!("el itinerario no tiene día {numero}").into());
            }
            json!({"evento": "cancelar_dia", "dia": numero})
        }
        Evento::QuitarParada => {
            let numero = p.dia.ok_or("quitar_parada necesita dia")?;
            let parada = p.parada.ok_or("quitar_parada necesita parada")?;
            let dia = dias
                .iter_mut()
                .find(|d| d.numero == numero)
                .ok_or_else(|| format!("el itinerario no tiene día {numero}"))?;
            let indice = usize::try_from(parada)
                .ok()
                .and_then(|n| n.checked_sub(1))
                .filter(|i| *i < dia.paradas.len())
                .ok_or_else(|| format!("el día {numero} no tiene parada {parada}"))?;
            dia.paradas.remove(indice);
            recalcular_tramos(&mut dia.paradas, &Traslados::leer(&obras)?);
            dias.retain(|d| !d.paradas.is_empty());
            json!({"evento": "quitar_parada", "dia": numero, "parada": parada})
        }
        Evento::QuitarSpot => {
            let spot_id = p.spot_id.as_deref().ok_or("quitar_spot necesita spot_id")?;
            let dia = dias
                .iter_mut()
                .find(|d| d.escenas().any(|l| l.spot_id == spot_id))
                .ok_or("ese spot no está en el itinerario")?;
            dia.paradas = dia
                .paradas
                .iter()
                .filter_map(|x| {
                    if x.escenas().all(|l| l.spot_id != spot_id) {
                        return Some(x.clone());
                    }
                    let quedan = x.escenas().filter(|l| l.spot_id != spot_id);
                    Parada::nueva(quedan.cloned().collect())
                })
                .collect();
            recalcular_tramos(&mut dia.paradas, &Traslados::leer(&obras)?);
            dias.retain(|d| !d.paradas.is_empty());
            json!({"evento": "quitar_spot", "spot_id": spot_id})
        }
        Evento::SumarObra => {
            let anilist_id = p.anilist_id.ok_or("sumar_obra necesita anilist_id")?;
            let nueva = bangumi_id(anilist_id)?;
            if obras.contains(&nueva) {
                return Err("esa obra ya está en el itinerario".into());
            }
            let ultimo = dias.last().ok_or("el itinerario no tiene días")?;
            let fecha = match &ultimo.fecha {
                Some(f) => Some(sumar_dias(f, 1)?),
                None => None,
            };
            let usados = dias
                .iter()
                .flat_map(Dia::escenas)
                .map(|l| l.spot_id.clone())
                .collect();
            let nuevos = planificar(
                &[nueva],
                1,
                anterior.criterio,
                ultimo.numero + 1,
                fecha.as_deref(),
                &usados,
                Episodios::default(),
            )?;
            dias.extend(nuevos);
            obras.push(nueva);
            json!({"evento": "sumar_obra", "anilist_id": anilist_id})
        }
    };
    if dias.is_empty() {
        return Err("el itinerario quedaría sin paradas: no se guardó el cambio".into());
    }

    let nueva = Version {
        itinerario_id: anterior.itinerario_id,
        version: anterior.version + 1,
        ritmo: anterior.ritmo.clone(),
        criterio: anterior.criterio,
        obras,
        dias,
    };
    guardar(&mut base, &nueva, &evento)?;
    let dias = nueva.dias_json(|d| {
        Ok(json!({
            "dia": d.numero,
            "fecha": d.fecha,
            "cantidad_paradas": d.paradas.len(),
            "paradas": d.paradas.iter().map(|x| &x.lugar.nombre).collect::<Vec<_>>(),
            "minutos_a_pie": redondear(d.minutos()),
        }))
    })?;
    let excursiones: Vec<&Value> = dias
        .iter()
        .filter(|d| d["excursion"] == true)
        .map(|d| &d["dia"])
        .collect();
    let avisos: Vec<String> = dias
        .iter()
        .filter(|d| d["excursion"] == true)
        .map(|d| {
            format!(
                "El día {} es una excursión, a {} km en línea recta del día anterior; tiempo de tren sin dato. Decirlo en la respuesta.",
                d["dia"], d["km_desde_dia_anterior"]
            )
        })
        .collect();
    let resumen = json!({
        "cantidad_dias": dias.len(),
        "minutos_a_pie": redondear(nueva.minutos()),
        "dias_de_excursion": excursiones,
        "avisos": avisos,
        "dias": dias,
    });
    Ok(json!({
        "fuente": "anitabi",
        "aclaracion": ACLARACION,
        "itinerario_id": nueva.itinerario_id,
        "version": nueva.version,
        "cambio": evento,
        "resumen": resumen,
        "diff": diff(&anterior, &nueva),
        "costos": "sin dato",
    }))
}

pub fn ver(p: &Ver) -> Resultado<Value> {
    let _turno = TURNO.lock().unwrap_or_else(PoisonError::into_inner);
    leer(&abrir()?, p.itinerario_id, p.version)?.a_json()
}

/// Arma los días con el criterio de docs/adr/0009-criterio-itinerario.md.
fn planificar(
    obras: &[i64],
    cantidad: i64,
    criterio: Criterio,
    primer_dia: i64,
    fecha: Option<&str>,
    excluidos: &HashSet<String>,
    episodios: Episodios,
) -> Resultado<Vec<Dia>> {
    let traslados = Traslados::leer(obras)?;
    let mut lugares = Vec::new();
    for obra in obras {
        for fila in consultar(
            "select s.spot_id, s.nombre, s.h3_res7, s.bangumi_id, s.origen as autor,
                    s.link_atribucion as link, s.latitud, s.longitud, s.prioridad,
                    s.segundo_escena::bigint as segundo_escena, s.episodio,
                    o.temporada::bigint as temporada
             from main_gold.gold_spots as s
             inner join main_gold.gold_obras as o on o.bangumi_id = s.bangumi_id
             where s.bangumi_id = $1
               and ($2::bigint is null or s.episodio_numero >= $2::bigint)
               and ($3::bigint is null or s.episodio_numero <= $3::bigint)
             order by s.spot_id",
            &[obra, &episodios.desde, &episodios.hasta],
        )? {
            let lugar = lugar(&fila)?;
            if !excluidos.contains(&lugar.spot_id) {
                lugares.push(lugar);
            }
        }
    }

    let metros = f64::from(positivo("AGRUPAR_METROS", 150)?);
    let mut disponibles = agrupar(lugares, metros);

    let mut zonas_usadas: HashSet<String> = HashSet::new();
    let mut dias = Vec::new();
    for (n, obra) in (0..cantidad).zip(obras.iter().cycle()) {
        let libre = |p: &&Parada| !zonas_usadas.contains(&p.lugar.h3_res7);
        let de_turno = |p: &&Parada| p.lugar.bangumi_id == *obra;
        let imperdible = disponibles
            .iter()
            .filter(|p| p.lugar.prioridad.is_some())
            .min_by_key(|p| (p.lugar.prioridad, !de_turno(p), p.lugar.spot_id.clone()));
        // Sin imperdibles: primero zonas sin usar de la obra de turno, después de
        // cualquiera, y por último lo que haya quedado en zonas ya visitadas.
        let Some(inicio) = imperdible
            .or_else(|| centro_de_zona(disponibles.iter().filter(libre).filter(de_turno)))
            .or_else(|| centro_de_zona(disponibles.iter().filter(libre)))
            .or_else(|| centro_de_zona(disponibles.iter()))
        else {
            break;
        };

        // gold_traslados tiene todos los pares de una zona y sus vecinas: si hay par con
        // el inicio, el lugar está en el grupo del día. Las vecinas ya usadas no entran.
        let grupo: Vec<&Parada> = disponibles
            .iter()
            .filter(|p| p.lugar.h3_res7 == inicio.lugar.h3_res7 || libre(p))
            .filter(|p| traslados.minutos(&inicio.lugar, &p.lugar).is_some())
            .collect();
        let paradas = recorrido(inicio, grupo, criterio, &traslados);

        let elegidas: HashSet<String> = paradas.iter().map(|x| x.lugar.spot_id.clone()).collect();
        zonas_usadas.extend(
            paradas
                .iter()
                .flat_map(Parada::escenas)
                .map(|l| l.h3_res7.clone()),
        );
        disponibles.retain(|p| !elegidas.contains(&p.lugar.spot_id));
        dias.push(Dia {
            numero: primer_dia + n,
            fecha: None,
            paradas,
        });
    }
    let mut dias = ordenar_por_cercania(dias);
    for (n, dia) in (0..).zip(&mut dias) {
        dia.numero = primer_dia + n;
        if let Some(f) = fecha {
            dia.fecha = Some(sumar_dias(f, n)?);
        }
    }
    if dias.is_empty() {
        if episodios.hay_rango() {
            return Err("sin dato: no hay lugares con número de episodio en ese rango".into());
        }
        return Err("no hay lugares cargados para esas obras".into());
    }
    Ok(dias)
}

/// Deja el primer día y sigue siempre por el más cercano al anterior, para no ir y volver entre
/// ciudades lejanas.
fn ordenar_por_cercania(mut quedan: Vec<Dia>) -> Vec<Dia> {
    let mut ordenados: Vec<Dia> = Vec::new();
    while !quedan.is_empty() {
        let desde = ordenados.last().and_then(Dia::centroide);
        let distancia = |d: &Dia| desde.zip(d.centroide()).map_or(0.0, |(a, b)| km(a, b));
        let proximo = (0..quedan.len())
            .min_by(|a, b| distancia(&quedan[*a]).total_cmp(&distancia(&quedan[*b])))
            .unwrap_or_default();
        ordenados.push(quedan.remove(proximo));
    }
    ordenados
}

/// Junta en una parada los lugares que están todos a menos de `metros` entre sí. Los
/// imperdibles se reparten primero; cada lugar va a la primera parada en la que entra.
fn agrupar(mut lugares: Vec<Lugar>, metros: f64) -> Vec<Parada> {
    let cerca = |a: &Lugar, b: &Lugar| {
        punto(a)
            .zip(punto(b))
            .is_some_and(|(a, b)| km(a, b) * 1000.0 < metros)
    };
    lugares.sort_by_key(|l| l.prioridad.unwrap_or(i64::MAX));
    let mut grupos: Vec<Vec<Lugar>> = Vec::new();
    for lugar in lugares {
        match grupos
            .iter_mut()
            .find(|g| g.iter().all(|l| cerca(l, &lugar)))
        {
            Some(grupo) => grupo.push(lugar),
            None => grupos.push(vec![lugar]),
        }
    }
    grupos.into_iter().filter_map(Parada::nueva).collect()
}

/// De la zona con más escenas, la parada más cercana al centro de las paradas de esa zona.
fn centro_de_zona<'a>(paradas: impl Iterator<Item = &'a Parada>) -> Option<&'a Parada> {
    let mut zonas: HashMap<&str, Vec<&Parada>> = HashMap::new();
    for parada in paradas {
        zonas.entry(&parada.lugar.h3_res7).or_default().push(parada);
    }
    let escenas = |z: &[&Parada]| z.iter().map(|p| p.escenas().count()).sum::<usize>();
    // En un empate gana la zona de id menor, para que el resultado sea reproducible.
    let (_, zona) = zonas
        .into_iter()
        .max_by(|a, b| escenas(&a.1).cmp(&escenas(&b.1)).then(b.0.cmp(a.0)))?;
    let centro = centroide(zona.iter().map(|p| &p.lugar))?;
    zona.into_iter()
        .filter_map(|p| Some((p, km(centro, punto(&p.lugar)?))))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(p, _)| p)
}

/// Vecino más cercano desde `inicio`, con los imperdibles antes que los comunes, hasta
/// llegar al tope de paradas o de minutos.
fn recorrido(
    inicio: &Parada,
    mut quedan: Vec<&Parada>,
    criterio: Criterio,
    traslados: &Traslados,
) -> Vec<Parada> {
    let mut actual = inicio;
    let mut total = 0.0;
    let mut paradas = vec![inicio.clone()];
    while paradas.len() < criterio.paradas {
        let proximo = quedan
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let minutos = traslados.minutos(&actual.lugar, &p.lugar)?;
                Some((i, p.lugar.prioridad.is_none(), minutos))
            })
            .filter(|(_, _, minutos)| total + minutos <= criterio.minutos)
            .min_by(|a, b| a.1.cmp(&b.1).then(a.2.total_cmp(&b.2)));
        let Some((i, _, minutos)) = proximo else {
            break;
        };
        actual = quedan.remove(i);
        total += minutos;
        paradas.push(Parada {
            minutos: Some(minutos),
            ..actual.clone()
        });
    }
    paradas
}

/// Recalcula los minutos entre paradas consecutivas sin cambiar el orden.
fn recalcular_tramos(paradas: &mut [Parada], traslados: &Traslados) {
    let mut anterior: Option<Lugar> = None;
    for parada in paradas {
        parada.minutos = anterior
            .as_ref()
            .and_then(|a| traslados.minutos(a, &parada.lugar));
        anterior = Some(parada.lugar.clone());
    }
}

fn punto(lugar: &Lugar) -> Option<(f64, f64)> {
    lugar.latitud.zip(lugar.longitud)
}

/// Promedio de coordenadas. Nulo si falta alguna.
fn centroide<'a>(lugares: impl Iterator<Item = &'a Lugar>) -> Option<(f64, f64)> {
    let puntos: Vec<(f64, f64)> = lugares.map(punto).collect::<Option<_>>()?;
    let n = puntos.len() as f64;
    let (latitud, longitud) = puntos
        .iter()
        .fold((0.0, 0.0), |(a, b), (lat, lon)| (a + lat, b + lon));
    (n > 0.0).then_some((latitud / n, longitud / n))
}

/// Distancia en línea recta (haversine) entre dos puntos (latitud, longitud) en grados.
pub fn km(a: (f64, f64), b: (f64, f64)) -> f64 {
    const RADIO_TIERRA_KM: f64 = 6371.0;
    let (lat_a, lat_b) = (a.0.to_radians(), b.0.to_radians());
    let h = ((lat_b - lat_a) / 2.0).sin().powi(2)
        + lat_a.cos() * lat_b.cos() * ((b.1 - a.1).to_radians() / 2.0).sin().powi(2);
    2.0 * RADIO_TIERRA_KM * h.sqrt().min(1.0).asin()
}

fn diff(antes: &Version, despues: &Version) -> Value {
    let solo_en = |a: &Version, b: &Version| -> Vec<Value> {
        let en_b: HashSet<&str> = b.lugares().map(|l| l.spot_id.as_str()).collect();
        a.lugares()
            .filter(|l| !en_b.contains(l.spot_id.as_str()))
            .map(|l| {
                let mut lugar = l.a_json();
                lugar["latitud"] = l.latitud.into();
                lugar["longitud"] = l.longitud.into();
                lugar
            })
            .collect()
    };
    let (entran, salen) = (solo_en(despues, antes), solo_en(antes, despues));
    json!({
        "contra_version": antes.version,
        "paradas_antes": antes.paradas(),
        "paradas_ahora": despues.paradas(),
        "escenas_que_entran": entran.len(),
        "escenas_que_salen": salen.len(),
        "entran": entran,
        "salen": salen,
        "minutos_a_pie_antes": redondear(antes.minutos()),
        "minutos_a_pie_ahora": redondear(despues.minutos()),
        "diferencia_minutos_a_pie": redondear(despues.minutos() - antes.minutos()),
        "km_entre_dias_antes": antes.km().map(redondear),
        "km_entre_dias_ahora": despues.km().map(redondear),
        "diferencia_km_entre_dias": antes.km().zip(despues.km()).map(|(a, b)| redondear(b - a)),
    })
}

impl Dia {
    fn minutos(&self) -> f64 {
        self.paradas.iter().filter_map(|x| x.minutos).sum()
    }

    fn escenas(&self) -> impl Iterator<Item = &Lugar> {
        self.paradas.iter().flat_map(Parada::escenas)
    }

    fn a_json(&self) -> Resultado<Value> {
        let paradas: Vec<Value> = self
            .paradas
            .iter()
            .enumerate()
            .map(|(i, x)| {
                let escenas: Vec<Value> = x.escenas().map(Lugar::a_json).collect();
                let mut parada = json!({
                    "parada": i + 1,
                    "nombre": x.lugar.nombre,
                    "h3_res7": x.lugar.h3_res7,
                    "latitud": x.lugar.latitud,
                    "longitud": x.lugar.longitud,
                    "escenas": escenas,
                });
                // La primera parada no tiene tramo; en las demás, null es sin dato.
                if i > 0 {
                    parada["minutos_desde_anterior"] = x.minutos.map(redondear).into();
                }
                parada
            })
            .collect();
        Ok(json!({
            "dia": self.numero,
            "fecha": self.fecha,
            "minutos_a_pie": redondear(self.minutos()),
            "centroide": self.centroide().map(|(lat, lon)| json!({"latitud": lat, "longitud": lon})),
            "clima": self.clima()?,
            "etiqueta": self.etiqueta()?,
            "paradas": paradas,
        }))
    }

    fn centroide(&self) -> Option<(f64, f64)> {
        centroide(self.paradas.iter().map(|x| &x.lugar))
    }

    /// Reglas de etiqueta de los tipos de lugar del día, con las paradas a las que aplican.
    fn etiqueta(&self) -> Resultado<Vec<Value>> {
        let ids: Vec<&str> = self.escenas().map(|l| l.spot_id.as_str()).collect();
        let filas = consultar(
            "select e.regla_id, e.tipo_lugar, e.tipo_regla, e.regla, e.fuente, e.es_ejemplo,
                    list(s.spot_id) as spots
             from main_gold.gold_etiqueta as e
             inner join main_gold.gold_spots as s on s.tipo_lugar = e.tipo_lugar
             where list_contains(from_json(?, '[\"VARCHAR\"]'), s.spot_id)
             group by all
             order by e.regla_id",
            &[&serde_json::to_string(&ids)?],
        )?;
        let mut reglas = Vec::new();
        for mut regla in filas {
            let spots = regla["spots"].take();
            let spots: HashSet<&str> = spots
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let paradas: Vec<i64> = (1i64..)
                .zip(&self.paradas)
                .filter(|(_, p)| p.escenas().any(|l| spots.contains(l.spot_id.as_str())))
                .map(|(numero, _)| numero)
                .collect();
            if let Some(campos) = regla.as_object_mut() {
                campos.remove("regla_id");
                campos.remove("spots");
                campos.insert("paradas".into(), paradas.into());
            }
            reglas.push(regla);
        }
        Ok(reglas)
    }

    /// Pronóstico de la zona de la primera parada.
    fn clima(&self) -> Resultado<Value> {
        let (Some(fecha), Some(primera)) = (&self.fecha, self.paradas.first()) else {
            return Ok("sin dato: el itinerario no tiene fecha de inicio".into());
        };
        let pronostico = consultar(
            "select temperatura_max_c, temperatura_min_c, probabilidad_lluvia_pct,
                    'open-meteo' as fuente
             from main_gold.gold_clima_zona
             where h3_res7 = ? and fecha = ?::date",
            &[&primera.lugar.h3_res7, fecha],
        )?
        .pop();
        Ok(pronostico.unwrap_or_else(|| "sin dato: no hay pronóstico para esa fecha".into()))
    }
}

impl Version {
    fn lugares(&self) -> impl Iterator<Item = &Lugar> {
        self.dias.iter().flat_map(Dia::escenas)
    }

    fn paradas(&self) -> usize {
        self.dias.iter().map(|d| d.paradas.len()).sum()
    }

    fn minutos(&self) -> f64 {
        self.dias.iter().map(Dia::minutos).sum()
    }

    /// Km en línea recta desde el día anterior, para cada día después del primero.
    /// Nulo si faltan coordenadas.
    fn tramos(&self) -> Vec<Option<f64>> {
        self.dias
            .windows(2)
            .map(|par| Some(km(par[0].centroide()?, par[1].centroide()?)))
            .collect()
    }

    /// Suma de los tramos entre días. Nula si falta alguno.
    fn km(&self) -> Option<f64> {
        self.tramos().into_iter().sum()
    }

    /// Pasa los días a JSON con `detalle` y les agrega el tramo desde el día anterior.
    fn dias_json(&self, detalle: impl Fn(&Dia) -> Resultado<Value>) -> Resultado<Vec<Value>> {
        let umbral = f64::from(positivo("EXCURSION_KM", 30)?);
        let mut dias: Vec<Value> = self.dias.iter().map(detalle).collect::<Resultado<_>>()?;
        for (dia, tramo) in dias.iter_mut().skip(1).zip(self.tramos()) {
            dia["km_desde_dia_anterior"] =
                tramo.map_or_else(|| "sin dato".into(), |km| redondear(km).into());
            if tramo.is_some_and(|km| km > umbral) {
                dia["excursion"] = true.into();
                dia["tiempo_de_tren"] = "sin dato".into();
            }
        }
        Ok(dias)
    }

    fn obras_sin_paradas(&self) -> Vec<i64> {
        let con: HashSet<i64> = self.lugares().map(|l| l.bangumi_id).collect();
        self.obras
            .iter()
            .copied()
            .filter(|o| !con.contains(o))
            .collect()
    }

    fn a_json(&self) -> Resultado<Value> {
        Ok(json!({
            "fuente": "anitabi",
            "aclaracion": ACLARACION,
            "itinerario_id": self.itinerario_id,
            "version": self.version,
            "obras": titulos(&self.obras)?,
            "ritmo": self.ritmo,
            "paradas_por_dia_max": self.criterio.paradas,
            "minutos_por_dia_max": self.criterio.minutos,
            "minutos_a_pie": redondear(self.minutos()),
            "km_entre_dias": self.km().map(redondear),
            "costos": "sin dato",
            "dias": self.dias_json(Dia::a_json)?,
        }))
    }
}

fn abrir() -> Resultado<Connection> {
    let ruta = env::var("TABI_APP_DUCKDB_PATH")
        .ok()
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| APP_DUCKDB_PATH.into());
    let base = Connection::open(ruta)?;
    base.execute_batch(TABLAS)?;
    Ok(base)
}

fn guardar(base: &mut Connection, v: &Version, evento: &Value) -> Resultado<()> {
    let tx = base.transaction()?;
    tx.execute(
        "insert into itinerarios_versiones
             (itinerario_id, version, evento, ritmo, paradas_por_dia, obras, minutos_max, creado_utc)
         values (?, ?, ?, ?, ?, ?, ?, now() at time zone 'UTC')",
        params![
            v.itinerario_id,
            v.version,
            evento.to_string(),
            v.ritmo,
            v.criterio.paradas as i64,
            serde_json::to_string(&v.obras)?,
            v.criterio.minutos
        ],
    )?;
    for dia in &v.dias {
        for (orden, parada) in (1i64..).zip(&dia.paradas) {
            let l = &parada.lugar;
            tx.execute(
                "insert into itinerarios_paradas
                     (itinerario_id, version, dia, orden, fecha, spot_id, nombre, h3_res7, bangumi_id,
                      autor, link, minutos_desde_anterior, latitud, longitud, prioridad,
                      segundo_escena, episodio, temporada)
                 values (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    v.itinerario_id,
                    v.version,
                    dia.numero,
                    orden,
                    dia.fecha,
                    l.spot_id,
                    l.nombre,
                    l.h3_res7,
                    l.bangumi_id,
                    l.autor,
                    l.link,
                    parada.minutos,
                    l.latitud,
                    l.longitud,
                    l.prioridad,
                    l.segundo_escena,
                    l.episodio,
                    l.temporada
                ],
            )?;
            for (escena, l) in (2i64..).zip(&parada.otras) {
                tx.execute(
                    "insert into itinerarios_escenas values (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    params![
                        v.itinerario_id,
                        v.version,
                        dia.numero,
                        orden,
                        escena,
                        l.spot_id,
                        l.nombre,
                        l.h3_res7,
                        l.bangumi_id,
                        l.autor,
                        l.link,
                        l.latitud,
                        l.longitud,
                        l.prioridad,
                        l.segundo_escena,
                        l.episodio,
                        l.temporada
                    ],
                )?;
            }
        }
    }
    Ok(tx.commit()?)
}

/// Lee una versión; sin número, la última.
fn leer(base: &Connection, itinerario_id: i64, version: Option<i64>) -> Resultado<Version> {
    let cabecera = filas(
        base,
        "select version, ritmo, paradas_por_dia, minutos_max, obras from itinerarios_versiones
         where itinerario_id = ? and version = coalesce(?, version)
         order by version desc limit 1",
        &[&itinerario_id, &version],
    )?
    .pop()
    .ok_or("no existe ese itinerario o esa versión")?;
    let version = cabecera["version"].as_i64().ok_or("versión inválida")?;

    // Los itinerarios viejos no tienen filas acá: cada parada es una sola escena.
    let mut otras: HashMap<(i64, i64), Vec<Lugar>> = HashMap::new();
    for fila in filas(
        base,
        "select * from itinerarios_escenas
         where itinerario_id = ? and version = ?
         order by dia, orden, escena",
        &[&itinerario_id, &version],
    )? {
        otras.entry(clave(&fila)?).or_default().push(lugar(&fila)?);
    }

    let mut dias: Vec<Dia> = Vec::new();
    for fila in filas(
        base,
        "select dia, orden, fecha, spot_id, nombre, h3_res7, bangumi_id, autor, link,
                minutos_desde_anterior, latitud, longitud, prioridad, segundo_escena,
                episodio, temporada
         from itinerarios_paradas
         where itinerario_id = ? and version = ?
         order by dia, orden",
        &[&itinerario_id, &version],
    )? {
        let clave = clave(&fila)?;
        let numero = clave.0;
        if dias.last().is_none_or(|d| d.numero != numero) {
            dias.push(Dia {
                numero,
                fecha: fila["fecha"].as_str().map(Into::into),
                paradas: Vec::new(),
            });
        }
        if let Some(dia) = dias.last_mut() {
            dia.paradas.push(Parada {
                lugar: lugar(&fila)?,
                otras: otras.remove(&clave).unwrap_or_default(),
                minutos: fila["minutos_desde_anterior"].as_f64(),
            });
        }
    }
    // Las versiones viejas no guardaron el tope de minutos: se usa el actual del ritmo.
    let ritmo: Ritmo = serde_json::from_value(cabecera["ritmo"].clone())?;
    let (nombre, actual) = ritmo.criterio()?;
    Ok(Version {
        itinerario_id,
        version,
        ritmo: nombre.into(),
        criterio: Criterio {
            paradas: cabecera["paradas_por_dia"]
                .as_u64()
                .ok_or("paradas_por_dia inválido")? as usize,
            minutos: cabecera["minutos_max"].as_f64().unwrap_or(actual.minutos),
        },
        obras: serde_json::from_str(&texto(&cabecera, "obras")?)?,
        dias,
    })
}

/// Día y orden de una parada.
fn clave(fila: &Value) -> Resultado<(i64, i64)> {
    fila["dia"]
        .as_i64()
        .zip(fila["orden"].as_i64())
        .ok_or_else(|| "parada sin día u orden".into())
}

fn lugar(fila: &Value) -> Resultado<Lugar> {
    Ok(Lugar {
        spot_id: texto(fila, "spot_id")?,
        nombre: fila["nombre"].as_str().map(Into::into),
        h3_res7: texto(fila, "h3_res7")?,
        bangumi_id: fila["bangumi_id"].as_i64().ok_or("spot sin obra")?,
        autor: fila["autor"].as_str().map(Into::into),
        link: fila["link"].as_str().map(Into::into),
        latitud: fila["latitud"].as_f64(),
        longitud: fila["longitud"].as_f64(),
        prioridad: fila["prioridad"].as_i64(),
        segundo_escena: fila["segundo_escena"].as_i64(),
        episodio: fila["episodio"].as_str().map(Into::into),
        temporada: fila["temporada"].as_i64(),
    })
}

fn bangumi_id(anilist_id: i64) -> Resultado<i64> {
    let obra = Obra {
        anilist_id: Some(anilist_id),
        bangumi_id: None,
    };
    Ok(obtener_obra(&obra)?.1)
}

fn titulos(obras: &[i64]) -> Resultado<Value> {
    obras
        .iter()
        .map(|id| {
            let obra = Obra {
                anilist_id: None,
                bangumi_id: Some(*id),
            };
            Ok(obtener_obra(&obra)?.0["titulo_romaji"].clone())
        })
        .collect()
}

fn sumar_dias(fecha: &str, dias: i64) -> Resultado<String> {
    let fila = consultar(
        "select (try_cast(? as date) + ?::integer)::varchar as fecha",
        &[&fecha, &dias],
    )?;
    fila[0]["fecha"]
        .as_str()
        .map(Into::into)
        .ok_or_else(|| "fecha_inicio inválida: usar AAAA-MM-DD".into())
}

fn texto(fila: &Value, campo: &str) -> Resultado<String> {
    Ok(fila[campo]
        .as_str()
        .ok_or_else(|| format!("falta {campo}"))?
        .into())
}

pub fn redondear(minutos: f64) -> f64 {
    // El + 0.0 evita mostrar -0.0.
    (minutos * 10.0).round() / 10.0 + 0.0
}
