# public_samples/

Versiones **de ejemplo y mínimas** del contenido privado de Tabi, para que un clon del repo corra de punta a punta.

| Carpeta | Qué hay | Versión completa |
|---|---|---|
| `prompts/` | Prompt de sistema genérico | `private/prompts/` |
| `seeds/` | 3 o 4 filas de ejemplo por seed (`es_ejemplo = true`) | `private/seeds/` |
| `evals/` | 5 evals de muestra | `private/evals/` |

En `imperdibles.csv` los `spot_id` existen en Anitabi, pero la selección es de ejemplo (`motivo` empieza con `EJEMPLO`). La prioridad va de 1 (la más alta) a 3.

Fuera de eso, ninguna fila de acá es un dato real: los montos y fechas van vacíos y la fuente dice `ejemplo`. El esquema de los seeds es provisorio hasta F2.

## Formato de las evals

`evals/evals.jsonl` tiene un caso por línea y se corre con `cargo run -p agent -- eval`. Los chequeos son código, sin otro LLM como juez, y todos son opcionales:

| Campo | Qué mira | Alcance |
|---|---|---|
| `id`, `mensajes` | Nombre del caso y mensajes del usuario, en orden (obligatorios) | |
| `debe_llamar`, `no_debe_llamar` | Nombres de tools | Todo el caso |
| `max_llamadas` | Máximo de llamadas a tools | Todo el caso |
| `no_puede_aparecer` | Expresiones regulares | Todas las respuestas |
| `debe_aparecer` | Expresiones regulares | Última respuesta |
| `debe_declinar` | Si declina por fuera de nicho: no llama tools, usa una frase de rechazo y nombra anime, manga o videojuegos | Última respuesta |
| `debe_haber_creditos` | Si hay bloque de créditos | Última respuesta |
| `max_tokens` | Tokens de entrada más salida | Todo el caso |

Además, en todos los casos se revisa que ninguna respuesta muestre ids internos (`spot_id`, celdas H3, ids de AniList y Bangumi). El id de itinerario no cuenta.

Cómo se elige la carpeta: ver la sección "Open core" del README raíz y `.env.example`.
