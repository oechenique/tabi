{{ config(severity='warn') }}

-- Recuadro aproximado de Japón, con sus islas extremas. Devuelve los spots que caen afuera.
select spot_id, bangumi_id, nombre, latitud, longitud
from {{ ref('silver_spots') }}
where latitud not between 20 and 46
   or longitud not between 122 and 154
