{{ config(materialized='view') }}

select
    * exclude (filename),
    filename as archivo_origen,
    strptime(regexp_extract(filename, '(\d{8}T\d{6}Z)\.json$', 1), '%Y%m%dT%H%M%SZ') as fecha_carga
from read_json(
    '../data/landing/openmeteo_historico/*.json',
    columns = {
        'latitude': 'DOUBLE',
        'longitude': 'DOUBLE',
        'timezone': 'VARCHAR',
        'daily': 'STRUCT("time" DATE[], temperature_2m_max DOUBLE[], temperature_2m_min DOUBLE[], precipitation_sum DOUBLE[], snowfall_sum DOUBLE[])'
    },
    filename = true
)
