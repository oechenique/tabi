# Globos

La forma del globo dice qué tipo de mensaje es, como en el manga. `hoja-de-estilo.png` queda como referencia original del diseño y no se actualiza: ahí el agente todavía usa el globo dentado. Para los globos vale este documento.

| Globo | Clase | Cuándo se usa | De dónde sale |
|---|---|---|---|
| Óvalo con colita | `.usuario`, `.agente` | Mensajes normales. La colita va a la derecha para el usuario y a la izquierda para Tabi | Lo que escribe el usuario y `respuesta` de `/api/chat` |
| Pensamiento: nube con burbujitas | `.pensamiento` | Estado de carga | Pedido en curso |
| Dentado (grito) | `.grito` | Solo avisos de excursión y de etiqueta | `excursion` y `etiqueta` de cada día, en el GeoJSON |
| Estrella de muchas puntas (anuncio) | `.anuncio` | Se armó o cambió un itinerario | `itinerario_id` y `version` del GeoJSON, si son más nuevos que los últimos anunciados |
| Recuadro de narrador | `.narrador` | Clima, créditos e información del sistema | `clima` del GeoJSON, `creditos` de la API y textos fijos |
| Punteado (susurro) | `.susurro` | Aclaraciones secundarias: minutos estimados, reglas de etiqueta de muestra | Textos fijos y `es_ejemplo` de cada regla |
| Negro con texto blanco | `.error` | Errores de la API o del proveedor | Pedido fallido |

## Reglas

- El tipo lo deciden los datos, nunca el texto del modelo. Si Tabi habla de clima o de etiqueta en su respuesta, sigue siendo un óvalo.
- Volver a mostrar un itinerario ya anunciado no lleva estrella.
- El anuncio y el grito llevan textos cortos: las puntas ocupan mucho lugar.
- Los errores no se guardan: al recargar la página no vuelven a aparecer.

## Cómo están hechos

Son dibujos propios: `web/globos.js` calcula cada contorno SVG según el tamaño del texto (`CONTORNOS`), y `web/base.css` define color, trazo y márgenes. Los usan el chat y la [demo grabada](../demo-web.md). El narrador es un recuadro CSS, sin SVG.

Para sumar un tipo: una función en `CONTORNOS`, su clase en `base.css` y una fila en esta tabla.

![Globos en escritorio](capturas/globos-escritorio.webp)
