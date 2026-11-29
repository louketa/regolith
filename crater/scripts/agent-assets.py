#!/usr/bin/env python3
"""Builds the Agent Smith portraits of the Claude dashboard (`assets/agent_<state>.hex`) from the source GIFs.

    scripts/agent-assets.py [--width N] [SOURCE_DIR] [OUT_DIR]      (defaults: 48, ~/Downloads/agent-smith, ../assets)

Format, read by `home_ui/claude.rs`: first line `W H N`, then N frames of H lines of W pixels as `rrggbb`.
The whole frame is kept (no crop: the checkmarks and the hand gesture live near the edges) and scaled to
W x H with the proportion of the source art (H follows the idle GIF, and the four states share one size), so the
terminal only has to shrink it once more.
"""
import os
import sys

from PIL import Image

SOURCES = {
    "idle": "Agent Smith Green Matrix Loop.gif",
    "working": "Animated Agent Smith Typing in the Matrix.gif",
    "completed": "Agent Smith’s Neon Checkmark Victory.gif",
    "attention": "Pixel Agent’s Rising Hand Gesture.gif",
}


def frames(path, size):
    im = Image.open(path)
    for i in range(im.n_frames):
        im.seek(i)
        frame = im.convert("RGBA")
        base = Image.new("RGBA", frame.size, (0, 0, 0, 255))
        base.alpha_composite(frame)
        yield base.convert("RGB").resize(size, Image.LANCZOS)


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    args, width = sys.argv[1:], 48
    if "--width" in args:
        i = args.index("--width")
        width = int(args[i + 1])
        del args[i : i + 2]
    src = os.path.expanduser(args[0]) if args else os.path.expanduser("~/Downloads/agent-smith")
    out = args[1] if len(args) > 1 else os.path.join(here, "..", "assets")
    os.makedirs(out, exist_ok=True)
    idle = os.path.join(src, SOURCES["idle"])
    if not os.path.isfile(idle):
        sys.exit(f"missing {idle}")
    iw, ih = Image.open(idle).size
    W, H = width, max(1, round(width * ih / iw))
    for state, name in SOURCES.items():
        path = os.path.join(src, name)
        if not os.path.isfile(path):
            print(f"{state}: source missing, keeping the current agent_{state}.hex")
            continue
        fs = list(frames(path, (W, H)))
        lines = [f"{W} {H} {len(fs)}"]
        for f in fs:
            px = f.load()
            lines += ["".join("%02x%02x%02x" % px[x, y] for x in range(W)) for y in range(H)]
        with open(os.path.join(out, f"agent_{state}.hex"), "w") as fh:
            fh.write("\n".join(lines) + "\n")
        print(f"{state}: {len(fs)} frames {W}x{H}")


main()
