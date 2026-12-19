{{ config(materialized='view') }}

select
    data,
    filename as archivo_origen,
    strptime(regexp_extract(filename, '(\d{8}T\d{6}Z)\.json$', 1), '%Y%m%dT%H%M%SZ') as fecha_carga
from read_json(
    '../data/landing/anilist/*.json',
    columns = {'data': 'JSON'},
    filename = true
)
