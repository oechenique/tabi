-- Devuelve las claves (fecha, origen) repetidas.
select fecha, origen, count(*) as filas
from {{ ref('gold_agente_metricas') }}
group by fecha, origen
having count(*) > 1
