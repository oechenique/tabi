{{ config(materialized='table') }}

with pronosticos as (
    select
        -- La respuesta de Open-Meteo no trae la celda: sale del nombre del archivo.
        regexp_extract(archivo_origen, '([0-9a-f]+)_\d{8}T\d{6}Z\.json$', 1) as h3_res5,
        daily,
        fecha_carga
    from {{ ref('bronze_openmeteo') }}
),

ultima_carga as (
    select *
    from pronosticos
    qualify row_number() over (partition by h3_res5 order by fecha_carga desc) = 1
)

select
    h3_res5,
    unnest(daily."time") as fecha,
    unnest(daily.temperature_2m_max) as temperatura_max_c,
    unnest(daily.temperature_2m_min) as temperatura_min_c,
    unnest(daily.precipitation_probability_max) as probabilidad_lluvia_pct,
    fecha_carga
from ultima_carga
