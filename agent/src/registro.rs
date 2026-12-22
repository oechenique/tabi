//! Observabilidad: cada turno se guarda como un JSON en Landing. No incluye el texto de los
//! mensajes.

use std::{
    collections::BTreeSet,
    fs, io,
    sync::atomic::{AtomicU64, Ordering},
};

use chrono::{DateTime, Utc};
use serde::Serialize;

const LANDING: &str = "data/landing/agente";
const LANDING_PEDIDAS: &str = "data/landing/obras_pedidas";

/// Hace único el nombre de archivo dentro del proceso.
static NUMERO: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Origen {
    Api,
    Terminal,
    Eval,
}

/// Proveedor del LLM.
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Proveedor {
    Openrouter,
    Openai,
}

impl Proveedor {
    pub fn nombre(self) -> &'static str {
        match self {
            Self::Openrouter => "openrouter",
            Self::Openai => "openai",
        }
    }

    /// Variable de entorno con su clave.
    pub fn clave(self) -> &'static str {
        match self {
            Self::Openrouter => "OPENROUTER_API_KEY",
            Self::Openai => "OPENAI_API_KEY",
        }
    }
}

#[derive(Serialize)]
pub struct Turno {
    pub timestamp: String,
    pub session_id: String,
    pub origen: Origen,
    pub proveedor: Proveedor,
    pub modelo: String,
    /// Identifica la corrida de evals. Nulo en los demás orígenes.
    pub corrida_id: Option<String>,
    pub tools: Vec<String>,
    pub tokens_entrada: Option<u64>,
    pub tokens_salida: Option<u64>,
    pub latencia_ms: u64,
    pub error: Option<String>,
    /// Solo en el último turno de una eval.
    pub chequeos: Option<Vec<Chequeo>>,
}

#[derive(Clone, Serialize)]
pub struct Chequeo {
    pub chequeo: String,
    pub paso: bool,
    /// Por qué falló.
    pub motivo: Option<String>,
}

impl Turno {
    /// Si no se puede escribir, avisa y sigue: el registro no puede cortar una conversación.
    pub fn guardar(&self) {
        if let Err(e) = escribir(LANDING, self) {
            eprintln!("No se pudo guardar el turno en {LANDING}: {e}");
        }
    }

    /// Guarda las obras que se buscaron en este turno y no están cargadas, una vez cada una.
    pub fn guardar_pedidas(&self, titulos: &BTreeSet<String>) {
        for titulo in titulos {
            let pedida = ObraPedida {
                timestamp: &self.timestamp,
                session_id: &self.session_id,
                origen: self.origen,
                titulo,
            };
            if let Err(e) = escribir(LANDING_PEDIDAS, &pedida) {
                eprintln!("No se pudo guardar la obra pedida en {LANDING_PEDIDAS}: {e}");
            }
        }
    }
}

/// Pedido de una obra que no está cargada. Lleva solo el título buscado, no el mensaje.
#[derive(Serialize)]
struct ObraPedida<'a> {
    timestamp: &'a str,
    session_id: &'a str,
    origen: Origen,
    titulo: &'a str,
}

fn escribir(carpeta: &str, registro: &impl Serialize) -> io::Result<()> {
    fs::create_dir_all(carpeta)?;
    // El session_id lo elige el cliente de la API: no puede ir en la ruta.
    let ruta = format!(
        "{carpeta}/{}_{}_{}.json",
        std::process::id(),
        NUMERO.fetch_add(1, Ordering::Relaxed),
        marca(Utc::now())
    );
    serde_json::to_writer(fs::File::create_new(ruta)?, registro)?;
    Ok(())
}

/// Fecha y hora UTC con el formato de los nombres de archivo de Landing.
pub fn marca(momento: DateTime<Utc>) -> String {
    momento.format("%Y%m%dT%H%M%SZ").to_string()
}
