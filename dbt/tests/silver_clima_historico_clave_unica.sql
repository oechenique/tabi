-- Devuelve las claves (h3_res5, fecha) repetidas.
select h3_res5, fecha, count(*) as filas
from {{ ref('silver_clima_historico') }}
group by h3_res5, fecha
having count(*) > 1
