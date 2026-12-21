-- Devuelve las claves (categoria, consejo_id) repetidas.
select categoria, consejo_id, count(*) as filas
from {{ ref('gold_seguridad') }}
group by categoria, consejo_id
having count(*) > 1
