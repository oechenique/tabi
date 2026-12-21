# public_samples/

Versiones **de ejemplo y mínimas** del contenido privado de Tabi, para que un clon del repo corra de punta a punta.

| Carpeta | Qué hay | Versión completa |
|---|---|---|
| `prompts/` | Prompt de sistema genérico | `private/prompts/` |
| `seeds/` | 3 o 4 filas de ejemplo por seed (`es_ejemplo = true`) | `private/seeds/` |
| `evals/` | 5 evals de muestra | `private/evals/` |

En `imperdibles.csv` los `spot_id` existen en Anitabi, pero la selección es de ejemplo (`motivo` empieza con `EJEMPLO`). La prioridad va de 1 (la más alta) a 3.

Fuera de eso, ninguna fila de acá es un dato real: los montos y fechas van vacíos y la fuente dice `ejemplo`. El esquema de los seeds es provisorio hasta F2.

El formato de las evals y el criterio de los chequeos están en [`evals/README.md`](evals/README.md).

Cómo se elige la carpeta: ver la sección "Open core" del README raíz y `.env.example`.
