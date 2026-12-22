{{ config(materialized='table') }}

select
    z.h3_res7,
    month(c.fecha)::integer as mes,
    {{ metricas_clima_historico() }}
from {{ ref('gold_clusters_zona') }} as z
inner join {{ ref('silver_clima_historico') }} as c on c.h3_res5 = h3_cell_to_parent(z.h3_res7, 5)
group by z.h3_res7, month(c.fecha)
