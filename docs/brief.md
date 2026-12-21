# Tabi 旅 — Travel Anime-Based Itineraries

Agente de viajes especializado en **seichi junrei** (聖地巡礼): viajes a Japón para visitar las locaciones reales de anime. Es una POC de portfolio con presupuesto mínimo (como Mila) que muestra el lado de ingeniería: un lakehouse local con DuckDB + dbt, ingesta en Rust y una capa agéntica servida por MCP.

---

## 1. Visión

Tabi no es "un chat de turismo en Japón". Es **tu propio agente de viajes** para un nicho cerrado: el fan que quiere pararse en el mismo lugar que la escena de su anime favorito.

El usuario le dice qué obras le gustan, cuántos días tiene y qué presupuesto maneja. Tabi le arma el viaje completo y lo acompaña cuando cambia de idea.

**Regla de oro (aprendida de Mila):** cuanto más cerrado el alcance, mejor responde. Lo que esté fuera del nicho se declina con amabilidad y se redirige.

---

## 2. Qué hace el agente

### 2.1 Armar el itinerario
- Recibe obras (ej. "Your Name", "Slam Dunk", "Yuru Camp"), ciudad base, cantidad de días, ritmo (tranqui / normal / intenso) y presupuesto
- Busca los spots de cada obra y los **agrupa por zona geográfica, no por obra** (así se camina menos)
- Ordena el recorrido de cada día y estima tiempos de traslado
- Sugiere el horario ideal por spot cuando hay dato (ej. luz de la escena original, horarios de templos)

### 2.2 Replanificar ante cambios
Cada itinerario se guarda versionado. Ante un evento, Tabi calcula la nueva versión y muestra el **diff** contra la anterior:
- **Cancela un día o un spot**: reacomoda lo que queda y avisa qué se pierde
- **Suma algo** (otra obra, un spot, un día más): lo integra y muestra el impacto
- **Llueve**: con el pronóstico, propone mover spots al aire libre y adelantar los techados

Para cada cambio informa: tiempo de más o de menos, costo de más o de menos y spots que entran o salen.

### 2.3 Comparar opciones
Ante dos alternativas ("¿Kamakura o Hida-Takayama el día 3?") devuelve pros y contras, delta de costo y delta de tiempo de traslado.

### 2.4 Estimar costos
- Estimación por día y total: traslados, entradas y comida de referencia
- **Nunca inventa precios.** Usa una tabla de costos de referencia curada a mano con fuente y fecha de relevamiento. Si un ítem no tiene dato, lo informa como `sin dato`
- Siempre aclara que son estimaciones y la fecha del relevamiento

### 2.5 Cultura y etiqueta
Antes de cada tipo de spot muestra qué hacer y qué no:
- **Zonas residenciales** (muy común en seichi): no bloquear la vereda, no hacer ruido, no fotografiar casas ni personas
- **Santuarios y templos**: purificación en el temizuya, cómo saludar, dónde no sacar fotos
- **Trenes**: silencio, no hablar por teléfono, filas en el andén
- **Generales**: basura (hay pocos cestos), propinas (no se dejan), efectivo vs tarjeta

### 2.6 Lo que NO hace
- No reserva ni cobra nada
- No da precios en tiempo real de vuelos u hoteles
- No responde fuera del nicho (Japón + anime/manga/videojuegos). Declina y redirige

---

## 3. Arquitectura

```
┌─────────────────────────────────────────────────────────┐
│  FRONT  · Mapa (MapLibre) + chat                         │
├─────────────────────────────────────────────────────────┤
│  API    · Axum (Rust)                                    │
├─────────────────────────────────────────────────────────┤
│  CAPA AGÉNTICA · Agente (crate rig) + servidor MCP Rust  │
│  Expone Gold + semántica de dbt (manifest.json)          │
├─────────────────────────────────────────────────────────┤
│  GOLD    · dbt · modelos listos para el agente           │
│  SILVER  · dbt · limpieza, dedupe, contratos, tests      │
│  BRONZE  · dbt · tipado + metadatos de carga             │
│  LANDING · archivos crudos inmutables (Parquet / JSON)   │
├─────────────────────────────────────────────────────────┤
│  INGESTA · binario Rust con scheduler interno            │
└─────────────────────────────────────────────────────────┘
         Motor: DuckDB (+ extensiones spatial y h3)
         Todo en contenedores con un solo docker-compose
```

### 3.1 Decisiones de arquitectura (ADRs a documentar en `docs/adr/`)
1. **DuckDB en vez de Databricks/Snowflake**: costo cero, corre en una notebook, mismo patrón Medallion
2. **Capa Landing separada de Bronze**: Landing es inmutable y reprocesable; Bronze ya es tabla tipada
3. **dbt en las tres capas**: linaje, tests y documentación en un solo lugar
4. **Capa agéntica sobre Gold vía MCP**: misma idea que las capas de contexto que presentó AWS en re:Invent 2026, pero open source. La semántica sale gratis del `manifest.json` de dbt
5. **Rust para ingesta, MCP y API**: binarios livianos y rápidos. Polars disponible para análisis exploratorio en Python
6. **Sin Airflow**: orquestación con scheduler interno en Rust (`tokio-cron-scheduler`) que dispara `dbt build` al terminar la ingesta
7. **Clustering espacial con H3**: los spots se agrupan por celda H3 para armar días caminables
8. **Itinerarios versionados**: cada cambio genera una versión nueva y el diff es una consulta, no lógica del LLM

---

## 4. Fuentes de datos

| Fuente | Qué aporta | Licencia / nota |
|---|---|---|
| Anitabi | Spots de anime con coordenadas y capturas | CC BY-NC-SA 4.0: uso no comercial con atribución. Verificar forma de acceso antes de codear |
| AniList (GraphQL) | Metadatos de obras: títulos, años, estudios, géneros | API pública gratuita |
| Open-Meteo | Pronóstico del clima por coordenadas | Gratis, sin API key |
| OpenStreetMap | Estaciones, templos, comercios cercanos | ODbL |
| OSRM (perfil a pie) | Tiempos y rutas caminando entre spots | Open source, autohosteable |
| Seeds curados (CSV en `public_samples/seeds/` y `private/seeds/`) | Costos de referencia y reglas de etiqueta | Armados a mano, con fuente y fecha por fila |

**Regla:** si una fuente no tiene un dato, se marca `sin dato`. No se completa con supuestos.

---

## 5. Modelo de datos (Gold)

| Modelo | Grano | Para qué lo usa el agente |
|---|---|---|
| `gold_obras` | una fila por obra | Buscar obras por título o alias (incluye títulos en japonés y romaji) |
| `gold_spots` | una fila por spot | Coordenadas, obra, escena, tipo de lugar, celda H3 |
| `gold_clusters_zona` | una fila por celda H3 | Agrupar spots caminables para armar un día |
| `gold_traslados` | par de spots | Distancia y tiempo a pie (OSRM) |
| `gold_costos_referencia` | ítem de costo | Estimar presupuesto con fuente y fecha |
| `gold_etiqueta` | tipo de lugar × regla | Qué hacer y qué no según el spot |
| `gold_itinerarios` | itinerario × versión × parada | Estado del viaje y diffs entre versiones |
| `gold_agente_metricas` | conversación | Observabilidad del agente (ver sección 8) |

Cada modelo lleva descripción y tests en su `schema.yml`. Esa descripción es la que el MCP le sirve al agente como contexto.

---

## 6. Capa agéntica

### 6.1 Herramientas MCP
| Tool | Entrada | Salida |
|---|---|---|
| `describir_datos` | — | Modelos Gold disponibles y su semántica (desde `manifest.json`) |
| `buscar_obra` | título | Obras candidatas con id |
| `spots_por_obra` | obra_id, ciudad opcional | Spots con coordenadas y escena |
| `armar_itinerario` | spots, días, ritmo, ciudad base | Itinerario v1 agrupado por zona |
| `replanificar` | itinerario_id, evento | Nueva versión + diff (tiempo, costo, spots) |
| `comparar_opciones` | opción A, opción B | Pros, contras, delta de costo y tiempo |
| `estimar_costo` | itinerario_id | Costo por día y total, con fuente y fecha |
| `pronostico` | ciudad, fechas | Clima por día |
| `etiqueta` | tipo de lugar | Reglas de qué hacer y qué no |

### 6.2 Personalidad
- Habla como un agente de viajes que además es fan: cálido, entusiasta y preciso
- Siempre cierra con un próximo paso concreto ("¿te sumo el día de Kamakura?")
- Cita la fuente de cada dato sensible (costos, horarios)
- Prompt de sistema cerrado al nicho, igual que Mila

### 6.3 LLM
- Vía OpenRouter u OpenAI directo, con el proveedor y el modelo configurables por variable de entorno
- Opción de modelo local con Ollama para demo a costo cero

---

## 7. Estructura del repo

```
tabi/
├── docker-compose.yml
├── README.md
├── docs/
│   ├── adr/
│   └── arquitectura.md
├── ingest/            # Rust: binario de ingesta + scheduler
├── data/
│   └── landing/       # crudos inmutables (gitignored)
├── dbt/
│   ├── models/{bronze,silver,gold}/
│   └── tests/
├── mcp/               # Rust: servidor MCP sobre DuckDB
├── agent/             # Rust: agente (rig) + API Axum
├── web/               # mapa + chat
├── public_samples/    # contenido de ejemplo, versión mínima de lo privado
│   ├── prompts/       # prompt de sistema genérico
│   ├── evals/         # evals de muestra
│   └── seeds/         # seeds de ejemplo para dbt
└── private/           # versión completa: en .gitignore, no se sube nunca
```

---

## 8. Lo que vende: ingeniería visible

- **Contratos de datos**: tests de dbt en Silver (unicidad, no nulos, coordenadas dentro de Japón, rangos válidos)
- **Linaje navegable**: `dbt docs` publicado como parte del demo
- **Evals del agente**: un set fijo de ~20 preguntas en `public_samples/evals/` y `private/evals/` (armar viaje, cancelar día, sumar obra, pregunta fuera de nicho, ítem sin precio) con resultado esperado. Se corren y se guarda el puntaje
- **Observabilidad**: cada llamada a tool se loguea a Landing, pasa por el Medallion y termina en `gold_agente_metricas` (latencia, tools usadas, tokens, costo por conversación). El agente se monitorea con su propio lakehouse
- **Reproducibilidad**: `docker compose up` y anda
- **Costo**: documentar cuánto cuesta correrlo (objetivo: centavos por conversación o cero con modelo local)

---

## 9. Fases (Claudio frena al final de cada una para revisión)

1. **F0 · Scaffold**: estructura del repo, docker-compose vacío, README base
2. **F1 · Ingesta**: binario Rust que baja AniList y Anitabi a Landing (empezar con 3 obras de prueba)
3. **F2 · Medallion**: modelos dbt Bronze → Silver → Gold con tests, H3 y seeds curados
4. **F3 · Traslados y clima**: OSRM a pie y Open-Meteo integrados en Gold
5. **F4 · MCP**: servidor Rust con las tools de la sección 6.1
6. **F5 · Agente + API**: agente con rig, prompt cerrado al nicho, itinerarios versionados
7. **F6 · Front**: mapa + chat (reusar el front del asesor de turismo)
8. **F7 · Evals y observabilidad**: set de evals y `gold_agente_metricas`
9. **F8 · Demo**: README final, diagrama, video y post

---

## 10. Reglas para Claudio

- Commit y push solo con autorización explícita de Gastón
- Nada de `private/` se sube nunca
- No lanzar subagentes ni hacer cosas que no se pidieron
- No suponer nada: lo que no esté en un archivo, una API o un log se marca `sin dato` y se consulta
- Trabajar fase por fase y frenar al terminar cada una
- Como referencia de estructura de agente y tools, usar el proyecto del agente Pokémon (Gastón indica la ruta)
- Atribuir Anitabi en el README y en el front según su licencia
- Sin Airflow ni servicios cloud pagos
