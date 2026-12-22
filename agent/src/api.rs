//! API web del agente (F6a). Por defecto escucha solo en 127.0.0.1.

use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr},
    sync::{Arc, Mutex, PoisonError},
    time::Instant,
};

use axum::{
    extract::{Path, State},
    http::{header, request::Parts, HeaderValue, Method, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use rig::tool::rmcp::McpConnection;
use rmcp::model::CallToolRequestParams;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tower_http::cors::{AllowOrigin, CorsLayer};

use crate::{geojson, limite, registro::Origen, turno, Agente, Resultado, Sesion};

/// Valores por defecto de lo que se configura en .env.
const PUERTO: u64 = 3000;
const MAX_SESIONES: u64 = 20;

struct Api {
    agente: Agente,
    mcp: McpConnection,
    max_tool_calls: u64,
    max_caracteres: u64,
    max_sesiones: usize,
    sesiones: Mutex<HashMap<String, Abierta>>,
}

struct Abierta {
    /// Un turno a la vez por sesión: el segundo espera al primero.
    sesion: Arc<tokio::sync::Mutex<Sesion>>,
    ultimo_uso: Instant,
}

#[derive(Deserialize)]
struct Pedido {
    session_id: String,
    mensaje: String,
    ritmo: Option<Ritmo>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Ritmo {
    Tranqui,
    Normal,
    Intenso,
}

impl Ritmo {
    fn nombre(self) -> &'static str {
        match self {
            Self::Tranqui => "tranqui",
            Self::Normal => "normal",
            Self::Intenso => "intenso",
        }
    }
}

struct Falla(StatusCode, String);

impl IntoResponse for Falla {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error": self.1}))).into_response()
    }
}

pub async fn servir(
    agente: Agente,
    mcp: McpConnection,
    max_tool_calls: u64,
    max_caracteres: u64,
) -> Resultado<()> {
    let puerto = u16::try_from(limite("TABI_API_PORT", PUERTO)?)
        .map_err(|_| "TABI_API_PORT tiene que ser un puerto válido, hasta 65535")?;
    let host = match std::env::var("TABI_API_HOST") {
        Ok(v) if !v.trim().is_empty() => v
            .trim()
            .parse()
            .map_err(|_| "TABI_API_HOST tiene que ser una IP, por ejemplo 127.0.0.1")?,
        _ => IpAddr::from(Ipv4Addr::LOCALHOST),
    };
    let api = Api {
        agente,
        mcp,
        max_tool_calls,
        max_caracteres,
        max_sesiones: usize::try_from(limite("TABI_API_MAX_SESIONES", MAX_SESIONES)?)?,
        sesiones: Mutex::default(),
    };
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(|origen: &HeaderValue, _: &Parts| {
            es_local(origen)
        }))
        .allow_methods([Method::GET, Method::POST])
        .allow_headers([header::CONTENT_TYPE]);
    let rutas = Router::new()
        .route("/api/health", get(health))
        .route("/api/chat", post(chat))
        .route("/api/itinerario/{id}/{version}", get(itinerario))
        .layer(cors)
        .with_state(Arc::new(api));

    let escucha = TcpListener::bind((host, puerto))
        .await
        .map_err(|e| format!("no se pudo abrir el puerto {puerto}: {e}"))?;
    println!("Tabi · API en http://{}", escucha.local_addr()?);
    Ok(axum::serve(escucha, rutas).await?)
}

/// Compara el host exacto, para que no pase algo como localhost.otro.com.
fn es_local(origen: &HeaderValue) -> bool {
    origen
        .to_str()
        .ok()
        .and_then(|o| o.parse::<Uri>().ok())
        .is_some_and(|uri| matches!(uri.host(), Some("localhost" | "127.0.0.1" | "[::1]")))
}

async fn health() -> Json<Value> {
    Json(json!({"estado": "ok"}))
}

async fn chat(
    State(api): State<Arc<Api>>,
    Json(pedido): Json<Pedido>,
) -> Result<Json<Value>, Falla> {
    let invalido = |motivo: String| Falla(StatusCode::BAD_REQUEST, motivo);
    let mensaje = pedido.mensaje.trim();
    if pedido.session_id.trim().is_empty() || mensaje.is_empty() {
        return Err(invalido("Faltan session_id o mensaje.".into()));
    }
    if mensaje.chars().count() as u64 > api.max_caracteres {
        return Err(invalido(format!(
            "El mensaje pasa los {} caracteres: acortalo.",
            api.max_caracteres
        )));
    }

    let pregunta = match pedido.ritmo {
        Some(ritmo) => format!(
            "{mensaje}\n\n(Ritmo elegido en la interfaz: {}. Usalo si hay que armar un itinerario nuevo y el mensaje no pide otro.)",
            ritmo.nombre()
        ),
        None => mensaje.to_string(),
    };

    let sesion = api.sesion(&pedido.session_id)?;
    let mut sesion = sesion.lock().await;
    let (respuesta, registro) = turno(
        &api.agente,
        &mut sesion,
        &pregunta,
        api.max_tool_calls,
        Origen::Api,
        &pedido.session_id,
    )
    .await;
    registro.guardar();
    let respuesta = respuesta.map_err(|e| {
        eprintln!("ERROR en /api/chat: {e}");
        Falla(
            StatusCode::BAD_GATEWAY,
            "El agente no pudo responder: el detalle está en la consola del servidor.".into(),
        )
    })?;
    respuesta.mostrar_tokens();
    Ok(Json(json!({
        "session_id": pedido.session_id,
        "respuesta": respuesta.texto,
        "creditos": respuesta.creditos,
        "geojson": geojson::coleccion(&respuesta.resultados),
    })))
}

async fn itinerario(
    State(api): State<Arc<Api>>,
    Path((id, version)): Path<(i64, i64)>,
) -> Result<Json<Value>, Falla> {
    let interno = |motivo: String| {
        eprintln!("ERROR en /api/itinerario: {motivo}");
        Falla(
            StatusCode::BAD_GATEWAY,
            "No se pudo leer el itinerario: el detalle está en la consola del servidor.".into(),
        )
    };
    let mut pedido = CallToolRequestParams::new("ver_itinerario");
    pedido.arguments = json!({"itinerario_id": id, "version": version})
        .as_object()
        .cloned();
    let resultado = api
        .mcp
        .peer()
        .call_tool(pedido)
        .await
        .map_err(|e| interno(e.to_string()))?;
    if resultado.is_error == Some(true) {
        let motivo = resultado
            .content
            .iter()
            .filter_map(|c| c.as_text())
            .map(|t| t.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        // Es el texto con el que ver_itinerario avisa que no encontró la versión.
        return Err(if motivo.starts_with("no existe ese itinerario") {
            Falla(StatusCode::NOT_FOUND, motivo)
        } else {
            interno(motivo)
        });
    }
    let datos = resultado
        .structured_content
        .ok_or_else(|| interno("ver_itinerario no devolvió datos".into()))?;
    Ok(Json(geojson::coleccion(&[datos])))
}

impl Api {
    /// Devuelve la sesión o la crea. Al llegar al tope descarta la que lleva más tiempo sin
    /// uso, sin tocar las que están respondiendo.
    fn sesion(&self, id: &str) -> Result<Arc<tokio::sync::Mutex<Sesion>>, Falla> {
        let mut sesiones = self.sesiones.lock().unwrap_or_else(PoisonError::into_inner);
        if !sesiones.contains_key(id) && sesiones.len() >= self.max_sesiones {
            let vieja = sesiones
                .iter()
                .filter(|(_, a)| Arc::strong_count(&a.sesion) == 1)
                .min_by_key(|(_, a)| a.ultimo_uso)
                .map(|(id, _)| id.clone())
                .ok_or_else(|| {
                    Falla(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "Todas las sesiones están ocupadas: probá en un rato.".into(),
                    )
                })?;
            sesiones.remove(&vieja);
        }
        let abierta = sesiones.entry(id.into()).or_insert_with(|| Abierta {
            sesion: Arc::default(),
            ultimo_uso: Instant::now(),
        });
        abierta.ultimo_uso = Instant::now();
        Ok(abierta.sesion.clone())
    }
}
