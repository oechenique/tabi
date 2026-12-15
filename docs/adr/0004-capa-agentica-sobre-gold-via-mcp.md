# ADR 0004 · Capa agéntica sobre Gold vía MCP

**Estado:** aceptada

## Contexto
El agente necesita consultar datos confiables y entender qué significan, sin acceso directo a crudos ni capas intermedias. El brief toma como referencia las capas de contexto presentadas por AWS en re:Invent 2026, en versión open source.

## Decisión
Exponer solo los modelos Gold mediante un servidor MCP en Rust. La semántica de cada modelo se toma del `manifest.json` de dbt (descripciones de `schema.yml`).

## Consecuencias
- La semántica sale gratis de dbt: documentar un modelo es documentarlo para el agente.
- El agente solo ve datos ya testeados.
- Cambios en Gold impactan directamente en las tools del MCP.
