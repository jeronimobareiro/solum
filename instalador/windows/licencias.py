# SPDX-License-Identifier: GPL-3.0-or-later
"""Junta las licencias de las bibliotecas que van dentro de Solum para Windows.

Uso: licencias.py SALIDA
"""

import json
import subprocess
import sys
from pathlib import Path

DESTINO = "x86_64-pc-windows-gnu"


def paquetes():
    datos = json.loads(
        subprocess.check_output(["cargo", "metadata", "--format-version=1", "--locked", "--filter-platform", DESTINO])
    )
    por_id = {p["id"]: p for p in datos["packages"]}
    nodos = {n["id"]: n for n in datos["resolve"]["nodes"]}
    pendientes = [i for i in datos["workspace_members"]]
    vistos = set(pendientes)
    while pendientes:
        for d in nodos[pendientes.pop()]["deps"]:
            # Lo que solo hace falta para compilar o probar no va en el programa.
            if any(k["kind"] is None for k in d["dep_kinds"]) and d["pkg"] not in vistos:
                vistos.add(d["pkg"])
                pendientes.append(d["pkg"])
    ajenos = [por_id[i] for i in vistos if i not in datos["workspace_members"]]
    return sorted(ajenos, key=lambda p: (p["name"], p["version"]))


def textos(paquete):
    carpeta = Path(paquete["manifest_path"]).parent
    for f in sorted(carpeta.iterdir()):
        if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")):
            yield f.read_text(encoding="utf-8", errors="replace").strip()


def main():
    lista, quienes = [], {}
    for p in paquetes():
        nombre = f"{p['name']} {p['version']}"
        lista.append(f"{nombre} | {p['license'] or 'ver su texto'} | {p['repository'] or ''}")
        for t in textos(p):
            quienes.setdefault(t, []).append(nombre)
    partes = ["Bibliotecas de terceros incluidas en Solum, con su licencia y su sitio:\n", "\n".join(lista)]
    partes.append("\nLa biblioteca estándar de Rust (MIT OR Apache-2.0) y las de MinGW-w64 también forman parte del programa.")
    for t, de in quienes.items():
        partes.append("\n" + "=" * 80 + "\n" + ", ".join(de) + "\n" + "-" * 80 + "\n" + t)
    Path(sys.argv[1]).write_text("\n".join(partes) + "\n", encoding="utf-8")
    print(f"{len(lista)} bibliotecas, {len(quienes)} textos")


main()
