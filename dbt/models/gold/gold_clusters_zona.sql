{{ config(materialized='table') }}

select
    s.h3_res7,
    count(*) as cantidad_spots,
    list(distinct o.titulo_romaji order by o.titulo_romaji) as obras,
    h3_cell_to_lat(h3_string_to_h3(s.h3_res7)) as centroide_latitud,
    h3_cell_to_lng(h3_string_to_h3(s.h3_res7)) as centroide_longitud
from {{ ref('gold_spots') }} as s
left join {{ ref('gold_obras') }} as o on o.bangumi_id = s.bangumi_id
group by s.h3_res7
