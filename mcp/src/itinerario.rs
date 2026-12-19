//! Itinerarios versionados. El plan y el diff los arma este código, no el LLM.
//! El estado va en una base propia, con escritura; la de dbt sigue en solo lectura.

use std::{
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
const ACLARACION: &str = "Minutos a pie estimados en línea recta, con velocidad y desvío supuestos. No incluyen los viajes entre días. Los km entre días son en línea recta entre los centros de sus paradas. Paradas y minutos por día son un criterio del ritmo, no un dato.";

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
alter table itinerarios_paradas add column if not exists prioridad bigint;";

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
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
pub enum Evento {
    CancelarDia,
    QuitarSpot,
    SumarObra,
}

#[derive(Deserialize, JsonSchema)]
pub struct Replanificar {
    /// Id del itinerario. Se parte de su última versión.
    itinerario_id: i64,
    /// Qué cambia. sumar_obra agrega un día al final para esa obra.
    evento: Evento,
    /// Número de día. Solo para cancelar_dia.
    #[serde(default)]
    #[schemars(with = "i64", skip_serializing_if = "Option::is_none")]
    dia: Option<i64>,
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
        lugar
    }
}

#[derive(Clone)]
struct Parada {
    lugar: Lugar,
    /// Nulo en la primera parada del día y si gold_traslados no tiene el par.
    minutos: Option<f64>,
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
    fn leer() -> Resultado<Self> {
        let mut pares: HashMap<String, HashMap<String, f64>> = HashMap::new();
        for fila in consultar(
            "select spot_id_a, spot_id_b, tiempo_a_pie_min from main_gold.gold_traslados",
            &[],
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
    let fecha = p.fecha_inicio.as_deref().filter(|f| !f.trim().is_empty());
    let dias = planificar(&obras, p.dias, criterio, 1, fecha, &HashSet::new())?;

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
    guardar(&mut base, &version, &json!({"evento": "armar"}))?;

    let mut salida = version.a_json()?;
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
        Evento::QuitarSpot => {
            let spot_id = p.spot_id.as_deref().ok_or("quitar_spot necesita spot_id")?;
            let dia = dias
                .iter_mut()
                .find(|d| d.paradas.iter().any(|x| x.lugar.spot_id == spot_id))
                .ok_or("ese spot no está en el itinerario")?;
            dia.paradas.retain(|x| x.lugar.spot_id != spot_id);
            recalcular_tramos(&mut dia.paradas, &Traslados::leer()?);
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
                .flat_map(|d| &d.paradas)
                .map(|x| x.lugar.spot_id.clone())
                .collect();
            let nuevos = planificar(
                &[nueva],
                1,
                anterior.criterio,
                ultimo.numero + 1,
                fecha.as_deref(),
                &usados,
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
            "paradas": d.paradas.len(),
            "minutos_a_pie": redondear(d.minutos()),
        }))
    })?;
    Ok(json!({
        "fuente": "anitabi",
        "aclaracion": ACLARACION,
        "itinerario_id": nueva.itinerario_id,
        "version": nueva.version,
        "cambio": evento,
        "dias": dias,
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
) -> Resultado<Vec<Dia>> {
    let traslados = Traslados::leer()?;
    let mut disponibles = Vec::new();
    for obra in obras {
        for fila in consultar(
            "select s.spot_id, s.nombre, s.h3_res7, s.bangumi_id, s.origen as autor,
                    s.link_atribucion as link, s.latitud, s.longitud, s.prioridad
             from main_gold.gold_spots as s
             inner join main_gold.gold_clusters_zona as z on z.h3_res7 = s.h3_res7
             where s.bangumi_id = ?
             order by s.spot_id",
            &[obra],
        )? {
            let lugar = lugar(&fila)?;
            if !excluidos.contains(&lugar.spot_id) {
                disponibles.push(lugar);
            }
        }
    }

    let mut zonas_usadas: HashSet<String> = HashSet::new();
    let mut dias = Vec::new();
    for (n, obra) in (0..cantidad).zip(obras.iter().cycle()) {
        let libre = |l: &&Lugar| !zonas_usadas.contains(&l.h3_res7);
        let de_turno = |l: &&Lugar| l.bangumi_id == *obra;
        let imperdible = disponibles
            .iter()
            .filter(|l| l.prioridad.is_some())
            .min_by_key(|l| (l.prioridad, !de_turno(l), l.spot_id.clone()));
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
        let grupo: Vec<&Lugar> = disponibles
            .iter()
            .filter(|l| l.h3_res7 == inicio.h3_res7 || libre(l))
            .filter(|l| traslados.minutos(inicio, l).is_some())
            .collect();
        let paradas = recorrido(inicio, grupo, criterio, &traslados);

        let elegidos: HashSet<String> = paradas.iter().map(|x| x.lugar.spot_id.clone()).collect();
        zonas_usadas.extend(paradas.iter().map(|x| x.lugar.h3_res7.clone()));
        disponibles.retain(|l| !elegidos.contains(&l.spot_id));
        dias.push(Dia {
            numero: primer_dia + n,
            fecha: match fecha {
                Some(f) => Some(sumar_dias(f, n)?),
                None => None,
            },
            paradas,
        });
    }
    if dias.is_empty() {
        return Err("no hay lugares cargados para esas obras".into());
    }
    Ok(dias)
}

/// De la zona con más lugares, el más cercano al centro de los lugares de esa zona.
fn centro_de_zona<'a>(lugares: impl Iterator<Item = &'a Lugar>) -> Option<&'a Lugar> {
    let mut zonas: HashMap<&str, Vec<&Lugar>> = HashMap::new();
    for lugar in lugares {
        zonas.entry(&lugar.h3_res7).or_default().push(lugar);
    }
    // En un empate gana la zona de id menor, para que el resultado sea reproducible.
    let (_, zona) = zonas
        .into_iter()
        .max_by(|a, b| a.1.len().cmp(&b.1.len()).then(b.0.cmp(a.0)))?;
    let centro = centroide(zona.iter().copied())?;
    zona.into_iter()
        .filter_map(|l| Some((l, km(centro, (l.latitud?, l.longitud?)))))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(l, _)| l)
}

/// Vecino más cercano desde `inicio`, con los imperdibles antes que los comunes, hasta
/// llegar al tope de paradas o de minutos.
fn recorrido(
    inicio: &Lugar,
    mut quedan: Vec<&Lugar>,
    criterio: Criterio,
    traslados: &Traslados,
) -> Vec<Parada> {
    let mut actual = inicio;
    let mut total = 0.0;
    let mut paradas = vec![Parada {
        lugar: inicio.clone(),
        minutos: None,
    }];
    while paradas.len() < criterio.paradas {
        let proximo = quedan
            .iter()
            .enumerate()
            .filter_map(|(i, l)| Some((i, l.prioridad.is_none(), traslados.minutos(actual, l)?)))
            .filter(|(_, _, minutos)| total + minutos <= criterio.minutos)
            .min_by(|a, b| a.1.cmp(&b.1).then(a.2.total_cmp(&b.2)));
        let Some((i, _, minutos)) = proximo else {
            break;
        };
        actual = quedan.remove(i);
        total += minutos;
        paradas.push(Parada {
            lugar: actual.clone(),
            minutos: Some(minutos),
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

/// Promedio de coordenadas. Nulo si falta alguna.
fn centroide<'a>(lugares: impl Iterator<Item = &'a Lugar>) -> Option<(f64, f64)> {
    let puntos: Vec<(f64, f64)> = lugares
        .map(|l| Some((l.latitud?, l.longitud?)))
        .collect::<Option<_>>()?;
    let n = puntos.len() as f64;
    let (latitud, longitud) = puntos
        .iter()
        .fold((0.0, 0.0), |(a, b), (lat, lon)| (a + lat, b + lon));
    (n > 0.0).then_some((latitud / n, longitud / n))
}

/// Distancia en línea recta (haversine) entre dos puntos (latitud, longitud) en grados.
fn km(a: (f64, f64), b: (f64, f64)) -> f64 {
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
            .map(Lugar::a_json)
            .collect()
    };
    let (entran, salen) = (solo_en(despues, antes), solo_en(antes, despues));
    json!({
        "contra_version": antes.version,
        "cantidad_entran": entran.len(),
        "cantidad_salen": salen.len(),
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
        suma(&self.paradas)
    }

    fn a_json(&self) -> Resultado<Value> {
        let paradas: Vec<Value> = self
            .paradas
            .iter()
            .enumerate()
            .map(|(i, x)| {
                let mut parada = x.lugar.a_json();
                parada["h3_res7"] = x.lugar.h3_res7.clone().into();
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
            "paradas": paradas,
        }))
    }

    fn centroide(&self) -> Option<(f64, f64)> {
        centroide(self.paradas.iter().map(|x| &x.lugar))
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
        self.dias.iter().flat_map(|d| &d.paradas).map(|x| &x.lugar)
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
                      autor, link, minutos_desde_anterior, latitud, longitud, prioridad)
                 values (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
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
                    l.prioridad
                ],
            )?;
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

    let mut dias: Vec<Dia> = Vec::new();
    for fila in filas(
        base,
        "select dia, fecha, spot_id, nombre, h3_res7, bangumi_id, autor, link,
                minutos_desde_anterior, latitud, longitud, prioridad
         from itinerarios_paradas
         where itinerario_id = ? and version = ?
         order by dia, orden",
        &[&itinerario_id, &version],
    )? {
        let numero = fila["dia"].as_i64().ok_or("día inválido")?;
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

fn suma(paradas: &[Parada]) -> f64 {
    paradas.iter().filter_map(|x| x.minutos).sum()
}

fn redondear(minutos: f64) -> f64 {
    // El + 0.0 evita mostrar -0.0.
    (minutos * 10.0).round() / 10.0 + 0.0
}
