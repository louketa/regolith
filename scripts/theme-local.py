#!/usr/bin/env python3
"""Partes de arquivos sincronizados que o `theme set` gera por máquina (cada uma tem o seu tema ativo).

    theme-local.py <caminho relativo ao $HOME> <destino> <fonte>

Troca, no destino, a parte gerada pelo tema pela da fonte. O backup.sh usa com fonte = versão do repo (o tema desta
máquina não sobe); o restore.sh usa com fonte = cópia local de antes (o tema da outra máquina não desce). Arquivo fora
da lista, fonte ausente ou sem a parte: não faz nada.
"""
import re
import sys

PARTS = {
    ".config/wtf/config.yml": r"[ ]*# theme:begin.*?# theme:end[^\n]*",
    ".config/pgcli/config": r"(?m)^syntax_style[ ]*=.*$",
}


def main():
    rel, dest, src = sys.argv[1:4]
    pat = PARTS.get(rel)
    if not pat:
        return
    try:
        with open(src, encoding="utf-8") as f:
            theirs = re.search(pat, f.read(), re.S)
        with open(dest, encoding="utf-8") as f:
            text = f.read()
    except OSError:
        return
    if not theirs or not re.search(pat, text, re.S):
        return
    new = re.sub(pat, lambda _: theirs.group(0), text, count=1, flags=re.S)
    if new != text:
        with open(dest, "w", encoding="utf-8") as f:
            f.write(new)


if __name__ == "__main__":
    main()
