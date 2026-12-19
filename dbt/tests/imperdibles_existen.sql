{{ config(severity='warn') }}

-- Devuelve los imperdibles cuyo spot no está en los datos: no tendrían efecto.
select i.spot_id, i.motivo
from {{ ref('imperdibles') }} as i
left join {{ ref('silver_spots') }} as s on s.spot_id = i.spot_id
where s.spot_id is null
