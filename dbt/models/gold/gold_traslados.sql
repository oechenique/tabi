{{ config(materialized='table') }}

-- Estimación en línea recta, sin ruteo por calles. Velocidad y desvío son vars de dbt_project.yml.
with vecinos as (
    select
        spot_id,
        latitud,
        longitud,
        unnest(h3_grid_disk(h3_res7, 1)) as celda_vecina
    from {{ ref('gold_spots') }}
),

pares as (
    select
        a.spot_id as spot_id_a,
        b.spot_id as spot_id_b,
        h3_great_circle_distance(a.latitud, a.longitud, b.latitud, b.longitud, 'm') as distancia_m
    from vecinos as a
    inner join {{ ref('gold_spots') }} as b
        on b.h3_res7 = a.celda_vecina
        and a.spot_id < b.spot_id
)

select
    spot_id_a,
    spot_id_b,
    distancia_m,
    distancia_m * {{ var('factor_desvio_calles') }}
        / ({{ var('velocidad_a_pie_kmh') }} * 1000 / 60) as tiempo_a_pie_min,
    'linea_recta_estimada' as metodo
from pares
