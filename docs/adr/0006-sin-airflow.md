# ADR 0006 · Sin Airflow

**Estado:** aceptada

## Contexto
El pipeline es chico: ingesta y luego `dbt build`. Un orquestador dedicado agrega servicios y costo.

## Decisión
Orquestar con un scheduler interno en Rust (`tokio-cron-scheduler`) dentro del binario de ingesta, que dispara `dbt build` al terminar la ingesta.

## Consecuencias
- Un servicio menos en el docker-compose.
- Sin UI de orquestación ni reintentos avanzados: se resuelven en el propio binario si hace falta.
