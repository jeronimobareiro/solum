// SPDX-License-Identifier: GPL-3.0-or-later
//! En un cono y en un valle el agua va por donde dice la teoría.
#![allow(clippy::unwrap_used)]

use anahi_geom::{Agua, Fin, Punto, Tin};

fn tin(v: &[[f64; 3]], breaklines: &[Vec<Punto>]) -> Tin {
    let v: Vec<Punto> = v.iter().map(|[x, y, z]| Punto { x: *x, y: *y, z: *z }).collect();
    Tin::nuevo(&v, breaklines).unwrap().0
}

/// Anillos de un cono con la punta en el centro. `signo` −1 es un cerro y 1 un pozo.
fn cono(signo: f64) -> Tin {
    let mut v = vec![[0.0, 0.0, 50.0]];
    for r in 1..=20 {
        for k in 0..72 {
            let (s, c) = (f64::from(k) * 5.0 + f64::from(r % 2) * 2.5).to_radians().sin_cos();
            let r = f64::from(r) * 5.0;
            v.push([r * c, r * s, 50.0 + signo * 0.2 * r]);
        }
    }
    tin(&v, &[])
}

#[test]
fn en_un_cono_baja_derecho() {
    let t = cono(-1.0);
    let a = Agua::nueva(&t);
    for g in [10.0_f64, 77.0, 201.3, 340.0] {
        let (s, c) = g.to_radians().sin_cos();
        let r = a.gota([12.0 * c, 12.0 * s]).unwrap();
        assert_eq!(r.fin, Fin::Borde);
        let u = r.puntos.last().unwrap();
        assert!(u.x.hypot(u.y) > 99.0);
        // Todos los puntos siguen sobre el mismo radio, con lo que permite un cono hecho de caras planas.
        let peor = r.puntos.iter().map(|p| (p.x * s - p.y * c).abs()).fold(0.0, f64::max);
        assert!(peor < 5.0, "{g}: {peor}");
        assert!(r.puntos.windows(2).all(|w| w[1].z < w[0].z + 1e-9));
    }
    // Dado vuelta, todo termina en la punta, y la cuenca es el terreno entero.
    let t = cono(1.0);
    let a = Agua::nueva(&t);
    let r = a.gota([63.0, -41.0]).unwrap();
    assert_eq!((r.fin, r.puntos.last().unwrap().z), (Fin::Pozo, 50.0));
    let c = a.cuenca([1.0, 0.7], 0.0).unwrap();
    assert_eq!((c.salida.x, c.salida.y), (0.0, 0.0));
    assert!((c.area / t.estadisticas().area - 1.0).abs() < 1e-3, "{}", c.area);
    assert!((c.cauce.len() > 10) && a.gota([1e4, 0.0]).is_none());
}

/// Valle recto con laderas al 20 % y fondo al 5 % bajando hacia el sur.
#[test]
fn en_un_valle_junta_lo_de_arriba() {
    let z = |x: f64, y: f64| 100.0 + 0.2 * x.abs() + 0.05 * y;
    let mut v = Vec::new();
    for i in -10..=10 {
        for j in 0..=40 {
            let (x, y) = (f64::from(i) * 5.0, f64::from(j) * 5.0);
            v.push([x, y, z(x, y)]);
        }
    }
    let fondo = (0..=40).map(|j| f64::from(j) * 5.0).map(|y| Punto {
        x: 0.0,
        y,
        z: z(0.0, y),
    });
    let t = tin(&v, &[fondo.collect()]);
    let a = Agua::nueva(&t);
    // Desde (30, 160): baja 0,05 al sur por cada 0,2 hacia el fondo. Llega en y = 160 − 30/4.
    let r = a.gota([30.0, 160.0]).unwrap();
    assert_eq!(r.fin, Fin::Borde);
    let llega = r.puntos.iter().find(|p| p.x.abs() < 1e-9).unwrap();
    assert!((llega.y - 152.5).abs() <= 5.0, "{llega:?}");
    let recta = r.puntos.iter().filter(|p| p.x > 1e-9);
    assert!(recta.clone().count() > 3 && recta.clone().all(|p| (p.y - 160.0 - (p.x - 30.0) / 4.0).abs() < 1e-6));
    assert!(r.puntos.last().unwrap().x.abs() < 1e-9 && r.puntos.last().unwrap().y.abs() < 1e-9);
    // Todo lo que llega al fondo aguas arriba de y = 60: de cada lado, un trapecio con y > 60 + x/4.
    let c = a.cuenca([0.5, 61.0], 0.0).unwrap();
    assert_eq!((c.salida.x, c.salida.y), (0.0, 60.0));
    // Tocando la ladera cerca del fondo, toma el fondo.
    let cerca = a.cuenca([4.0, 58.0], 6.0).unwrap();
    assert_eq!((cerca.salida.x, cerca.salida.y), (0.0, 55.0));
    let teorica = 2.0 * 50.0 * (140.0 + 140.0 - 12.5) / 2.0;
    assert!((c.area / teorica - 1.0).abs() < 0.01, "{} {teorica}", c.area);
    // El más largo sale de la esquina de arriba: 50 m en diagonal y el resto por el fondo.
    let largo: f64 = c
        .cauce
        .windows(2)
        .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
        .sum();
    let teorico = 50.0_f64.hypot(12.5) + 140.0 - 12.5;
    // Las muestras están un poco adentro de cada triángulo de 5 m.
    assert!(largo <= teorico && largo > 0.99 * teorico, "{largo} {teorico}");
}

#[test]
fn en_un_llano_se_detiene() {
    let t = tin(
        &[[0.0, 0.0, 5.0], [10.0, 0.0, 5.0], [0.0, 10.0, 5.0], [10.0, 10.0, 5.0]],
        &[],
    );
    let a = Agua::nueva(&t);
    assert_eq!(a.gota([3.0, 4.0]).unwrap().fin, Fin::Llano);
    assert!(a.cuenca([3.0, 4.0], 0.0).is_none());
}
