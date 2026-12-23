/* Narración con ElevenLabs: un mp3 y los tiempos de cada letra por escena, en media/audio/<pieza>/.
   Desde la raíz del repo:

     node --env-file=.env tools/video/narrar.mjs

   Para rehacer un párrafo que salió mal, genera varias tomas sin pisar la que está y después usa una:

     node --env-file=.env tools/video/narrar.mjs reel-dominio/01-shibuya 2
     node --env-file=.env tools/video/narrar.mjs reel-dominio/01-shibuya usar 1

   Sin argumentos, solo genera lo que falta o cambió de texto: media/audio/registro.json guarda un hash, la duración
   y los caracteres de cada audio. La key y la voz salen de variables de entorno y no se guardan. */

import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { MEDIA, piezas } from "./guion.mjs";

const { ELEVENLABS_API_KEY: clave, ELEVENLABS_VOICE_ID: voz } = process.env;
if (!clave || !voz) throw new Error("Faltan ELEVENLABS_API_KEY y ELEVENLABS_VOICE_ID en el entorno.");
const MODELO = "eleven_multilingual_v2";
// Escenas o piezas con ajustes propios; las demás usan los de la voz. El valor por defecto de la API es 0,5.
const AJUSTES = { "reel-dominio/01-shibuya": { stability: 0.65 }, "reel-medallion": { stability: 0.65 } };
const [soloEscena, cuantas, elegida] = process.argv.slice(2);

const rutaRegistro = `${MEDIA}/audio/registro.json`;
const registro = existsSync(rutaRegistro) ? JSON.parse(readFileSync(rutaRegistro, "utf8")) : {};

for (const { pieza, escenas } of piezas()) {
  mkdirSync(`${MEDIA}/audio/${pieza}`, { recursive: true });
  for (const [i, { id, texto }] of escenas.entries()) {
    const base = `${MEDIA}/audio/${pieza}/${id}`;
    const escena = `${pieza}/${id}`;
    const ajustes = AJUSTES[escena] ?? AJUSTES[pieza];
    const hash = createHash("sha256").update(JSON.stringify([voz, MODELO, texto, ajustes].filter(Boolean))).digest("hex");
    if (soloEscena ? soloEscena !== escena : existsSync(`${base}.mp3`) && registro[escena]?.hash === hash) continue;
    if (cuantas === "usar") {
      for (const tipo of ["mp3", "json"]) copyFileSync(`${base}.toma${elegida}.${tipo}`, `${base}.${tipo}`);
      registro[escena] = JSON.parse(readFileSync(`${base}.toma${elegida}.registro.json`, "utf8"));
      writeFileSync(rutaRegistro, JSON.stringify(registro, null, 2));
      continue;
    }
    for (let toma = 1; toma <= (Number(cuantas) || 1); toma++) {
      const destino = soloEscena ? `${base}.toma${toma}` : base;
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
            voice_settings: ajustes,
          }),
        },
      );
      if (!respuesta.ok) throw new Error(`${pieza}/${id}: ElevenLabs respondió ${respuesta.status}: ${await respuesta.text()}`);
      const { audio_base64: audio, alignment: tiempos } = await respuesta.json();
      writeFileSync(`${destino}.mp3`, Buffer.from(audio, "base64"));
      writeFileSync(`${destino}.json`, JSON.stringify(tiempos));
      const duracion = Number(
        execFileSync("ffprobe", ["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", `${destino}.mp3`]),
      );
      const costo = Number(respuesta.headers.get("character-cost")) || null;
      const datos = { hash, duracion, caracteres: [...texto].length, costo };
      if (soloEscena) writeFileSync(`${destino}.registro.json`, JSON.stringify(datos));
      else {
        registro[escena] = datos;
        writeFileSync(rutaRegistro, JSON.stringify(registro, null, 2));
      }
      console.log(`${pieza}/${id}: ${duracion.toFixed(2)} s, ${[...texto].length} caracteres, costo ${costo ?? "sin dato"}`);
    }
  }
}
const total = (campo) => Object.values(registro).reduce((suma, r) => suma + (r[campo] ?? 0), 0);
console.log(`Total: ${total("duracion").toFixed(1)} s, ${total("caracteres")} caracteres enviados, costo ${total("costo")}`);
