//! Observabilidad: cada turno se guarda como un JSON en Landing. No incluye el texto de los
//! mensajes.

use std::{
    fs, io,
    sync::atomic::{AtomicU64, Ordering},
};

use chrono::{DateTime, Utc};
use serde::Serialize;

const LANDING: &str = "data/landing/agente";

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
        if let Err(e) = self.escribir() {
            eprintln!("No se pudo guardar el turno en {LANDING}: {e}");
        }
    }

    fn escribir(&self) -> io::Result<()> {
        fs::create_dir_all(LANDING)?;
        // El session_id lo elige el cliente de la API: no puede ir en la ruta.
        let ruta = format!(
            "{LANDING}/{}_{}_{}.json",
            std::process::id(),
            NUMERO.fetch_add(1, Ordering::Relaxed),
            marca(Utc::now())
        );
        serde_json::to_writer(fs::File::create_new(ruta)?, self)?;
        Ok(())
    }
}

/// Fecha y hora UTC con el formato de los nombres de archivo de Landing.
pub fn marca(momento: DateTime<Utc>) -> String {
    momento.format("%Y%m%dT%H%M%SZ").to_string()
}
