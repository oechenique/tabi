/* Lee docs/video/guiones.md: [{ pieza, vertical, escenas: [{ id, texto }] }]. */

import { readFileSync } from "node:fs";

export const MEDIA = "media";
/** Aire después de cada párrafo, en segundos. Es parte de la escena. */
export const PAUSA = 0.45;
export const CUADROS = 30;
/** Silencio antes de la primera palabra de una pieza, en segundos. También está en grabar.py. */
export const ENTRADA = { "reel-dominio": 0.3, "reel-medallion": 0.3 };
/** Aire extra al final de una escena, para que se llegue a leer lo que muestra. También en grabar.py. */
export const RESPIRO = { "reel-medallion/05-pregunta": 1.6, "reel-medallion/06-cierre": 0.6 };

export function piezas() {
  const salida = [];
  for (const linea of readFileSync("docs/video/guiones.md", "utf8").split(/\r?\n/)) {
    const pieza = linea.match(/^## (\S+) \((16:9|9:16)\)/);
    const escena = linea.match(/^### (\S+)/);
    if (pieza) salida.push({ pieza: pieza[1], vertical: pieza[2] === "9:16", escenas: [] });
    else if (escena) salida.at(-1).escenas.push({ id: escena[1] });
    else if (linea.startsWith("> ")) salida.at(-1).escenas.at(-1).texto = linea.slice(2).trim();
  }
  return salida;
}
