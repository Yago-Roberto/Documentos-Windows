#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Yago Roberto Reis Costa
"""Junta num arquivo só as licenças de tudo que vai dentro do programa. Uso: licencas.py saida.txt

Lê as dependências que o Cargo usa no Windows e copia os arquivos de licença que vêm no código de cada uma."""
import json
import pathlib
import re
import subprocess
import sys

ALVO = "x86_64-pc-windows-msvc"
NOMES = re.compile(r"^(licen[cs]e|copying|copyright|notice|ofl|unlicense|ftl|authors)", re.I)
# Partes do MuPDF e do FLTK que não são compiladas aqui
FORA = {"curl", "freeglut", "leptonica", "tesseract", "zint", "zxing-cpp", "documentation", "fluid", "libdecor", "test", "tests", "examples",
        "mupdf-sys", "docs-src", "builds", "plugins", "utils", "contrib", "subprojects"}

raiz = pathlib.Path(__file__).resolve().parent.parent
meta = json.loads(subprocess.run(
    ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", ALVO, "--features", "documentos/gui"],
    cwd=raiz, check=True, capture_output=True).stdout)
pacotes = {p["id"]: p for p in meta["packages"]}
nos = {n["id"]: n for n in meta["resolve"]["nodes"]}


def usados(inicio):
    """Só o que entra no programa: ferramentas de compilação e de teste ficam de fora."""
    vistos, fila = set(), [inicio]
    while fila:
        i = fila.pop()
        if i in vistos:
            continue
        vistos.add(i)
        fila += [d["pkg"] for d in nos[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    return vistos


def textos(pasta):
    for p in sorted(pasta.rglob("*")):
        dentro = p.relative_to(pasta)
        # O libjpeg traz a licença dentro do README
        vale = NOMES.match(p.name) or p.parent.name == "libjpeg" and p.name == "README"
        if p.is_file() and vale and p.suffix not in {".fl", ".dox", ".rs", ".c", ".h", ".html"} and not FORA & set(dentro.parts[:-1]):
            yield dentro.as_posix(), p.read_text(encoding="utf-8", errors="replace").strip()


app = next(p for p in meta["packages"] if p["name"] == "documentos")
lista, blocos, sem = [], {}, []
for i in sorted(usados(app["id"]), key=lambda i: (pacotes[i]["name"], pacotes[i]["version"])):
    p = pacotes[i]
    if p["source"] is None:
        continue
    nome = f"{p['name']} {p['version']}"
    lista.append(f"{nome}: {p['license'] or 'ver o texto'}. {p['repository'] or ''}".strip())
    achou = False
    for onde, t in textos(pathlib.Path(p["manifest_path"]).parent):
        achou = True
        blocos.setdefault(t, []).append(f"{nome}, {onde}")
    if not achou:
        sem.append((nome, p["license"], ", ".join(p["authors"])))

motores = raiz / "motores"
for f, quem in (("LICENSE", "ONNX Runtime"), ("ThirdPartyNotices.txt", "ONNX Runtime, componentes de outros autores")):
    blocos.setdefault((motores / f).read_text(encoding="utf-8", errors="replace").strip(), []).append(quem)

blocos.setdefault((raiz / "app/icones/LICENSE").read_text(encoding="utf-8").strip(), []).append("Fluent UI System Icons, da Microsoft")

if "--faltam" in sys.argv:
    print(*sem, sep="\n")
    sys.exit()

risca = "=" * 100
with open(sys.argv[1], "w", encoding="utf-8", newline="\r\n") as f:
    f.write("Licenças dos componentes do Documentos para Windows\n\n")
    f.write("O programa é GPL-3.0-or-later e inclui o MuPDF e o heic, que são AGPL-3.0. O código completo está em\n")
    f.write("https://github.com/Yago-Roberto/Documentos-Windows\n\nModelos de reconhecimento de texto PP-OCRv6, da PaddlePaddle: Apache-2.0.\n\n")
    f.write("\n".join(lista) + "\n\n")
    if sem:
        f.write("Estes componentes não trazem o texto da licença no código. Valem os textos das licenças de mesmo nome, abaixo:\n")
        f.write("\n".join(f"{n}: {l}. {a}".rstrip() for n, l, a in sem) + "\n\n")
    for t, quem in blocos.items():
        f.write(f"{risca}\n{'; '.join(quem)}\n{risca}\n\n{t}\n\n")
print(f"{len(lista)} componentes, {len(blocos)} textos, {len(sem)} sem texto próprio")
