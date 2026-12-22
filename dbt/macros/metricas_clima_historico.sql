{# Métricas de clima histórico, iguales para la semana y para el mes. #}
{% macro metricas_clima_historico() %}
    round(avg(c.temperatura_max_c), 1) as temperatura_max_promedio_c,
    round(avg(c.temperatura_min_c), 1) as temperatura_min_promedio_c,
    round(100 * avg((c.lluvia_mm >= {{ var('lluvia_minima_mm') }})::integer), 1) as dias_con_lluvia_pct,
    round(100 * avg((c.nevada_cm > 0)::integer), 1) as dias_con_nieve_pct,
    count(distinct year(c.fecha)) filter (c.temperatura_max_c is not null) as anios_usados
{% endmacro %}
