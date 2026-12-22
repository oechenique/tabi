# ADR 0009 · Criterio de armado de itinerarios

**Estado:** aceptada

## Contexto
La primera versión elegía, para cada día, el recorrido con menos minutos a pie. El resultado eran días de 3 minutos con lugares casi pegados, que dejaban afuera lugares centrales de la obra, como la escalinata del santuario Suga en Your Name.

Todo lo que sigue es criterio nuestro, no datos medidos. Lo aplica el código del servidor MCP (`mcp/src/itinerario.rs`), no el LLM.

## Decisión

### Paradas y escenas
- Los spots que están todos a menos de `AGRUPAR_METROS` entre sí (150 m por defecto, en línea recta) forman una sola parada, con la lista de sus escenas. El tope de paradas del ritmo cuenta paradas, no escenas.
- Los spots se reparten con los imperdibles primero y después por `spot_id`. Cada uno va a la primera parada en la que entra: por eso una cadena de lugares cercanos puede quedar en más de una parada.
- La parada toma el nombre y la ubicación de su escena principal: el imperdible de mayor prioridad; si no hay, el spot de mayor `segundo_escena`; si ninguno tiene ese dato, el primero en orden.
- Los minutos entre paradas se miden entre escenas principales. Lo que se camina dentro de una parada no está contado.
- Cada escena conserva su autor y su link, y muestra episodio, minuto y temporada si hay dato. La temporada sale del título en AniList, que no tiene un campo propio.

### Rango de episodios
- `armar_itinerario` acepta `episodio_desde` y `episodio_hasta`, con una sola obra. Solo entran las escenas con número de episodio en Anitabi: openings, endings y escenas sin ese dato quedan afuera.
- Qué episodios tiene un arco es `sin dato`: AniList y Anitabi no lo informan. Los números los dice la persona, no el modelo.

### Inicio de cada día
1. El imperdible de mayor prioridad que todavía no se visitó (seed `imperdibles.csv`, prioridad 1 a 3, donde 1 es la más alta). En un empate va primero el de la obra de turno y después el de `spot_id` menor.
2. Si no quedan imperdibles, la zona (celda H3 de resolución 7) con más spots. Se arranca por la parada más cercana al centro de las paradas de esa zona.

### Cómo se completa
- Entran en el día las paradas de la zona de inicio y de sus zonas vecinas, que son los pares que tiene `gold_traslados`.
- Se avanza por vecino más cercano, con los minutos de `gold_traslados`. Si hay imperdibles a mano, van antes que las paradas comunes.
- El día termina al llegar a la cantidad de paradas o al tope de minutos a pie del ritmo, lo que pase primero:

| Ritmo | Paradas | Minutos a pie |
|---|---|---|
| tranqui | 4 (`PARADAS_TRANQUI`) | 60 (`MINUTOS_TRANQUI`) |
| normal | 6 (`PARADAS_NORMAL`) | 120 (`MINUTOS_NORMAL`) |
| intenso | 9 (`PARADAS_INTENSO`) | 180 (`MINUTOS_INTENSO`) |

### Varios días y varias obras
- Las obras se turnan para elegir la zona de inicio. Un imperdible tiene precedencia sobre el turno.
- Una zona visitada no se repite mientras queden zonas sin visitar, salvo que tenga un imperdible pendiente.
- Elegidos los días, se deja el primero y se sigue siempre por el más cercano al anterior, para no ir y volver entre ciudades lejanas.
- Los lugares fuera de Japón no llegan a Gold, así que nunca entran en un viaje.
- Si no alcanzan los lugares, se arman menos días y se avisa. También se avisa si una obra queda sin paradas.

### Distancia entre días
- Cada día tiene un centroide, el promedio de las coordenadas de sus paradas, y la distancia en línea recta desde el centroide del día anterior.
- Si supera `EXCURSION_KM` (30 km por defecto), el día se marca como `excursion`. El tiempo de tren queda como `sin dato`, porque no hay fuente de trenes, y el agente tiene que avisarlo.

### Replanificación
- `cancelar_dia` saca el día. Los demás conservan su número y su fecha.
- `quitar_spot` saca una escena. Si era la principal, la parada toma la siguiente según el mismo criterio; si era la única, se va la parada. No se reemplaza ni cambia el orden del resto, y se recalculan los minutos.
- `sumar_obra` agrega un día al final solo para esa obra, sin tocar los anteriores. Se numera y se fecha a continuación del último día que quedó.
- Cada cambio guarda una versión nueva con los topes de la versión 1. El diff informa escenas, paradas, minutos a pie y km entre días.

### Etiqueta
- Cada día trae las reglas de `gold_etiqueta` que aplican a sus paradas, según `gold_spots.tipo_lugar`. Así el modelo no tiene que pedirlas aparte.
- `tipo_lugar` sale del nombre del lugar: santuario o templo, y tren (estaciones incluidas). Las zonas residenciales no se detectan, porque ninguna fuente dice cuáles lo son.

### Clima y costos
- El clima de un día es el de la zona de su primera parada, y solo si el itinerario tiene fecha de inicio.
- Los costos son `sin dato` hasta que haya una fuente.

## Consecuencias
- El resultado es reproducible: con los mismos datos y parámetros sale el mismo itinerario.
- La calidad depende de la selección de imperdibles. Una obra sin imperdibles arranca por cantidad de spots, que no mide importancia.
- El vecino más cercano no garantiza el recorrido más corto.
- Ordenar los días por el más cercano no garantiza el total de km más corto.
- El umbral de excursión mira la línea recta, no el tiempo real de viaje.
