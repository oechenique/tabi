{{ config(materialized='table') }}

select
    z.h3_res7,
    c.fecha,
    c.temperatura_max_c,
    c.temperatura_min_c,
    c.probabilidad_lluvia_pct,
    c.h3_res5,
    c.fecha_carga
from {{ ref('gold_clusters_zona') }} as z
inner join {{ ref('silver_clima') }} as c on c.h3_res5 = h3_cell_to_parent(z.h3_res7, 5)
