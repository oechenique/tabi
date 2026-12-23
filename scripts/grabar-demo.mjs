/* Graba los escenarios de la demo contra la API real. No toca lo que devuelve: si una toma no
   sirve, se vuelve a grabar entera. Con la API levantada, desde la raíz del repo:

     node scripts/grabar-demo.mjs              graba todos
     node scripts/grabar-demo.mjs shibuya      graba solo ese

   Los tokens, la latencia y las tools salen del registro de turnos (data/landing/agente/), que la
   API escribe antes de responder. */

import { readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { randomUUID } from "node:crypto";
import { globosDeRespuesta, itinerarioDe, novedad } from "../web/turno.js";

const API = "http://127.0.0.1:3000";
const REGISTRO = "data/landing/agente";
const SALIDA = "web/demo";

const ESCENARIOS = [
  {
    id: "your-name",
    titulo: "Your Name",
    mensajes: ["Armame un viaje de Your Name de 2 días, ritmo normal", "Cancelá el día 2", "Sumá Yuru Camp"],
  },
  {
    id: "shibuya",
    titulo: "Incidente de Shibuya",
    mensajes: [
      "Quiero recorrer los lugares del Incidente de Shibuya, de Jujutsu Kaisen 2. Tengo 2 días",
      "Dale con la temporada 2 completa, a ritmo normal",
    ],
  },
  { id: "nieve", titulo: "¿Nieva en Tokio en Navidad?", mensajes: ["¿Nieva en Tokio en Navidad?"] },
  { id: "fuera-de-tema", titulo: "Fuera de tema", mensajes: ["¿Qué playas me recomendás en Brasil?"] },
];

async function pedir(ruta, opciones) {
  const respuesta = await fetch(API + ruta, opciones);
  const datos = await respuesta.json();
  if (!respuesta.ok) throw new Error(`${ruta}: HTTP ${respuesta.status}: ${datos.error}`);
  return datos;
}

/** Turnos registrados de una sesión, en orden. */
function registrados(sesion, desde) {
  return readdirSync(REGISTRO)
    .map((archivo) => `${REGISTRO}/${archivo}`)
    .filter((ruta) => ruta.endsWith(".json") && statSync(ruta).mtimeMs >= desde)
    .map((ruta) => JSON.parse(readFileSync(ruta, "utf8")))
    .filter((turno) => turno.session_id === sesion)
    .sort((a, b) => a.timestamp.localeCompare(b.timestamp));
}

async function grabar({ id, titulo, mensajes }) {
  const [sesion, desde] = [randomUUID(), Date.now() - 2000];
  const turnos = [];
  let anunciado = null;
  for (const mensaje of mensajes) {
    const datos = await pedir("/api/chat", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ session_id: sesion, mensaje }),
    });
    const registro = registrados(sesion, desde).at(-1);
    if (!registro || registro.error) throw new Error(`${id}: el turno no quedó registrado o falló`);
    const ultima = itinerarioDe(datos.geojson.features);
    const viaje = ultima ? await pedir(`/api/itinerario/${ultima.itinerario_id}/${ultima.version}`) : null;
    const anuncio = novedad(datos.geojson, anunciado);
    if (anuncio) anunciado = anuncio;
    turnos.push({
      mensaje,
      respuesta: datos.respuesta,
      creditos: datos.creditos,
      globos: [{ tipo: "usuario", texto: mensaje }, ...globosDeRespuesta(datos, anuncio?.texto)].map((g) => g.tipo),
      anuncio: anuncio?.texto ?? null,
      geojson: datos.geojson,
      viaje,
      grabado: registro.timestamp,
      tools: registro.tools,
      tokens_entrada: registro.tokens_entrada,
      tokens_salida: registro.tokens_salida,
      latencia_ms: registro.latencia_ms,
    });
    console.log(`${id}: ${registro.latencia_ms} ms, tools: ${registro.tools.join(", ") || "ninguna"}`);
  }
  writeFileSync(`${SALIDA}/${id}.json`, JSON.stringify({ id, titulo, turnos }) + "\n");
}

const pedidos = process.argv.slice(2);
const elegidos = ESCENARIOS.filter((e) => pedidos.length === 0 || pedidos.includes(e.id));
if (elegidos.length === 0) throw new Error(`Escenarios: ${ESCENARIOS.map((e) => e.id).join(", ")}`);
// Cada escenario es una sesión aparte: se pueden grabar a la vez, pero la latencia sería otra.
for (const escenario of elegidos) await grabar(escenario);
