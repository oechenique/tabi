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
const ACLARACION: &str = "Minutos a pie estimados en línea recta, con velocidad y desvío supuestos. No incluyen los viajes entre días. Las paradas por día son un criterio del ritmo, no un dato.";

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
);";

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
pub enum Ritmo {
    Tranqui,
    Normal,
    Intenso,
}

impl Ritmo {
    /// Nombre y paradas por día. La cantidad es un criterio configurable, no un dato.
    fn criterio(self) -> Resultado<(&'static str, usize)> {
        let (nombre, variable, por_defecto) = match self {
            Self::Tranqui => ("tranqui", "PARADAS_TRANQUI", 4),
            Self::Normal => ("normal", "PARADAS_NORMAL", 6),
            Self::Intenso => ("intenso", "PARADAS_INTENSO", 9),
        };
        let paradas = match env::var(variable) {
            Ok(v) if !v.trim().is_empty() => v
                .trim()
                .parse()
                .ok()
                .filter(|n| *n > 0)
                .ok_or(format!("{variable} tiene que ser un entero mayor que 0"))?,
            _ => por_defecto,
        };
        Ok((nombre, paradas))
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct Armar {
    /// Ids de AniList de las obras, tal como los devuelve buscar_obra.
    anilist_ids: Vec<i64>,
    /// Cantidad de días.
    dias: i64,
    /// Ritmo del viaje: define cuántas paradas por día.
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
}

impl Lugar {
    fn a_json(&self) -> Value {
        json!({
            "spot_id": self.spot_id,
            "nombre": self.nombre,
            "atribucion": {"autor": self.autor, "link": self.link},
        })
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
    paradas_por_dia: usize,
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
    let (ritmo, paradas_por_dia) = p.ritmo.criterio()?;
    let mut obras = Vec::new();
    for id in &p.anilist_ids {
        let bangumi_id = bangumi_id(*id)?;
        if !obras.contains(&bangumi_id) {
            obras.push(bangumi_id);
        }
    }
    let fecha = p.fecha_inicio.as_deref().filter(|f| !f.trim().is_empty());
    let dias = planificar(&obras, p.dias, paradas_por_dia, 1, fecha, &HashSet::new())?;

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
        paradas_por_dia,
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
            let quedan: Vec<Lugar> = dia
                .paradas
                .iter()
                .map(|x| x.lugar.clone())
                .filter(|l| l.spot_id != spot_id)
                .collect();
            dia.paradas = reordenar(&quedan, &Traslados::leer()?);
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
                anterior.paradas_por_dia,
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
        paradas_por_dia: anterior.paradas_por_dia,
        obras,
        dias,
    };
    guardar(&mut base, &nueva, &evento)?;
    let dias: Vec<Value> = nueva
        .dias
        .iter()
        .map(|d| {
            json!({
                "dia": d.numero,
                "fecha": d.fecha,
                "paradas": d.paradas.len(),
                "minutos_a_pie": redondear(d.minutos()),
            })
        })
        .collect();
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

/// Arma los días. Cada uno parte de la zona con más lugares de una obra (las obras se
/// turnan), suma las zonas vecinas y recorre por vecino más cercano.
fn planificar(
    obras: &[i64],
    cantidad: i64,
    tope: usize,
    primer_dia: i64,
    fecha: Option<&str>,
    excluidos: &HashSet<String>,
) -> Resultado<Vec<Dia>> {
    let traslados = Traslados::leer()?;
    let mut disponibles = Vec::new();
    for obra in obras {
        for fila in consultar(
            "select s.spot_id, s.nombre, s.h3_res7, s.bangumi_id, s.origen as autor,
                    s.link_atribucion as link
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
        // Primero zonas sin usar de la obra de turno, después de cualquiera, y por
        // último lo que haya quedado en zonas ya visitadas.
        let libre = |l: &&Lugar| !zonas_usadas.contains(&l.h3_res7);
        let semilla = zona_con_mas(
            disponibles
                .iter()
                .filter(libre)
                .filter(|l| l.bangumi_id == *obra),
        )
        .or_else(|| zona_con_mas(disponibles.iter().filter(libre)));
        let repetir = semilla.is_none();
        let Some(semilla) = semilla.or_else(|| zona_con_mas(disponibles.iter())) else {
            break;
        };

        let (inicios, otros): (Vec<&Lugar>, Vec<&Lugar>) = disponibles
            .iter()
            .filter(|l| repetir || libre(l))
            .partition(|l| l.h3_res7 == semilla);
        // gold_traslados tiene todos los pares de zonas vecinas: si hay par, son vecinas.
        let vecinas: HashSet<&str> = otros
            .iter()
            .filter(|l| inicios.iter().any(|i| traslados.minutos(i, l).is_some()))
            .map(|l| l.h3_res7.as_str())
            .collect();
        let mut grupo = inicios.clone();
        grupo.extend(
            otros
                .iter()
                .filter(|l| vecinas.contains(l.h3_res7.as_str())),
        );

        let paradas = mejor_recorrido(&grupo, inicios.len(), tope, &traslados, false);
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

fn zona_con_mas<'a>(lugares: impl Iterator<Item = &'a Lugar>) -> Option<String> {
    let mut cantidades: HashMap<&str, usize> = HashMap::new();
    for lugar in lugares {
        *cantidades.entry(&lugar.h3_res7).or_default() += 1;
    }
    // En un empate gana la zona de id menor, para que el resultado sea reproducible.
    cantidades
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0)))
        .map(|(zona, _)| zona.into())
}

/// Vuelve a ordenar las paradas de un día sin perder ninguna.
fn reordenar(lugares: &[Lugar], traslados: &Traslados) -> Vec<Parada> {
    let lugares: Vec<&Lugar> = lugares.iter().collect();
    mejor_recorrido(&lugares, lugares.len(), lugares.len(), traslados, true)
}

/// Prueba el vecino más cercano desde cada uno de los primeros `inicios` lugares y se
/// queda con el recorrido de más paradas y, a igual cantidad, menos minutos.
fn mejor_recorrido(
    lugares: &[&Lugar],
    inicios: usize,
    tope: usize,
    traslados: &Traslados,
    saltar: bool,
) -> Vec<Parada> {
    let huecos = |r: &[Parada]| r.iter().filter(|x| x.minutos.is_none()).count();
    (0..inicios)
        .map(|inicio| recorrido(lugares, inicio, tope, traslados, saltar))
        .min_by(|a, b| {
            b.len()
                .cmp(&a.len())
                .then(huecos(a).cmp(&huecos(b)))
                .then(suma(a).total_cmp(&suma(b)))
        })
        .unwrap_or_default()
}

/// Vecino más cercano. Si no queda ninguno con traslado conocido, corta o, con
/// `saltar`, sigue con el próximo lugar y deja esos minutos sin dato.
fn recorrido(
    lugares: &[&Lugar],
    inicio: usize,
    tope: usize,
    traslados: &Traslados,
    saltar: bool,
) -> Vec<Parada> {
    let mut quedan = lugares.to_vec();
    let mut actual = quedan.remove(inicio);
    let mut paradas = vec![Parada {
        lugar: actual.clone(),
        minutos: None,
    }];
    while paradas.len() < tope && !quedan.is_empty() {
        let cercano = quedan
            .iter()
            .enumerate()
            .filter_map(|(i, l)| Some((i, traslados.minutos(actual, l)?)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let (i, minutos) = match cercano {
            Some((i, m)) => (i, Some(m)),
            None if saltar => (0, None),
            None => break,
        };
        actual = quedan.remove(i);
        paradas.push(Parada {
            lugar: actual.clone(),
            minutos,
        });
    }
    paradas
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
            "clima": self.clima()?,
            "paradas": paradas,
        }))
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

    fn obras_sin_paradas(&self) -> Vec<i64> {
        let con: HashSet<i64> = self.lugares().map(|l| l.bangumi_id).collect();
        self.obras
            .iter()
            .copied()
            .filter(|o| !con.contains(o))
            .collect()
    }

    fn a_json(&self) -> Resultado<Value> {
        let dias: Vec<Value> = self
            .dias
            .iter()
            .map(Dia::a_json)
            .collect::<Resultado<_>>()?;
        Ok(json!({
            "fuente": "anitabi",
            "aclaracion": ACLARACION,
            "itinerario_id": self.itinerario_id,
            "version": self.version,
            "obras": titulos(&self.obras)?,
            "ritmo": self.ritmo,
            "paradas_por_dia_max": self.paradas_por_dia,
            "minutos_a_pie": redondear(self.minutos()),
            "costos": "sin dato",
            "dias": dias,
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
        "insert into itinerarios_versiones values (?, ?, ?, ?, ?, ?, now() at time zone 'UTC')",
        params![
            v.itinerario_id,
            v.version,
            evento.to_string(),
            v.ritmo,
            v.paradas_por_dia as i64,
            serde_json::to_string(&v.obras)?
        ],
    )?;
    for dia in &v.dias {
        for (orden, parada) in (1i64..).zip(&dia.paradas) {
            let l = &parada.lugar;
            tx.execute(
                "insert into itinerarios_paradas values (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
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
                    parada.minutos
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
        "select version, ritmo, paradas_por_dia, obras from itinerarios_versiones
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
                minutos_desde_anterior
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
    Ok(Version {
        itinerario_id,
        version,
        ritmo: texto(&cabecera, "ritmo")?,
        paradas_por_dia: cabecera["paradas_por_dia"]
            .as_u64()
            .ok_or("paradas_por_dia inválido")? as usize,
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
