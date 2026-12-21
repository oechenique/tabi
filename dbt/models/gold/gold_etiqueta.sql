{{ config(materialized='table') }}

select
    id as regla_id,
    tipo_lugar,
    tipo_regla,
    regla,
    fuente,
    fecha_relevamiento,
    es_ejemplo
from {{ ref('etiqueta') }}
