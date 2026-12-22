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

/** Contorno de puntas alrededor de un rectángulo de ancho × alto. */
function puntas(ancho, alto, largo, paso) {
  const puntos = [];
  const lado = (desde, hasta, normal) => {
    const distancia = Math.hypot(hasta[0] - desde[0], hasta[1] - desde[1]);
    const cantidad = Math.max(2, Math.round(distancia / paso));
    for (let i = 0; i < cantidad; i++) {
      const en = (t) => [desde[0] + (hasta[0] - desde[0]) * t, desde[1] + (hasta[1] - desde[1]) * t];
      const [x, y] = en(i / cantidad);
      puntos.push([x, y]);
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
  return `M${puntos.map((p) => p.map((n) => n.toFixed(1)).join(" ")).join("L")}Z`;
}

const alCambiarTamano = new ResizeObserver((cambios) => {
  for (const { target } of cambios) {
    const { largo, paso } = target.dataset;
    target
      .querySelector("path")
      .setAttribute("d", puntas(target.offsetWidth, target.offsetHeight, Number(largo), Number(paso)));
  }
});

function globoDentado(clase, contenido, largo, paso) {
  const globo = crear("div", `dentado ${clase}`);
  globo.dataset.largo = largo;
  globo.dataset.paso = paso;
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("aria-hidden", "true");
  svg.append(document.createElementNS("http://www.w3.org/2000/svg", "path"));
  const texto = crear("div", "texto");
  texto.append(contenido);
  globo.append(svg, texto);
  alCambiarTamano.observe(globo);
  return globo;
}

const grito = (texto) => globoDentado("grito", texto, 20, 30);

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

/** Agrega un elemento al chat y lo lleva a la vista. */
function decir(elemento) {
  mensajes.append(elemento);
  const arriba = elemento.getBoundingClientRect().top - mensajes.getBoundingClientRect().top;
  mensajes.scrollBy({ top: arriba - 40, behavior: suave });
  verChat();
  return elemento;
}

const ELEMENTOS = {
  usuario: (texto) => crear("div", "usuario", texto),
  agente: (texto) => globoDentado("agente", markdown(texto), 14, 22),
  creditos: (texto) => crear("div", "creditos", texto),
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

  // Clima, excursión y distancia son del día: alcanza con su primera parada.
  const dias = [...new Map(visibles.map((f) => [f.properties.dia, f.properties]).reverse()).values()].reverse();
  $("clima").replaceChildren(
    ...dias.map((d) => crear("p", "", `Día ${d.dia}${d.fecha ? ` (${d.fecha})` : ""}: ${textoClima(d.clima)}`)),
  );
  const excursiones = dias.filter((d) => d.excursion);
  $("aviso").hidden = excursiones.length === 0;
  $("tira").classList.toggle("sin-avisos", excursiones.length === 0);
  $("gritos").replaceChildren(
    ...excursiones.map((d) => {
      const km = d.km_desde_dia_anterior;
      const distancia = typeof km === "number" ? `${km.toLocaleString("es-AR")} km en línea recta` : "distancia sin dato";
      return grito(`¡El día ${d.dia} es una excursión! Desde el día anterior: ${distancia}.`);
    }),
  );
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

async function actualizarMapa({ features }) {
  if (features.length === 0) return;
  $("pestanas").hidden = true;
  $("tira").hidden = true;
  guardar("mapa", { features, viaje: false });
  pintar(features);
  const ultima = features.findLast((f) => f.properties.itinerario_id != null)?.properties;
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
  const pensando = decir(crear("p", "narrador pensando", "Tabi está pensando"));
  try {
    const datos = await pedir("/api/chat", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ session_id: sesion, mensaje, ritmo: ritmoElegido() }),
    });
    pensando.remove();
    decir(anotar("agente", datos.respuesta));
    if (datos.creditos) mensajes.append(anotar("creditos", datos.creditos));
    await actualizarMapa(datos.geojson);
  } catch (error) {
    pensando.remove();
    const globo = grito(error.message);
    globo.setAttribute("role", "alert");
    decir(globo);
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
