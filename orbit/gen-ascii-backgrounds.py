#!/usr/bin/env python3
"""Plano de fundo "logo do Arch em ASCII" do terminal, um por tema: windows/.wezterm_bg/ascii/<tema>.png.

O logo (o mesmo do neofetch) é desenhado linha a linha num degradê da paleta (accent1 -> magenta, ou accent2
se as duas forem parecidas) sobre a cor de fundo do tema. As imagens ficam no repositório, como as da arte
(`gen-backgrounds.sh` chama este script): o WezTerm só escolhe o arquivo na hora da troca.

  ./gen-ascii-backgrounds.py            # todos os temas
  ./gen-ascii-backgrounds.py nord ...   # só estes
"""
import sys
import tomllib
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parent
PALETTES = ROOT / "home/.config/theme/palettes"
OUT = ROOT / "windows/.wezterm_bg/ascii"
FONT = "/usr/share/fonts/TTF/JetBrainsMono-Bold.ttf"
SIZE = (1920, 1080)
FONT_PX, LINE_PX = 23, 26
BLUR = 1.5  # raio do desfoque gaussiano (px); 0 = nítido

ARCH = r"""
                   -`
                  .o+`
                 `ooo/
                `+oooo:
               `+oooooo:
               -+oooooo+:
             `/:-:++oooo+:
            `/++++/+++++++:
           `/++++++++++++++:
          `/+++ooooooooooooo/`
         ./ooosssso++osssssso+`
        .oossssso-````/ossssss+`
       -osssssso.      :ssssssso.
      :osssssss/        osssso+++.
     /ossssssss/        +ssssooo/-
   `/ossssso+/:-        -:/+osssso+-
  `+sso+:-`                 `.-/+oso:
 `++:.                           `-/+/
 .`                                 `/
""".strip("\n").splitlines()


def rgb(h):
    h = h.lstrip("#")
    return tuple(int(h[i:i + 2], 16) for i in (0, 2, 4))


def mix(a, b, t):
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


def dist(a, b):
    return sum((x - y) ** 2 for x, y in zip(a, b)) ** 0.5


def render(palette):
    with open(palette, "rb") as f:
        c = tomllib.load(f)["colors"]
    top, bottom = rgb(c["accent1"]), rgb(c["magenta"])
    if dist(top, bottom) < 60:
        bottom = rgb(c["accent2"])
    img = Image.new("RGB", SIZE, rgb(c["bg"]))
    draw = ImageDraw.Draw(img)
    font = ImageFont.truetype(FONT, FONT_PX)
    cw = font.getlength("M")
    x0 = (SIZE[0] - max(len(l) for l in ARCH) * cw) / 2
    y0 = (SIZE[1] - len(ARCH) * LINE_PX) / 2
    for i, line in enumerate(ARCH):
        color = mix(top, bottom, i / (len(ARCH) - 1))
        for j, ch in enumerate(line):
            if ch != " ":
                draw.text((x0 + j * cw, y0 + i * LINE_PX), ch, font=font, fill=color)
    if BLUR:
        img = img.filter(ImageFilter.GaussianBlur(BLUR))
    OUT.mkdir(parents=True, exist_ok=True)
    img.save(OUT / f"{palette.stem}.png", optimize=True)
    print(f"{palette.stem}  ascii")


names = sys.argv[1:] or [p.stem for p in sorted(PALETTES.glob("*.toml"))]
for n in names:
    render(PALETTES / f"{n}.toml")
