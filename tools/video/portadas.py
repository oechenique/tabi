"""Genera las portadas de los videos en media/portadas/<pieza>.jpg.

Desde la raíz del repo, después de narrar.mjs (usa los mismos programas que grabar.py):

    python tools/video/portadas.py

Frena si algo se sale de cuadro, si en las verticales el centro no entra en el recorte 3:4 de la
grilla o si un archivo pesa 2 MB o más. En media/portadas/miniaturas.png deja todas a 320 px.
"""

from PIL import Image
from playwright.sync_api import sync_playwright

from grabar import DEMO, MEDIA, abrir_diagrama, momentos

SALIDA = MEDIA / "portadas"
PIEZAS = ["principal", "reel-nieve", "reel-dominio", "reel-medallion"]


def mapa_de_shibuya(navegador):
    """El mapa del capítulo 1.2, tal como lo dibuja la demo publicada, con su atribución."""
    contexto = navegador.new_context(viewport={"width": 330, "height": 800}, device_scale_factor=3, is_mobile=True)
    p = contexto.new_page()
    p.goto(f"{DEMO}#shibuya")
    p.add_style_tag(content=".vineta.mapa { height: 236px !important; min-height: 0 !important } .pestanas, .golpe { display: none !important } .maplibregl-ctrl-attrib { font-size: 9px !important; line-height: 1.4 !important }")
    for _ in range(2):
        p.wait_for_selector(".turno.actual")
        p.wait_for_timeout(700)
        if "Mostrar todo" in p.inner_text("#siguiente"):
            p.click("#siguiente")
        p.wait_for_timeout(700)
        if not p.locator(".turno.actual .lugar-mapa").count():
            p.click("#siguiente")
    p.locator(".turno.actual .lugar-mapa").scroll_into_view_if_needed()
    p.wait_for_timeout(4000)
    p.locator(".turno.actual .lugar-mapa").screenshot(path=SALIDA / "fuentes/shibuya.png")
    contexto.close()


def diagrama_de_capas(navegador):
    """El diagrama del reel en "le sumé dos capas": Landing y la agéntica, en bermellón."""
    _, m = momentos()
    p = abrir_diagrama(navegador)
    # El dibujo sin el marco ni el fondo: el último grupo es la pila.
    svg = p.evaluate(
        """([t, m]) => { dibujar(t, m); const s = document.getElementById("lienzo"), pila = [...s.querySelectorAll("g[clip-path] > g")].at(-1);
           return `<svg viewBox="140 500 800 1040" style="display:block;width:100%">${s.querySelector("defs").outerHTML}${pila.outerHTML}</svg>`; }""",
        [m["dosCapas"] + 1.2, m],
    )
    p.close()
    return svg


def main():
    (SALIDA / "fuentes").mkdir(parents=True, exist_ok=True)
    with sync_playwright() as playwright:
        navegador = playwright.chromium.launch(channel="chrome")
        mapa_de_shibuya(navegador)
        svg = diagrama_de_capas(navegador)
        p = navegador.new_page(viewport={"width": 1280, "height": 1920})
        p.route("http://tabi.local/**", lambda ruta: ruta.fulfill(path=ruta.request.url.removeprefix("http://tabi.local/")))
        p.goto("http://tabi.local/tools/video/portadas.html")
        p.evaluate("(svg) => { document.getElementById('diagrama').innerHTML = svg }", svg)
        miniaturas = []
        for pieza in PIEZAS:
            p.evaluate("(id) => document.querySelectorAll('.portada').forEach((x) => x.classList.toggle('actual', x.id === id))", pieza)
            p.evaluate("Promise.all([document.fonts.ready, ...[...document.images].map((i) => i.decode())])")
            problemas = p.evaluate(
                """() => { const portada = document.querySelector(".portada.actual"), c = portada.getBoundingClientRect();
                   // Recorte 3:4 de la grilla en las verticales; la imagen entera en la horizontal.
                   const corte = c.height > c.width ? (c.height - c.width * 4 / 3) / 2 : 0, borde = 24;
                   // El ancho es el del texto; el alto, el del renglón.
                   return [...portada.querySelectorAll(".titulo span, .sonido, .firma, .mapa, #diagrama")].filter((e) => {
                     const r = document.createRange(); r.selectNodeContents(e); const q = r.getBoundingClientRect(), y = e.getBoundingClientRect();
                     return q.left < c.left + borde || q.right > c.right - borde || y.top < c.top + corte + borde || y.bottom > c.bottom - corte - borde;
                   }).map((e) => e.className || e.id || e.textContent); }"""
            )
            if problemas:
                raise RuntimeError(f"{pieza}: fuera de la zona segura: {problemas}")
            ruta = SALIDA / f"{pieza}.jpg"
            p.locator(f"#{pieza}").screenshot(path=SALIDA / "fuentes/portada.png")
            imagen = Image.open(SALIDA / "fuentes/portada.png").convert("RGB")
            imagen.save(ruta, quality=92, subsampling=0, optimize=True)
            peso = ruta.stat().st_size
            if peso >= 2_000_000:
                raise RuntimeError(f"{ruta} pesa {peso} bytes")
            miniaturas.append(imagen.resize((320, round(320 * imagen.height / imagen.width)), Image.LANCZOS))
            print(f"{ruta.as_posix()}: {imagen.width}x{imagen.height}, {peso / 1000:.0f} KB")
        navegador.close()
    hoja = Image.new("RGB", (330 * len(miniaturas), max(m.height for m in miniaturas)), "white")
    for n, miniatura in enumerate(miniaturas):
        hoja.paste(miniatura, (330 * n, 0))
    hoja.save(SALIDA / "miniaturas.png")


if __name__ == "__main__":
    main()
