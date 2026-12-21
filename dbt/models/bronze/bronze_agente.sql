{{ config(materialized='view') }}

select
    * exclude (filename),
    filename as archivo_origen,
    strptime(regexp_extract(filename, '(\d{8}T\d{6}Z)\.json$', 1), '%Y%m%dT%H%M%SZ') as fecha_carga
from read_json(
    '../data/landing/agente/*.json',
    columns = {
        'timestamp': 'VARCHAR',
        'session_id': 'VARCHAR',
        'origen': 'VARCHAR',
        'proveedor': 'VARCHAR',
        'modelo': 'VARCHAR',
        'corrida_id': 'VARCHAR',
        'tools': 'VARCHAR[]',
        'tokens_entrada': 'BIGINT',
        'tokens_salida': 'BIGINT',
        'latencia_ms': 'BIGINT',
        'error': 'VARCHAR',
        'chequeos': 'STRUCT(chequeo VARCHAR, paso BOOLEAN, motivo VARCHAR)[]'
    },
    filename = true
)
