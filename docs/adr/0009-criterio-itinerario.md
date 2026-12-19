# ADR 0009 · Criterio de armado de itinerarios

**Estado:** aceptada

## Contexto
La primera versión elegía, para cada día, el recorrido con menos minutos a pie. El resultado eran días de 3 minutos con lugares casi pegados, que dejaban afuera lugares centrales de la obra, como la escalinata del santuario Suga en Your Name.

Todo lo que sigue es criterio nuestro, no datos medidos. Lo aplica el código del servidor MCP (`mcp/src/itinerario.rs`), no el LLM.

## Decisión

### Inicio de cada día
1. El imperdible de mayor prioridad que todavía no se visitó (seed `imperdibles.csv`, prioridad 1 a 3, donde 1 es la más alta). En un empate va primero el de la obra de turno y después el de `spot_id` menor.
2. Si no quedan imperdibles, la zona (celda H3 de resolución 7) con más spots. Se arranca por el spot más cercano al centro de los spots de esa zona.

### Cómo se completa
- Entran en el día los spots de la zona de inicio y de sus zonas vecinas, que son los pares que tiene `gold_traslados`.
- Se avanza por vecino más cercano, con los minutos de `gold_traslados`. Si hay imperdibles a mano, van antes que los spots comunes.
- El día termina al llegar a la cantidad de paradas o al tope de minutos a pie del ritmo, lo que pase primero:

| Ritmo | Paradas | Minutos a pie |
|---|---|---|
| tranqui | 4 (`PARADAS_TRANQUI`) | 60 (`MINUTOS_TRANQUI`) |
| normal | 6 (`PARADAS_NORMAL`) | 120 (`MINUTOS_NORMAL`) |
| intenso | 9 (`PARADAS_INTENSO`) | 180 (`MINUTOS_INTENSO`) |

### Varios días y varias obras
- Las obras se turnan para elegir la zona de inicio. Un imperdible tiene precedencia sobre el turno.
- Una zona visitada no se repite mientras queden zonas sin visitar, salvo que tenga un imperdible pendiente.
- Si no alcanzan los lugares, se arman menos días y se avisa. También se avisa si una obra queda sin paradas.

### Distancia entre días
- Cada día tiene un centroide, el promedio de las coordenadas de sus paradas, y la distancia en línea recta desde el centroide del día anterior.
- Si supera `EXCURSION_KM` (30 km por defecto), el día se marca como `excursion`. El tiempo de tren queda como `sin dato`, porque no hay fuente de trenes, y el agente tiene que avisarlo.

### Replanificación
- `cancelar_dia` saca el día. Los demás conservan su número y su fecha.
- `quitar_spot` saca la parada sin reemplazarla ni cambiar el orden del resto, y recalcula los minutos.
- `sumar_obra` agrega un día al final solo para esa obra, sin tocar los anteriores. Se numera y se fecha a continuación del último día que quedó.
- Cada cambio guarda una versión nueva con los topes de la versión 1. El diff informa spots, minutos a pie y km entre días.

### Clima y costos
- El clima de un día es el de la zona de su primera parada, y solo si el itinerario tiene fecha de inicio.
- Los costos son `sin dato` hasta que haya una fuente.

## Consecuencias
- El resultado es reproducible: con los mismos datos y parámetros sale el mismo itinerario.
- La calidad depende de la selección de imperdibles. Una obra sin imperdibles arranca por cantidad de spots, que no mide importancia.
- El vecino más cercano no garantiza el recorrido más corto.
- Los días no se ordenan para reducir la distancia entre ellos: solo se informa.
- El umbral de excursión mira la línea recta, no el tiempo real de viaje.
