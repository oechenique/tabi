# Demo grabada

`web/demo/` es una página estática que reproduce conversaciones reales con Tabi como si fueran un manga. No usa la API ni el modelo: lee un JSON por escenario. Es lo que se publica en Vercel. El guion del video está aparte, en [demo.md](demo.md).

![Portada](design/capturas/demo-portada.webp)

![Capítulo de Shibuya con el panel "Detrás de escena"](design/capturas/demo-shibuya.webp)

## Qué guarda cada escenario

`scripts/grabar-demo.mjs` le escribe a la API real y guarda cada turno sin retocarlo. Si una toma no sirve, se graba de nuevo entera.

| Campo | De dónde sale |
|---|---|
| `mensaje`, `respuesta`, `creditos`, `geojson` | `/api/chat` |
| `viaje` | `/api/itinerario/{id}/{version}`, lo mismo que pide el chat para dibujar los días |
| `globos`, `anuncio` | `web/turno.js`, la misma regla que usa el chat ([globos.md](design/globos.md)) |
| `tools`, `tokens_entrada`, `tokens_salida`, `latencia_ms`, `grabado` | El registro del turno en `data/landing/agente/` |

No guarda el `session_id`, el prompt ni los argumentos de las tools. Los números fijos del omake son los del README: si cambian ahí, hay que cambiarlos en `web/demo/index.html`. Los de "Esta demo, en números" se suman de los JSON.

## Volver a grabar

```bash
cargo build -p mcp && cargo run -p agent -- serve    # en otra terminal
node scripts/grabar-demo.mjs            # todos
node scripts/grabar-demo.mjs shibuya    # uno solo
```

## Verla en local

```bash
python -m http.server 8080 --directory web    # http://localhost:8080/demo/
```

Teclado: `→` avanza y `←` vuelve. Con `prefers-reduced-motion` no hay animaciones y cada página aparece completa.

## Publicar en Vercel

`vercel.json` sirve `web/` sin build y manda `/` a `/demo/`. `.vercelignore` es una lista de lo que sí se sube, para que `data/`, `private/` y `.env` no salgan tampoco si se publica con la CLI desde esta carpeta.

Antes de compartir el link hay que reemplazar:

1. `TU-DOMINIO.vercel.app` en `web/demo/index.html`. LinkedIn pide la dirección completa de la imagen.
2. `TU-USUARIO` de LinkedIn, en el mismo archivo.
3. El link a la demo en el README.

`og.jpg` es la única imagen que no es WebP, porque no todas las redes lo aceptan en la vista previa. Sale de `scripts/og.html`.
