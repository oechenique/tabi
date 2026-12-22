{{ config(materialized='table') }}

with spots as (
    select bangumi_id, count(*) as cantidad_spots
    from {{ ref('silver_spots') }}
    where en_japon
    group by bangumi_id
)

select
    o.anilist_id,
    o.bangumi_id,
    o.titulo_romaji,
    o.titulo_ingles,
    o.titulo_japones,
    o.sinonimos,
    o.temporada,
    o.episodios,
    o.anio,
    o.estudios,
    o.generos,
    coalesce(s.cantidad_spots, 0) as cantidad_spots
from {{ ref('silver_obras') }} as o
left join spots as s on s.bangumi_id = o.bangumi_id
