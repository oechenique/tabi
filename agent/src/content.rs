//! Resolución de contenido open core.
//!
//! Cada archivo (prompt, evals) se busca primero en la carpeta privada y, si no
//! existe ahí, en `public_samples/`. La carpeta privada se configura con
//! `TABI_PRIVATE_DIR` (por defecto `private`, relativa al directorio de trabajo,
//! que es la raíz del repo).

use std::env;
use std::path::PathBuf;

pub const PRIVATE_DIR_ENV: &str = "TABI_PRIVATE_DIR";
const DEFAULT_PRIVATE_DIR: &str = "private";
const SAMPLES_DIR: &str = "public_samples";

/// Carpeta privada configurada (exista o no).
pub fn private_dir() -> PathBuf {
    env::var_os(PRIVATE_DIR_ENV)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_PRIVATE_DIR))
}

/// Devuelve la ruta de `rel` en la carpeta privada si existe; si no, la de
/// `public_samples/` si existe; si no está en ninguna, `None`.
pub fn resolve(rel: &str) -> Option<PathBuf> {
    [private_dir(), PathBuf::from(SAMPLES_DIR)]
        .into_iter()
        .map(|dir| dir.join(rel))
        .find(|path| path.exists())
}
