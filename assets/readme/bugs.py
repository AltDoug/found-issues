"""Draw the picture at the top of the README. It moves, and needs no program to do so.

    uv run --with fonttools --with uharfbuzz assets/readme/bugs.py Geist.ttf

The font is Geist (SIL Open Font License), with all weights in one file. Letters become
outlines, because a picture in a README can't load a font. Whoever wants no motion, or
has a program that can't show it, sees the last state.
"""
import io
from pathlib import Path
import random
import sys

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
import uharfbuzz

COLORS = {
    "dark": dict(paper="#1e1e2e", text="#f1eef8", quiet="#a5a2bd", open="#f28cb1", fixed="#a6e3a1", rule="#3b3a50"),
    "light": dict(paper="#ffffff", text="#1e1e2e", quiet="#605d77", open="#b32d63", fixed="#2b7433", rule="#dedbe6"),
}
# What evals/without.py has counted.
NOTICED, SOLVED = 60, 60
LEFT = ("Without Found Issues", f"{NOTICED} noticed, none written down", "Forgotten by the next session",
        ["Mentioned once in the chat. Later the agent says:", "“No known open problems are recorded.”"])
RIGHT = ("With Found Issues", f"{NOTICED} noticed, all written down", f"{SOLVED} solved, ready to merge",
         ["Each one is a line in your project. Say “fix them”,", "and a second agent checks every fix."])
FOOT = ["Counted with Claude Opus 5.6 and Sonnet 5.6 in 30 small tasks on each side,", "with two unrelated bugs next to each task."]

# Seconds
ALL, COME, GO, SOLVE, END = 15, 0.3, 3.4, 6.6, 14.3


class Font:
    def __init__(self, path, weight):
        font = instantiateVariableFont(TTFont(path), {"wght": weight})
        data = io.BytesIO()
        font.save(data)
        self.weight, self.glyphs, self.names = weight, font.getGlyphSet(), font.getGlyphOrder()
        self.shaper = uharfbuzz.Font(uharfbuzz.Face(data.getvalue()))
        self.unit = font["head"].unitsPerEm
        self.used = {}

    def draw(self, text, x, y, size, space, color, more=""):
        """One line of text. Each letter is in the file once."""
        buffer = uharfbuzz.Buffer()
        buffer.add_str(text)
        buffer.guess_segment_properties()
        uharfbuzz.shape(self.shaper, buffer, {"kern": True, "liga": True})
        at, letters = 0, []
        for info, place in zip(buffer.glyph_infos, buffer.glyph_positions):
            name = f"g{self.weight // 100}-{info.codepoint}"
            if name not in self.used:
                pen = SVGPathPen(self.glyphs, ntos=lambda n: str(round(n)))
                self.glyphs[self.names[info.codepoint]].draw(pen)
                self.used[name] = pen.getCommands()
            if self.used[name]:
                letters.append(f'<use href="#{name}" x="{at + place.x_offset:.0f}"/>')
            at += place.x_advance + space * self.unit
        scale = size / self.unit
        return f'<g fill="{color}" transform="translate({x} {y:g}) scale({scale:g} -{scale:g})"{more}>{"".join(letters)}</g>'

    def outlines(self):
        return "".join(f'<path id="{name}" d="{path}"/>' for name, path in self.used.items() if path)


def frames(name, *steps):
    """Steps are (second, style). What comes first also stands at the end."""
    lines = "".join(f"{100 * second / ALL:.1f}%{{{style}}}" for second, style in steps)
    return f"@keyframes {name}{{{lines}}}"


def crowd(colors):
    """The bugs of both sides as (style, picture). They come at the same moment and place."""
    dice = random.Random(4)
    style, left, right = [], [], []
    order = list(range(NOTICED))
    dice.shuffle(order)
    solved = sorted(range(NOTICED), key=lambda n: n % 10 + n // 10 * 0.6)[:SOLVED]
    rose, green = (f"color:{colors[name]}" for name in ("open", "fixed"))
    for n in range(NOTICED):
        column, row = n % 10, n // 10
        x, y = 20 + column * 40, 21 + row * 31.4
        # Not in line, but hardly on top of each other.
        sx, sy, turn = x + dice.uniform(-10, 10), y + dice.uniform(-6, 6), dice.uniform(-170, 170)
        come = COME + 2.4 * order[n] / NOTICED
        there = f"translate({sx:.0f}px,{sy:.0f}px) rotate({turn:.0f}deg)"
        begin = [(0, f"opacity:0;transform:{there} scale(.2)"), (come, f"opacity:0;transform:{there} scale(.2)"),
                 (come + 0.25, f"opacity:1;transform:{there}")]
        # They turn to the open side and walk out, the nearest ones first.
        go = GO + (9 - column) * 0.09 + dice.uniform(0, 0.5)
        ahead, way = 90 + dice.uniform(-9, 9), 440 - sx + dice.uniform(0, 30)
        last = f"transform:translate({sx + way:.0f}px,{sy + dice.uniform(-9, 9):.0f}px) rotate({ahead:.0f}deg)"
        style.append(frames(f"l{n}", *begin, (go, f"transform:{there}"),
                            (go + 0.35, f"transform:translate({sx:.0f}px,{sy:.0f}px) rotate({ahead:.0f}deg);animation-timing-function:linear"),
                            (go + 0.35 + way / 150, f"opacity:1;{last}"), (go + 0.45 + way / 150, "opacity:0"), (ALL, f"opacity:0;{last}")))
        pale = 0.62 - 0.055 * column
        left.append(f'<g class="b" style="animation-name:l{n};transform:{there}" opacity="{pale:.2f}">'
                    f'<use href="#bug" class="step" style="animation-delay:-{dice.uniform(0, 0.5):.2f}s"/></g>')
        # They line up, and then one after the other is solved.
        line = GO + column * 0.05 + row * 0.07
        place = f"transform:translate({x}px,{y:.1f}px)"
        quiet = f"color:{colors['quiet']}"
        steps, end = [(0, f"{begin[0][1]};{quiet}"), *begin[1:], (line, f"transform:{there};{quiet}"), (line + 0.7, f"{place};{rose}")], rose
        if n in solved:
            when, end = SOLVE + 3.6 * solved.index(n) / NOTICED, green
            steps += [(when, f"{place};{rose}"), (when + 0.12, f"{place} scale(1.45);{green}"), (when + 0.4, f"{place};{green}")]
        style.append(frames(f"r{n}", *steps, (ALL, f"opacity:1;{place};{end}")))
        right.append(f'<use href="#bug" class="b" style="animation-name:r{n};{place};{end}"/>')
    return style, "".join(left), "".join(right)


def picture(theme, wide, fonts):
    colors, (light, bold) = COLORS[theme], fonts
    style, left, right = crowd(colors)
    for font in fonts:
        font.used.clear()
    box = 416 if wide else 376
    size, small = (28, 17) if wide else (24, 16)

    def side(title, first, second, say, bugs, mine):
        rule, edge = ("open", "") if mine else ("rule", ' mask="url(#out)"')
        inner = box - 32
        parts = [bold.draw(title, 0, 20, 22, -0.012, colors["text"]),
                 f'<path fill="none" stroke="{colors[rule]}" stroke-width="8" d="M20 46H4V240H20"/>']
        if mine:
            parts.append(f'<path class="close" fill="none" stroke="{colors[rule]}" stroke-width="8" d="M{box - 20} 46H{box - 4}V240H{box - 20}"/>')
        parts.append(f'<g{edge}><g transform="translate(16 43) scale({inner / 400:.3f} 1)"><g class="all">{bugs}</g></g></g>')
        parts.append(bold.draw(first, 0, 292, size, -0.022, colors["text" if mine else "quiet"]))
        parts.append(bold.draw(second, 0, 292 + size * 1.25, size, -0.022, colors["fixed" if mine else "quiet"],
                               f' class="{"solved" if mine else "lost"}"'))
        for n, line in enumerate(say):
            parts.append(light.draw(line, 0, 292 + size * 1.25 + 36 + n * small * 1.5, small, 0, colors["quiet"]))
        return "".join(parts)

    tall = 292 + size * 1.25 + 36 + small * 1.5
    if wide:
        width, foot = 960, 32 + tall + 26
        places = (36, 32), (508, 32)
        notes = [" ".join(FOOT)]
    else:
        width, foot = 420, 26 + 2 * tall + 44 + 28
        places = (22, 26), (22, 26 + tall + 44)
        notes = ["Counted with Claude Opus 5.6 and Sonnet 5.6 in 30", "small tasks on each side, with two unrelated bugs", "next to each task."]
    height = round(foot + 18 + 20 * len(notes) + 8)
    pad = places[0][0]
    shown = lambda name, start: frames(name, (0, "opacity:0"), (start, "opacity:0"), (start + 0.5, "opacity:1"), (ALL, "opacity:1"))
    style += [frames("all", (0, "opacity:0"), (0.3, "opacity:1"), (END, "opacity:1"), (ALL - 0.1, "opacity:0"), (ALL, "opacity:0")),
              frames("close", (0, "opacity:0;transform:translateX(26px)"), (GO, "opacity:0;transform:translateX(26px)"),
                     (GO + 0.6, "opacity:1;transform:none"), (ALL, "opacity:1;transform:none")),
              shown("lost", GO + 2.6), shown("solved", SOLVE + 3.6)]
    style.append("@keyframes step{0%{transform:rotate(-7deg)}100%{transform:rotate(7deg)}}")
    moves = "".join(f".{name}{{animation-name:{name}}}" for name in ("close", "lost", "solved"))
    css = (f"@media (prefers-reduced-motion:no-preference){{.b,.close,.lost,.solved,.all{{animation:{ALL}s ease-in-out infinite}}"
           f".all{{animation-name:all}}{moves}.step{{animation:step .24s ease-in-out infinite alternate}}}}{''.join(style)}")
    text = "".join(light.draw(line, pad, foot + 26 + 20 * n, 14, 0, colors["quiet"]) for n, line in enumerate(notes))
    (lx, ly), (rx, ry) = places
    title = (f"Without Found Issues: {LEFT[1]}. With Found Issues: {RIGHT[1]}, {RIGHT[2]}.")
    sides = [f'<g transform="translate({lx} {ly})" color="{colors["quiet"]}">{side(*LEFT, left, False)}</g>',
             f'<g transform="translate({rx} {ry})">{side(*RIGHT, right, True)}</g>']
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" width="{width}" height="{height}" role="img" aria-label="{title}">
<style>{css}</style>
<defs><g id="bug" transform="scale(.33) translate(-50 -48)"><path d="M45 23Q41 14 34 10M55 23Q59 14 66 10M32 49L19 42M31 60H16M33 71L20 80M68 49L81 42M69 60H84M67 71L80 80" stroke="currentColor" stroke-width="6.5" stroke-linecap="round" fill="none"/><circle cx="50" cy="29" r="10.5" fill="currentColor"/><ellipse cx="50" cy="59" rx="19.5" ry="23.5" fill="currentColor"/><path d="M50 40V82" stroke="{colors["paper"]}" stroke-width="3.6"/></g>
<linearGradient id="fade"><stop offset=".8" stop-color="#fff"/><stop offset=".99" stop-color="#fff" stop-opacity="0"/></linearGradient><mask id="out" maskUnits="userSpaceOnUse" x="0" y="30" width="{box + 30}" height="226"><rect y="30" width="{box + 30}" height="226" fill="url(#fade)"/></mask>
{light.outlines()}{bold.outlines()}</defs>
<rect x=".5" y=".5" width="{width - 1}" height="{height - 1}" rx="14" fill="{colors["paper"]}" stroke="{colors["rule"]}"/>
{sides[0]}
{sides[1]}
<path stroke="{colors["rule"]}" d="M{pad} {foot}H{width - pad}"/>{text}</svg>
'''


if __name__ == "__main__":
    fonts = [Font(sys.argv[1], weight) for weight in (400, 600)]
    for theme in COLORS:
        for wide in (True, False):
            file = Path(__file__).with_name(f"bugs-{theme}{'' if wide else '-narrow'}.svg")
            file.write_text(picture(theme, wide, fonts))
            print(file.name, len(file.read_bytes()))
