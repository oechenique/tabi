-- Devuelve las claves (h3_res7, mes) repetidas.
select h3_res7, mes, count(*) as filas
from {{ ref('gold_clima_historico_mes') }}
group by h3_res7, mes
having count(*) > 1
