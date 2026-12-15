# ADR 0003 · dbt en las tres capas

**Estado:** aceptada

## Contexto
Bronze, Silver y Gold necesitan transformaciones, tests y documentación consistentes.

## Decisión
Modelar Bronze, Silver y Gold con dbt sobre DuckDB (adapter `dbt-duckdb`).

## Consecuencias
- Linaje, tests y documentación en un solo lugar.
- `dbt docs` se puede publicar como parte del demo.
- El `manifest.json` queda disponible como fuente de semántica para la capa agéntica (ver ADR 0004).
