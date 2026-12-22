# Arquitectura de Tabi

Detalle técnico del sistema. El resumen está en el [README](../README.md) y el porqué de cada decisión, en los [ADR](adr/).

## Componentes

```mermaid
flowchart TD
    subgraph FUENTES["Fuentes"]
        ANILIST["AniList<br/>obras"]
        ANITABI["Anitabi<br/>lugares y autores"]
        METEO["Open-Meteo<br/>pronóstico e histórico"]
    end
    INGEST["ingest (Rust)<br/>anilist · anitabi<br/>openmeteo · openmeteo-historico"]
    ANILIST --> INGEST
    ANITABI --> INGEST
    METEO --> INGEST

    LANDING[("data/landing/<br/>JSON crudos")]
    INGEST --> LANDING
    SEEDS["Seeds CSV<br/>seeds_core + public_samples o private"]

    subgraph DBT["data/tabi.duckdb · solo dbt escribe"]
        BRONZE["Bronze<br/>vistas tipadas"] --> SILVER["Silver<br/>limpieza y dedupe"] --> GOLD["Gold<br/>modelos para el agente"]
    end
    LANDING --> BRONZE
    SEEDS --> SILVER
    SEEDS --> GOLD
    DBT -->|dbt build| MANIFEST["manifest.json<br/>descripciones"]

    subgraph MCP["mcp (Rust) · servidor MCP por stdio"]
        CONSULTA["Consulta<br/>describir_datos · buscar_obra<br/>spots_por_obra · zonas_de_obra<br/>vecinos_de_un_spot · clima_zona · consejos"]
        VIAJE["Itinerarios<br/>armar_itinerario · replanificar<br/>ver_itinerario"]
    end
    GOLD -->|solo lectura| CONSULTA
    GOLD -->|solo lectura| VIAJE
    MANIFEST --> CONSULTA
    APP[("data/tabi_app.duckdb<br/>itinerarios versionados")]
    VIAJE <-->|lee y escribe| APP

    AGENTE["agent (Rust, rig)<br/>prompt, límites, créditos"]
    CONSULTA <--> AGENTE
    VIAJE <--> AGENTE
    AGENTE <--> LLM["LLM<br/>OpenRouter u OpenAI"]
    API["API (Axum)<br/>127.0.0.1:3000"]
    AGENTE <--> API
    WEB["web<br/>chat + mapa MapLibre"]
    API <--> WEB
    AGENTE -.->|un JSON por turno| LANDING
```

## Bases DuckDB

| Base | Quién escribe | Quién lee | Qué tiene |
|---|---|---|---|
| `data/tabi.duckdb` | Solo dbt | `mcp` e `ingest`, en solo lectura | Bronze, Silver y Gold |
| `data/tabi_app.duckdb` | `mcp` | `mcp` | `itinerarios_versiones`, `itinerarios_paradas` e `itinerarios_escenas` |

Están separadas para que `dbt build` pueda rehacer la primera sin tocar los viajes guardados. El servidor MCP abre cada base en cada llamada y no la deja tomada. Mientras corre un `dbt build`, la base de dbt está ocupada y las tools pueden fallar.

## Tools del MCP

| Tool | Qué devuelve |
|---|---|
| `describir_datos` | Modelos Gold y sus columnas, sacados del `manifest.json` de dbt |
| `buscar_obra` | Obras por título o sinónimo, con sus ids. Si no está cargada, la lista de las disponibles |
| `spots_por_obra` | Lugares de una obra, hasta 10, con autor y link |
| `zonas_de_obra` | Zonas H3 con lugares de la obra |
| `vecinos_de_un_spot` | Los 10 lugares más cercanos a uno, con minutos estimados |
| `clima_zona` | Pronóstico o promedio histórico. El campo `tipo` dice cuál es |
| `consejos` | Etiqueta, estafas y emergencias |
| `armar_itinerario` | Un viaje nuevo por día, guardado como versión 1. Acepta un rango de episodios |
| `replanificar` | Versión nueva, diff contra la anterior y resumen con avisos de excursión |
| `ver_itinerario` | Una versión guardada, completa |

## Un turno del chat

```mermaid
sequenceDiagram
    actor U as Usuario
    participant W as web
    participant A as API
    participant G as Agente
    participant L as LLM
    participant M as MCP
    participant D as DuckDB

    U->>W: "Sumá Yuru Camp"
    W->>A: POST /api/chat
    A->>G: mensaje y sesión
    Note over G: agrega la fecha de hoy
    loop hasta MAX_TOOL_CALLS
        G->>L: prompt, historial y tools
        L-->>G: pide una tool
        G->>M: llamada
        M->>D: lee Gold, lee y escribe itinerarios
        D-->>M: filas
        M-->>G: JSON con los cálculos hechos
    end
    G->>L: resultados de las tools
    L-->>G: texto final
    Note over G: saca los ids internos, arma los créditos<br/>y achica el historial
    G-->>A: respuesta y resultados de las tools
    Note over A: guarda el turno en Landing<br/>y arma el GeoJSON
    A-->>W: respuesta, créditos y GeoJSON
    opt hay un itinerario
        W->>A: GET /api/itinerario/id/versión
        A->>M: ver_itinerario
        M-->>A: versión completa
        A-->>W: GeoJSON del viaje
    end
    W-->>U: chat, mapa, clima y avisos
```

## Qué hace el código y qué hace el LLM

| Código | LLM |
|---|---|
| Elegir y ordenar paradas, calcular minutos y km | Entender el pedido y elegir la tool |
| Diff entre versiones | Contarlo |
| Créditos de autores, con link | Nombrar los lugares |
| Mapa, clima y avisos de la pantalla | Nada: la pantalla no se arma con su texto |
| Chequeos de las evals | Nada: no hay LLM como juez |

## Métricas del agente

Cada turno (API, terminal o eval) se guarda como JSON en `data/landing/agente/`, sin el texto de los mensajes. dbt lo lleva a `gold_agente_metricas`: tokens, latencia y evals aprobadas, por corrida. Las corridas con errores 402 o 429 del proveedor quedan marcadas como no válidas.

Cuando piden una obra que no está cargada, el título buscado se guarda en `data/landing/obras_pedidas/`, sin el mensaje. `gold_obras_pedidas` cuenta los pedidos por título, con las evals aparte. Solo registra lo que pasa por el agente, no el uso del servidor MCP desde otro cliente.

## Lo que falta

- **Scheduler:** el [ADR 0006](adr/0006-sin-airflow.md) lo prevé dentro de `ingest`, pero todavía no existe. Cada paso se corre a mano.
- **Rutas reales:** los minutos a pie son estimaciones en línea recta hasta sumar OSRM.
