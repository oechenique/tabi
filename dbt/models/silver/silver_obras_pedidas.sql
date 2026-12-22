{{ config(materialized='table') }}

select
    regexp_extract(archivo_origen, '([^/\\]+)\.json$', 1) as pedido_id,
    session_id,
    origen,
    trim(titulo) as titulo,
    -- Sin mayúsculas, acentos ni signos, para juntar las formas de escribir un mismo título.
    regexp_replace(strip_accents(lower(titulo)), '[^\p{L}\p{N}]', '', 'g') as titulo_normalizado,
    "timestamp"::timestamp as fecha_hora,
    fecha_carga
from {{ ref('bronze_obras_pedidas') }}
