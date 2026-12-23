/* Demo grabada: reproduce los JSON de esta carpeta, que salen de scripts/grabar-demo.mjs. No
   llama a la API ni al modelo. */

import { ELEMENTOS, avisosDe, crear, diasDe, globo, lineasDeClima } from "/globos.js";
import { MAPLIBRE, crearMapa } from "/mapa.js";
import { SUSURRO_MINUTOS } from "/turno.js";

const CAPITULOS = ["your-name", "shibuya", "nieve", "fuera-de-tema"];
/* Viñeta de los capítulos sin mapa: el sonido que usaría un manga y qué quiere decir. */
const MUDAS = {
  nieve: { sonido: "しんしん", nota: "しんしん, shin shin: así suena la nieve cuando cae en silencio." },
  "fuera-de-tema": { sonido: "シーン", clase: "silencio", nota: "シーン, shiin: el sonido del silencio incómodo." },
};
/* Para un turno sin mapa en un capítulo que sí lo tiene: Tabi pregunta antes de armar. */
const MUDA = { sonido: "ゴゴゴ", clase: "silencio", nota: "ゴゴゴ, gogogo: la tensión de una pregunta sin responder." };
const TOOLS = {
  buscar_obra: "Busca la obra por título o sinónimo.",
  armar_itinerario: "Arma los días, ordena las paradas y guarda la versión 1.",
  replanificar: "Guarda una versión nueva y calcula qué cambió.",
  clima_zona: "Devuelve el pronóstico o el promedio histórico de una zona.",
};
const PALABRAS_POR_SEGUNDO = 26;

const $ = (id) => document.getElementById(id);
const libro = $("libro");
const siguiente = $("siguiente");
const numero = (n) => (n == null ? "sin dato" : n.toLocaleString("es-AR"));
const segundos = (ms) =>
  ms == null ? "sin dato" : `${(ms / 1000).toLocaleString("es-AR", { minimumFractionDigits: 1, maximumFractionDigits: 1 })} s`;
const quieto = matchMedia("(prefers-reduced-motion: reduce)");
const webtoon = matchMedia("(max-width: 860px)");

let velocidad = 1;
let automatico = false;
/** Capítulo abierto: { id, indice, datos, paginas, pagina }. Nulo en portada, índice y omake. */
let capitulo = null;

/* ---------- Datos ---------- */

const grabaciones = new Map();
function grabacion(id) {
  if (!grabaciones.has(id)) {
    const pedido = fetch(`/demo/${id}.json`).then((r) => {
      if (!r.ok) throw new Error(`No se pudo abrir el capítulo (${r.status}).`);
      return r.json();
    });
    // Si falla, el próximo intento vuelve a pedirla.
    pedido.catch(() => grabaciones.delete(id));
    grabaciones.set(id, pedido);
  }
  return grabaciones.get(id);
}

/* ---------- Tiempo de cada página ---------- */

/** Esperas de una página, que se pueden adelantar todas juntas o cortar si se sale de ella. */
class Reloj {
  adelantado = false;
  cortado = false;
  #despertar = new Set();

  esperar(ms) {
    if (this.adelantado || this.cortado) return Promise.resolve();
    return new Promise((listo) => {
      const seguir = () => {
        clearTimeout(id);
        this.#despertar.delete(seguir);
        listo();
      };
      const id = setTimeout(seguir, ms / velocidad);
      this.#despertar.add(seguir);
    });
  }

  cuadro() {
    return this.adelantado || this.cortado ? Promise.resolve() : new Promise(requestAnimationFrame);
  }

  adelantar() {
    this.adelantado = true;
    [...this.#despertar].forEach((seguir) => seguir());
  }

  cortar() {
    this.cortado = true;
    this.adelantar();
  }
}

/* ---------- Texto de a poco ---------- */

/** Oculta las palabras de un globo ya armado, así no cambia de tamaño mientras aparecen. */
function ocultarPalabras(elemento) {
  const partes = [];
  const recorrer = document.createTreeWalker(elemento, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
  const nodos = [];
  while (recorrer.nextNode()) nodos.push(recorrer.currentNode);
  for (const nodo of nodos) {
    if (nodo.nodeType === Node.ELEMENT_NODE) {
      // La viñeta o el número de la lista aparecen con su primera palabra.
      if (nodo.matches("li, hr")) partes.push(nodo);
      continue;
    }
    if (!nodo.data.trim()) continue;
    const palabras = nodo.data.split(/(?<=\s)/).map((palabra) => crear("span", "", palabra));
    nodo.replaceWith(...palabras);
    partes.push(...palabras);
  }
  partes.forEach((parte) => parte.classList.add("oculta"));
  return partes;
}

async function escribir(elemento, reloj, alAvanzar) {
  const partes = ocultarPalabras(elemento);
  let [hechas, avance, antes] = [0, 0, performance.now()];
  while (hechas < partes.length) {
    await reloj.cuadro();
    const ahora = performance.now();
    avance += ((ahora - antes) / 1000) * PALABRAS_POR_SEGUNDO * velocidad;
    antes = ahora;
    const hasta = reloj.adelantado ? partes.length : Math.min(partes.length, Math.floor(avance));
    while (hechas < hasta) partes[hechas++].classList.remove("oculta");
    if (hechas && !reloj.adelantado) alAvanzar(partes[hechas - 1]);
  }
}

/* ---------- Mapa ---------- */

/* Hay un solo mapa vivo, que se muda a la página que se está leyendo. En las que quedan atrás
   deja una foto, para no tener un WebGL por turno. */
const contenedorMapa = crear("div");
contenedorMapa.id = "mapa-vivo";
let mapaListo = null;
let paginaDelMapa = null;

function cargarMapa() {
  mapaListo ??= (async () => {
    const hoja = crear("link");
    hoja.rel = "stylesheet";
    hoja.href = `${MAPLIBRE}.css`;
    const estilos = new Promise((listo, falla) => Object.assign(hoja, { onload: listo, onerror: falla }));
    document.head.prepend(hoja);
    const [maplibregl] = await Promise.all([import(`${MAPLIBRE}.mjs`), estilos]);
    contenedorMapa.replaceChildren();
    // En mobile, un dedo recorre la página y dos mueven el mapa.
    return crearMapa(maplibregl, contenedorMapa, { sinMovimiento: quieto.matches, cooperativeGestures: webtoon.matches });
  })();
  mapaListo.catch(() => (mapaListo = null));
  return mapaListo;
}

function sacarFoto(mapa) {
  return new Promise((listo) => {
    const guardar = () => {
      const foto = contenedorMapa.cloneNode(true);
      foto.removeAttribute("id");
      foto.classList.add("foto-mapa");
      foto.inert = true;
      const imagen = crear("img");
      imagen.alt = "";
      imagen.src = mapa.getCanvas().toDataURL("image/webp", 0.8);
      foto.querySelector("canvas").replaceWith(imagen);
      foto.querySelectorAll(".cae").forEach((pin) => pin.classList.remove("cae"));
      clearTimeout(limite);
      listo(foto);
    };
    // El dibujo de WebGL solo se puede leer dentro del cuadro en que se hizo.
    mapa.once("render", guardar);
    const limite = setTimeout(() => {
      mapa.off("render", guardar);
      listo(null);
    }, 400);
    mapa.triggerRepaint();
  });
}

/** Lleva el mapa vivo a una página y deja una foto en la anterior. */
async function mudarMapa(pagina) {
  const vivo = await cargarMapa();
  if (paginaDelMapa === pagina) return vivo;
  if (paginaDelMapa?.lugarMapa.isConnected) {
    const anterior = paginaDelMapa;
    const foto = await sacarFoto(vivo.mapa);
    if (foto) anterior.lugarMapa.replaceChildren(foto);
  }
  paginaDelMapa = pagina;
  pagina.lugarMapa.replaceChildren(contenedorMapa);
  vivo.mapa.resize();
  // Los pins de la página anterior ya quedaron en su foto.
  vivo.pintar([]);
  return vivo;
}

/** Espera a que haya calles dibujadas, sin frenar la lectura si la red es lenta. */
function mapaDibujado(mapa, reloj) {
  if (mapa.loaded()) return Promise.resolve();
  return Promise.race([new Promise((listo) => mapa.once("idle", listo)), reloj.esperar(3000)]);
}

function elegirDia(pagina, dia) {
  for (const boton of pagina.pestanas.children) {
    boton.setAttribute("aria-pressed", String(boton.dataset.dia === String(dia ?? "")));
  }
  return pagina.paradas.filter((f) => dia === null || f.properties.dia === dia);
}

/** Encuadra día por día, con los pins cayendo, y termina en el viaje completo. */
async function recorrerMapa(pagina, reloj) {
  const { mapa, pintar } = await mudarMapa(pagina);
  await mapaDibujado(mapa, reloj);
  if (reloj.cortado) return;
  const dias = diasDe(pagina.paradas);
  if (!quieto.matches) {
    for (const { dia, excursion } of dias) {
      if (reloj.adelantado) break;
      const paradas = elegirDia(pagina, dia);
      contenedorMapa.style.setProperty("--ritmo", velocidad);
      pintar(paradas, { cae: true });
      // Tensión si el día queda lejos; impacto si no.
      const golpe = crear("span", "golpe", excursion ? "ゴゴゴ" : "ドン");
      golpe.lang = "ja";
      golpe.setAttribute("aria-hidden", "true");
      golpe.addEventListener("animationend", () => golpe.remove());
      pagina.lugarMapa.after(golpe);
      await reloj.esperar(1600 + paradas.length * 110);
    }
  }
  if (reloj.cortado || pagina.diaElegido) return;
  pintar(elegirDia(pagina, null));
}

/* ---------- Páginas ---------- */

function vineta(clase, etiqueta) {
  const marco = crear(clase === "escena" ? "aside" : "section", `vineta ${clase}`);
  marco.setAttribute("aria-label", etiqueta);
  const dentro = crear("div", "dentro");
  marco.append(dentro);
  return { marco, dentro };
}

function lista(pares) {
  return pares.flatMap(([nombre, valor]) => [crear("dt", "", nombre), crear("dd", "", valor)]);
}

function detrasDeEscena(turno, id) {
  const { marco, dentro } = vineta("escena", "Detrás de escena");
  const tools = crear("ol", "tools");
  for (const tool of turno.tools) {
    const item = crear("li");
    item.append(crear("code", "", tool), TOOLS[tool] ?? "");
    tools.append(item);
  }
  const datos = crear("dl", "datos");
  datos.append(
    ...lista([
      ["Tokens de entrada", numero(turno.tokens_entrada)],
      ["Tokens de salida", numero(turno.tokens_salida)],
      ["Latencia", segundos(turno.latencia_ms)],
      ["Grabado", new Date(turno.grabado).toLocaleDateString("es-AR", { timeZone: "America/Argentina/Buenos_Aires" })],
    ]),
  );
  const nota = crear("p", "nota", "Tal cual quedó en el registro de turnos. ");
  const crudo = crear("a", "", "Ver el JSON");
  crudo.href = `/demo/${id}.json`;
  nota.append(crudo);
  dentro.append(
    crear("h3", "rotulo", "Detrás de escena"),
    crear("h3", "", turno.tools.length ? "Tools que llamó, en orden" : "Tools que llamó"),
    turno.tools.length ? tools : crear("p", "", "Ninguna: respondió sin consultar datos."),
    crear("h3", "", "Lo que costó este turno"),
    datos,
    nota,
  );
  return marco;
}

function armarPagina({ id, titulo, turnos }, indice, numeroDePagina) {
  const turno = turnos[numeroDePagina];
  const hoja = crear("article", "hoja turno");
  hoja.setAttribute("aria-label", `${titulo}, página ${numeroDePagina + 1} de ${turnos.length}`);
  const charla = vineta("charla", "Conversación");
  const mensajes = crear("div", "mensajes");
  mensajes.setAttribute("role", "log");
  mensajes.tabIndex = 0;
  mensajes.setAttribute("aria-label", "Mensajes");
  charla.dentro.append(
    crear("h2", "folio", `Capítulo 1.${indice + 1} · ${titulo} · ${numeroDePagina + 1}/${turnos.length}`),
    mensajes,
  );
  const pagina = { hoja, turno, mensajes, paradas: turno.viaje?.features ?? [], reloj: null, completa: false };
  const mapa = vineta("mapa", "Mapa del viaje");
  hoja.append(charla.marco, mapa.marco);

  if (pagina.paradas.length) {
    pagina.lugarMapa = crear("div", "lugar-mapa");
    pagina.pestanas = crear("div", "pestanas");
    pagina.pestanas.setAttribute("role", "group");
    pagina.pestanas.setAttribute("aria-label", "Días del viaje");
    const dias = diasDe(pagina.paradas);
    for (const dia of [null, ...dias.map((d) => d.dia)]) {
      const boton = crear("button", "", dia === null ? "Todo" : `Día ${dia}`);
      boton.type = "button";
      boton.dataset.dia = dia ?? "";
      boton.addEventListener("click", async () => {
        pagina.diaElegido = true;
        const { pintar } = await mudarMapa(pagina);
        pintar(elegirDia(pagina, dia));
      });
      pagina.pestanas.append(boton);
    }
    elegirDia(pagina, null);
    mapa.dentro.append(pagina.lugarMapa, pagina.pestanas);

    const tira = crear("div", "tira");
    const clima = vineta("clima", "Clima");
    const narrador = crear("div", "narrador");
    narrador.append(...lineasDeClima(dias));
    clima.dentro.append(narrador);
    tira.append(clima.marco);
    const avisos = avisosDe(dias);
    if (avisos.length) {
      const aviso = vineta("aviso", "Avisos");
      aviso.dentro.append(...avisos);
      tira.append(aviso.marco);
    }
    tira.classList.toggle("sin-avisos", avisos.length === 0);
    // Se pueden recorrer con el teclado si el contenido no entra.
    tira.querySelectorAll(".dentro").forEach((d) => (d.tabIndex = 0));
    pagina.tira = tira;
    hoja.append(tira);
  } else {
    const { sonido, clase, nota } = MUDAS[id] ?? MUDA;
    hoja.classList.add("sin-viaje");
    mapa.marco.setAttribute("aria-label", "Viñeta");
    mapa.dentro.classList.add("muda", clase ?? id);
    const efecto = crear("span", "sonido", sonido);
    efecto.lang = "ja";
    efecto.setAttribute("aria-hidden", "true");
    mapa.dentro.append(efecto, crear("p", "narrador", nota));
  }
  hoja.append(detrasDeEscena(turno, id));
  return pagina;
}

/** Espera a que un elemento se vea: en mobile, el mapa arranca cuando la lectura llega hasta él. */
function alVerse(elemento, reloj) {
  return new Promise((listo) => {
    const mira = new IntersectionObserver(
      (entradas) => {
        if (!entradas.some((e) => e.isIntersecting) && !reloj.cortado) return;
        mira.disconnect();
        listo();
      },
      { threshold: 0.35 },
    );
    mira.observe(elemento);
  });
}

const desplazar = (elemento, bloque = "start") =>
  elemento.scrollIntoView({ behavior: quieto.matches ? "auto" : "smooth", block: bloque });

/** Reproduce una página desde cero. Termina cuando está todo a la vista. */
async function reproducir(pagina) {
  const { mensajes, turno } = pagina;
  const reloj = (pagina.reloj = new Reloj());
  pagina.completa = false;
  pagina.diaElegido = false;
  mensajes.replaceChildren();
  if (quieto.matches) reloj.adelantar();

  // Sigue la lectura, salvo que la persona haya movido la conversación.
  let seguir = true;
  const soltar = () => (seguir = false);
  mensajes.addEventListener("wheel", soltar, { passive: true, once: true });
  mensajes.addEventListener("touchmove", soltar, { passive: true, once: true });
  const acompanar = (parte) => {
    if (!seguir) return;
    if (webtoon.matches) {
      const falta = parte.getBoundingClientRect().bottom - innerHeight * 0.62;
      if (automatico && falta > 0) scrollBy(0, falta);
    } else {
      const [caja, vista] = [parte.getBoundingClientRect(), mensajes.getBoundingClientRect()];
      // Un globo más alto que la viñeta se muestra desde arriba.
      const falta = Math.min(caja.bottom - vista.bottom + 50, caja.top - vista.top - 14);
      if (falta > 0) mensajes.scrollTop += falta;
    }
  };
  const sumar = (elemento) => {
    if (!reloj.adelantado) elemento.classList.add("aparece");
    mensajes.append(elemento);
    if (!reloj.adelantado) acompanar(elemento);
    return elemento;
  };

  let mapa = Promise.resolve();
  if (pagina.lugarMapa) {
    mapa = alVerse(pagina.lugarMapa, reloj)
      .then(() => !reloj.cortado && recorrerMapa(pagina, reloj))
      .catch(() => {
        if (!reloj.cortado) pagina.lugarMapa.replaceChildren(globo("error", "No se pudo cargar el mapa. La lectura sigue igual."));
      });
  }

  sumar(ELEMENTOS.usuario(turno.mensaje));
  await reloj.esperar(700);
  if (!reloj.adelantado) {
    const pensando = sumar(globo("pensamiento", "Tabi está pensando"));
    await reloj.esperar(1500);
    pensando.remove();
  }
  const textos = { anuncio: turno.anuncio, agente: turno.respuesta, susurro: SUSURRO_MINUTOS, creditos: turno.creditos };
  for (const tipo of turno.globos.slice(1)) {
    if (reloj.cortado) return;
    const elemento = sumar(ELEMENTOS[tipo](textos[tipo]));
    if (tipo === "agente") await escribir(elemento.querySelector(".texto"), reloj, acompanar);
    else await reloj.esperar(tipo === "anuncio" ? 900 : 450);
  }
  if (reloj.cortado) return;
  if (automatico && webtoon.matches && pagina.lugarMapa) desplazar(pagina.lugarMapa.closest(".vineta"), "center");
  // Con el texto completo ya se puede avanzar; el modo automático además espera al mapa.
  pagina.completa = true;
  actualizarControles();
  if (!automatico && webtoon.matches) return;
  await mapa;
}

/* ---------- Navegación ---------- */

/** Cambia la hoja visible. `sentido` es 1 si avanza y -1 si vuelve. */
function pasarHoja(nueva, sentido) {
  const vieja = libro.querySelector(".hoja.actual");
  if (vieja === nueva) return;
  libro.querySelectorAll(".pasando").forEach((h) => h.classList.remove("pasando", "vuelve"));
  vieja?.classList.remove("actual");
  nueva.classList.add("actual");
  if (!vieja || quieto.matches || webtoon.matches) return;
  // Al avanzar se dobla la que se va; al volver, regresa la anterior.
  const movil = sentido > 0 ? vieja : nueva;
  movil.classList.add("pasando");
  movil.classList.toggle("vuelve", sentido < 0);
  const terminar = (evento) => {
    if (evento.target !== movil || evento.pseudoElement) return;
    movil.classList.remove("pasando", "vuelve");
    movil.removeEventListener("animationend", terminar);
  };
  movil.addEventListener("animationend", terminar);
}

const esperaDeLectura = ({ turno }) => Math.min(9000, 2500 + turno.respuesta.split(/\s+/).length * 45);

async function abrirPagina(n, sentido = 1) {
  const libroAbierto = capitulo;
  libroAbierto.paginas[libroAbierto.pagina]?.reloj?.cortar();
  libroAbierto.pagina = n;
  const pagina = libroAbierto.paginas[n];
  libroAbierto.paginas.forEach((p, i) => p?.hoja.classList.toggle("leida", i < n));
  // En mobile las páginas siguientes desaparecen: la historia termina donde se está leyendo.
  pasarHoja(pagina.hoja, sentido);
  if (webtoon.matches) desplazar(pagina.hoja);
  if (pagina.completa) {
    // Ya leída: queda como estaba, con el mapa otra vez vivo.
    pagina.reloj = new Reloj();
    pagina.reloj.adelantar();
    actualizarControles();
    if (pagina.lugarMapa) recorrerMapa(pagina, pagina.reloj).catch(() => {});
  } else {
    const lectura = reproducir(pagina);
    actualizarControles();
    await lectura;
  }
  if (automatico) seguirSolo(pagina);
}

/** En modo automático, deja tiempo para leer y avanza. */
async function seguirSolo(pagina) {
  const { reloj } = pagina;
  const espera = new Reloj();
  pagina.espera?.cortar();
  pagina.espera = espera;
  if (webtoon.matches && pagina.tira) {
    await espera.esperar(1500);
    if (automatico && !reloj.cortado && !espera.cortado) desplazar(pagina.tira, "center");
  }
  await espera.esperar(esperaDeLectura(pagina));
  if (automatico && !espera.cortado && capitulo?.paginas[capitulo.pagina] === pagina && !reloj.cortado) avanzar();
}

function destinoSiguiente() {
  if (capitulo.pagina < capitulo.paginas.length - 1) return null;
  return CAPITULOS[capitulo.indice + 1] ?? "omake";
}

function avanzar() {
  if (!capitulo) return;
  const pagina = capitulo.paginas[capitulo.pagina];
  pagina.espera?.cortar();
  if (!pagina.completa) {
    pagina.reloj?.adelantar();
    return;
  }
  const destino = destinoSiguiente();
  if (destino) location.hash = destino;
  else abrirPagina(capitulo.pagina + 1);
}

function volver() {
  if (!capitulo) return;
  capitulo.paginas[capitulo.pagina].espera?.cortar();
  if (capitulo.pagina > 0) abrirPagina(capitulo.pagina - 1, -1);
  else location.hash = CAPITULOS[capitulo.indice - 1] ?? "indice";
}

function actualizarControles() {
  if (!capitulo) return;
  const pagina = capitulo.paginas[capitulo.pagina];
  const destino = destinoSiguiente();
  let texto = "Siguiente viñeta";
  if (!pagina.completa) texto = "Mostrar todo";
  else if (destino) texto = destino === "omake" ? "Ir al omake" : "Siguiente capítulo";
  siguiente.firstElementChild.textContent = texto;
}

function cerrarCapitulo() {
  if (!capitulo) return;
  for (const pagina of capitulo.paginas) {
    pagina.reloj?.cortar();
    pagina.espera?.cortar();
  }
  capitulo = null;
}

const orden = (hash) => ["", "indice", ...CAPITULOS, "omake"].indexOf(hash);
let actual = "";
let pedido = 0;

async function ir(hash) {
  if (orden(hash) < 0) hash = "";
  const sentido = orden(hash) >= orden(actual) ? 1 : -1;
  const este = ++pedido;
  actual = hash;
  const indice = CAPITULOS.indexOf(hash);
  if (indice < 0) {
    cerrarCapitulo();
    if (hash === "omake") ponerAutomatico(false);
    $("lectura").hidden = true;
    pasarHoja($(`hoja-${hash || "portada"}`), sentido);
    limpiarPaginas();
    scrollTo(0, 0);
    if (hash) $(`titulo-${hash}`).focus({ preventScroll: true });
    if (hash === "indice") {
      // Adelanta lo que va a pedir cualquier capítulo.
      CAPITULOS.forEach((id) => grabacion(id).catch(() => {}));
      import(`${MAPLIBRE}.mjs`).catch(() => {});
    }
    if (hash === "omake") mostrarTotales();
    return;
  }
  let datos;
  try {
    datos = await grabacion(hash);
  } catch (error) {
    if (este !== pedido) return;
    const aviso = globo("error", error.message);
    aviso.setAttribute("role", "alert");
    $("hoja-indice").append(aviso);
    location.hash = "indice";
    return;
  }
  if (este !== pedido) return;
  cerrarCapitulo();
  const paginas = datos.turnos.map((_, n) => armarPagina(datos, indice, n));
  capitulo = { id: hash, indice, datos, paginas, pagina: 0 };
  libro.append(...paginas.map((p) => p.hoja));
  if (datos.turnos.some((t) => t.viaje)) cargarMapa().catch(() => {});
  const venia = document.activeElement;
  $("lectura").hidden = false;
  scrollTo(0, 0);
  const lectura = abrirPagina(0, sentido);
  limpiarPaginas();
  if (!$("lectura").contains(venia)) siguiente.focus({ preventScroll: true });
  await lectura;
}

/** Saca las páginas de otros capítulos, cuando termina de pasar la hoja. */
function limpiarPaginas() {
  setTimeout(() => {
    const vigentes = new Set(capitulo?.paginas.map((p) => p.hoja));
    libro.querySelectorAll(".turno").forEach((hoja) => vigentes.has(hoja) || hoja.remove());
  }, webtoon.matches || quieto.matches ? 0 : 700);
}

/* ---------- Controles ---------- */

function ponerAutomatico(valor) {
  automatico = valor;
  $("automatico").setAttribute("aria-pressed", String(valor));
  const pagina = capitulo?.paginas[capitulo.pagina];
  if (!pagina) return;
  if (!valor) pagina.espera?.cortar();
  else if (pagina.completa) seguirSolo(pagina);
}

siguiente.addEventListener("click", avanzar);
$("anterior").addEventListener("click", volver);
$("automatico").addEventListener("click", () => ponerAutomatico(!automatico));
$("velocidad").addEventListener("input", ({ target }) => {
  velocidad = Number(target.value);
  const texto = `${velocidad.toLocaleString("es-AR")}×`;
  $("velocidad-valor").textContent = texto;
  target.setAttribute("aria-valuetext", texto);
});
$("escena").addEventListener("click", ({ currentTarget }) => {
  const abierta = document.body.classList.toggle("con-escena");
  currentTarget.setAttribute("aria-expanded", String(abierta));
  if (abierta && webtoon.matches) desplazar(capitulo.paginas[capitulo.pagina].hoja.querySelector(".escena"), "center");
});

document.addEventListener("keydown", (evento) => {
  if (evento.altKey || evento.ctrlKey || evento.metaKey || evento.shiftKey) return;
  // Las flechas ya tienen un uso en la velocidad y en el mapa.
  if (evento.target.closest("input, .maplibregl-map")) return;
  if (evento.key === "ArrowRight") capitulo ? avanzar() : actual === "" && (location.hash = "indice");
  else if (evento.key === "ArrowLeft") volver();
});

/* ---------- Omake ---------- */

async function mostrarTotales() {
  try {
    const turnos = (await Promise.all(CAPITULOS.map(grabacion))).flatMap((g) => g.turnos);
    const suma = (campo) => turnos.reduce((total, t) => total + t[campo], 0);
    $("totales").replaceChildren(
      ...lista([
        ["Turnos grabados", numero(turnos.length)],
        ["Llamadas a tools", numero(turnos.reduce((total, t) => total + t.tools.length, 0))],
        ["Tokens de entrada", numero(suma("tokens_entrada"))],
        ["Tokens de salida", numero(suma("tokens_salida"))],
        ["Latencia promedio", segundos(suma("latencia_ms") / turnos.length)],
      ]),
    );
  } catch {
    $("totales").replaceChildren(...lista([["Grabaciones", "sin dato"]]));
  }
}

/* ---------- Arranque ---------- */

$("porque").append(globo("susurro", "Esto es una demo grabada: acá no hay un modelo que conteste. Para escribirle, corré Tabi en tu máquina."));
addEventListener("hashchange", () => ir(location.hash.slice(1)));
if (location.hash) ir(location.hash.slice(1));
