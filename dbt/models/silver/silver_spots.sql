{{ config(materialized='table') }}

with spots as (
    select
        *,
        -- La respuesta de Anitabi no trae el id de la obra: sale del nombre del archivo.
        regexp_extract(archivo_origen, '(\d+)_\d{8}T\d{6}Z\.json$', 1)::bigint as bangumi_id
    from {{ ref('bronze_anitabi') }}
),

ultima_carga as (
    select *
    from spots
    qualify rank() over (partition by bangumi_id order by fecha_carga desc) = 1
),

numerados as (
    select
        *,
        -- Solo números de episodio, como 7, 12.5, EP22 o 第4集. No OP, ED ni tomos.
        try_cast(
            regexp_extract(trim(ep), '(?i)^(?:ep|第)?\s*(\d+(?:\.\d+)?)\s*(?:集|话|話)?$', 1) as double
        ) as numero_ep
    from ultima_carga
)

select
    n.id as spot_id,
    n.bangumi_id,
    n.name as nombre,
    n.geo[1] as latitud,
    n.geo[2] as longitud,
    -- Recuadro aproximado de Japón, con sus islas extremas.
    n.geo[1] between 20 and 46 and n.geo[2] between 122 and 154 as en_japon,
    n.ep as episodio,
    -- Un número mayor que los episodios de la obra según AniList es un error de carga.
    case when n.numero_ep <= coalesce(o.episodios, n.numero_ep) then n.numero_ep end as episodio_numero,
    n.s as segundo_escena,
    n.image as imagen_url,
    n.origin as origen,
    coalesce(n."originURL", n."originLink") as link_atribucion,
    n.fecha_carga
from numerados as n
left join {{ ref('silver_obras') }} as o on o.bangumi_id = n.bangumi_id
