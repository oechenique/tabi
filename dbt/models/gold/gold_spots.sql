{{ config(materialized='table') }}

with celdas as (
    select *, h3_latlng_to_cell(latitud, longitud, 8) as celda
    from {{ ref('silver_spots') }}
)

select
    c.* exclude (celda),
    h3_h3_to_string(c.celda) as h3_res8,
    h3_h3_to_string(h3_cell_to_parent(c.celda, 7)) as h3_res7,
    i.spot_id is not null as es_imperdible,
    i.prioridad
from celdas as c
left join {{ ref('imperdibles') }} as i on i.spot_id = c.spot_id
