{{ config(materialized='view') }}

-- Columnas explícitas: no todas las obras traen los mismos campos, y ep mezcla números y texto.
select
    * exclude (filename),
    filename as archivo_origen,
    strptime(regexp_extract(filename, '(\d{8}T\d{6}Z)\.json$', 1), '%Y%m%dT%H%M%SZ') as fecha_carga
from read_json(
    '../data/landing/anitabi/*.json',
    columns = {
        'id': 'VARCHAR',
        'name': 'VARCHAR',
        'geo': 'DOUBLE[]',
        'image': 'VARCHAR',
        'ep': 'VARCHAR',
        's': 'INTEGER',
        'origin': 'VARCHAR',
        'originLink': 'VARCHAR',
        'originURL': 'VARCHAR'
    },
    filename = true
)
