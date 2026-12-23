import * as maplibregl from "https://unpkg.com/maplibre-gl@6.23.0/dist/maplibre-gl.mjs";
import { ELEMENTOS, avisosDe, crear, diasDe, globo, lineasDeClima } from "./globos.js";
import { crearMapa } from "./mapa.js";
import { globosDeRespuesta, itinerarioDe, novedad } from "./turno.js";

// Publicado no hay API: ahí solo funciona la demo grabada.
if (!["localhost", "127.0.0.1", "[::1]"].includes(location.hostname)) location.replace("/demo/");

const API = "http://127.0.0.1:3000";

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

const historial = [];

/** Crea un mensaje y lo suma al historial guardado. */
function anotar(tipo, texto) {
  historial.push({ tipo, texto });
  guardar("historial", historial);
  return ELEMENTOS[tipo](texto);
}

const { pintar } = crearMapa(maplibregl, "mapa", { sinMovimiento });

/* ---------- Viaje ---------- */

function mostrarDia(features, dia) {
  guardar("mapa", { features, viaje: true, dia });
  for (const boton of $("pestanas").children) {
    boton.setAttribute("aria-pressed", String(boton.dataset.dia === String(dia ?? "")));
  }
  const visibles = features.filter((f) => dia === null || f.properties.dia === dia);
  pintar(visibles);

  const dias = diasDe(visibles);
  $("clima").replaceChildren(...lineasDeClima(dias));
  const gritos = avisosDe(dias);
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
    const anuncio = novedad(datos.geojson, leer("anunciado"));
    if (anuncio) guardar("anunciado", { id: anuncio.id, version: anuncio.version });
    const globos = globosDeRespuesta(datos, anuncio?.texto).map(({ tipo, texto }) => anotar(tipo, texto));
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
