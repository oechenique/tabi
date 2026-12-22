{{ config(materialized='view') }}

{# read_json falla si no hay ningún archivo, y en un clon nuevo todavía nadie pidió nada. #}
{% set carpeta = '../data/landing/obras_pedidas/*.json' %}
{% set hay_archivos = execute and run_query("select count(*) from glob('" ~ carpeta ~ "')").columns[0][0] > 0 %}
{% if hay_archivos %}
select
    * exclude (filename),
    filename as archivo_origen,
    strptime(regexp_extract(filename, '(\d{8}T\d{6}Z)\.json$', 1), '%Y%m%dT%H%M%SZ') as fecha_carga
from read_json(
    '{{ carpeta }}',
    columns = {
        'timestamp': 'VARCHAR',
        'session_id': 'VARCHAR',
        'origen': 'VARCHAR',
        'titulo': 'VARCHAR'
    },
    filename = true
)
{% else %}
select
    null::varchar as "timestamp",
    null::varchar as session_id,
    null::varchar as origen,
    null::varchar as titulo,
    null::varchar as archivo_origen,
    null::timestamp as fecha_carga
where false
{% endif %}
