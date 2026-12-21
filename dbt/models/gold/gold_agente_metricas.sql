{{ config(materialized='table') }}

select
    fecha,
    origen,
    count(*) as turnos,
    round(avg(tokens_entrada), 1) as tokens_entrada_promedio,
    round(avg(tokens_salida), 1) as tokens_salida_promedio,
    round(avg(tokens_entrada + tokens_salida), 1) as tokens_promedio,
    round(avg(latencia_ms), 1) as latencia_promedio_ms,
    count(eval_aprobada) as evals,
    round(100 * avg(eval_aprobada::integer), 1) as evals_aprobadas_pct
from {{ ref('silver_agente_turnos') }}
group by fecha, origen
