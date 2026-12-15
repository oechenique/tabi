# ADR 0008 · Itinerarios versionados

**Estado:** aceptada

## Contexto
Tabi replanifica ante cambios (cancelaciones, lluvia, obras nuevas) y debe mostrar qué cambió en tiempo, costo y spots.

## Decisión
Cada cambio genera una versión nueva del itinerario (`gold_itinerarios`: itinerario × versión × parada). El diff entre versiones es una consulta, no lógica del LLM.

## Consecuencias
- Diffs reproducibles y auditables.
- El LLM no puede "alucinar" un diff.
- Se acumula historial de versiones por itinerario.
