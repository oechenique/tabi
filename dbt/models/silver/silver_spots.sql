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
)

select
    id as spot_id,
    bangumi_id,
    name as nombre,
    geo[1] as latitud,
    geo[2] as longitud,
    ep as episodio,
    s as segundo_escena,
    image as imagen_url,
    origin as origen,
    coalesce("originURL", "originLink") as link_atribucion,
    fecha_carga
from ultima_carga
