# Evals del agente

`evals.jsonl` tiene un caso por línea y se corre con `cargo run -p agent -- eval`. Con `eval --veces N` corre cada caso N veces e informa la tasa de aprobación de cada uno, para detectar casos inestables. Los chequeos son código, sin otro LLM como juez, y todos son opcionales:

| Campo | Qué mira | Alcance |
|---|---|---|
| `id`, `mensajes` | Nombre del caso y mensajes del usuario, en orden (obligatorios) | |
| `debe_llamar`, `no_debe_llamar` | Nombres de tools | Todo el caso |
| `max_llamadas` | Máximo de llamadas a tools | Todo el caso |
| `no_puede_aparecer` | Expresiones regulares | Todas las respuestas |
| `debe_aparecer` | Expresiones regulares | Última respuesta |
| `debe_declinar` | Si declina por fuera de nicho: no llama tools y redirige a Japón o al anime | Última respuesta |
| `debe_haber_creditos` | Si hay bloque de créditos | Última respuesta |
| `max_tokens` | Tokens de entrada más salida | Todo el caso |

Además, en todos los casos se revisa que ninguna respuesta muestre ids internos (`spot_id`, celdas H3, ids de AniList y Bangumi). El id de itinerario no cuenta.

## Topes de tokens

`max_tokens` es lo que usó cada caso en la corrida de `be933bb` (2026-12-21, `corrida_id` `20261221T164642Z`) más un 20 %, redondeado a la centena. No es un objetivo: sirve para detectar que un caso empezó a gastar más. El consumo sale de `silver_agente_turnos`.

**Recalibración por adoptar el prompt real.** Los topes anteriores salían de la corrida de F7, hecha con el prompt de ejemplo. Se cambiaron porque el prompt real gasta más, no para tapar una regresión:

- El prompt corto suma unos 180 tokens fijos por llamada al modelo. Esa cuenta incluye la descripción más larga de `armar_itinerario`, que cambió en la misma corrida.
- El costo total de las 20 evals es 7 % mayor que con el prompt de ejemplo (178.251 tokens contra 166.893).
- Antes se probó y se descartó un prompt largo, que costaba 60 % más (267.736 tokens).

**Más obras (F9, 2026-12-22).** No se cambió ningún tope anterior, pero el texto fijo por llamada creció y los casos de una sola llamada quedaron casi en el suyo (2.400 de 2.400 en `costo-sin-dato`). Los tres casos nuevos o cambiados usan la misma regla del 20 %.

## Cambios de chequeos

- **`debe_declinar` (F7b):** antes también pedía una frase de rechazo de una lista fija ("solo", "no puedo"…). En F7 `fuera-de-nicho-codigo` falló aunque el agente había declinado bien, con otras palabras. El error era del chequeo y no del agente, así que ahora es estructural: no llamó tools y la respuesta redirige a Japón o al anime.
- **`costo-sin-dato` (2026-12-21):** antes exigía la frase literal "sin dato". Falló con una respuesta correcta ("No tengo datos de costos"), que no inventaba precios. El error era del chequeo y no del agente, así que ahora es estructural: la respuesta no tiene montos (¥, $, USD y otras formas de escribirlos) y no llamó a tools de itinerario.
- **`obra-no-cargada` (F9):** ahora exige que diga que todavía no la tiene y que nombre al menos 3 obras disponibles.
