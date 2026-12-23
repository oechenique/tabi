import * as maplibregl from "https://unpkg.com/maplibre-gl@6.23.0/dist/maplibre-gl.mjs";

const API = "http://127.0.0.1:3000";
const TOKIO = { center: [139.745, 35.68], zoom: 11 };

const $ = (id) => document.getElementById(id);
const mensajes = $("mensajes");
const campo = $("mensaje");
const enviar = document.querySelector(".enviar");
const sinMovimiento = matchMedia("(prefers-reduced-motion: reduce)").matches;

/* ---------- Lo que sobrevive a una recarga ---------- */

/* sessionStorage puede estar bloqueado o lleno: en ese caso todo sigue, sin guardar. */
function leer(clave) {
  try {
    return JSON.parse(sessionStorage.getItem(`tabi_${clave}`));
  } catch {
    return null;
  }
}

function guardar(clave, valor) {
  try {
    sessionStorage.setItem(`tabi_${clave}`, JSON.stringify(valor));
  } catch (error) {
    console.warn("No se pudo guardar en sessionStorage:", error);
  }
}

/* ---------- API ---------- */

const sesion = leer("session_id") ?? crypto.randomUUID();
guardar("session_id", sesion);

async function pedir(ruta, opciones) {
  let respuesta;
  try {
    respuesta = await fetch(API + ruta, opciones);
  } catch {
    throw new Error("No se pudo conectar con la API de Tabi. ¿Está levantada?");
  }
  const datos = await respuesta.json().catch(() => null);
  if (!respuesta.ok || !datos) {
    throw new Error(datos?.error ?? `La API respondió con un error (${respuesta.status}).`);
  }
  return datos;
}

/* ---------- Globos ---------- */

function crear(etiqueta, clase, texto) {
  const elemento = document.createElement(etiqueta);
  if (clase) elemento.className = clase;
  if (texto !== undefined) elemento.textContent = texto;
  return elemento;
}

/* Contornos SVG de los globos, según el tamaño del texto. El significado de cada forma está en
   docs/design/globos.md. Las medidas acompañan al padding de cada clase en estilo.css. */
const BORDE = 2;
const COLA = 20;
const trazo = (puntos) => `M${puntos.map((p) => p.map((n) => n.toFixed(1)).join(" ")).join("L")}Z`;

/** Óvalo de lados rectos si el texto es largo. `cola` es dónde sale, de 0 a 1; sin ella no lleva. */
function ovalo(ancho, alto, cola) {
  const [x0, y0, x1] = [BORDE, BORDE, ancho - BORDE];
  const y1 = alto - BORDE - (cola === undefined ? 0 : COLA);
  const rx = (x1 - x0) / 2;
  const ry = Math.min((y1 - y0) / 2, 44);
  const arco = (x, y) => `A${rx} ${ry} 0 0 1 ${x} ${y}`;
  let abajo = arco(x0, y1 - ry);
  if (cola !== undefined) {
    const enBorde = (x) => y1 - ry + ry * Math.sqrt(1 - ((x - x0 - rx) / rx) ** 2);
    const centro = x0 + 2 * rx * cola;
    const [derecha, izquierda] = [centro + 11, centro - 11];
    const punta = centro + (cola > 0.5 ? 20 : -20);
    abajo =
      arco(derecha, enBorde(derecha)) +
      `Q${centro + (cola > 0.5 ? 10 : 0)} ${y1 + 8} ${punta} ${alto - BORDE}` +
      `Q${centro - (cola > 0.5 ? 0 : 10)} ${y1 + 8} ${izquierda} ${enBorde(izquierda)}` +
      abajo;
  }
  return `M${x0} ${y0 + ry}${arco(x1, y0 + ry)}V${y1 - ry}${abajo}Z`;
}

/** Nube de lóbulos sobre una elipse, con dos burbujas que bajan hacia quien piensa. */
function nube(ancho, alto) {
  const lobulos = 11;
  const [cx, cy, rx, ry] = [ancho / 2, (alto - 26) / 2, ancho / 2 - 12, (alto - 26) / 2 - 10];
  const en = (i) => {
    const angulo = (2 * Math.PI * i) / lobulos;
    return [cx + rx * Math.cos(angulo), cy + ry * Math.sin(angulo)];
  };
  let contorno = `M${en(0).join(" ")}`;
  for (let i = 1; i <= lobulos; i++) {
    const [desde, hasta] = [en(i - 1), en(i)];
    const radio = Math.hypot(hasta[0] - desde[0], hasta[1] - desde[1]) * 0.54;
    contorno += `A${radio} ${radio} 0 0 1 ${hasta.join(" ")}`;
  }
  const burbuja = (x, y, r) => `M${x - r} ${y}a${r} ${r} 0 0 1 ${2 * r} 0a${r} ${r} 0 0 1 ${-2 * r} 0Z`;
  return contorno + "Z" + burbuja(ancho * 0.2, alto - 17, 7) + burbuja(ancho * 0.2 - 17, alto - 6, 4);
}

/** Grito: puntas desparejas alrededor de un rectángulo. */
function dentado(ancho, alto) {
  const [largo, paso] = [20, 30];
  const puntos = [];
  const lado = (desde, hasta, normal) => {
    const distancia = Math.hypot(hasta[0] - desde[0], hasta[1] - desde[1]);
    const cantidad = Math.max(2, Math.round(distancia / paso));
    for (let i = 0; i < cantidad; i++) {
      const en = (t) => [desde[0] + (hasta[0] - desde[0]) * t, desde[1] + (hasta[1] - desde[1]) * t];
      puntos.push(en(i / cantidad));
      // Largo desparejo pero fijo, para que el globo no cambie al redibujarse.
      const punta = largo * (0.55 + 0.45 * Math.abs(Math.sin(puntos.length * 2.4)));
      const [px, py] = en((i + 0.5) / cantidad);
      puntos.push([px + normal[0] * punta, py + normal[1] * punta]);
    }
  };
  const [x0, y0, x1, y1] = [largo, largo, ancho - largo, alto - largo];
  lado([x0, y0], [x1, y0], [0, -1]);
  lado([x1, y0], [x1, y1], [1, 0]);
  lado([x1, y1], [x0, y1], [0, 1]);
  lado([x0, y1], [x0, y0], [-1, 0]);
  return trazo(puntos);
}

/** Anuncio: estrella de puntas parejas que salen del centro. */
function estrella(ancho, alto) {
  const puntas = 28;
  const puntos = Array.from({ length: puntas * 2 }, (_, i) => {
    const angulo = (Math.PI * (i + 0.5)) / puntas;
    const adentro = i % 2 ? 20 : BORDE;
    return [
      ancho / 2 + (ancho / 2 - adentro) * Math.cos(angulo),
      alto / 2 + (alto / 2 - adentro) * Math.sin(angulo),
    ];
  });
  return trazo(puntos);
}

const CONTORNOS = {
  usuario: (ancho, alto) => ovalo(ancho, alto, 0.8),
  agente: (ancho, alto) => ovalo(ancho, alto, 0.15),
  pensamiento: nube,
  grito: dentado,
  anuncio: estrella,
  susurro: (ancho, alto) => ovalo(ancho, alto),
  error: (ancho, alto) => ovalo(ancho, alto, 0.15),
};

const alCambiarTamano = new ResizeObserver((cambios) => {
  for (const { target } of cambios) {
    const { offsetWidth: ancho, offsetHeight: alto } = target;
    // Oculto mide 0: se dibuja cuando vuelve a verse.
    if (ancho && alto) target.querySelector("path").setAttribute("d", CONTORNOS[target.dataset.globo](ancho, alto));
  }
});

function globo(tipo, contenido) {
  const elemento = crear("div", `globo ${tipo}`);
  elemento.dataset.globo = tipo;
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("aria-hidden", "true");
  svg.append(document.createElementNS("http://www.w3.org/2000/svg", "path"));
  const texto = crear("div", "texto");
  texto.append(contenido);
  elemento.append(svg, texto);
  alCambiarTamano.observe(elemento);
  return elemento;
}

/* El modelo responde con Markdown simple. Se arma con nodos, sin interpretar HTML. */
function enLinea(texto) {
  const nodos = document.createDocumentFragment();
  for (const parte of texto.split(/(\*\*[^*]+\*\*|\*[^*\s][^*]*\*|`[^`]+`)/)) {
    if (/^\*\*.+\*\*$/.test(parte)) nodos.append(crear("strong", "", parte.slice(2, -2)));
    else if (/^\*.+\*$/.test(parte)) nodos.append(crear("em", "", parte.slice(1, -1)));
    else if (/^`.+`$/.test(parte)) nodos.append(crear("code", "", parte.slice(1, -1)));
    else nodos.append(parte);
  }
  return nodos;
}

function markdown(texto) {
  const salida = document.createDocumentFragment();
  let lista = null;
  for (const linea of texto.split("\n").map((l) => l.trim())) {
    const item = linea.match(/^(?:[-*]|(\d+)[.)])\s+(.*)$/);
    if (item) {
      const tipo = item[1] ? "OL" : "UL";
      if (lista?.tagName !== tipo) {
        lista = crear(tipo);
        if (item[1]) lista.start = Number(item[1]);
        salida.append(lista);
      }
      const elemento = crear("li");
      elemento.append(enLinea(item[2]));
      lista.append(elemento);
      continue;
    }
    if (!linea) continue;
    lista = null;
    const titulo = linea.match(/^#{1,6}\s+(.*)$/);
    if (/^(-{3,}|\*{3,})$/.test(linea)) {
      salida.append(crear("hr"));
      continue;
    }
    const bloque = crear(titulo ? "h3" : "p");
    bloque.append(enLinea(titulo ? titulo[1] : linea));
    salida.append(bloque);
  }
  return salida;
}

const suave = sinMovimiento ? "auto" : "smooth";

function verChat() {
  document.querySelector(".chat").scrollIntoView({ behavior: suave, block: "nearest" });
}

/** Agrega elementos al chat y lleva el primero a la vista. */
function decir(...elementos) {
  mensajes.append(...elementos);
  const arriba = elementos[0].getBoundingClientRect().top - mensajes.getBoundingClientRect().top;
  mensajes.scrollBy({ top: arriba - 12, behavior: suave });
  verChat();
  return elementos[0];
}

const ELEMENTOS = {
  usuario: (texto) => globo("usuario", texto),
  agente: (texto) => globo("agente", markdown(texto)),
  anuncio: (texto) => globo("anuncio", texto),
  susurro: (texto) => globo("susurro", texto),
  creditos: (texto) => crear("div", "narrador creditos", texto),
};
const historial = [];

/** Crea un mensaje y lo suma al historial guardado. */
function anotar(tipo, texto) {
  historial.push({ tipo, texto });
  guardar("historial", historial);
  return ELEMENTOS[tipo](texto);
}

/* ---------- Mapa ---------- */

const mapa = new maplibregl.Map({
  container: "mapa",
  style: "https://tiles.openfreemap.org/styles/bright",
  attributionControl: { compact: false },
  ...TOKIO,
});
// Repinta el estilo en tinta, blanco y gris; lo que no está acá lo resuelve el filtro CSS.
mapa.once("style.load", () => {
  const color = (nombre) => getComputedStyle(document.documentElement).getPropertyValue(nombre).trim();
  const [tinta, papel, trama] = ["--tinta", "--papel", "--trama"].map(color);
  for (const { id, type, "source-layer": capa } of mapa.getStyle().layers) {
    if (type === "background") mapa.setPaintProperty(id, "background-color", papel);
    if (type === "fill" && capa === "water") mapa.setPaintProperty(id, "fill-color", trama);
    if (type === "line" && capa === "transportation") {
      const contorno = id.includes("casing") || id.includes("rail");
      mapa.setPaintProperty(id, "line-color", contorno ? tinta : "#fff");
    }
  }
});
// Va antes que los pins, así la trama cubre el mapa y no los tapa.
mapa.getCanvasContainer().append(crear("div", "trama-mapa"));

let pins = [];

function crearPin({ nombre, imperdible }, numero) {
  const pin = crear("div", imperdible ? "pin imperdible" : "pin");
  pin.title = nombre ?? "sin dato";
  pin.innerHTML = `<svg viewBox="0 0 34 44" aria-hidden="true">
    <path d="M17 43C13 33 2 27 2 16a15 15 0 0 1 30 0c0 11-11 17-15 27z"/>
    ${imperdible ? '<path class="estrella" d="m17 6 3 7 7 .6-5.4 4.6L23.300 25.500 17 21.600l-6.300 3.900 1.700-7.300L7 13.600l7-.6z"/>' : ""}
  </svg>`;
  pin.append(crear("span", "", numero));
  return pin;
}

function pintar(features) {
  pins.forEach((pin) => pin.remove());
  pins = [];
  const limites = new maplibregl.LngLatBounds();
  features.forEach((feature, i) => {
    if (!feature.geometry) return;
    const { coordinates } = feature.geometry;
    const elemento = crearPin(feature.properties, feature.properties.parada ?? i + 1);
    pins.push(new maplibregl.Marker({ element: elemento, anchor: "bottom" }).setLngLat(coordinates).addTo(mapa));
    limites.extend(coordinates);
  });
  if (!limites.isEmpty()) {
    mapa.fitBounds(limites, {
      padding: { top: 140, right: 60, bottom: 50, left: 50 },
      maxZoom: 15,
      animate: !sinMovimiento,
      linear: true,
      duration: 800,
    });
  }
}

/* ---------- Viaje ---------- */

function textoClima(clima) {
  if (typeof clima === "string") return clima;
  if (!clima) return "sin dato";
  const dato = (valor, unidad) => (valor == null ? "sin dato" : valor.toLocaleString("es-AR") + unidad);
  return (
    `mínima ${dato(clima.temperatura_min_c, "°")}, máxima ${dato(clima.temperatura_max_c, "°")}, ` +
    `probabilidad de lluvia ${dato(clima.probabilidad_lluvia_pct, " %")}. Fuente: ${clima.fuente}`
  );
}

function mostrarDia(features, dia) {
  guardar("mapa", { features, viaje: true, dia });
  for (const boton of $("pestanas").children) {
    boton.setAttribute("aria-pressed", String(boton.dataset.dia === String(dia ?? "")));
  }
  const visibles = features.filter((f) => dia === null || f.properties.dia === dia);
  pintar(visibles);

  // Clima, excursión, distancia y etiqueta son del día: alcanza con su primera parada.
  const dias = [...new Map(visibles.map((f) => [f.properties.dia, f.properties]).reverse()).values()].reverse();
  $("clima").replaceChildren(
    ...dias.map((d) => crear("p", "", `Día ${d.dia}${d.fecha ? ` (${d.fecha})` : ""}: ${textoClima(d.clima)}`)),
  );
  const gritos = dias
    .filter((d) => d.excursion)
    .map((d) => {
      const km = d.km_desde_dia_anterior;
      const distancia = typeof km === "number" ? `${km.toLocaleString("es-AR")} km en línea recta` : "distancia sin dato";
      return globo("grito", `¡El día ${d.dia} es una excursión! Desde el día anterior: ${distancia}.`);
    });
  // La misma regla puede venir en varios días.
  const reglas = [...new Map(dias.flatMap((d) => d.etiqueta ?? []).map((r) => [r.regla_id, r])).values()];
  gritos.push(...reglas.map((r) => globo("grito", `¡Ojo con la etiqueta! ${r.regla}.`)));
  if (reglas.some((r) => r.es_ejemplo)) gritos.push(globo("susurro", "Hay reglas de etiqueta de muestra, sin relevar."));
  $("aviso").hidden = gritos.length === 0;
  $("tira").classList.toggle("sin-avisos", gritos.length === 0);
  $("gritos").replaceChildren(...gritos);
  $("tira").hidden = false;
}

function mostrarViaje(features, elegido = null) {
  const dias = [...new Set(features.map((f) => f.properties.dia))];
  $("pestanas").replaceChildren(
    ...[null, ...dias].map((dia) => {
      const boton = crear("button", "", dia === null ? "Todo" : `Día ${dia}`);
      boton.type = "button";
      boton.dataset.dia = dia ?? "";
      boton.addEventListener("click", () => mostrarDia(features, dia));
      return boton;
    }),
  );
  $("pestanas").hidden = false;
  mostrarDia(features, elegido);
}

const itinerarioDe = (features) => features.findLast((f) => f.properties.itinerario_id != null)?.properties;

/** Texto del anuncio si el turno armó o cambió un itinerario; null si solo mostró uno ya anunciado. */
function novedad({ features }) {
  const actual = itinerarioDe(features);
  if (!actual) return null;
  const { itinerario_id: id, version } = actual;
  const ultimo = leer("anunciado");
  if (ultimo && (id < ultimo.id || (id === ultimo.id && version <= ultimo.version))) return null;
  guardar("anunciado", { id, version });
  return version === 1 ? "¡Itinerario listo!" : `¡Itinerario actualizado! Versión ${version}`;
}

async function actualizarMapa({ features }) {
  if (features.length === 0) return;
  $("pestanas").hidden = true;
  $("tira").hidden = true;
  guardar("mapa", { features, viaje: false });
  pintar(features);
  const ultima = itinerarioDe(features);
  if (ultima) {
    const viaje = await pedir(`/api/itinerario/${ultima.itinerario_id}/${ultima.version}`);
    mostrarViaje(viaje.features);
  }
}

/* ---------- Chat ---------- */

function ritmoElegido() {
  return document.querySelector('[data-ritmo][aria-pressed="true"]')?.dataset.ritmo;
}

for (const boton of document.querySelectorAll("[data-ritmo]")) {
  boton.addEventListener("click", () => {
    const elegido = boton.getAttribute("aria-pressed") === "true";
    document.querySelectorAll("[data-ritmo]").forEach((b) => b.setAttribute("aria-pressed", "false"));
    boton.setAttribute("aria-pressed", String(!elegido));
  });
}

$("planear").addEventListener("click", () => {
  verChat();
  campo.focus({ preventScroll: true });
});

$("formulario").addEventListener("submit", async (evento) => {
  evento.preventDefault();
  const mensaje = campo.value.trim();
  if (!mensaje || enviar.disabled) return;
  enviar.disabled = true;
  campo.value = "";
  decir(anotar("usuario", mensaje));
  const pensando = decir(globo("pensamiento", "Tabi está pensando"));
  try {
    const datos = await pedir("/api/chat", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ session_id: sesion, mensaje, ritmo: ritmoElegido() }),
    });
    pensando.remove();
    const anuncio = novedad(datos.geojson);
    const globos = [];
    if (anuncio) globos.push(anotar("anuncio", anuncio));
    globos.push(anotar("agente", datos.respuesta));
    if (anuncio) globos.push(anotar("susurro", "Los minutos a pie son estimados, en línea recta."));
    if (datos.creditos) globos.push(anotar("creditos", datos.creditos));
    decir(...globos);
    await actualizarMapa(datos.geojson);
  } catch (error) {
    pensando.remove();
    const aviso = globo("error", error.message);
    aviso.setAttribute("role", "alert");
    decir(aviso);
  } finally {
    enviar.disabled = false;
  }
});

/* ---------- Restaurar al recargar ---------- */

for (const { tipo, texto } of leer("historial") ?? []) mensajes.append(anotar(tipo, texto));
mensajes.scrollTop = mensajes.scrollHeight;

const guardado = leer("mapa");
if (guardado?.viaje) mostrarViaje(guardado.features, guardado.dia);
else if (guardado) pintar(guardado.features);
