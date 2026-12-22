{{ config(severity='warn') }}

-- Devuelve los spots fuera de Japón. Es un aviso: gold_spots los deja afuera.
select spot_id, bangumi_id, nombre, latitud, longitud
from {{ ref('silver_spots') }}
where not en_japon
