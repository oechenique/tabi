{{ config(materialized='table') }}

with obras as (
    select
        (data ->> '$.Media.id')::bigint as anilist_id,
        data ->> '$.Media.title.romaji' as titulo_romaji,
        data ->> '$.Media.title.english' as titulo_ingles,
        data ->> '$.Media.title.native' as titulo_japones,
        (data ->> '$.Media.startDate.year')::integer as anio,
        data ->> '$.Media.studios.nodes[*].name' as estudios,
        data ->> '$.Media.genres[*]' as generos,
        fecha_carga
    from {{ ref('bronze_anilist') }}
),

ultima_carga as (
    select *
    from obras
    qualify row_number() over (partition by anilist_id order by fecha_carga desc) = 1
)

select
    o.anilist_id,
    m.bangumi_id::bigint as bangumi_id,
    o.titulo_romaji,
    o.titulo_ingles,
    o.titulo_japones,
    o.anio,
    o.estudios,
    o.generos,
    o.fecha_carga
from ultima_carga as o
left join {{ ref('mapeo_obras') }} as m on m.anilist_id = o.anilist_id
