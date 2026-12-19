-- Devuelve las claves (h3_res7, fecha) repetidas.
select h3_res7, fecha, count(*) as filas
from {{ ref('gold_clima_zona') }}
group by h3_res7, fecha
having count(*) > 1
