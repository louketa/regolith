#!/usr/bin/env python3
"""Times the Python and Rust `theme` engines on the same commands, in throwaway worlds
(fake HOME/WINHOME, no tmux reload). Nothing of the real environment is touched.

    scripts/theme-bench.py [--runs 20] [--src ~/repo/regolith/orbit/home/.config/theme] [--rust target/release/theme]
"""
import argparse
import os
import shutil
import statistics
import subprocess
import tempfile
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--runs", type=int, default=20)
    ap.add_argument("--src", default=str(Path.home() / "repo/regolith/orbit/home/.config/theme"), help="engine tree with the Python bin/theme")
    ap.add_argument("--rust", default=str(REPO / "target/release/theme"))
    args = ap.parse_args()
    src, rust = Path(args.src), Path(args.rust)
    if not (src / "bin/theme").exists() or not rust.exists():
        raise SystemExit("precisa do motor Python em --src e do binário Rust em --rust (cargo build --release -p theme-engine)")

    work = Path(tempfile.mkdtemp(prefix="theme-bench."))
    try:
        for w in ("py", "rs"):
            (work / w / ".config").mkdir(parents=True)
            (work / f"{w}-win").mkdir()
            shutil.copytree(src, work / w / ".config/theme", ignore=shutil.ignore_patterns("build", "__pycache__"))
        python_bin = work / "py/.config/theme/bin/theme"

        def run(world, *a):
            env = dict(os.environ, HOME=str(work / world), WINHOME=str(work / f"{world}-win"),
                       THEME_NO_RELOAD="1", THEME_TMUX_SOCKET=str(work / "none"))
            t = time.perf_counter()
            subprocess.run([str(python_bin if world == "py" else rust), *a], env=env,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            return (time.perf_counter() - t) * 1000

        def measure(world, a):
            run(world, "set", "dracula")  # warm state
            xs = [run(world, *a) for _ in range(args.runs)]
            return statistics.median(xs), min(xs)

        print(f"{'comando':<26}{'Python (mediana/min)':>24}{'Rust (mediana/min)':>24}{'ganho':>8}")
        for label, a in [("current (só iniciar)", ("current",)), ("list", ("list",)), ("build <tema>", ("build", "nord")),
                         ("preview <tema>", ("preview", "nord")), ("set <tema> (completo)", ("set", "nord")), ("sync", ("sync",))]:
            p, r = measure("py", a), measure("rs", a)
            print(f"{label:<26}{p[0]:>16.1f} /{p[1]:>5.1f} ms{r[0]:>14.1f} /{r[1]:>5.1f} ms{p[0] / r[0]:>7.1f}x")
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
