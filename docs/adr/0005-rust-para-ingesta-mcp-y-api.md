# ADR 0005 · Rust para ingesta, MCP y API

**Estado:** aceptada

## Contexto
Ingesta, servidor MCP y API son procesos de larga vida que corren en contenedores.

## Decisión
Escribirlos en Rust, en un workspace de Cargo con los crates `ingest`, `mcp` y `agent`. Polars queda disponible para análisis exploratorio en Python.

## Consecuencias
- Binarios livianos y rápidos, imágenes chicas.
- Mayor costo de desarrollo que Python para prototipar.
- El análisis exploratorio queda fuera del camino productivo.
