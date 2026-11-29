#!/usr/bin/env python3
"""neko-gif: converte um GIF em quadros de texto (braille ou ASCII) para o gato do terminal (neko-live.zsh).

Uso: neko-gif.py arquivo.gif [-o saida.neko] [--mode braille|ascii] [--width 48] [--height 14] [--fps 10]
                 [--invert] [--bg 0..1] [--gain 1.5] [--cut 0.2] [--despeckle 9] [--crop x,y,w,h | --no-trim] [--preview]

Formato de saída (.neko): 1ª linha "LARGURA ALTURA CENTISEGUNDOS_POR_QUADRO"; depois os quadros separados por
form-feed (\\f), cada um com ALTURA linhas de exatamente LARGURA colunas. Sem cores: o player pinta com o tema.

Regras de "tinta": por padrão a tinta é o escuro (gato escuro em fundo claro, como as fotos antigas). Com --invert
a tinta é o claro (fundo escuro). Em GIFs com transparência, a parte transparente vira o fundo.
--durations 3000,200 troca o tempo (ms) de cada quadro do GIF (útil em GIFs de 2 quadros, como um piscar).
"""
import argparse
import os
import sys

import numpy as np
from PIL import Image, ImageFilter, ImageSequence

WORK_MAX = 900  # lado maior (px) usado durante o processamento


def bayer(n):
    m = np.array([[0]])
    while m.shape[0] < n:
        m = np.block([[4 * m, 4 * m + 2], [4 * m + 3, 4 * m + 1]])
    return (m + 0.5) / (n * n)


BAYER = bayer(8)
# bits do braille: (x, y) -> bit
BRAILLE_BITS = np.array([[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]], dtype=np.uint16)
RAMP = " .:-=+*#%@"


def load_frames(path):
    im = Image.open(path)
    frames, durs = [], []
    for fr in ImageSequence.Iterator(im):
        rgba = fr.convert("RGBA")
        scale = WORK_MAX / max(rgba.size)
        if scale < 1:
            rgba = rgba.resize((max(1, int(rgba.width * scale)), max(1, int(rgba.height * scale))), Image.LANCZOS)
        frames.append(rgba)
        durs.append(max(20, fr.info.get("duration", im.info.get("duration", 100))))
    return frames, durs


def resample(frames, durs, fps):
    """Reamostra no tempo para no máximo `fps` quadros por segundo (mantém todos se já for mais lento)."""
    total = sum(durs)
    src_fps = 1000 * len(frames) / total
    # tempos iguais e GIF já mais lento que o limite: nada a fazer; tempos desiguais precisam ir para a grade de fps
    if src_fps <= fps + 0.01 and max(durs) - min(durs) < 1:
        return frames, durs
    step = 1000.0 / fps
    out, outd, t, acc, i = [], [], 0.0, 0.0, 0
    ends = np.cumsum(durs)
    while t < total:
        while i < len(frames) - 1 and ends[i] <= t:
            i += 1
        out.append(frames[i])
        outd.append(step)
        t += step
    return out, outd


def to_arrays(rgba):
    a = np.asarray(rgba, dtype=np.float32) / 255.0
    lum = a[..., :3] @ np.array([0.299, 0.587, 0.114], dtype=np.float32)
    return lum, a[..., 3]


def make_ink(lum, alpha, has_alpha, invert, bg, gain, cut):
    if has_alpha:
        # transparência = fundo: compõe sobre o fundo (branco; preto com --invert) e segue a regra normal
        bg = 0.0 if invert else 1.0
        lum = lum * alpha + bg * (1.0 - alpha)
    if invert:
        ink = np.clip((lum - bg) / max(1.0 - bg, 1e-3), 0, 1)
    else:
        ink = np.clip((bg - lum) / max(bg, 1e-3), 0, 1)
    ink = np.clip(ink * gain, 0, 1)
    ink[ink < cut] = 0
    return ink


def despeckle(ink, size):
    """Mantém só a tinta que está dentro de manchas grossas (tira linhas finas de grade, poeira, ruído)."""
    if size < 3:
        return ink
    size |= 1
    m = Image.fromarray(((ink > 0.25) * 255).astype(np.uint8), "L")
    m = m.filter(ImageFilter.MinFilter(size)).filter(ImageFilter.MaxFilter(size + 4))
    return ink * (np.asarray(m) > 0)


def estimate_bg(lum, invert):
    border = np.concatenate([lum[:4].ravel(), lum[-4:].ravel(), lum[:, :4].ravel(), lum[:, -4:].ravel()])
    return float(np.median(border))


def encode_braille(ink, W, H):
    h4, w2 = H * 4, W * 2
    tile = np.tile(BAYER, (h4 // 8 + 1, w2 // 8 + 1))[:h4, :w2]
    dots = (ink > tile).astype(np.uint16)
    cells = dots.reshape(H, 4, W, 2) * BRAILLE_BITS[None, :, None, :]
    codes = cells.sum(axis=(1, 3))
    rows = []
    for r in range(H):
        rows.append("".join(" " if c == 0 else chr(0x2800 + int(c)) for c in codes[r]))
    return rows


def encode_ascii(ink, W, H):
    idx = np.clip((ink * (len(RAMP) - 1) + 0.5).astype(int), 0, len(RAMP) - 1)
    return ["".join(RAMP[i] for i in row) for row in idx]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("gif")
    ap.add_argument("-o", "--out")
    ap.add_argument("--mode", choices=["braille", "ascii"], default="braille")
    ap.add_argument("--width", type=int, default=48, help="largura em colunas (padrão 48)")
    ap.add_argument("--height", type=int, default=14, help="altura máxima em linhas (padrão 14)")
    ap.add_argument("--fps", type=float, default=10, help="máximo de quadros por segundo (padrão 10)")
    ap.add_argument("--invert", action="store_true", help="tinta = claro (para GIFs de fundo escuro)")
    ap.add_argument("--bg", type=float, help="nível do fundo 0..1 (padrão: estimado pelas bordas)")
    ap.add_argument("--gain", type=float, default=1.5, help="contraste da tinta (padrão 1.5)")
    ap.add_argument("--cut", type=float, default=0.2, help="abaixo disso vira fundo (tira linhas/grades fracas)")
    ap.add_argument("--despeckle", type=int, default=9, help="tamanho (px) mínimo das manchas; 0 desliga (padrão 9)")
    ap.add_argument("--crop", help="x,y,w,h em pixels do GIF original redimensionado (desliga o corte automático)")
    ap.add_argument("--no-trim", action="store_true", help="não corta as margens vazias automaticamente")
    ap.add_argument("--durations", help="tempo em ms de cada quadro do GIF, separado por vírgula (ex.: 3000,200)")
    ap.add_argument("--max-frames", type=int, default=120)
    ap.add_argument("--preview", action="store_true", help="mostra o primeiro quadro no terminal")
    args = ap.parse_args()

    frames, durs = load_frames(args.gif)
    if args.durations:
        custom = [max(20, int(v)) for v in args.durations.split(",")]
        durs = [custom[i % len(custom)] for i in range(len(frames))]
    frames, durs = resample(frames, durs, args.fps)
    frames, durs = frames[: args.max_frames], durs[: args.max_frames]
    arrs = [to_arrays(f) for f in frames]
    has_alpha = any(a.min() < 0.98 for _, a in arrs)
    bg = args.bg if args.bg is not None else estimate_bg(arrs[0][0], args.invert)

    inks = [despeckle(make_ink(l, a, has_alpha, args.invert, bg, args.gain, args.cut), args.despeckle) for l, a in arrs]
    hh, ww = inks[0].shape

    # corte: manual ou união das caixas com tinta em todos os quadros
    if args.crop:
        x, y, w, h = (int(v) for v in args.crop.split(","))
        box = (x, y, x + w, y + h)
    elif args.no_trim:
        box = (0, 0, ww, hh)
    else:
        union = np.zeros((hh, ww), bool)
        for ink in inks:
            union |= ink > 0.3
        ys, xs = np.where(union)
        if len(xs) < 10:
            box = (0, 0, ww, hh)
        else:
            mx, my = int(0.02 * ww), int(0.02 * hh)
            box = (max(0, xs.min() - mx), max(0, ys.min() - my), min(ww, xs.max() + 1 + mx), min(hh, ys.max() + 1 + my))
    cw, ch = box[2] - box[0], box[3] - box[1]

    # dimensões em células. braille: ponto ~quadrado (célula = 2x4 pontos); ascii: célula ~1x2
    vert = 2.0 if args.mode == "braille" else 2.0  # linhas = largura * (ch/cw) / vert (cada célula tem ~1:2)
    W = args.width
    H = max(1, round(W * ch / cw / vert))
    if H > args.height:
        H = args.height
        W = max(4, int(H * vert * cw / ch))
    px = (W * 2, H * 4) if args.mode == "braille" else (W, H)

    out_frames = []
    for (lum, alpha), ink0 in zip(arrs, inks):
        ink_img = Image.fromarray((ink0 * 255).astype(np.uint8), "L").crop(box)
        small = np.asarray(ink_img.resize(px, Image.LANCZOS), dtype=np.float32) / 255.0
        rows = encode_braille(small, W, H) if args.mode == "braille" else encode_ascii(small, W, H)
        out_frames.append("\n".join(rows))

    cs = max(4, int(round(float(np.mean(durs)) / 10)))
    out = args.out or os.path.join(os.path.dirname(os.path.abspath(__file__)), "gifs",
                                   os.path.splitext(os.path.basename(args.gif))[0] + ".neko")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with open(out, "w", encoding="utf-8") as f:
        f.write(f"{W} {H} {cs}\n" + "\f".join(out_frames))
    print(f"{out}: {len(out_frames)} quadros, {W}x{H} colunas, {100 / cs:.1f} fps ({args.mode})", file=sys.stderr)
    if args.preview:
        print(out_frames[0])


if __name__ == "__main__":
    main()
