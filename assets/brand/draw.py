"""Draw the logo files and the card that a link to the project shows.

    uv run --with playwright assets/brand/draw.py
"""
from pathlib import Path

from playwright.sync_api import sync_playwright

HERE = Path(__file__).resolve().parent
INK, ROSE, LIGHT = "#1e1e2e", "#f28cb1", "#f5f5f7"


def mark(color, bracket=46, leg=6.5, seam=3.6, size=2.75):
    """The bug in its brackets, on 512 x 512. The line down its back is a gap, so any ground works."""
    x, y = 256 - 50 * size, 256 - 47.8 * size
    return (f'<path d="M180 92H108V420H180M332 92H404V420H332" stroke="{color}" stroke-width="{bracket}" fill="none"/>'
            f'<g transform="translate({x:g} {y:g}) scale({size})">'
            f'<path d="M45 23Q41 14 34 10M55 23Q59 14 66 10M32 49L19 42M31 60H16M33 71L20 80M68 49L81 42M69 60H84M67 71L80 80" stroke="{color}" stroke-width="{leg}" stroke-linecap="round" fill="none"/>'
            f'<mask id="gap"><path fill="#fff" d="M0 0H100V100H0Z"/><path d="M50 40V90" stroke="#000" stroke-width="{seam}"/></mask>'
            f'<g fill="{color}" mask="url(#gap)"><circle cx="50" cy="29" r="10.5"/><ellipse cx="50" cy="59" rx="19.5" ry="23.5"/></g></g>')


def tile(near):
    """The outline of an app icon: its corners bend slowly, unlike those of a rounded square."""
    side, r = 512 - 2 * near, 0.225 * (512 - 2 * near)
    corner = [(1.52866, 0), (1.08849, 0), (0.86841, 0), (0.66993, 0.06550), (0.63149, 0.07491), (0.37282, 0.16906),
              (0.16906, 0.37282), (0.07491, 0.63149), (0, 0.86841), (0, 1.08849), (0, 1.52866)]
    # The four corners, clockwise from the top right one
    turns = [lambda a, b: (side - a, b), lambda a, b: (side - b, side - a), lambda a, b: (a, side - b), lambda a, b: (b, a)]
    path = ""
    for turn in turns:
        at = [f"{near + x:.1f} {near + y:.1f}" for x, y in (turn(a * r, b * r) for a, b in corner)]
        path += f"{'L' if path else 'M'}{at[0]}C{' '.join(at[1:4])}L{at[4]}C{' '.join(at[5:8])}C{' '.join(at[8:])}"
    return path + "Z"


def svg(inside, more=""):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">{more}{inside}</svg>\n'


def icon(small):
    """Below 100 pixels the mark is larger and its lines are thicker, or the legs would vanish."""
    drawn = mark(INK, 50, 9, 6, 2.8) if small else mark(INK)
    scale = 1.0 if small else 0.84
    ground = ('<defs><linearGradient id="paper" x2="0" y2="1"><stop stop-color="#fafafb"/><stop offset="1" stop-color="#d9d9dc"/></linearGradient>'
              '<linearGradient id="rim" x2="0" y2="1"><stop stop-color="#fff"/><stop offset=".5" stop-color="#fff" stop-opacity="0"/></linearGradient></defs>'
              f'<path fill="url(#paper)" stroke="#000" stroke-opacity=".12" stroke-width="2" d="{tile(1)}"/><path fill="none" stroke="url(#rim)" stroke-width="4" d="{tile(4)}"/>')
    return svg(f'<g transform="translate({256 - 256 * scale:g} {256 - 256 * scale:g}) scale({scale})">{drawn}</g>', ground)


def lockup(color, drawn):
    return (f'<link href="https://fonts.googleapis.com/css2?family=Geist:wght@600&display=block" rel="stylesheet">'
            f'<div id="it" style="display:inline-flex;align-items:center;gap:15px;padding:4px 6px 4px 0;color:{color};font:600 46px/1 Geist;letter-spacing:-.04em;-webkit-font-smoothing:antialiased">'
            f'<div style="width:36px;height:42px;overflow:hidden"><div style="width:57px;height:57px;margin:-7.5px 0 0 -9.5px">{drawn.replace("<svg", "<svg style=width:100%;height:100%")}</div></div>Found Issues</div>')


with sync_playwright() as play:
    browser = play.chromium.launch()

    def shot(html, selector, file, scale=1):
        tab = browser.new_page(device_scale_factor=scale, viewport={"width": 1280, "height": 1100})
        tab.set_content(f'<body style="margin:0;background:transparent">{html}', wait_until="networkidle")
        tab.evaluate("document.fonts.ready")
        tab.locator(selector).screenshot(path=str(HERE / file), omit_background=True)
        tab.close()

    (HERE / "logo-icon.svg").write_text(icon(False))
    (HERE / "logo-icon-small.svg").write_text(icon(True))
    (HERE / "logo-mark.svg").write_text(svg(mark(ROSE)))
    (HERE / "logo-mark-ink.svg").write_text(svg(mark(INK)))
    for size in (1024, 512, 256, 64, 32):
        drawn = icon(size < 100).replace('width="512" height="512"', f'width="{size}" height="{size}" style="display:block"')
        shot(drawn, "svg", f"logo-icon-{size}.png")
    shot(lockup(INK, svg(mark(INK))), "#it", "logo-lockup-light.png", 3)
    shot(lockup(LIGHT, svg(mark(LIGHT))), "#it", "logo-lockup-dark.png", 3)
    card = browser.new_page(viewport={"width": 1280, "height": 900})
    card.goto(f"file://{HERE}/social-preview.html", wait_until="networkidle")
    card.evaluate("document.fonts.ready")
    card.locator("#card").screenshot(path=str(HERE / "social-preview.png"))
