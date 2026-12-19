-- Devuelve las claves (spot_id_a, spot_id_b) repetidas.
select spot_id_a, spot_id_b, count(*) as filas
from {{ ref('gold_traslados') }}
group by spot_id_a, spot_id_b
having count(*) > 1
