-- Devuelve los turnos de eval sin corrida_id y los de otro origen que tengan uno.
select turno_id, origen, corrida_id
from {{ ref('silver_agente_turnos') }}
where (origen = 'eval') != (coalesce(corrida_id, '') != '')
