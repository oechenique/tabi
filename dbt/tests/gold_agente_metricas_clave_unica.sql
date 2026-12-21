-- Devuelve las claves repetidas: corrida_id en las evals, fecha y origen en el resto.
select origen, corrida_id, case when origen != 'eval' then fecha end as dia, count(*) as filas
from {{ ref('gold_agente_metricas') }}
group by all
having count(*) > 1
