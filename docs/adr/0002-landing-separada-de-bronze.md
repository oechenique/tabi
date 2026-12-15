# ADR 0002 · Capa Landing separada de Bronze

**Estado:** aceptada

## Contexto
Las fuentes (Anitabi, AniList, Open-Meteo, etc.) devuelven datos crudos que pueden cambiar o fallar. Hace falta poder reprocesar sin volver a bajar todo.

## Decisión
Guardar los crudos en `data/landing/` como archivos inmutables (Parquet / JSON). Bronze lee de Landing y ya es una tabla tipada con metadatos de carga.

## Consecuencias
- Landing es inmutable y reprocesable: Bronze se puede reconstruir en cualquier momento.
- Landing queda fuera de git.
- Se duplica almacenamiento entre archivos crudos y tablas, aceptable por el volumen.
