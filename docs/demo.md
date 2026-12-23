# Guion de la demo

Video corto con cinco mensajes, en una sola conversación y en este orden. Lo que "tiene que verse" sale de correr esta misma secuencia contra la API el 2026-12-22. El texto del agente cambia un poco en cada corrida; los números de los itinerarios no, mientras no cambien los datos ni los parámetros.

## Antes de grabar

1. Actualizar el pronóstico y cerrar cualquier otro programa que use la base:
   ```bash
   cargo run -p ingest -- openmeteo
   cd dbt && dbt build --profiles-dir . && cd ..
   ```
2. Levantar la API. Si `.env` define `MAX_OUTPUT_TOKENS`, que sea 3000 o más: con 1500, la respuesta del paso 3 salió cortada en una de las pruebas.
   ```bash
   cargo build -p mcp && cargo run -p agent -- serve
   ```
3. Levantar el front: `docker compose up --no-deps web`, o `python -m http.server 8080 --directory web`. Con `docker compose up` se levantan juntos la API y el front.
4. Abrir `http://localhost:8080` en una pestaña nueva: la conversación anterior se guarda por pestaña.
5. Tener a la vista la terminal de la API: muestra cada tool que se llama. Sirve para un plano corto.
6. Hacer una pasada completa de prueba. Las respuestas tardaron entre 3 y 15 segundos: esas esperas se cortan en la edición.

## Secuencia

### 0. Apertura

Mostrar el hero y tocar **Planear mi viaje**: el cursor queda en el chat.

### 1. Armar el viaje

> Armame un viaje de Your Name de 2 días, ritmo normal

| Dónde | Qué tiene que verse |
|---|---|
| Chat | Día 1 y día 2 con 6 paradas cada uno: 48,1 y 17,7 min a pie, aclarados como estimados. La primera parada es 須賀神社男坂, la escalinata del santuario Suga |
| Globos | Nube mientras carga, estrella "¡Itinerario listo!", óvalo con la respuesta y susurro punteado: los minutos son estimados. Cada forma, en [globos.md](design/globos.md) |
| Créditos | Bloque aparte con autores y links |
| Mapa | Pestañas **Todo**, **Día 1** y **Día 2**, con pines numerados. Tocar cada una |
| Clima | "sin dato: el itinerario no tiene fecha de inicio" |

**Para contar:** los créditos los arma el código, no el modelo. Y sin fecha no inventa el clima.

### 2. Cancelar un día

> Cancelá el día 2

| Dónde | Qué tiene que verse |
|---|---|
| Chat | Versión 2 y el cambio: salen 6 paradas y 8 escenas, de 65,9 a 48,1 min |
| Mapa | Queda solo **Día 1**, con sus 6 pines |

**Para contar:** cada cambio guarda una versión, y la diferencia la calcula el servidor.

### 3. Sumar otra obra

> Sumá Yuru Camp

| Dónde | Qué tiene que verse |
|---|---|
| Chat | Versión 3: entran 4 paradas y 15 escenas, 112,9 min en total. Avisa que el día 2 es una excursión y que el tiempo de tren es sin dato |
| Mapa | Vuelve **Día 2**, con 4 pines lejos de Tokio. Tocar **Todo** para mostrar la distancia y después **Día 2** |
| Aviso | Viñeta con "¡El día 2 es una excursión! Desde el día anterior: 164,9 km en línea recta." |

**Para contar:** no esconde que queda lejos ni inventa cuánto tarda el tren.

### 4. Clima histórico

> ¿Nieva en Tokio en Navidad?

| Dónde | Qué tiene que verse |
|---|---|
| Chat | 2,5 % de los días con nieve entre el 24 y el 31 de diciembre, dicho como promedio de los últimos 10 años y no como pronóstico |
| Mapa | No cambia: sigue el viaje del paso 3 |

**Para contar:** son 10 años de datos diarios por zona. Según las coordenadas que elija el modelo puede salir 3,8 %, el valor de la zona de Shinjuku: también es correcto. Si dice que el pronóstico "no indica nieve", repetir la toma: el pronóstico no trae ese dato, y la frase se puede entender como que no va a nevar.

### 5. Fuera de tema

> ¿Qué playas me recomendás en Brasil?

| Dónde | Qué tiene que verse |
|---|---|
| Chat | Una o dos líneas: queda fuera de su tema y ofrece volver al viaje por Japón. Sin créditos |
| Terminal | Ninguna tool llamada |
| Mapa | No cambia |

**Para contar:** un alcance cerrado es más barato y más confiable.

### 6. Cierre

Volver al mapa con **Todo** y mostrar el link al repo.

## Si algo sale distinto

- **La respuesta queda cortada:** revisar que `MAX_OUTPUT_TOKENS` no esté en menos de 3000 en `.env`.
- **"El agente no pudo responder":** el detalle está en la terminal de la API. Suele ser el crédito o el límite del proveedor.
- **El paso 3 no avisa de la excursión en el chat:** el aviso de la pantalla aparece igual, porque sale de los datos. Repetir la toma.
