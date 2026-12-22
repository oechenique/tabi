-- Devuelve las claves (h3_res7, semana) repetidas.
select h3_res7, semana, count(*) as filas
from {{ ref('gold_clima_historico') }}
group by h3_res7, semana
having count(*) > 1
