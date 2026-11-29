#!/usr/bin/env python3
"""Turns `tmux capture-pane -e -p -N` output into an SVG screenshot (window chrome included).

    tmux capture-pane -t sess -e -p -N | ansi2svg.py --cols 112 --rows 32 --title hub out.svg

Colors the program sets explicitly (truecolor / 256) are kept; the terminal's default
foreground/background and the 16 base colors come from the palette below.
"""
import argparse
import re
import sys
from xml.sax.saxutils import escape

BG, FG = "#1e1e2e", "#cdd6f4"
BASE16 = [
    "#45475a", "#f38ba8", "#a6e3a1", "#f9e2af", "#89b4fa", "#f5c2e7", "#94e2d5", "#bac2de",
    "#585b70", "#f38ba8", "#a6e3a1", "#f9e2af", "#89b4fa", "#f5c2e7", "#94e2d5", "#a6adc8",
]
CELL_W, CELL_H, FONT = 9.03, 18.0, 15
PAD_X, PAD_TOP, PAD_BOTTOM, TITLE_H = 16, 12, 16, 34
# box drawing: char -> (directions, heavy); `r` after a direction set marks a rounded corner
_L = {"─": "lr", "│": "ud", "┌": "rd", "┐": "ld", "└": "ru", "┘": "lu", "├": "udr", "┤": "udl", "┬": "lrd", "┴": "lru", "┼": "lrud"}
_H = {"━": "lr", "┃": "ud", "┏": "rd", "┓": "ld", "┗": "ru", "┛": "lu", "┣": "udr", "┫": "udl", "┳": "lrd", "┻": "lru", "╋": "lrud",
      "═": "lr", "║": "ud", "╔": "rd", "╗": "ld", "╚": "ru", "╝": "lu", "╠": "udr", "╣": "udl", "╦": "lrd", "╩": "lru", "╬": "lrud"}
_R = {"╭": "rd", "╮": "ld", "╰": "ru", "╯": "lu"}
BOX = {**{c: (d, False, False) for c, d in _L.items()}, **{c: (d, True, False) for c, d in _H.items()}, **{c: (d, False, True) for c, d in _R.items()}}
# block elements: char -> (x0, y0, x1, y1) fractions of the cell, plus opacity
BLOCKS = {"█": (0, 0, 1, 1, 1), "▌": (0, 0, .5, 1, 1), "▐": (.5, 0, 1, 1, 1), "▀": (0, 0, 1, .5, 1), "▄": (0, .5, 1, 1, 1),
          "░": (0, 0, 1, 1, .25), "▒": (0, 0, 1, 1, .5), "▓": (0, 0, 1, 1, .75)}

SGR = re.compile(r"\x1b\[([0-9;:]*)m")


def indexed(n):
    if n < 16:
        return BASE16[n]
    if n < 232:
        n -= 16
        steps = [0, 95, 135, 175, 215, 255]
        return "#%02x%02x%02x" % (steps[n // 36], steps[(n // 6) % 6], steps[n % 6])
    v = 8 + (n - 232) * 10
    return "#%02x%02x%02x" % (v, v, v)


class Style:
    def __init__(self):
        self.reset()

    def reset(self):
        self.fg = self.bg = None
        self.bold = self.italic = self.underline = self.reverse = self.dim = False

    def key(self):
        return (self.fg, self.bg, self.bold, self.italic, self.underline, self.reverse, self.dim)

    def apply(self, params):
        p = [int(x) if x else 0 for x in re.split(r"[;:]", params)] if params else [0]
        i = 0
        while i < len(p):
            c = p[i]
            if c == 0:
                self.reset()
            elif c == 1:
                self.bold = True
            elif c == 2:
                self.dim = True
            elif c == 3:
                self.italic = True
            elif c == 4:
                self.underline = True
            elif c == 7:
                self.reverse = True
            elif c == 22:
                self.bold = self.dim = False
            elif c == 23:
                self.italic = False
            elif c == 24:
                self.underline = False
            elif c == 27:
                self.reverse = False
            elif 30 <= c <= 37:
                self.fg = BASE16[c - 30]
            elif c == 39:
                self.fg = None
            elif 40 <= c <= 47:
                self.bg = BASE16[c - 40]
            elif c == 49:
                self.bg = None
            elif 90 <= c <= 97:
                self.fg = BASE16[c - 90 + 8]
            elif 100 <= c <= 107:
                self.bg = BASE16[c - 100 + 8]
            elif c in (38, 48) and i + 1 < len(p):
                target = "fg" if c == 38 else "bg"
                if p[i + 1] == 5 and i + 2 < len(p):
                    setattr(self, target, indexed(p[i + 2]))
                    i += 2
                elif p[i + 1] == 2 and i + 4 < len(p):
                    setattr(self, target, "#%02x%02x%02x" % tuple(p[i + 2:i + 5]))
                    i += 4
            i += 1


def parse_line(line, cols):
    """-> list of (char, style key) of exactly `cols` cells."""
    style, cells, pos = Style(), [], 0
    while pos < len(line):
        m = SGR.match(line, pos)
        if m:
            style.apply(m.group(1))
            pos = m.end()
            continue
        if line[pos] == "\x1b":  # any other escape: skip the sequence
            m = re.compile(r"\x1b\[[0-9;?]*[A-Za-z]").match(line, pos)
            pos = m.end() if m else pos + 1
            continue
        cells.append((line[pos], style.key()))
        pos += 1
    blank = Style().key()
    cells = cells[:cols] + [(" ", blank)] * (cols - len(cells))
    return cells


def runs(cells):
    out, start = [], 0
    for i in range(1, len(cells) + 1):
        if i == len(cells) or cells[i][1] != cells[start][1]:
            out.append((start, i, cells[start][1], "".join(c for c, _ in cells[start:i])))
            start = i
    return out


def box_shape(ch, x, y, color):
    """SVG for one box-drawing / block-element cell, or None for ordinary text."""
    cx, cy = x + CELL_W / 2, y + CELL_H / 2
    if ch in BLOCKS:
        x0, y0, x1, y1, op = BLOCKS[ch]
        return (f'<rect x="{x + x0 * CELL_W:.1f}" y="{y + y0 * CELL_H:.1f}" width="{(x1 - x0) * CELL_W + .4:.1f}" '
                f'height="{(y1 - y0) * CELL_H + .4:.1f}" fill="{color}" opacity="{op}"/>')
    if ch not in BOX:
        return None
    dirs, heavy, rounded = BOX[ch]
    w = 2.4 if heavy else 1.3
    ends = {"l": (x, cy), "r": (x + CELL_W + .4, cy), "u": (cx, y), "d": (cx, y + CELL_H + .4)}
    if rounded:
        r = 5
        # arc from the vertical edge to the horizontal one, control point at the cell center
        horiz = ends["r"] if "r" in dirs else ends["l"]
        vert = ends["d"] if "d" in dirs else ends["u"]
        hx = cx + (r if "r" in dirs else -r)
        vy = cy + (r if "d" in dirs else -r)
        return (f'<path d="M{vert[0]:.1f},{vert[1]:.1f} L{cx:.1f},{vy:.1f} Q{cx:.1f},{cy:.1f} {hx:.1f},{cy:.1f} L{horiz[0]:.1f},{horiz[1]:.1f}" '
                f'stroke="{color}" stroke-width="{w}" fill="none"/>')
    parts = " ".join(f"M{cx:.1f},{cy:.1f} L{ends[d][0]:.1f},{ends[d][1]:.1f}" for d in dirs)
    return f'<path d="{parts}" stroke="{color}" stroke-width="{w}" fill="none" shape-rendering="crispEdges"/>'


def render(lines, cols, rows, title):
    lines = (lines + [""] * rows)[:rows]
    width = round(PAD_X * 2 + cols * CELL_W)
    height = round(TITLE_H + PAD_TOP + rows * CELL_H + PAD_BOTTOM)
    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">',
        f'<rect width="{width}" height="{height}" rx="10" fill="{BG}"/>',
        f'<rect width="{width}" height="{TITLE_H}" rx="10" fill="#181825"/>',
        f'<rect y="{TITLE_H - 10}" width="{width}" height="10" fill="#181825"/>',
        '<circle cx="20" cy="17" r="6" fill="#f38ba8"/><circle cx="40" cy="17" r="6" fill="#f9e2af"/><circle cx="60" cy="17" r="6" fill="#a6e3a1"/>',
        f'<text x="{width / 2}" y="22" text-anchor="middle" font-family="DejaVu Sans Mono, monospace" font-size="12" fill="#a6adc8">{escape(title)}</text>',
        f'<g font-family="DejaVu Sans Mono, Menlo, Consolas, monospace" font-size="{FONT}" xml:space="preserve">',
    ]
    texts = []
    for r, line in enumerate(lines):
        y0 = TITLE_H + PAD_TOP + r * CELL_H
        for a, b, key, text in runs(parse_line(line, cols)):
            fg, bg, bold, italic, underline, reverse, dim = key
            fg_c, bg_c = fg or FG, bg
            if reverse:
                fg_c, bg_c = (bg or BG), (fg or FG)
            x = PAD_X + a * CELL_W
            w = (b - a) * CELL_W
            if bg_c:
                out.append(f'<rect x="{x:.1f}" y="{y0:.1f}" width="{w + 0.6:.1f}" height="{CELL_H + 0.6:.1f}" fill="{bg_c}"/>')
            shapes = [box_shape(ch, x + i * CELL_W, y0, fg_c) for i, ch in enumerate(text)]
            texts.extend(sh for sh in shapes if sh)
            text = "".join(" " if sh else ch for ch, sh in zip(text, shapes))
            if text.strip():
                attrs = f'x="{x:.1f}" y="{y0 + CELL_H - 5:.1f}" textLength="{w:.1f}" lengthAdjust="spacing" fill="{fg_c}"'
                if bold:
                    attrs += ' font-weight="bold"'
                if italic:
                    attrs += ' font-style="italic"'
                if underline:
                    attrs += ' text-decoration="underline"'
                if dim:
                    attrs += ' opacity="0.6"'
                texts.append(f"<text {attrs}>{escape(text)}</text>")
    out += texts + ["</g>", "</svg>"]
    return "\n".join(out)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cols", type=int, required=True)
    ap.add_argument("--rows", type=int, required=True)
    ap.add_argument("--title", default="hub")
    ap.add_argument("out")
    args = ap.parse_args()
    lines = sys.stdin.read().split("\n")
    with open(args.out, "w", encoding="utf-8") as f:
        f.write(render(lines, args.cols, args.rows, args.title))


if __name__ == "__main__":
    main()
