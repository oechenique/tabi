/* Narración con ElevenLabs: un mp3 y los tiempos de cada letra por escena, en media/audio/<pieza>/.
   Desde la raíz del repo:

     node --env-file=.env tools/video/narrar.mjs

   Solo genera lo que falta o cambió de texto: media/audio/registro.json guarda un hash, la duración
   y los caracteres de cada audio. La key y la voz salen de variables de entorno y no se guardan. */

import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { MEDIA, piezas } from "./guion.mjs";

const { ELEVENLABS_API_KEY: clave, ELEVENLABS_VOICE_ID: voz } = process.env;
if (!clave || !voz) throw new Error("Faltan ELEVENLABS_API_KEY y ELEVENLABS_VOICE_ID en el entorno.");
const MODELO = "eleven_multilingual_v2";

const rutaRegistro = `${MEDIA}/audio/registro.json`;
const registro = existsSync(rutaRegistro) ? JSON.parse(readFileSync(rutaRegistro, "utf8")) : {};

for (const { pieza, escenas } of piezas()) {
  mkdirSync(`${MEDIA}/audio/${pieza}`, { recursive: true });
  for (const [i, { id, texto }] of escenas.entries()) {
    const base = `${MEDIA}/audio/${pieza}/${id}`;
    const hash = createHash("sha256").update(JSON.stringify([voz, MODELO, texto])).digest("hex");
    if (existsSync(`${base}.mp3`) && registro[`${pieza}/${id}`]?.hash === hash) continue;
    const respuesta = await fetch(
      `https://api.elevenlabs.io/v1/text-to-speech/${voz}/with-timestamps?output_format=mp3_44100_128`,
      {
        method: "POST",
        headers: { "xi-api-key": clave, "content-type": "application/json" },
        // El texto vecino es para la entonación: no se lee.
        body: JSON.stringify({
          text: texto,
          model_id: MODELO,
          previous_text: escenas[i - 1]?.texto,
          next_text: escenas[i + 1]?.texto,
        }),
      },
    );
    if (!respuesta.ok) throw new Error(`${pieza}/${id}: ElevenLabs respondió ${respuesta.status}: ${await respuesta.text()}`);
    const { audio_base64: audio, alignment: tiempos } = await respuesta.json();
    writeFileSync(`${base}.mp3`, Buffer.from(audio, "base64"));
    writeFileSync(`${base}.json`, JSON.stringify(tiempos));
    const duracion = Number(
      execFileSync("ffprobe", ["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", `${base}.mp3`]),
    );
    const costo = Number(respuesta.headers.get("character-cost")) || null;
    registro[`${pieza}/${id}`] = { hash, duracion, caracteres: [...texto].length, costo };
    writeFileSync(rutaRegistro, JSON.stringify(registro, null, 2));
    console.log(`${pieza}/${id}: ${duracion.toFixed(2)} s, ${[...texto].length} caracteres, costo ${costo ?? "sin dato"}`);
  }
}
const total = (campo) => Object.values(registro).reduce((suma, r) => suma + (r[campo] ?? 0), 0);
console.log(`Total: ${total("duracion").toFixed(1)} s, ${total("caracteres")} caracteres enviados, costo ${total("costo")}`);
