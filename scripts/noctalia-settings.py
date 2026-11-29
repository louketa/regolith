#!/usr/bin/env python3
"""Settings do noctalia (~/.local/state/noctalia/settings.toml) entre o $HOME e o repositório.

O `theme set` reescreve [theme] e [wallpaper*] a cada troca de tema, e cada máquina tem um tema ativo diferente: essas
seções nunca vão para o repo. O resto (switcher, lockscreen, barra...) é configuração de verdade e vai.

  noctalia-settings.py export <settings.toml> <saida>   grava o arquivo sem [theme] e [wallpaper*]
  noctalia-settings.py merge  <semente> <settings.toml> aplica a semente e preserva [theme]/[wallpaper*] do destino
"""
import os
import re
import sys

LOCAL = ("theme", "wallpaper")  # primeiro segmento do cabeçalho das seções que pertencem à máquina
HEADER = re.compile(r"^\s*\[\[?\s*([^\]\s.]+)")


def blocks(text):
    """Divide em (seção, linhas): a seção é None antes do primeiro cabeçalho."""
    out, cur, name = [], [], None
    for line in text.splitlines(keepends=True):
        m = HEADER.match(line)
        if m:
            out.append((name, cur))
            cur, name = [], m.group(1)
        cur.append(line)
    out.append((name, cur))
    return out


def pick(text, local):
    return "".join("".join(b) for n, b in blocks(text) if (n in LOCAL) == local)


def write(path, text):
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    tmp = path + ".tmp"
    with open(tmp, "w") as f:
        f.write(text)
    os.replace(tmp, path)


def main(argv):
    if len(argv) != 4 or argv[1] not in ("export", "merge"):
        sys.exit(__doc__)
    if argv[1] == "export":
        write(argv[3], pick(open(argv[2]).read(), local=False))
    else:
        seed = pick(open(argv[2]).read(), local=False)
        dst = argv[3]
        keep = pick(open(dst).read(), local=True) if os.path.exists(dst) else ""
        write(dst, seed.rstrip("\n") + "\n" + ("\n" + keep if keep else ""))


main(sys.argv)
