{{ config(materialized='table') }}

-- Las evals se agrupan por corrida, para compararlas entre sí; el resto, por día. Siempre se
-- separa por proveedor del LLM.
select
    min(fecha) as fecha,
    origen,
    proveedor,
    corrida_id,
    count(*) as turnos,
    sum(tokens_entrada + tokens_salida)::bigint as tokens_totales,
    round(avg(tokens_entrada), 1) as tokens_entrada_promedio,
    round(avg(tokens_salida), 1) as tokens_salida_promedio,
    round(avg(tokens_entrada + tokens_salida), 1) as tokens_promedio,
    round(avg(latencia_ms), 1) as latencia_promedio_ms,
    count(eval_aprobada) as evals,
    round(100 * avg(eval_aprobada::integer), 1) as evals_aprobadas_pct,
    -- Un 402 (sin crédito) o un 429 (límite) es del proveedor: la corrida no mide al agente.
    case when origen = 'eval' then
        not bool_or(coalesce(regexp_matches(error, 'status (402|429)\b'), false))
    end as corrida_valida
from {{ ref('silver_agente_turnos') }}
group by origen, proveedor, corrida_id, case when origen != 'eval' then fecha end
