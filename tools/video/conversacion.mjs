/* Graba una conversación real para los videos, con el formato de la demo, en media/demo-local/datos.json.
   No se publica. Con la API levantada, desde la raíz del repo:

     node tools/video/conversacion.mjs */

import { mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { randomUUID } from "node:crypto";
import { MEDIA } from "./guion.mjs";

const MENSAJE = "¿Qué datos tenés y qué significa cada uno?";
const REGISTRO = "data/landing/agente";

const [sesion, desde] = [randomUUID(), Date.now() - 2000];
const respuesta = await fetch("http://127.0.0.1:3000/api/chat", {
  method: "POST",
  headers: { "Content-Type": "application/json" },
  body: JSON.stringify({ session_id: sesion, mensaje: MENSAJE }),
});
const datos = await respuesta.json();
if (!respuesta.ok) throw new Error(`HTTP ${respuesta.status}: ${datos.error}`);

// Las tools, los tokens y la latencia salen del registro que escribe la API, no de acá.
const registro = readdirSync(REGISTRO)
  .map((archivo) => `${REGISTRO}/${archivo}`)
  .filter((ruta) => ruta.endsWith(".json") && statSync(ruta).mtimeMs >= desde)
  .map((ruta) => JSON.parse(readFileSync(ruta, "utf8")))
  .find((turno) => turno.session_id === sesion);
if (!registro?.tools.includes("describir_datos")) throw new Error(`Esta vez no llamó a describir_datos: ${registro?.tools}`);

mkdirSync(`${MEDIA}/demo-local`, { recursive: true });
const turno = {
  mensaje: MENSAJE,
  respuesta: datos.respuesta,
  creditos: datos.creditos,
  globos: ["usuario", "agente"],
  anuncio: null,
  geojson: datos.geojson,
  viaje: null,
  grabado: registro.timestamp,
  tools: registro.tools,
  tokens_entrada: registro.tokens_entrada,
  tokens_salida: registro.tokens_salida,
  latencia_ms: registro.latencia_ms,
};
writeFileSync(`${MEDIA}/demo-local/datos.json`, JSON.stringify({ id: "datos", titulo: "Los datos de Tabi", turnos: [turno] }) + "\n");
console.log(`tools: ${registro.tools.join(", ")}, ${registro.latencia_ms} ms`);
