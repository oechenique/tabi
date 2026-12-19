{{ config(materialized='table') }}

with celdas as (
    select *, h3_latlng_to_cell(latitud, longitud, 8) as celda
    from {{ ref('silver_spots') }}
)

select
    * exclude (celda),
    h3_h3_to_string(celda) as h3_res8,
    h3_h3_to_string(h3_cell_to_parent(celda, 7)) as h3_res7
from celdas
