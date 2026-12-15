# ADR 0007 · Clustering espacial con H3

**Estado:** aceptada

## Contexto
El itinerario agrupa spots por zona geográfica, no por obra, para que cada día sea caminable.

## Decisión
Asignar a cada spot una celda H3 (extensión h3 de DuckDB) y agrupar por celda en `gold_clusters_zona`.

## Consecuencias
- Agrupamiento determinístico y consultable en SQL.
- La resolución de celda define qué es "caminable": se ajusta en F2.
- Spots en bordes de celda pueden quedar en grupos distintos.
