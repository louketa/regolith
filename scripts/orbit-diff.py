"""Resumo do modo seco do backup.sh: compara orbit/ (como está) com o que o backup geraria (diretório temporário).
Uso: orbit-diff.py <orbit> <gerado>. Lê a saída de `diff -rq <orbit> <gerado>` no stdin e agrupa por área."""
import collections
import os
import re
import sys

src, out = sys.argv[1:3]
areas = collections.defaultdict(lambda: {"novo": [], "alterado": [], "removido": []})


def area(path, base):
    rel = path[len(base):].lstrip("/")
    return (rel.split("/", 1)[0] if "/" in rel else "(raiz)"), rel


for line in sys.stdin:
    line = line.rstrip("\n")
    m = re.match(r"Only in (.+?): (.+)$", line)
    if m:
        p = m.group(1) + "/" + m.group(2)
        base, kind = (out, "novo") if p.startswith(out) else (src, "removido")
        # pasta inteira nova/removida: lista os arquivos dela (pasta vazia não conta, o git não a versiona)
        paths = [os.path.join(d, f) for d, _, fs in os.walk(p) for f in fs] if os.path.isdir(p) else [p]
        for q in paths:
            a, rel = area(q, base)
            areas[a][kind].append(rel)
        continue
    m = re.match(r"Files (.+?) and (.+?) differ$", line)
    if m:
        a, rel = area(m.group(1), src)
        areas[a]["alterado"].append(rel)

if not areas:
    print("sem diferenças: orbit/ já está igual ao que este backup geraria")
sinal = {"removido": "-", "alterado": "~", "novo": "+"}
for a in sorted(areas):
    c = areas[a]
    print("%-10s novo %-3d alterado %-3d REMOVIDO %-3d" % (a + "/", len(c["novo"]), len(c["alterado"]), len(c["removido"])))
    for k in ("removido", "alterado", "novo"):
        for rel in c[k][:12]:
            print("    %s %s" % (sinal[k], rel))
        if len(c[k]) > 12:
            print("    ... e mais %d (%s)" % (len(c[k]) - 12, k))
