"""Draw the picture at the top of the README. It moves, and needs no program to do so.

    uv run --with fonttools --with uharfbuzz assets/readme/bugs.py Geist.ttf GeistMono.ttf

The fonts are Geist and Geist Mono (SIL Open Font License), each with all weights in one file.
Letters become outlines, because a picture in a README can't load a font. Whoever wants no
motion, or has a program that can't show it, sees the last state.
"""
import base64
import io
from pathlib import Path
import random
import sys

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
import uharfbuzz

HERE = Path(__file__).resolve().parent
TILE, INK, QUIET = "#e5e5e5", "#1d1d1f", "#6e6e73"
SCREEN, SAID, ASKED, RULE, PALE, OPEN, FIXED = "#14141b", "#eceaf3", "#2a2a38", "#34334a", "#8d8aa6", "#f28cb1", "#a6e3a1"
# What evals/without.py has counted.
NOTICED, SOLVED = 60, 60
WITHOUT = ("Without Found Issues", [f"{NOTICED} noticed.", "None written down."],
           ["Mentioned once in the chat,", "forgotten by the next session."])
WITH = ("With Found Issues", [f"{NOTICED} noticed.", "All written down."],
        ["Each one is a line in your project.", "Say “fix them”, and a second agent checks every fix."])
QUESTION, ANSWER = "Which problems do we know about?", ["No known open problems are", "recorded for this project."]

# Seconds
ALL, COME, GO, SOLVE, END = 15, 0.3, 3.4, 6.6, 14.3


class Font:
    def __init__(self, path, weight, name):
        font = instantiateVariableFont(TTFont(path), {"wght": weight})
        data = io.BytesIO()
        font.save(data)
        self.name, self.glyphs, self.names = name, font.getGlyphSet(), font.getGlyphOrder()
        self.shaper = uharfbuzz.Font(uharfbuzz.Face(data.getvalue()))
        self.unit = font["head"].unitsPerEm
        self.used = {}

    def draw(self, text, x, y, size, space, color, middle=False):
        """One line of text. Each letter is in the file once."""
        buffer = uharfbuzz.Buffer()
        buffer.add_str(text)
        buffer.guess_segment_properties()
        uharfbuzz.shape(self.shaper, buffer, {"kern": True, "liga": False})
        at, letters, scale = 0, [], size / self.unit
        for info, place in zip(buffer.glyph_infos, buffer.glyph_positions):
            name = f"{self.name}{info.codepoint}"
            if name not in self.used:
                pen = SVGPathPen(self.glyphs, ntos=lambda n: str(round(n)))
                self.glyphs[self.names[info.codepoint]].draw(pen)
                self.used[name] = pen.getCommands()
            if self.used[name]:
                letters.append(f'<use href="#{name}" x="{at + place.x_offset:.0f}"/>')
            at += place.x_advance + space * self.unit
        if middle:
            x -= (at - space * self.unit) * scale / 2
        return f'<g fill="{color}" transform="translate({x:.1f} {y:.1f}) scale({scale:g} -{scale:g})">{"".join(letters)}</g>'

    def outlines(self):
        return "".join(f'<path id="{name}" d="{path}"/>' for name, path in self.used.items() if path)


def frames(name, *steps):
    """Steps are (second, style). What comes first also stands at the end."""
    lines = "".join(f"{100 * second / ALL:.1f}%{{{style}}}" for second, style in steps)
    return f"@keyframes {name}{{{lines}}}"


def shown(name, start, stop=None):
    """Something that comes from a little below, and may leave again."""
    steps = [(0, "opacity:0;transform:translateY(8px)"), (start, "opacity:0;transform:translateY(8px)"), (start + 0.45, "opacity:1;transform:none")]
    if stop:
        steps += [(stop, "opacity:1;transform:none"), (stop + 0.3, "opacity:0;transform:translateY(-6px)"), (ALL, "opacity:0")]
    return frames(name, *steps, *([] if stop else [(ALL, "opacity:1;transform:none")]))


def crowd(width, height):
    """The bugs of both sides as (style, picture). They come at the same moment and place."""
    dice = random.Random(4)
    style, left, right = [], [], []
    order = list(range(NOTICED))
    dice.shuffle(order)
    solved = sorted(range(NOTICED), key=lambda n: n % 10 + n // 10 * 0.6)[:SOLVED]
    across, down = (width - 28) / 10, (height - 54) / 6
    for n in range(NOTICED):
        column, row = n % 10, n // 10
        x, y = 14 + across * (column + 0.5), 12 + down * (row + 0.5)
        # Not in line, but hardly on top of each other.
        sx, sy, turn = x + dice.uniform(-8, 8), y + 10 + dice.uniform(-6, 6), dice.uniform(-170, 170)
        come = COME + 2.4 * order[n] / NOTICED
        there = f"translate({sx:.0f}px,{sy:.0f}px) rotate({turn:.0f}deg)"
        begin = [(0, f"opacity:0;transform:{there} scale(.2)"), (come, f"opacity:0;transform:{there} scale(.2)"),
                 (come + 0.25, f"opacity:1;transform:{there}")]
        # They turn to the open side and walk out, the nearest ones first.
        go = GO + (9 - column) * 0.09 + dice.uniform(0, 0.5)
        ahead, way = 90 + dice.uniform(-9, 9), width + 24 - sx + dice.uniform(0, 30)
        last = f"transform:translate({sx + way:.0f}px,{sy + dice.uniform(-9, 9):.0f}px) rotate({ahead:.0f}deg)"
        style.append(frames(f"l{n}", *begin, (go, f"opacity:1;transform:{there}"),
                            (go + 0.35, f"opacity:1;transform:translate({sx:.0f}px,{sy:.0f}px) rotate({ahead:.0f}deg);animation-timing-function:linear"),
                            (go + 0.35 + way / 130, f"opacity:1;{last}"), (ALL, f"opacity:0;{last}")))
        left.append(f'<g class="b" opacity="0" style="animation-name:l{n}">'
                    f'<use href="#bug" class="step" style="animation-delay:-{dice.uniform(0, 0.5):.2f}s"/></g>')
        # They line up, and then one after the other is solved.
        line = GO + column * 0.05 + row * 0.07
        place, pale, rose, green = f"transform:translate({x:.1f}px,{y:.1f}px)", f"color:{PALE}", f"color:{OPEN}", f"color:{FIXED}"
        steps, end = [(0, f"{begin[0][1]};{pale}"), *begin[1:], (line, f"transform:{there};{pale}"), (line + 0.7, f"{place};{rose}")], rose
        if n in solved:
            when, end = SOLVE + 3.6 * solved.index(n) / NOTICED, green
            steps += [(when, f"{place};{rose}"), (when + 0.12, f"{place} scale(1.4);{green}"), (when + 0.4, f"{place};{green}")]
        style.append(frames(f"r{n}", *steps, (ALL, f"opacity:1;{place};{end}")))
        right.append(f'<use href="#bug" class="b" style="animation-name:r{n};{place};{end}"/>')
    return style, "".join(left), "".join(right)


def picture(wide, light, bold, mono):
    for font in (light, bold, mono):
        font.used.clear()
    tile, title, small, laptop = (472, 42, 17, 424) if wide else (420, 38, 16, 372)
    part = laptop / 1612.5
    sx, sy, sw, sh = (part * n for n in (153.2, 41.2, 1308.2, 829.5))
    top = 66 + 2 * 1.05 * title + 26
    under = top + 970.5 * part + 26
    height = round(under + 2 * 1.42 * small + (32 if wide else 28))
    style, left, right = crowd(sw, sh)
    code = 14.5 if wide else 13
    letter, foot = 0.57 * code, sh - 13.5
    dot = lambda x, y: f'<circle cx="{x}" cy="{y:.1f}" r="{code * 0.27:.1f}" fill="{SAID}"/>'
    row = 12.5 if wide else 11.5
    after = 14 + 14 * 0.57 * row

    chat = (f'<g class="asks"><rect x="13" y="20" width="{sw - 26:.1f}" height="31" rx="5" fill="{ASKED}"/>'
            f'{mono.draw("> " + QUESTION, 22, 40.5, code, -0.03, "#fff")}</g><g class="says">{dot(26, 72.5)}'
            + "".join(mono.draw(line, 22 + 2 * letter, 77.5 + n * code * 1.45, code, -0.03, SAID) for n, line in enumerate(ANSWER)) + "</g>")
    status = (f'<g class="row"><path stroke="{RULE}" d="M14 {sh - 32:.1f}H{sw - 14:.1f}"/>{mono.draw("Found Issues", 14, foot, row, -0.03, OPEN)}</g>'
              f'<g class="open" opacity="0">{mono.draw(f"{NOTICED} open", after, foot, row, -0.03, SAID)}</g>'
              f'<g class="done"><path fill="none" stroke="{FIXED}" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" d="M{after:.1f} {foot - 4:.1f}l2.6 3 4.6-7.4"/>'
              f'{mono.draw(f"{SOLVED} fixed, ready to merge", after + 13, foot, row, -0.03, FIXED)}</g>')

    def side(words, on_screen):
        name, lines, say = words
        middle = tile / 2
        parts = [f'<rect width="{tile}" height="{height}" rx="24" fill="{TILE}"/>', bold.draw(name, middle, 52.5, 17, -0.015, QUIET, True)]
        parts += [bold.draw(line, middle, 66 + (0.881 + 1.05 * n) * title, title, -0.045, INK, True) for n, line in enumerate(lines)]
        parts += [light.draw(line, middle, under + (1.03 + 1.42 * n) * small, small, -0.015, QUIET, True) for n, line in enumerate(say)]
        parts.append(f'<g transform="translate({(tile - laptop) / 2:g} {top:.1f})"><use href="#laptop"/><g transform="translate({sx:.1f} {sy:.1f})" clip-path="url(#screen)"><g class="all">{on_screen}</g></g></g>')
        return "".join(parts)

    sides = side(WITHOUT, left + chat), side(WITH, right + status)
    place = (tile + 16, 0) if wide else (0, height + 16)
    size = (2 * tile + 16, height) if wide else (tile, 2 * height + 16)
    style += [frames("all", (0, "opacity:0"), (0.3, "opacity:1"), (END, "opacity:1"), (ALL - 0.1, "opacity:0"), (ALL, "opacity:0")),
              shown("asks", 7.6), shown("says", 8.5), shown("row", GO + 0.7), shown("open", GO + 0.9, SOLVE + 3.5), shown("done", SOLVE + 3.8),
              "@keyframes step{0%{transform:rotate(-7deg)}100%{transform:rotate(7deg)}}"]
    names = ("all", "asks", "says", "row", "open", "done")
    css = (f"@media (prefers-reduced-motion:no-preference){{.b,{','.join('.' + name for name in names)}{{animation:{ALL}s ease-in-out infinite}}"
           f"{''.join(f'.{name}{{animation-name:{name}}}' for name in names)}.step{{animation:step .24s ease-in-out infinite alternate}}}}{''.join(style)}")
    photo = base64.b64encode((HERE / "laptop.webp").read_bytes()).decode()
    label = f"Without Found Issues: {' '.join(WITHOUT[1])} With Found Issues: {' '.join(WITH[1])} {SOLVED} fixed, ready to merge."
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size[0]} {size[1]}" width="{size[0]}" height="{size[1]}" role="img" aria-label="{label}">
<style>{css}</style>
<defs><g id="bug" transform="scale({0.285 if wide else 0.245}) translate(-50 -48)"><path d="M45 23Q41 14 34 10M55 23Q59 14 66 10M32 49L19 42M31 60H16M33 71L20 80M68 49L81 42M69 60H84M67 71L80 80" stroke="currentColor" stroke-width="6.5" stroke-linecap="round" fill="none"/><circle cx="50" cy="29" r="10.5" fill="currentColor"/><ellipse cx="50" cy="59" rx="19.5" ry="23.5" fill="currentColor"/><path d="M50 40V82" stroke="{SCREEN}" stroke-width="3.6"/></g>
<filter id="soft" x="-20%" y="-400%" width="140%" height="900%"><feGaussianBlur stdDeviation="6 2.4"/></filter><clipPath id="screen"><rect width="{sw:.1f}" height="{sh:.1f}"/></clipPath>
<g id="laptop"><ellipse cx="{laptop / 2}" cy="{971 * part:.1f}" rx="{740 * part:.1f}" ry="3.4" opacity=".34" filter="url(#soft)"/><image href="data:image/webp;base64,{photo}" width="{laptop}" height="{971 * part:.1f}"/><rect x="{sx:.1f}" y="{sy:.1f}" width="{sw:.1f}" height="{sh:.1f}" fill="{SCREEN}"/></g>
{light.outlines()}{bold.outlines()}{mono.outlines()}</defs>
<g color="{PALE}">{sides[0]}</g>
<g transform="translate({place[0]} {place[1]})">{sides[1]}</g></svg>
'''


if __name__ == "__main__":
    fonts = Font(sys.argv[1], 400, "a"), Font(sys.argv[1], 600, "b"), Font(sys.argv[2], 500, "m")
    for wide, name in ((True, "bugs.svg"), (False, "bugs-narrow.svg")):
        (HERE / name).write_text(picture(wide, *fonts))
        print(name, len((HERE / name).read_bytes()))
