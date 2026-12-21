# Tabi 旅 — Travel Anime-Based Itineraries

Agente de viajes especializado en **seichi junrei** (聖地巡礼): viajes a Japón para visitar las locaciones reales de anime.

Le decís qué obras te gustan, cuántos días tenés y qué presupuesto manejás. Tabi arma el itinerario agrupando spots por zona caminable, estima costos con fuente y fecha, replanifica ante cambios (cancelaciones, lluvia, obras nuevas) mostrando el diff, y te cuenta la etiqueta de cada tipo de lugar. No reserva, no cobra y no inventa precios: lo que no tiene dato lo informa como `sin dato`.

Es una POC de portfolio: un lakehouse local con DuckDB + dbt, ingesta en Rust y una capa agéntica servida por MCP.

> Estado: **F0 · Scaffold**. Estructura del repo y proyectos vacíos. Todavía no hay ingesta, modelos ni agente.

## Arquitectura en capas

```
FRONT           Mapa (MapLibre) + chat
API             Axum (Rust)
CAPA AGÉNTICA   Agente (crate rig) + servidor MCP en Rust
                Expone Gold + semántica de dbt (manifest.json)
GOLD            dbt · modelos listos para el agente
SILVER          dbt · limpieza, dedupe, contratos, tests
BRONZE          dbt · tipado + metadatos de carga
LANDING         archivos crudos inmutables (Parquet / JSON)
INGESTA         binario Rust con scheduler interno
```

- **Landing** (`data/landing/`): crudos inmutables tal como llegan de las fuentes. Reprocesables, fuera de git.
- **Bronze**: tablas tipadas con metadatos de carga.
- **Silver**: limpieza, dedupe y contratos de datos (tests de dbt).
- **Gold**: modelos listos para el agente, con descripción en `schema.yml`.
- **Capa agéntica**: servidor MCP sobre DuckDB que expone Gold y la semántica del `manifest.json` de dbt; agente con `rig` detrás de una API Axum.

Motor: DuckDB (con extensiones spatial y h3). Orquestación sin Airflow: scheduler interno en Rust que dispara `dbt build` al terminar la ingesta. Decisiones en [`docs/adr/`](docs/adr/) y brief completo en [`docs/brief.md`](docs/brief.md).

## Stack

| Pieza | Tecnología |
|---|---|
| Ingesta | Rust + `tokio-cron-scheduler` |
| Almacenamiento / motor | DuckDB (spatial, h3) |
| Transformación | dbt con `dbt-duckdb` |
| Capa agéntica | Servidor MCP en Rust + agente con `rig` |
| API | Axum (Rust) |
| LLM | OpenRouter u OpenAI (proveedor y modelo por variable de entorno) u Ollama local |
| Front | MapLibre + chat |
| Contenedores | Docker Compose |

## Estructura

```
tabi/
├── Cargo.toml          # workspace Rust: ingest, mcp, agent
├── docker-compose.yml
├── docs/               # brief.md y adr/
├── ingest/             # Rust: binario de ingesta + scheduler
├── data/landing/       # crudos inmutables (gitignored)
├── dbt/                # models/{bronze,silver,gold}, tests/
├── mcp/                # Rust: servidor MCP sobre DuckDB
├── agent/              # Rust: agente (rig) + API Axum
├── web/                # mapa + chat
├── public_samples/     # contenido de ejemplo (ver Open core)
│   ├── prompts/        # prompt de sistema genérico
│   ├── evals/          # evals de muestra
│   └── seeds/          # seeds de ejemplo para dbt
└── private/            # versión completa: en .gitignore, no se sube
```

## Cómo levantarlo

Requisitos: Rust (cargo), Python 3 y Docker.

```bash
cp .env.example .env          # completar LLM_PROVIDER, la clave de ese proveedor y LLM_MODEL

# Rust
cargo build

# dbt
python -m venv .venv
.venv/Scripts/activate        # Windows (en Linux/macOS: source .venv/bin/activate)
pip install -r dbt/requirements.txt
cd dbt && dbt debug --profiles-dir .

# Todo junto en contenedores
docker compose up --build
```

## Open core

Este repo es la base técnica de Tabi: estructura, ingesta, modelos dbt, servidor MCP, API y ADRs, con **datos de muestra** en [`public_samples/`](public_samples/) para que cualquiera pueda levantarlo y ver que funciona. La versión completa (prompt de sistema, seeds curados, set completo de evals, front y datos reales de las fuentes) vive en `private/`, que está en `.gitignore` y no es pública.

- Agente: cada archivo se busca primero en `TABI_PRIVATE_DIR` (por defecto `private/`) y, si no está, en `public_samples/`.
- dbt: los seeds salen siempre de `dbt/seeds_core/` (mapeo de ids entre fuentes) y además de `TABI_SEEDS_DIR` (por defecto `../public_samples/seeds`).
- Para usar los seeds privados, exportá `TABI_SEEDS_DIR=../private/seeds` en la shell antes de correr dbt.

## Fuentes de datos y atribución

Los spots de anime provienen de **Anitabi** (URL oficial: sin dato, se confirma en F1), bajo licencia **[CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/)** (Atribución – No Comercial – Compartir Igual). Tabi es un proyecto no comercial y los datos derivados de Anitabi quedan sujetos a esa licencia: uso no comercial, con atribución y compartiendo bajo la misma licencia.

Otras fuentes previstas: AniList (GraphQL), Open-Meteo, OpenStreetMap (ODbL), OSRM y seeds curados a mano con fuente y fecha por fila.
