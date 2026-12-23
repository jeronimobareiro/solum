# SPDX-License-Identifier: GPL-3.0-or-later
"""Valores de referencia de PROJ para tests/proj.rs.

    pip install pyproj==3.8.0 && python generar.py
"""

import pathlib

import pyproj

AQUI = pathlib.Path(__file__).parent
WGS = [(32600 + z, z, 1) for z in range(1, 61)] + [(32700 + z, z, -1) for z in range(1, 61)]
SIRGAS = (
    [(31954 + z, z, 1) for z in range(11, 23)]
    + [(6210, 23, 1), (6211, 24, 1)]
    + [(31960 + z, z, -1) for z in range(17, 26)]
    + [(5396, 26, -1)]
)


def puntos():
    # Zona 21S con sus vecinas, cada medio grado: cubre Paraguay entero.
    for epsg in (32721, 31981):
        for i in range(19):
            for j in range(25):
                yield epsg, -28 + i / 2, -63 + j / 2
    # Las demás zonas, con pocos puntos cada una, hasta 30° del meridiano central.
    for epsg, zona, signo in WGS + SIRGAS:
        for lat in (0, 12.3456789, 45.6, 79.9):
            for dl in (-30, -3, 0, 1.23456789, 12):
                yield epsg, signo * lat, (zona * 6 - 183 + dl + 180) % 360 - 180


def escribir(nombre, columnas, filas):
    cabecera = f"# pyproj {pyproj.__version__}, PROJ {pyproj.proj_version_str}\n{columnas}\n"
    (AQUI / nombre).write_text(cabecera + "".join(f + "\n" for f in filas))


def ida():
    proyecciones = {}
    for epsg, lat, lon in puntos():
        p = proyecciones.setdefault(epsg, pyproj.Proj(epsg))
        este, norte = p(lon, lat, errcheck=True)
        k = p.get_factors(lon, lat).meridional_scale
        yield f"{epsg},{lat:.9f},{lon:.9f},{norte:.7f},{este:.7f},{k:.12f}"


def entre_sistemas():
    for a, b in ((32721, 31981), (31981, 32721), (32721, 32720), (31981, 31982), (31981, 32722)):
        t = pyproj.Transformer.from_crs(a, b, always_xy=True)
        for norte in range(6_950_000, 7_900_000, 150_000):
            for este in range(150_000, 900_000, 150_000):
                e, n = t.transform(este, norte, errcheck=True)
                yield f"{a},{norte},{este},{b},{n:.7f},{e:.7f}"


def distancias():
    geod = pyproj.Geod(ellps="GRS80")
    p = pyproj.Proj(31981)
    for norte, este in ((7_200_000, 450_000), (7_350_000, 180_000), (6_980_000, 720_000)):
        for dn, de in ((1_000, 0), (0, 1_000), (3_000, -4_000), (-12_000, 9_000)):
            a, b = p(este, norte, inverse=True), p(este + de, norte + dn, inverse=True)
            s = geod.inv(*a, *b)[2]
            yield f"{norte},{este},{norte + dn},{este + de},{s:.7f}"


escribir("ida.csv", "epsg,latitud,longitud,norte,este,escala", ida())
escribir("entre_sistemas.csv", "origen,norte,este,destino,norte,este", entre_sistemas())
escribir("distancias.csv", "norte_a,este_a,norte_b,este_b,geodesica", distancias())
