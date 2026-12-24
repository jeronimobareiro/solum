#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Arma el instalador de Windows desde Linux, con lo que está en el último commit.
# Hace falta: rustup target add x86_64-pc-windows-gnu; apt install mingw-w64 nsis
# Uso: instalador/windows/armar.sh CARPETA_DE_SALIDA
set -euo pipefail

salida=$(realpath "${1:?falta la carpeta de salida}")
cd "$(dirname "$0")/../.."
destino=x86_64-pc-windows-gnu
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
compilado=${CARGO_TARGET_DIR:-target}/$destino/release
carpeta=$(mktemp -d)
trap 'rm -rf "$carpeta"' EXIT

cargo build --release --locked --target $destino -p solum-app -p solum-consola
cp "$compilado"/solum-app.exe "$compilado"/solum.exe "$carpeta/"
cp LICENSE "$carpeta/LICENSE.txt"
cp crates/solum-app/recursos/OFL.txt "$carpeta/Inter-OFL.txt"
python3 instalador/windows/licencias.py "$carpeta/licencias-de-terceros.txt"
# La GPL pide entregar el código junto con el programa.
git archive --format=zip -o "$carpeta/codigo-fuente.zip" HEAD

for f in ejemplos/*; do
    n=$(basename "$f")
    printf 'SetFileAttributes "$INSTDIR\\ejemplos\\%s" NORMAL\nFile "%s"\nSetFileAttributes "$INSTDIR\\ejemplos\\%s" READONLY\n' \
        "$n" "$PWD/$f" "$n" >>"$carpeta/ejemplos-poner.nsh"
    printf 'SetFileAttributes "$INSTDIR\\ejemplos\\%s" NORMAL\nDelete "$INSTDIR\\ejemplos\\%s"\n' \
        "$n" "$n" >>"$carpeta/ejemplos-sacar.nsh"
done

makensis -V2 -WX -INPUTCHARSET UTF8 "-DVERSION=$version" "-DCARPETA=$carpeta" \
    "-DICONO=$PWD/crates/solum-app/recursos/solum.ico" \
    "-DCOSTADO=$PWD/instalador/windows/costado.bmp" "-DSALIDA=$salida/instalar-solum-$version.exe" instalador/windows/solum.nsi
echo "$salida/instalar-solum-$version.exe"
