/* Mapa que comparten el chat y la demo. MapLibre llega por parámetro, para que la demo lo baje
   recién cuando hace falta. */

import { crear } from "./globos.js";

export const MAPLIBRE = "https://unpkg.com/maplibre-gl@6.23.0/dist/maplibre-gl";
const TOKIO = { center: [139.745, 35.68], zoom: 11 };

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

/** Devuelve { mapa, pintar }. `pintar` reemplaza los pins y encuadra; con `cae` entran con impacto. */
export function crearMapa(maplibregl, contenedor, { sinMovimiento, ...opciones }) {
  const mapa = new maplibregl.Map({
    container: contenedor,
    style: "https://tiles.openfreemap.org/styles/bright",
    attributionControl: { compact: false },
    ...TOKIO,
    ...opciones,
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
  mapa.getCanvas().setAttribute("aria-label", "Mapa");
  // Va antes que los pins, así la trama cubre el mapa y no los tapa.
  mapa.getCanvasContainer().append(crear("div", "trama-mapa"));

  let pins = [];

  function pintar(features, { cae = false } = {}) {
    pins.forEach((pin) => pin.remove());
    pins = [];
    const limites = new maplibregl.LngLatBounds();
    features.forEach((feature, i) => {
      if (!feature.geometry) return;
      const { coordinates } = feature.geometry;
      const elemento = crearPin(feature.properties, feature.properties.parada ?? i + 1);
      if (cae) {
        elemento.classList.add("cae");
        elemento.style.setProperty("--orden", i);
      }
      pins.push(new maplibregl.Marker({ element: elemento, anchor: "bottom" }).setLngLat(coordinates).addTo(mapa));
      limites.extend(coordinates);
    });
    if (!limites.isEmpty()) {
      // En un mapa bajo, los márgenes completos no dejarían lugar para los pins.
      const alto = mapa.getContainer().clientHeight;
      mapa.fitBounds(limites, {
        padding: { top: Math.min(140, alto * 0.38), right: 60, bottom: Math.min(50, alto * 0.14), left: 50 },
        maxZoom: 15,
        animate: !sinMovimiento,
        linear: true,
        duration: 800,
      });
    }
  }

  return { mapa, pintar };
}
