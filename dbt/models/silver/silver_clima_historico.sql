{{ config(materialized='table') }}

with historicos as (
    select
        -- La respuesta de Open-Meteo no trae la celda: sale del nombre del archivo.
        regexp_extract(archivo_origen, '([0-9a-f]+)_\d{8}T\d{6}Z\.json$', 1) as h3_res5,
        daily,
        fecha_carga
    from {{ ref('bronze_openmeteo_historico') }}
),

ultima_carga as (
    select *
    from historicos
    qualify row_number() over (partition by h3_res5 order by fecha_carga desc) = 1
),

dias as (
    select
        h3_res5,
        unnest(daily."time") as fecha,
        unnest(daily.temperature_2m_max) as temperatura_max_c,
        unnest(daily.temperature_2m_min) as temperatura_min_c,
        unnest(daily.precipitation_sum) as precipitacion_mm,
        unnest(daily.snowfall_sum) as nevada_cm,
        fecha_carga
    from ultima_carga
)

select
    h3_res5,
    fecha,
    -- Semanas de 7 días desde el 1 de enero, contadas en un año no bisiesto para que cada una
    -- caiga siempre en las mismas fechas. El 29/2 va con el 28/2 y el 31/12, con la semana 52.
    least(
        (dayofyear(make_date(2025, month(fecha), if(month(fecha) = 2, least(day(fecha), 28), day(fecha)))) - 1) // 7 + 1,
        52
    )::integer as semana,
    temperatura_max_c,
    temperatura_min_c,
    precipitacion_mm,
    nevada_cm,
    -- La precipitación incluye la nieve. Según Open-Meteo, 7 cm de nieve son 10 mm de agua.
    greatest(precipitacion_mm - nevada_cm * 10 / 7, 0) as lluvia_mm,
    fecha_carga
from dias
