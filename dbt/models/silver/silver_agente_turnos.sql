{{ config(materialized='table') }}

select
    regexp_extract(archivo_origen, '([^/\\]+)\.json$', 1) as turno_id,
    session_id,
    origen,
    -- Los turnos sin proveedor son anteriores a LLM_PROVIDER: solo se podía usar OpenRouter.
    coalesce(proveedor, 'openrouter') as proveedor,
    modelo,
    -- Las primeras corridas no guardaban corrida_id, pero está en el session_id.
    coalesce(
        corrida_id,
        case when origen = 'eval' then regexp_extract(session_id, '^eval-(\d{8}T\d{6}Z)-', 1) end
    ) as corrida_id,
    "timestamp"::timestamp as fecha_hora,
    "timestamp"::timestamp::date as fecha,
    tools,
    len(tools) as cantidad_tools,
    tokens_entrada,
    tokens_salida,
    latencia_ms,
    error,
    chequeos,
    -- Los chequeos de una eval van en su último turno: los demás quedan en nulo.
    list_bool_and(list_transform(chequeos, lambda c: c.paso)) as eval_aprobada,
    fecha_carga
from {{ ref('bronze_agente') }}
