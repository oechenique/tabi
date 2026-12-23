# Guiones de video

Tres piezas con narración en off y capturas de la [demo publicada](https://tabi-agent.vercel.app/demo/), sin música, sin texto agregado en pantalla y con los subtítulos en un `.srt` aparte.

Este archivo es la fuente de los scripts de `tools/video/`: cada `###` es una escena, su línea `>` es lo que dice la voz y la duración de ese audio define la de la escena.

Algunas frases cambiaron respecto del guion original, para que la voz coincida con lo que se ve en la demo: las evals aprobadas son el 96 % (24 de 25 en la última corrida completa) y la nieve es el 3,8 % de los días, el valor del capítulo 1.3. En el reel de Shibuya, la voz habla de la fuente citada y de los días, que es lo que muestra el capítulo 1.2.

## principal (16:9)

### 01-pregunta
El hero de la calle vacía, con zoom lento.
> ¿Alguna vez viste una escena de anime y pensaste: yo quiero pararme ahí?

### 02-lugares
Sigue el mismo zoom.
> Esos lugares existen. Escaleras, puentes, cruces de calles que aparecen en las series están en Japón, y se pueden visitar. Allá tiene nombre: seichi junrei, la peregrinación a lugares sagrados. El problema es que armar ese viaje por cuenta propia parece difícil: otro idioma, otras reglas y miles de datos sueltos.

### 03-tabi
La portada de capítulo de la demo.
> Por eso construí Tabi, un agente de viajes para fans del anime.

### 04-your-name
Capítulo 1.1, página 1: los pins entran al mapa, día por día.
> Le digo que quiero conocer los lugares de Your Name en Tokio, en dos días. Tabi arma el viaje agrupando las escenas por zona para caminar menos, y abre el primer día en la escalinata del santuario Suga, la escena final de la película.

### 05-cancelar
Capítulo 1.1, página 2: qué cambia al cancelar el día 2.
> Si cancelo el segundo día, rearma el plan y me muestra exactamente qué cambia: qué lugares salen y cuántos minutos de caminata me ahorro.

### 06-yuru-camp
Capítulo 1.1, página 3: el globo de grito de la excursión.
> Si sumo Yuru Camp, me avisa que ese día es una excursión: está a más de ciento sesenta kilómetros y el tren hay que planearlo aparte.

### 07-nieve
Capítulo 1.3, con la onomatopeya.
> ¿Y si pregunto si nieva en Tokio en Navidad? Tabi no adivina: según diez años de datos, nieva apenas en tres coma ocho de cada cien días.

### 08-fuera-de-tema
Capítulo 1.4.
> Y si le pregunto algo que no tiene que ver con el viaje, lo dice con buena onda y vuelve a lo suyo.

### 09-ingenieria
El diagrama de capas animado (`tools/video/capas.html`, en 16:9) y después el panel "Detrás de escena", con los créditos.
> Detrás hay ingeniería de datos de punta a punta. Los datos entran por una capa de aterrizaje, pasan por bronce, plata y oro con dbt sobre DuckDB, y arriba una capa agéntica los sirve por MCP, escrita en Rust. Los créditos de cada lugar los arma el código, no el modelo, para que cada autor quede bien citado.

### 10-evals
El omake, con las evals.
> Para saber si el agente cumple lo que promete, lo medí con evaluaciones automáticas. Empezó aprobando el sesenta y cinco por ciento. Hoy aprueba el noventa y seis por ciento.

### 11-costo
El omake, con el costo.
> Todo corre en una notebook, con herramientas abiertas, y el desarrollo completo costó menos de veinticinco centavos de dólar.

### 12-cierre
La portada en una ventana entera de Edge, con el link en la barra y el botón "Empezar a leer".
> La demo está publicada y el código está en GitHub. Si alguna vez quisiste pararte en esa escena, Tabi te lleva.

## reel-nieve (9:16)

### 01-pregunta
Capítulo 1.3 en mobile: la pregunta y la nube de pensamiento.
> ¿Nieva en Tokio en Navidad? Le pregunté a mi agente de viajes.

### 02-datos
La viñeta de la nieve, con la onomatopeya.
> No adivinó. Revisó diez años de datos meteorológicos de la última semana de diciembre.

### 03-respuesta
La respuesta de Tabi.
> La respuesta: nieva apenas en tres coma ocho de cada cien días. Si buscas nieve, mejor apunta a otra fecha.

### 04-tabi
El panel "Detrás de escena" abierto.
> Se llama Tabi, arma viajes por los lugares reales del anime en Japón, y lo construí con datos abiertos. El link está en mi perfil.

## reel-dominio (9:16)

### 01-shibuya
Capítulo 1.2 en mobile, página 1.
> No te voy a enseñar a hacer una expansión de dominio. Pero sí a pararte en Shibuya, donde pasó todo.

### 02-recorrido
Página 2: la respuesta, los pins cayendo en Shibuya y los créditos.
> Le pedí a mi agente un viaje por los lugares de Jujutsu Kaisen. Me armó el recorrido por zona, con cada escena en el mapa y su fuente citada.

### 03-dias
El mapa, día por día.
> Y lo organiza día por día, para caminar menos.

### 04-tabi
El viaje completo en el mapa.
> Se llama Tabi. Link en mi perfil.

## reel-medallion (9:16)

Usa un diagrama propio, `tools/video/capas.html`, dibujado cuadro por cuadro. La conversación del panel es real, pero no está en la demo publicada: la graba `tools/video/conversacion.mjs`.

### 01-chico
Bronze, Silver y Gold se apilan; en "dos capas" aparecen Landing y la capa agéntica, en bermellón.
> El clásico Medallion de bronce, plata y oro quedó chico. Le sumé dos capas.

### 02-landing
Queda solo Landing, con los archivos crudos que le caen encima.
> Abajo, una capa de aterrizaje: los datos crudos llegan tal cual y nunca se tocan. Si algo sale mal, se reprocesa todo desde ahí.

### 03-medallion
Bronze, Silver y Gold caen de a una, cuando la voz las nombra.
> En el medio, el Medallion de siempre, con dbt en las tres capas: tipado en bronce, limpieza y contratos de datos en plata, y modelos listos para usar en oro.

### 04-agentica
Cae la capa agéntica (MCP) y el agente se sube arriba de todo.
> Y arriba, la capa nueva: la capa agéntica. En re:Invent, AWS presentó su capa de contexto para agentes. Yo armé mi versión abierta: un servidor MCP en Rust que le da al agente los datos de oro junto con su significado, que sale gratis de la documentación de dbt.

### 05-pregunta
El agente y, en "lo pregunta", el panel "Detrás de escena" con la llamada a `describir_datos`.
> El agente no adivina qué hay en las tablas: lo pregunta.

### 06-cierre
La pila completa y, en "Se llama Tabi", la portada con el link en la barra del navegador.
> Todo corre en una notebook, con DuckDB, dbt y Rust. Se llama Tabi y el código está en GitHub.
