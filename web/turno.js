/* Qué globos lleva un turno. Sin DOM, para que lo usen el chat, la demo y scripts/grabar-demo.mjs.
   El significado de cada tipo está en docs/design/globos.md. */

export const SUSURRO_MINUTOS = "Los minutos a pie son estimados, en línea recta.";

/** Propiedades de la última feature que pertenece a un itinerario. */
export const itinerarioDe = (features) => features.findLast((f) => f.properties.itinerario_id != null)?.properties;

/**
 * Anuncio de un turno que armó o cambió un itinerario; null si solo mostró uno ya anunciado.
 * `ultimo` es el { id, version } del último anuncio, si hubo.
 */
export function novedad({ features }, ultimo) {
  const actual = itinerarioDe(features);
  if (!actual) return null;
  const { itinerario_id: id, version } = actual;
  if (ultimo && (id < ultimo.id || (id === ultimo.id && version <= ultimo.version))) return null;
  return { id, version, texto: version === 1 ? "¡Itinerario listo!" : `¡Itinerario actualizado! Versión ${version}` };
}

/** Globos de la respuesta, en orden: [{ tipo, texto }]. */
export function globosDeRespuesta({ respuesta, creditos }, anuncio) {
  const globos = [{ tipo: "agente", texto: respuesta }];
  if (anuncio) {
    globos.unshift({ tipo: "anuncio", texto: anuncio });
    globos.push({ tipo: "susurro", texto: SUSURRO_MINUTOS });
  }
  if (creditos) globos.push({ tipo: "creditos", texto: creditos });
  return globos;
}
