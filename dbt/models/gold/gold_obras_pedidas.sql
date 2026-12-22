{{ config(materialized='table') }}

-- Las evals piden siempre lo mismo: van aparte para no inflar la demanda real.
select
    titulo_normalizado,
    arg_max(titulo, fecha_hora) as titulo,
    count(*) filter (origen != 'eval') as cantidad_pedidos,
    count(*) filter (origen = 'eval') as cantidad_pedidos_eval,
    min(fecha_hora) as primer_pedido,
    max(fecha_hora) as ultimo_pedido
from {{ ref('silver_obras_pedidas') }}
where titulo_normalizado != ''
group by titulo_normalizado
