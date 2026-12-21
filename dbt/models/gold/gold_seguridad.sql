{{ config(materialized='table') }}

select
    'estafas' as categoria,
    id as consejo_id,
    situacion as tema,
    recomendacion,
    fuente,
    fecha_relevamiento,
    es_ejemplo
from {{ ref('anti_estafa') }}

union all

select
    'seguridad' as categoria,
    id as consejo_id,
    tema,
    recomendacion,
    fuente,
    fecha_relevamiento,
    es_ejemplo
from {{ ref('seguridad_viajero') }}
