<p align="center">
  <img src="web/assets/hero.webp" alt="Manga-style drawing of a Tokyo street crossing" width="100%">
</p>

# Tabi 旅 · Travel Anime-Based Itineraries

**Tabi is an AI travel agent that plans trips to the real places in Japan where your favorite anime are set.**
Behind the chat there is a local lakehouse (DuckDB + dbt), an MCP server and API in Rust, and a rule: the model never makes up a fact.

| Desktop | Mobile |
|---|---|
| <img src="docs/design/capturas/escritorio.webp" alt="Tabi on desktop: hero, chat and map with numbered stops on one screen" width="620"> | <img src="docs/design/capturas/mobile.webp" alt="Tabi on mobile" width="190"> |

**Live demo:** _link coming soon_ <!-- DEMO: al publicar, reemplazar por [nombre](https://TU-DOMINIO.vercel.app/demo/) -->. A recorded demo that reads like a manga: real conversations, with the tools, tokens and latency of every turn. It needs no backend.

The interface and the agent speak Spanish. Portfolio project, non-commercial.

## Why

Visiting the real locations of an anime has a name in Japan: *seichi junrei* (聖地巡礼), anime pilgrimage. Planning one on your own is intimidating. The places are scattered across maps made by fans, it is hard to tell what fits in a day, there are etiquette rules nobody told you about, and there are scams.

Tabi takes the works you like, the days you have and your pace. It returns walkable days on a map, replans when something changes and shows exactly what changed. When it does not have a fact, it answers `sin dato` ("no data") instead of guessing.

## Architecture

```mermaid
flowchart TD
    SRC["AniList · Anitabi · Open-Meteo"] -->|"ingest (Rust)"| LANDING
    subgraph LAKE["Lakehouse: DuckDB + dbt"]
        LANDING["Landing<br/>raw JSON files"] --> BRONZE[Bronze] --> SILVER[Silver] --> GOLD[Gold]
    end
    GOLD -->|read-only| MCP["Agentic layer<br/>MCP server (Rust)"]
    MCP <-->|tools| AGENT["Agent (Rust, rig)"]
    AGENT <--> LLM["LLM<br/>OpenRouter or OpenAI"]
    AGENT <--> API["API (Axum)"]
    API <--> WEB["Front<br/>chat + MapLibre map"]
    AGENT -.->|turn logs| LANDING
```

- **Landing:** immutable raw responses, so everything downstream can be rebuilt without downloading again.
- **Bronze:** typed views over the raw files, with load metadata.
- **Silver:** deduplicated and cleaned tables, with data tests.
- **Gold:** the models the agent can see, each one documented for it.
- **Agentic layer (MCP):** 10 tools over Gold. Planning, walking times and diffs are computed here, not by the model.
- **Agent:** picks the tools and writes the answer, with limits on tool calls and tokens.
- **API:** chat sessions, plus the GeoJSON of each trip built from tool results.
- **Front:** static manga-style page with the chat and the map, plus a [recorded demo](docs/demo-web.md) that runs without the API.

More detail, in Spanish: [docs/arquitectura.md](docs/arquitectura.md).

## Engineering highlights

- **Evals from 65% to 96%.** The first full run passed 13 of 20 cases; the latest passed 24 of 25, and the one that failed went over its token cap. Checks are plain code, with no LLM as a judge. Getting there took fixes to the agent and also to a few checks that rejected correct answers, and the suite grew by five cases along the way. It is one run per case, and an LLM can still vary between runs.
- **Token diet: 63% less input.** Compact tool results and a trimmed history took the same three questions from 68,187 to 24,893 input tokens.
- **The agent is monitored by its own lakehouse.** Every turn is logged to Landing and ends up in `gold_agente_metricas`. In the latest full run, a turn averaged 8,561 tokens and 7.5 seconds.
- **Development cost: 3.5 million tokens** over the first 414 logged turns, evals included (Dec 21–22, 2026). In dollars, the whole development cost **less than USD 0.25** on OpenRouter, as reported by the author on Dec 22, 2026. The turn logs do not record cost.
- **Credits are built by code, not by the LLM.** During development the model credited every place in an area to one author when 2 of 22 belonged to others. Now the program matches the places in the answer with the tool data and appends author and link.
- **Diffs cannot be hallucinated.** Every change saves a new version of the itinerary, and the server computes the difference.

## Decisions

Architecture decision records, in Spanish:

| ADR | In one line |
|---|---|
| [0001](docs/adr/0001-duckdb-en-vez-de-databricks-snowflake.md) | DuckDB instead of Databricks or Snowflake: same Medallion pattern, no cloud bill. |
| [0002](docs/adr/0002-landing-separada-de-bronze.md) | Landing is separate from Bronze, so raw data can always be reprocessed. |
| [0003](docs/adr/0003-dbt-en-las-tres-capas.md) | dbt in all three layers: lineage, tests and docs in one place. |
| [0004](docs/adr/0004-capa-agentica-sobre-gold-via-mcp.md) | The agent only sees Gold, through MCP, and reads its meaning from the dbt docs. |
| [0005](docs/adr/0005-rust-para-ingesta-mcp-y-api.md) | Rust for ingestion, MCP server and API: small, fast binaries. |
| [0006](docs/adr/0006-sin-airflow.md) | No Airflow: a scheduler inside the ingest binary is enough. Not built yet, today each step is run by hand. |
| [0007](docs/adr/0007-clustering-espacial-con-h3.md) | H3 cells group places into walkable areas. |
| [0008](docs/adr/0008-itinerarios-versionados.md) | Itineraries are versioned, so a diff is a computation and not an LLM opinion. |
| [0009](docs/adr/0009-criterio-itinerario.md) | How a day is built: must-see places first, then nearest neighbor within the limits of the pace. |

## How to run

You need Rust, Python 3 and an [OpenRouter](https://openrouter.ai/) or OpenAI API key. Docker is optional. Run everything from the root of the repo.

**1. Configure**

```bash
cp .env.example .env    # fill in LLM_MODEL and the key of your provider
python -m venv .venv
source .venv/bin/activate    # Windows: .venv\Scripts\activate
pip install -r dbt/requirements.txt
```

**2. Load the data.** The order matters: the weather is requested for the areas that dbt finds in the first build.

```bash
cargo run -p ingest -- anilist
cargo run -p ingest -- anitabi
(cd dbt && dbt build --profiles-dir . --exclude bronze_openmeteo+ bronze_openmeteo_historico+ bronze_agente+)

cargo run -p ingest -- openmeteo
cargo run -p ingest -- openmeteo-historico    # slow: it waits when Open-Meteo rate limits it
(cd dbt && dbt build --profiles-dir . --exclude bronze_agente+)
```

`bronze_agente` reads the turn logs. After your first chat, a plain `dbt build --profiles-dir .` works.

**3. Start the API and the front**

```bash
docker compose up --build    # API on 127.0.0.1:3000, front on http://localhost:8080
```

The first build is slow: it compiles DuckDB. If Docker is short on memory, run `docker compose build --build-arg CARGO_BUILD_JOBS=2 agent` first. Without Docker, in two terminals:

```bash
cargo build -p mcp && cargo run -p agent -- serve    # API
python -m http.server 8080 --directory web           # front
```

For a chat in the terminal, use `cargo run -p agent`. For the sample evals, `cargo run -p agent -- eval`.

> The `agent` image includes the MCP server, which the agent starts as a child process. Compose does not load the data: do step 2 first.

<details>
<summary><b>Environment variables</b> (all in <code>.env.example</code>)</summary>

| Variable | What it does | Default |
|---|---|---|
| `LLM_PROVIDER` | `openrouter` or `openai` | `openrouter` |
| `OPENROUTER_API_KEY` / `OPENAI_API_KEY` | Key of the chosen provider. **Required** | |
| `LLM_MODEL` | Model id, e.g. `openai/gpt-6-luna` on OpenRouter. **Required** | |
| `MAX_OUTPUT_TOKENS` | Output tokens per model call. A multi-day itinerary needs 3000: with 1500 the answer can be cut | 3000 |
| `MAX_TOOL_CALLS` | Tool calls per question | 8 |
| `MENSAJE_MAX_CARACTERES` | Length of a user message | 1000 |
| `OFFTOPIC_MAX_TOKENS` | Length requested for off-topic replies | 80 |
| `OPENROUTER_DATA_COLLECTION` | `deny` only uses providers that do not keep the data | `deny` |
| `TABI_API_PORT` | API port. The front expects 3000 | 3000 |
| `TABI_API_HOST` | IP the API listens on | `127.0.0.1` |
| `TABI_API_MAX_SESIONES` | Chat sessions kept in memory | 20 |
| `PARADAS_TRANQUI` / `_NORMAL` / `_INTENSO` | Stops per day for each pace | 4 / 6 / 9 |
| `MINUTOS_TRANQUI` / `_NORMAL` / `_INTENSO` | Walking minutes per day for each pace | 60 / 120 / 180 |
| `AGRUPAR_METROS` | Places closer than this form one stop | 150 |
| `EXCURSION_KM` | Distance from which a day is an excursion | 30 |
| `HISTORICO_PERIODO` | Full years of historical weather, `YYYY-YYYY`. Fixed on purpose: a new year downloads nothing until you change it | `2016-2025` |
| `DUCKDB_PATH` | dbt database | `data/tabi.duckdb` |
| `TABI_APP_DUCKDB_PATH` | Itineraries database | `data/tabi_app.duckdb` |
| `TABI_PRIVATE_DIR` | Folder with the private prompt and evals | `private` |
| `TABI_SEEDS_DIR` | dbt seeds, relative to `dbt/`. Export it in the shell: dbt does not read `.env` | `../public_samples/seeds` |
| `OLLAMA_BASE_URL` / `OLLAMA_MODEL` | Reserved for a local model. Not used yet | |

</details>

## Open core

| Public, in this repo | Private, not in this repo |
|---|---|
| All the code: ingestion, dbt models, MCP server, agent, API and front | The production system prompt |
| Sample prompt, 5 sample evals and sample seeds in [`public_samples/`](public_samples/) | The full set of 25 evals |
| ADRs and docs | Downloaded data and databases (you download your own) |

The agent looks for each file in `private/` first and falls back to `public_samples/`, so a clone works without the private part. The eval results above come from the private prompt and evals: with the sample ones, yours will differ.

## Honest limitations

- **Walking minutes are estimates** from straight-line distance, with an assumed speed and detour factor. They are not street routes.
- **No prices and no train times.** There is no source for them yet, so Tabi says so.
- **The forecast covers a few days.** Beyond that, Tabi uses the average of the last 10 full years and says it is not a forecast. The forecast has no snow data either: Tabi says so and gives the historical share of snowy days for that week.
- **Residential areas are not detected yet**, so their etiquette rules only appear if you ask.
- **The catalog is small:** 19 works and 1,201 places. Requests for missing works are logged and counted in `gold_obras_pedidas`.
- **Story arcs are not mapped to episodes.** No source confirms them, so Tabi asks for an episode range instead of guessing.
- **Safety, scam and must-see content is sample data**, and it is labeled as such.

## Roadmap

- Real walking routes with OSRM
- OpenStreetMap land use, to detect residential areas
- Online deployment of the agent

## Data credits and licenses

**Code:** [AGPL-3.0](LICENSE). The fonts in `web/assets/fuentes/` keep their own license, the SIL OFL 1.1.

**Data:** the code license does not cover it. Anitabi data, and anything derived from it, stays under its own CC BY-NC-SA 4.0. That includes the recorded conversations in `web/demo/*.json`. Tabi is non-commercial, and each source keeps its own terms:

| Source | Used for | Terms |
|---|---|---|
| [Anitabi](https://www.anitabi.cn) | Anime locations and their authors | [CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/). Data derived from it stays under the same license |
| [AniList](https://anilist.co) | Titles, years, studios and genres | [API terms](https://docs.anilist.co/guide/terms-of-use), free for non-commercial use |
| [Open-Meteo](https://open-meteo.com) | Forecast and historical weather | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| [OpenStreetMap](https://www.openstreetmap.org/copyright) | Base map, served by [OpenFreeMap](https://openfreemap.org) with [OpenMapTiles](https://openmaptiles.org) | © OpenStreetMap contributors, [ODbL](https://opendatacommons.org/licenses/odbl/) |
