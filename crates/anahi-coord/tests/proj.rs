// SPDX-License-Identifier: GPL-3.0-or-later
//! Contra PROJ. Los valores salen de `datos/generar.py`. El plan pide menos de 1 mm; se exige 0,01 mm.
#![allow(clippy::unwrap_used)]

use anahi_coord::{Geografica, Plana, Utm, a_terreno, factor};

const TOLERANCIA: f64 = 1e-5;

fn filas(texto: &str) -> impl Iterator<Item = Vec<f64>> {
    texto
        .lines()
        .skip(2)
        .map(|l| l.split(',').map(|c| c.parse().unwrap()).collect())
}

fn utm(codigo: f64) -> Utm {
    Utm::desde_epsg(format!("{codigo}").parse().unwrap()).unwrap()
}

fn separacion(a: Plana, b: Plana) -> f64 {
    (a.norte - b.norte).hypot(a.este - b.este)
}

#[test]
fn ida_vuelta_y_escala_como_proj() {
    let mut n = 0;
    for f in filas(include_str!("datos/ida.csv")) {
        let u = utm(f[0]);
        let g = Geografica {
            latitud: f[1],
            longitud: f[2],
        };
        let proj = Plana {
            norte: f[3],
            este: f[4],
        };
        let d = separacion(u.a_plana(g).unwrap(), proj);
        assert!(d < TOLERANCIA, "ida, {d} m: {f:?}");

        // La vuelta parte de PROJ, no de nuestra ida: un error igual en las dos no se cancela.
        // Los puntos a 30° justos pueden pasar el límite por redondeo.
        let borde = Plana {
            este: proj.este - (proj.este - 500_000.0) * 1e-12,
            ..proj
        };
        let v = u.a_geografica(borde).unwrap();
        let sur = (v.latitud - g.latitud).to_radians() * 6.4e6;
        let giro = (v.longitud - g.longitud + 540.0).rem_euclid(360.0) - 180.0;
        let oeste = giro.to_radians() * 6.4e6 * g.latitud.to_radians().cos();
        assert!(sur.hypot(oeste) < TOLERANCIA, "vuelta, {sur} {oeste} m: {f:?}");

        let k = factor(u, borde, 0.0).unwrap().escala;
        assert!((k - f[5]).abs() < 1e-9, "escala {k}: {f:?}");
        n += 1;
    }
    assert_eq!(n, 2 * 19 * 25 + (120 + 24) * 20);
}

#[test]
fn entre_sistemas_como_proj() {
    let mut n = 0;
    for f in filas(include_str!("datos/entre_sistemas.csv")) {
        let p = Plana {
            norte: f[1],
            este: f[2],
        };
        let proj = Plana {
            norte: f[4],
            este: f[5],
        };
        let (a, b) = (utm(f[0]), utm(f[3]));
        let d = separacion(a.convertir(b, p).unwrap(), proj);
        assert!(d < TOLERANCIA, "{d} m: {f:?}");
        let d = separacion(b.convertir(a, proj).unwrap(), p);
        assert!(d < TOLERANCIA, "de vuelta, {d} m: {f:?}");
        n += 1;
    }
    assert_eq!(n, 5 * 7 * 5);
}

/// A altura cero, la distancia corregida es la geodésica sobre el elipsoide.
#[test]
fn distancia_como_la_geodesica() {
    let u = utm(31981.0);
    let mut n = 0;
    for f in filas(include_str!("datos/distancias.csv")) {
        let a = Plana {
            norte: f[0],
            este: f[1],
        };
        let b = Plana {
            norte: f[2],
            este: f[3],
        };
        let d = a_terreno(u, a, b, 0.0).unwrap() - f[4];
        assert!(d.abs() < 1e-4, "{d} m: {f:?}");
        n += 1;
    }
    assert_eq!(n, 12);
}
