#!/usr/bin/env python3
"""Reserved words of the dictation, for a tmux popup: any key closes it."""
import json
import sys
import termios
import tty
from pathlib import Path

MOD = Path(__file__).resolve().parent
OWN = Path.home() / ".config/regolith/configuracoes"


def load(shipped, own):
    data = json.loads(shipped.read_text(encoding="utf-8"))
    try:
        data.update(json.loads((OWN / own).read_text(encoding="utf-8")))
    except (OSError, ValueError):
        pass
    return data


words = load(MOD / "ditado.json", "ditado.json")
mic = load(MOD / "ouvido/ouvido.json", "ouvido.json")
text = json.loads((MOD / "ajuda.json").read_text(encoding="utf-8"))

print()
for kind, what in text["linhas"]:
    said = text["novo"] if kind == "next" else words.get(kind, [])
    print(f"  {' · '.join(said):<44} {what}")
print(f'\n  Microfone: "{mic["gravar"]}" dita, "{mic["enviar"]}" envia, "{mic["anotar"]}" anota no Bloco de Notas.')

if sys.stdin.isatty():
    print("\n  qualquer tecla fecha ", end="", flush=True)
    saved = termios.tcgetattr(sys.stdin)
    try:
        tty.setcbreak(sys.stdin)
        sys.stdin.read(1)
    finally:
        termios.tcsetattr(sys.stdin, termios.TCSADRAIN, saved)
