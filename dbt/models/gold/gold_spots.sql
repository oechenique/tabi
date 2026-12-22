{{ config(materialized='table') }}

with celdas as (
    select *, h3_latlng_to_cell(latitud, longitud, 8) as celda
    from {{ ref('silver_spots') }}
    where en_japon
)

select
    c.* exclude (celda, en_japon),
    h3_h3_to_string(c.celda) as h3_res8,
    h3_h3_to_string(h3_cell_to_parent(c.celda, 7)) as h3_res7,
    i.spot_id is not null as es_imperdible,
    i.prioridad,
    -- Sale solo del nombre. Ninguna fuente dice qué lugares son zona residencial: esos quedan nulos.
    case
        when regexp_matches(c.nombre, '神社|大社|天満宮|神宮$|寺( |$)') then 'santuario_templo'
        -- 道の駅 es un parador de ruta, no una estación de tren.
        when c.nombre like '道の駅%' then null
        when regexp_matches(c.nombre, '[駅站]( |$)|駅.*口$|電車内|电车内') then 'tren'
    end as tipo_lugar
from celdas as c
left join {{ ref('imperdibles') }} as i on i.spot_id = c.spot_id
