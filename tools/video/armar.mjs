/* Une las capturas con la narración: media/<pieza>.mp4 y media/<pieza>.srt.
   Desde la raíz del repo, después de narrar.mjs y grabar.py:

     node tools/video/armar.mjs

   Las capturas ya salen en H.264 (-preset veryfast) y acá no se recomprimen. El audio de cada escena
   se completa con silencio hasta lo que dura su captura: la voz nunca se corta. */

import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { CUADROS, ENTRADA, MEDIA, PAUSA, RESPIRO, piezas } from "./guion.mjs";

const registro = JSON.parse(readFileSync(`${MEDIA}/audio/registro.json`, "utf8"));

const reloj = (s) => new Date(Math.round(s * 1000)).toISOString().slice(11, 23).replace(".", ",");

/** Parte el texto en subtítulos de hasta `maximo` letras, cortando en la puntuación si se puede. */
function partir(letras, maximo) {
  const cortes = [];
  let desde = 0;
  while (desde < letras.length) {
    let hasta = letras.length;
    if (hasta - desde > maximo) {
      const tramo = letras.slice(desde, desde + maximo + 1).join("");
      const signo = Math.max(...[". ", ", ", ": ", "? "].map((s) => tramo.lastIndexOf(s) + 1));
      hasta = desde + (signo > maximo * 0.35 ? signo : tramo.lastIndexOf(" "));
    }
    cortes.push([desde, hasta]);
    desde = hasta;
    while (letras[desde] === " ") desde++;
  }
  return cortes;
}

for (const { pieza, vertical, escenas } of piezas()) {
  const entradas = [];
  const filtros = [];
  const subtitulos = [];
  let inicio = 0;
  for (const [i, { id }] of escenas.entries()) {
    const captura = `${MEDIA}/capturas/${pieza}/${id}.mp4`;
    const voz = registro[`${pieza}/${id}`].duracion;
    const entrada = i === 0 ? (ENTRADA[pieza] ?? 0) : 0;
    const esperados = Math.round((entrada + voz + PAUSA + (RESPIRO[`${pieza}/${id}`] ?? 0)) * CUADROS);
    const cuadros = Number(
      execFileSync("ffprobe", ["-v", "error", "-select_streams", "v", "-show_entries", "stream=nb_frames", "-of", "csv=p=0", captura]),
    );
    if (cuadros !== esperados) throw new Error(`${captura}: ${cuadros} cuadros y el audio pide ${esperados}. Hay que volver a grabarla.`);
    const dura = cuadros / CUADROS;
    entradas.push("-i", `${MEDIA}/audio/${pieza}/${id}.mp3`);
    filtros.push(`[${i}:a]aresample=48000,adelay=${entrada * 1000}:all=1,apad,atrim=0:${dura.toFixed(6)}[a${i}]`);

    const t = JSON.parse(readFileSync(`${MEDIA}/audio/${pieza}/${id}.json`, "utf8"));
    for (const [desde, hasta] of partir(t.characters, vertical ? 42 : 80)) {
      subtitulos.push({
        desde: inicio + entrada + t.character_start_times_seconds[desde],
        hasta: inicio + Math.min(dura, entrada + t.character_end_times_seconds[hasta - 1] + 0.15),
        texto: t.characters.slice(desde, hasta).join("").trim(),
      });
    }
    inicio += dura;
  }

  for (const [i, s] of subtitulos.entries()) s.hasta = Math.min(s.hasta, subtitulos[i + 1]?.desde ?? s.hasta);
  writeFileSync(
    `${MEDIA}/${pieza}.srt`,
    subtitulos.map((s, i) => `${i + 1}\n${reloj(s.desde)} --> ${reloj(s.hasta)}\n${s.texto}\n`).join("\n"),
  );

  const lista = `${MEDIA}/capturas/${pieza}/lista.txt`;
  writeFileSync(lista, escenas.map(({ id }) => `file '${id}.mp4'`).join("\n"));
  const n = escenas.length;
  execFileSync("ffmpeg", [
    "-v", "error", "-y", ...entradas, "-f", "concat", "-safe", "0", "-i", lista,
    "-filter_complex",
    `${filtros.join(";")};${escenas.map((_, i) => `[a${i}]`).join("")}concat=n=${n}:v=0:a=1,loudnorm=I=-16:TP=-1.5:LRA=11,aresample=48000[voz]`,
    "-map", `${n}:v`, "-map", "[voz]", "-c:v", "copy", "-c:a", "aac", "-b:a", "192k", "-t", inicio.toFixed(6),
    "-movflags", "+faststart", `${MEDIA}/${pieza}.mp4`,
  ], { stdio: "inherit" });
  console.log(`${MEDIA}/${pieza}.mp4: ${inicio.toFixed(1)} s, ${subtitulos.length} subtítulos`);
}
