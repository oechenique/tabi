"""Graba las escenas de la demo publicada, sin sonido, en media/capturas/<pieza>/<escena>.mp4.

Cada escena dura lo que dura su audio más una pausa. El reloj de la página se adelanta de a un
cuadro (Date, timers, requestAnimationFrame y animaciones CSS), así el movimiento sale parejo sin
importar cuánto tarde cada captura. La cámara es un recorte de una captura más grande.

Desde la raíz del repo, después de narrar.mjs (necesita playwright, pillow y Chrome):

    python tools/video/grabar.py                 # todas las tomas, de a varias a la vez
    python tools/video/grabar.py your-name       # solo esa toma
"""

import ctypes
import io
import json
import re
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image, ImageGrab
from playwright.sync_api import sync_playwright

DEMO = "https://tabi-agent.vercel.app/demo/"
MEDIA = Path("media")
CUADROS = 30
PAUSA = 0.45  # la misma que en guion.mjs
ENTRADA = {"reel-dominio": 0.3}  # el mismo que en guion.mjs
A_LA_VEZ = 4

RELOJ = """
(() => {
  const inicio = new WeakMap(), listas = new WeakSet();
  // Pone cada animación CSS en el tiempo del cuadro; al terminar dispara animationend.
  window.__animar = (ahora) => {
    for (const a of document.getAnimations()) {
      if (listas.has(a)) continue;
      if (!inicio.has(a)) { inicio.set(a, ahora); a.pause(); }
      const t = ahora - inicio.get(a), fin = a.effect.getComputedTiming().endTime;
      if (Number.isFinite(fin) && t >= fin) { listas.add(a); a.finish(); } else a.currentTime = t;
    }
  };
  // Los desplazamientos suaves del navegador no siguen este reloj: se rehacen con él.
  window.__desplazar = (destino, ms = 900, caja = null) => {
    const leer = () => (caja ? caja.scrollTop : scrollY);
    const poner = (y) => (caja ? (caja.scrollTop = y) : scrollTo({ top: y, behavior: "instant" }));
    const desde = leer(), t0 = performance.now();
    const paso = () => {
      const p = Math.min(1, (performance.now() - t0) / ms), s = p * p * (3 - 2 * p);
      poner(desde + (destino - desde) * s);
      if (p < 1) requestAnimationFrame(paso);
    };
    requestAnimationFrame(paso);
  };
  const original = Element.prototype.scrollIntoView;
  Element.prototype.scrollIntoView = function (opciones) {
    if (opciones?.behavior !== "smooth") return original.call(this, opciones);
    const desde = scrollY;
    original.call(this, { ...opciones, behavior: "instant" });
    const destino = scrollY;
    scrollTo({ top: desde, behavior: "instant" });
    window.__desplazar(destino);
  };
})();
"""


class Escena:
    """Duración y momentos de una escena, según su audio."""

    def __init__(self, pieza, nombre):
        self.pieza, self.nombre = pieza, nombre
        registro = json.loads((MEDIA / "audio/registro.json").read_text(encoding="utf-8"))
        self.entrada = ENTRADA.get(pieza, 0) if nombre.startswith("01-") else 0
        self.cuadros = round((self.entrada + registro[f"{pieza}/{nombre}"]["duracion"] + PAUSA) * CUADROS)
        self.tiempos = json.loads((MEDIA / f"audio/{pieza}/{nombre}.json").read_text(encoding="utf-8"))

    @property
    def dura(self):
        return self.cuadros / CUADROS

    def al_decir(self, frase):
        """Segundo en que la voz empieza a decir esa frase."""
        lugar = "".join(self.tiempos["characters"]).index(frase)
        return self.entrada + self.tiempos["character_start_times_seconds"][lugar]


class Salida:
    def __init__(self, escena, medida):
        self.ruta = MEDIA / f"capturas/{escena.pieza}/{escena.nombre}.mp4"
        self.ruta.parent.mkdir(parents=True, exist_ok=True)
        self.medida = medida
        self.ffmpeg = subprocess.Popen(
            ["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{medida[0]}x{medida[1]}",
             "-r", str(CUADROS), "-i", "-", "-vf", "scale=out_color_matrix=bt709:out_range=tv",
             "-c:v", "libx264", "-preset", "veryfast", "-crf", "17", "-pix_fmt", "yuv420p", "-g", str(CUADROS * 2),
             "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", str(self.ruta)],
            stdin=subprocess.PIPE,
        )

    def cuadro(self, imagen, camara):
        """`camara` es (x, y, aumento): el punto que queda al centro, de 0 a 1, y cuánto se acerca."""
        x, y, aumento = camara
        ancho = min(imagen.width, imagen.height * self.medida[0] / self.medida[1])
        ancho, alto = ancho / aumento, ancho / aumento * self.medida[1] / self.medida[0]
        izquierda = min(max(x * imagen.width - ancho / 2, 0), imagen.width - ancho)
        arriba = min(max(y * imagen.height - alto / 2, 0), imagen.height - alto)
        recorte = imagen.resize(self.medida, Image.BICUBIC, box=(izquierda, arriba, izquierda + ancho, arriba + alto))
        self.ffmpeg.stdin.write(recorte.tobytes())

    def cerrar(self):
        self.ffmpeg.stdin.close()
        if self.ffmpeg.wait():
            raise RuntimeError(f"ffmpeg falló en {self.ruta}")
        print("listo", self.ruta.as_posix(), flush=True)


def camara_en(claves, t):
    """Interpola entre claves (segundo, x, y, aumento), con arranque y frenado suaves."""
    antes = claves[0]
    for clave in claves:
        if clave[0] > t:
            p = (t - antes[0]) / (clave[0] - antes[0])
            s = p * p * (3 - 2 * p)
            return tuple(a + (b - a) * s for a, b in zip(antes[1:], clave[1:]))
        antes = clave
    return antes[1:]


PLANO = [(0, 0.5, 0.5, 1)]


class Pagina:
    """Una pestaña de la demo con el reloj en nuestras manos."""

    def __init__(self, navegador, vertical=False):
        self.vertical = vertical
        self.medida = (1080, 1920) if vertical else (1920, 1080)
        opciones = (
            {"viewport": {"width": 432, "height": 768}, "device_scale_factor": 2.5, "is_mobile": True, "has_touch": True}
            if vertical
            else {"viewport": {"width": 1280, "height": 720}, "device_scale_factor": 2}
        )
        self.contexto = navegador.new_context(locale="es-AR", timezone_id="America/Argentina/Buenos_Aires", **opciones)
        self.ahora = 0
        self.resto = 0.0
        self.en_vuelo = set()

    def calentar(self, capitulo, paginas):
        """Recorre el capítulo a velocidad real, para dejar el mapa en la caché del navegador."""
        p = self.contexto.new_page()
        p.goto(f"{DEMO}#{capitulo}")
        for n in range(paginas):
            p.wait_for_selector(".turno.actual")
            p.wait_for_timeout(600)
            if "Mostrar todo" in p.inner_text("#siguiente"):
                p.click("#siguiente")
            if p.locator(".turno.actual .lugar-mapa").count():
                p.evaluate("document.querySelector('.turno.actual .mapa').scrollIntoView({block: 'center'})")
                p.wait_for_timeout(2500)
                dias = p.locator(".turno.actual .pestanas button")
                for i in [*range(1, dias.count()), 0]:
                    dias.nth(i).click()
                    p.wait_for_timeout(2200)
            if n < paginas - 1:
                p.click("#siguiente")
                p.wait_for_timeout(500)
        p.close()

    def abrir(self, hash=""):
        self.p = self.contexto.new_page()
        self.p.add_init_script(RELOJ)
        self.p.clock.install(time=1_800_000_000)
        self.p.on("pageerror", lambda e: print("ERROR en la página:", e, flush=True))
        # Las grabaciones de los otros capítulos no se dibujan: solo se espera lo que se ve.
        self.p.on("request", lambda r: self.en_vuelo.add(r))
        for evento in ("requestfinished", "requestfailed"):
            self.p.on(evento, lambda r: self.en_vuelo.discard(r))
        self.p.goto(DEMO + (f"#{hash}" if hash else ""))
        self.p.evaluate("document.fonts.ready")
        self.p.wait_for_timeout(1200)
        self.p.clock.pause_at(1_800_000_060)
        self.cdp = self.contexto.new_cdp_session(self.p)

    def avanzar(self, ms):
        """Corre el reloj de la página y espera lo que haya pedido a la red."""
        self.resto += ms
        entero = int(self.resto)
        self.resto -= entero
        self.ahora += entero
        self.p.clock.run_for(entero)
        self.p.evaluate("(t) => window.__animar(t)", self.ahora)
        if self.en_vuelo:
            limite = time.monotonic() + 5
            while self.en_vuelo and time.monotonic() < limite:
                time.sleep(0.02)
                self.p.evaluate("1")
            time.sleep(0.06)

    def foto(self):
        import base64

        datos = self.cdp.send("Page.captureScreenshot", {"format": "jpeg", "quality": 94, "optimizeForSpeed": True})
        return Image.open(io.BytesIO(base64.b64decode(datos["data"]))).convert("RGB")

    def tocar(self, selector, n=0):
        self.p.evaluate("([s, n]) => document.querySelectorAll(s)[n].click()", [selector, n])

    def ir(self, hash):
        self.p.evaluate("(h) => { location.hash = h }", hash)

    def completar(self):
        """Muestra entera la página actual: los avisos y los créditos aparecen recién al final."""
        if "Mostrar todo" in self.p.inner_text("#siguiente"):
            self.tocar("#siguiente")

    def pasar(self, segundos):
        """Corre el reloj sin grabar."""
        for _ in range(round(segundos * CUADROS)):
            self.avanzar(1000 / CUADROS)

    def hasta_pagina(self, numero):
        """Deja completa la página pedida del capítulo, sin grabar."""
        self.pasar(1.5)
        for n in range(1, numero + 1):
            self.completar()
            self.pasar(2.5)
            if n < numero:
                self.tocar("#siguiente")
                self.pasar(1.5)

    def desplazar(self, y, ms=900):
        self.p.evaluate("([y, ms]) => window.__desplazar(y, ms)", [y, ms])

    def centrar(self, selector, ms=1000, texto=None):
        """En mobile: lleva un elemento al centro de lo que dejan libre la cinta y los controles."""
        self.p.evaluate(
            """([s, ms]) => { const c = document.querySelector(s).getBoundingClientRect();
               const [arriba, abajo] = [56, innerHeight - 112];
               const y = c.height > abajo - arriba ? c.top - arriba - 8 : c.top + c.height / 2 - (arriba + abajo) / 2;
               window.__desplazar(scrollY + y, ms); }""",
            [selector, ms],
        )

    def subir_chat(self, selector_js, ms=900):
        """En escritorio: lleva un elemento del chat al borde de arriba de su viñeta."""
        self.p.evaluate(
            """([js, ms]) => { const m = document.querySelector('.turno.actual .mensajes'), e = eval(js);
               window.__desplazar(m.scrollTop + e.getBoundingClientRect().top - m.getBoundingClientRect().top - 12, ms, m); }""",
            [selector_js, ms],
        )

    def punto(self, selector):
        """Centro de un elemento, de 0 a 1 en la pantalla."""
        c = self.p.locator(selector).first.bounding_box()
        v = self.p.viewport_size
        return (c["x"] + c["width"] / 2) / v["width"], (c["y"] + c["height"] / 2) / v["height"]

    def grabar(self, escena, pasos=(), camara=PLANO, ritmo=1.0, salida=None, desde=0, hasta=None):
        """`pasos` son (segundo, función). `camara` puede ser una función, para medir la página ya armada."""
        propia = salida is None
        salida = salida or Salida(escena, self.medida)
        pendientes = sorted(pasos, key=lambda paso: paso[0])
        for n in range(desde, hasta or escena.cuadros):
            t = n / CUADROS
            while pendientes and pendientes[0][0] <= t:
                pendientes.pop(0)[1]()
            self.avanzar(1000 / CUADROS * ritmo)
            claves = camara() if callable(camara) else camara
            salida.cuadro(self.foto(), camara_en(claves, t))
        if propia:
            salida.cerrar()


def cambio_de_cuadro(lista):
    """Cámara cuyas claves se agregan durante la toma."""
    return lambda: lista


# ---------- Tomas del video principal ----------


def hero(navegador):
    """01 y 02: un solo zoom lento sobre la calle vacía."""
    imagen = Image.open("web/assets/hero.webp").convert("RGB")
    escenas = [Escena("principal", "01-pregunta"), Escena("principal", "02-lugares")]
    total = sum(e.cuadros for e in escenas)
    n = 0
    for e in escenas:
        salida = Salida(e, (1920, 1080))
        for _ in range(e.cuadros):
            p = n / (total - 1)
            salida.cuadro(imagen, (0.5 - 0.03 * p, 0.5 + 0.12 * p, 1 + 0.42 * p))
            n += 1
        salida.cerrar()


def portada(navegador):
    pagina = Pagina(navegador)
    pagina.abrir()
    e = Escena("principal", "03-tabi")
    pagina.grabar(e, camara=[(0, 0.5, 0.5, 1.12), (e.dura, 0.4, 0.5, 1)])


DIA = ".turno.actual .pestanas button"


def your_name(navegador):
    pagina = Pagina(navegador)
    pagina.calentar("your-name", 1)
    pagina.abrir("indice")
    e = Escena("principal", "04-your-name")
    dia1 = e.al_decir("abre el primer día") - 0.3
    camara = [(0, 0.5, 0.5, 1)]

    def ver_escalinata():
        x, y = pagina.punto(".turno.actual .pin.imperdible")
        camara.extend([(dia1 + 1.6, 0.5, 0.5, 1), (dia1 + 3.0, x, y + 0.03, 1.7), (e.dura, x, y + 0.03, 1.8)])

    pagina.grabar(
        e,
        [
            (0.7, lambda: pagina.ir("your-name")),
            (e.al_decir("Tabi arma"), pagina.completar),
            (dia1, lambda: pagina.tocar(DIA, 1)),
            (dia1 + 1.5, ver_escalinata),
        ],
        cambio_de_cuadro(camara),
    )


def cancelar(navegador):
    pagina = Pagina(navegador)
    pagina.calentar("your-name", 2)
    pagina.abrir("your-name")
    pagina.hasta_pagina(1)
    e = Escena("principal", "05-cancelar")
    cambio = e.al_decir("me muestra exactamente")
    camara = [(0, 0.5, 0.5, 1)]

    def ver_cambio():
        x, y = pagina.punto(".turno.actual .agente")
        camara.extend([(cambio, 0.5, 0.5, 1), (cambio + 1.4, x, y, 1.65), (e.dura, x, y, 1.72)])

    pagina.grabar(
        e,
        [(0.1, lambda: pagina.tocar("#siguiente")), (cambio - 0.6, pagina.completar), (cambio - 0.05, ver_cambio)],
        cambio_de_cuadro(camara),
    )


def yuru_camp(navegador):
    pagina = Pagina(navegador)
    pagina.calentar("your-name", 3)
    pagina.abrir("your-name")
    pagina.hasta_pagina(2)
    e = Escena("principal", "06-yuru-camp")
    aviso, lejos = e.al_decir("me avisa"), e.al_decir("está a más de")
    camara = [(0, 0.5, 0.5, 1)]

    def ver_grito():
        x, y = pagina.punto(".turno.actual .aviso .grito")
        camara.extend([(lejos, 0.5, 0.5, 1), (lejos + 1.2, x, y - 0.05, 1.7), (e.dura, x, y - 0.05, 1.78)])

    pagina.grabar(
        e,
        [(0.1, lambda: pagina.tocar("#siguiente")), (aviso, pagina.completar), (lejos - 0.05, ver_grito)],
        cambio_de_cuadro(camara),
    )


def nieve(navegador):
    pagina = Pagina(navegador)
    pagina.abrir("indice")
    e = Escena("principal", "07-nieve")
    dato = e.al_decir("nieva apenas")
    camara = [(0, 0.5, 0.5, 1)]

    def ver_dato():
        x, y = pagina.punto(".turno.actual .agente")
        camara.extend([(dato - 0.6, 0.5, 0.5, 1), (dato + 0.8, x, y, 1.6), (e.dura, x, y, 1.68)])

    pagina.grabar(e, [(0.5, lambda: pagina.ir("nieve")), (dato - 0.65, ver_dato)], cambio_de_cuadro(camara))


def fuera_de_tema(navegador):
    pagina = Pagina(navegador)
    pagina.abrir("nieve")
    pagina.tocar("#siguiente")
    e = Escena("principal", "08-fuera-de-tema")
    pagina.grabar(e, [(0, lambda: pagina.ir("fuera-de-tema"))], camara=[(0, 0.5, 0.5, 1), (2.5, 0.5, 0.5, 1), (e.dura, 0.44, 0.45, 1.12)], ritmo=1.15)


def diagrama(navegador):
    """El diagrama Mermaid del README, dibujado con la misma librería que usa GitHub."""
    codigo = re.search(r"```mermaid\n(.*?)```", Path("README.md").read_text(encoding="utf-8"), re.S)[1]
    p = navegador.new_page(viewport={"width": 1280, "height": 1400}, device_scale_factor=3)
    p.set_content("<body style='margin:0;background:#fff'><div id='d' style='display:inline-block;padding:30px'></div></body>")
    p.evaluate(
        """async (codigo) => {
          const { default: mermaid } = await import("https://cdn.jsdelivr.net/npm/mermaid@11/dist/mermaid.esm.min.mjs");
          mermaid.initialize({ startOnLoad: false, theme: "neutral" });
          const { svg } = await mermaid.render("arquitectura", codigo);
          const d = document.getElementById("d"); d.innerHTML = svg;
          const s = d.querySelector("svg"); s.style.maxWidth = "none"; s.style.height = "1340px"; s.style.width = "auto";
        }""",
        codigo,
    )
    p.wait_for_timeout(500)
    caja = p.locator("#d").bounding_box()
    imagen = Image.open(io.BytesIO(p.locator("#d").screenshot())).convert("RGB")
    nodos = {}
    for nodo in p.locator("#d .node").all():
        c = nodo.bounding_box()
        nodos[nodo.text_content().strip()] = (
            (c["x"] + c["width"] / 2 - caja["x"]) / caja["width"],
            (c["y"] + c["height"] / 2 - caja["y"]) / caja["height"],
        )
    p.close()
    # Lleva el diagrama a un lienzo 16:9, para poder mostrarlo entero.
    alto = imagen.height
    ancho = max(imagen.width, round(alto * 16 / 9))
    lienzo = Image.new("RGB", (ancho, round(ancho * 9 / 16)), "white")
    dx, dy = (ancho - imagen.width) // 2, (lienzo.height - alto) // 2
    lienzo.paste(imagen, (dx, dy))
    puntos = {k: ((dx + x * imagen.width) / ancho, (dy + y * alto) / lienzo.height) for k, (x, y) in nodos.items()}
    return lienzo, puntos


def ingenieria(navegador):
    e = Escena("principal", "09-ingenieria")
    lienzo, nodos = diagrama(navegador)
    creditos = e.al_decir("Los créditos")
    corte = round((creditos - 0.25) * CUADROS)
    salida = Salida(e, (1920, 1080))
    zoom = 2.6
    camara = [(0, 0.5, 0.5, 1), (e.al_decir("Los datos entran") - 0.6, 0.5, 0.5, 1.05)]
    for frase, nodo in (("una capa de aterrizaje", "Landing"), ("plata", "Silver"), ("una capa agéntica", "Agentic layer")):
        t = e.al_decir(frase)
        x, y = next(v for k, v in nodos.items() if k.startswith(nodo))
        camara += [(t, x, y, zoom), (t + 0.9, x, y, zoom)]
    for n in range(corte):
        salida.cuadro(lienzo, camara_en(camara, n / CUADROS))

    pagina = Pagina(navegador)
    pagina.calentar("your-name", 1)
    pagina.abrir("your-name")
    pagina.hasta_pagina(1)
    pagina.p.evaluate("document.querySelector('.turno.actual .mensajes').scrollTop = 0")
    for _ in range(5):
        pagina.avanzar(1000 / CUADROS)
    autor = e.al_decir("para que cada autor")
    camara2 = [(0, 0.5, 0.5, 1)]

    def ver_panel():
        x, y = pagina.punto(".turno.actual .escena .tools")
        camara2.extend([(creditos + 1.1, 0.5, 0.5, 1), (creditos + 2.2, x, y + 0.08, 1.55), (autor - 0.7, x, y + 0.08, 1.6)])

    def ver_creditos():
        x, y = pagina.punto(".turno.actual .creditos")
        camara2.extend([(autor + 0.5, x, y, 1.6), (e.dura, x, y, 1.68)])

    pagina.grabar(
        e,
        [
            (creditos + 0.3, lambda: pagina.tocar("#escena")),
            (creditos + 1.0, ver_panel),
            (creditos + 1.8, lambda: pagina.p.evaluate("(m => window.__desplazar(m.scrollHeight, 1200, m))(document.querySelector('.turno.actual .mensajes'))")),
            (autor - 0.75, ver_creditos),
        ],
        cambio_de_cuadro(camara2),
        salida=salida,
        desde=corte,
    )
    salida.cerrar()


def omake(navegador):
    pagina = Pagina(navegador)
    pagina.abrir("omake")
    evals = pagina.punto(".numeros > :nth-child(1)")
    costo = pagina.punto(".numeros > :nth-child(3)")
    e = Escena("principal", "10-evals")
    t = e.al_decir("Empezó")
    pagina.grabar(e, camara=[(0, 0.5, 0.5, 1), (t - 0.9, 0.5, 0.5, 1.03), (t + 0.5, *evals, 2), (e.dura, *evals, 2.08)])
    e = Escena("principal", "11-costo")
    t = e.al_decir("y el desarrollo")
    pagina.grabar(e, camara=[(0, *evals, 2.08), (1.3, 0.5, 0.5, 1.05), (t - 0.4, 0.5, 0.5, 1.08), (t + 1, *costo, 2), (e.dura, *costo, 2.08)])


def cierre(navegador):
    """La portada en una ventana real de Chrome, con un perfil vacío, para que se vea la dirección."""
    e = Escena("principal", "12-cierre")
    chrome = r"C:\Program Files\Google\Chrome\Application\chrome.exe"
    u = ctypes.windll.user32
    u.SetProcessDPIAware()
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as perfil:
        proceso = subprocess.Popen(
            [chrome, f"--user-data-dir={perfil}", "--no-first-run", "--no-default-browser-check", "--disable-sync",
             "--disable-features=Translate", "--lang=es-AR", "--force-device-scale-factor=1.5", "--window-position=0,0",
             "--window-size=1280,720", DEMO]
        )
        try:
            ventana = None
            limite = time.monotonic() + 25
            avisar = ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)

            def mirar(hwnd, _):
                nonlocal ventana
                texto = ctypes.create_unicode_buffer(300)
                u.GetWindowTextW(ctypes.c_void_p(hwnd), texto, 300)
                duenio = ctypes.c_ulong()
                u.GetWindowThreadProcessId(ctypes.c_void_p(hwnd), ctypes.byref(duenio))
                if duenio.value == proceso.pid and "Tabi" in texto.value and u.IsWindowVisible(ctypes.c_void_p(hwnd)):
                    ventana = hwnd
                return True

            while ventana is None and time.monotonic() < limite:
                u.EnumWindows(avisar(mirar), None)
                time.sleep(0.3)
            if ventana is None:
                raise RuntimeError("no apareció la ventana de Chrome")
            # Al frente unos segundos, para capturar solo el rectángulo de esta ventana.
            u.SetWindowPos(ctypes.c_void_p(ventana), ctypes.c_void_p(-1), 0, 0, 0, 0, 0x0043)
            time.sleep(4)
            borde = (ctypes.c_long * 4)()
            ctypes.windll.dwmapi.DwmGetWindowAttribute(ctypes.c_void_p(ventana), 9, borde, 16)
            x0, y0, x1, y1 = max(0, borde[0]), max(0, borde[1]), min(u.GetSystemMetrics(0), borde[2]), min(u.GetSystemMetrics(1), borde[3])
            u.WindowFromPoint.argtypes, u.WindowFromPoint.restype = [ctypes.c_longlong], ctypes.c_void_p
            u.GetAncestor.restype = ctypes.c_void_p
            for px in range(x0 + 20, x1 - 20, 60):
                for py in range(y0 + 20, y1 - 20, 60):
                    encima = u.GetAncestor(ctypes.c_void_p(u.WindowFromPoint(px | (py << 32))), 2)
                    if encima != ventana:
                        raise RuntimeError("hay otra ventana tapando la de la demo: no se captura")
            imagen = ImageGrab.grab(bbox=(x0, y0, x1, y1)).convert("RGB")
        finally:
            subprocess.run(["taskkill", "/PID", str(proceso.pid), "/T", "/F"], capture_output=True)
            time.sleep(1)
    imagen.save(MEDIA / "capturas/principal/12-cierre.png")
    salida = Salida(e, (1920, 1080))
    for n in range(e.cuadros):
        # Arranca ya acercada a la dirección: el botón de actualizar Chrome queda fuera de cuadro.
        salida.cuadro(imagen, camara_en([(0, 0, 0, 1.14), (e.dura, 0, 0, 1.2)], n / CUADROS))
    salida.cerrar()


# ---------- Tomas de los reels ----------


def reel_nieve(navegador):
    pagina = Pagina(navegador, vertical=True)
    pagina.abrir("indice")
    pagina.ir("nieve")
    e = Escena("reel-nieve", "01-pregunta")
    pagina.grabar(e, ritmo=0.6)
    e = Escena("reel-nieve", "02-datos")
    pagina.grabar(e, [(0, lambda: pagina.centrar(".turno.actual .mapa", 900))], camara=[(0, 0.5, 0.5, 1), (1, 0.5, 0.5, 1), (e.dura, 0.5, 0.5, 1.08)])
    e = Escena("reel-nieve", "03-respuesta")
    otra = e.al_decir("Si buscas nieve")
    pagina.grabar(
        e,
        [(0, lambda: pagina.centrar(".turno.actual .charla", 700)), (otra - 0.2, lambda: pagina.centrar(".turno.actual .mapa", 1000))],
        camara=[(0, 0.5, 0.5, 1.08), (0.7, 0.5, 0.45, 1), (otra - 0.4, 0.5, 0.42, 1.06), (otra + 0.8, 0.5, 0.5, 1), (e.dura, 0.5, 0.5, 1.04)],
    )
    e = Escena("reel-nieve", "04-tabi")
    pagina.grabar(e, [(0.1, lambda: pagina.tocar("#escena")), (0.2, lambda: pagina.centrar(".turno.actual .escena", 1000))], camara=[(0, 0.5, 0.5, 1.04), (1.2, 0.5, 0.5, 1), (e.dura, 0.5, 0.52, 1.05)])


def reel_dominio(navegador):
    pagina = Pagina(navegador, vertical=True)
    pagina.calentar("shibuya", 2)
    pagina.abrir("indice")
    pagina.ir("shibuya")
    e = Escena("reel-dominio", "01-shibuya")
    pagina.grabar(e, [(e.dura - 0.2, pagina.completar), (e.al_decir("Pero sí") + 0.4, lambda: pagina.centrar(".turno.actual .mapa", 1100))])
    e = Escena("reel-dominio", "02-recorrido")
    mapa, credito = e.al_decir("Me armó") - 0.3, e.al_decir("y su fuente")
    pagina.grabar(
        e,
        [
            (0, lambda: pagina.tocar("#siguiente")),
            (mapa - 0.9, pagina.completar),
            (mapa, lambda: pagina.centrar(".turno.actual .mapa", 800)),
            (credito - 0.3, lambda: pagina.centrar(".turno.actual .creditos", 800)),
        ],
        ritmo=1.0,
    )
    e = Escena("reel-dominio", "03-dias")
    pagina.grabar(e, [(0, lambda: pagina.centrar(".turno.actual .mapa", 700)), (0.8, lambda: pagina.tocar(DIA, 1)), (e.al_decir("para caminar"), lambda: pagina.tocar(DIA, 2))])
    e = Escena("reel-dominio", "04-tabi")
    pagina.grabar(e, [(0.1, lambda: pagina.tocar(DIA, 0))], camara=[(0, 0.5, 0.5, 1), (e.dura, 0.5, 0.48, 1.06)])


TOMAS = {
    "your-name": your_name, "cancelar": cancelar, "yuru-camp": yuru_camp, "ingenieria": ingenieria, "reel-dominio": reel_dominio, "reel-nieve": reel_nieve,
    "omake": omake, "nieve": nieve, "hero": hero, "portada": portada, "fuera-de-tema": fuera_de_tema, "cierre": cierre,
}


def tomar(nombre):
    with sync_playwright() as p:
        navegador = p.chromium.launch(channel="chrome")
        try:
            TOMAS[nombre](navegador)
        finally:
            navegador.close()


def aparte(nombre):
    inicio = time.monotonic()
    codigo = subprocess.run([sys.executable, __file__, nombre]).returncode
    print(f"{nombre}: {'bien' if codigo == 0 else 'FALLÓ'}, {time.monotonic() - inicio:.0f} s", flush=True)
    return codigo


if __name__ == "__main__":
    pedidas = sys.argv[1:] or list(TOMAS)
    if len(pedidas) == 1:
        tomar(pedidas[0])
    else:
        with ThreadPoolExecutor(A_LA_VEZ) as grupo:
            sys.exit(any(grupo.map(aparte, pedidas)))
