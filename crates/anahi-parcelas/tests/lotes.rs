// SPDX-License-Identifier: GPL-3.0-or-later
#![allow(clippy::unwrap_used)]

use std::f64::consts::FRAC_PI_2;

use anahi_parcelas::{Loteo, Pedido, Red, Reparto, area, centro};

fn cerca(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() < tol, "{a} no es {b}");
}

/// Manzana de 100 por 60, girada y lejos del origen, como en la vida real.
fn girada(v: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let (s, c) = 0.35_f64.sin_cos();
    (v.iter())
        .map(|[x, y]| [800.0 + x * c - y * s, 300.0 + x * s + y * c])
        .collect()
}

fn manzana() -> Red {
    let mut r = Red::default();
    r.agregar(&girada(&[[0.0, 0.0], [100.0, 0.0], [100.0, 60.0], [0.0, 60.0]]))
        .unwrap();
    r
}

fn todos(l: Loteo) -> Vec<usize> {
    l.nuevos.into_iter().chain(l.fondo).collect()
}

const PEDIDO: Pedido = Pedido {
    frente: 12.0,
    area: 360.0,
    fondo: Some(30.0),
    angulo: FRAC_PI_2,
    reparto: Reparto::AlFinal,
};

#[test]
fn loteo_con_lo_minimo() {
    let mut r = manzana();
    let v = todos(r.lotear(0, 0, &PEDIDO).unwrap());
    // 100 m dan ocho de 12 por 30, el último de 16, y atrás quedan 100 por 30.
    assert_eq!(v.len(), 9);
    for i in &v[..7] {
        cerca(r.area(*i), 360.0, 1e-6);
        assert_eq!(r.lados(*i).len(), 4);
    }
    cerca(r.area(v[7]), 480.0, 1e-6);
    cerca(r.area(v[8]), 3000.0, 1e-6);
    cerca(r.total(), 6000.0, 1e-6);
    // Repartido, los ocho son iguales.
    let mut r = manzana();
    let parejo = Pedido {
        reparto: Reparto::Parejo,
        ..PEDIDO
    };
    let v = todos(r.lotear(0, 0, &parejo).unwrap());
    for i in &v[..8] {
        cerca(r.area(*i), 375.0, 1e-3);
    }
    // Con los del otro lado, la manzana queda completa.
    let atras = v[8];
    let lado = r.lado_cercano(atras, girada(&[[50.0, 60.0]])[0]).unwrap();
    let w = todos(r.lotear(atras, lado, &parejo).unwrap());
    assert_eq!((w.len(), r.lotes.len()), (8, 16));
    cerca(r.total(), 6000.0, 1e-6);
    // Los de atrás lindan con los de adelante, espalda con espalda.
    assert!(r.lados(w[0]).iter().any(|l| l.vecino == Some(v[7])));
}

#[test]
fn la_superficie_manda_si_el_fondo_no_alcanza() {
    let mut r = Red::default();
    // Terreno en cuña: 20 m de fondo en una punta y 60 en la otra.
    r.agregar(&girada(&[[0.0, 0.0], [120.0, 0.0], [120.0, 60.0], [0.0, 20.0]]))
        .unwrap();
    let p = Pedido { fondo: None, ..PEDIDO };
    let v = todos(r.lotear(0, 0, &p).unwrap());
    let mut frentes = Vec::new();
    for i in &v {
        assert!(r.area(*i) > 360.0 - 1e-6);
        // La calle es el lado que da para afuera y está sobre la base.
        let l = r.lados(*i);
        let f = l
            .iter()
            .filter(|l| l.vecino.is_none())
            .map(|l| l.largo())
            .fold(0.0, f64::max);
        frentes.push(f);
        assert!(f > 12.0 - 1e-6);
    }
    // Donde hay poco fondo hacen falta más metros de calle.
    assert!(
        frentes[0] > 15.0 && (frentes[v.len() - 2] - 12.0).abs() < 0.8,
        "{frentes:?}"
    );
    cerca(r.total(), 4800.0, 1e-6);
}

#[test]
fn linderos_inclinados() {
    let mut r = manzana();
    let p = Pedido { angulo: 1.2, ..PEDIDO };
    let v = todos(r.lotear(0, 0, &p).unwrap());
    // El frente se mide sobre la calle, y un paralelogramo de 12 por 30 también da 360.
    cerca(r.area(v[2]), 360.0, 1e-6);
    cerca(r.total(), 6000.0, 1e-6);
}

#[test]
fn cortar_unir_y_volver() {
    let mut r = manzana();
    let q = girada(&[[30.0, -5.0], [40.0, 70.0]]);
    let nuevo = r.cortar(0, q[0], q[1]).unwrap();
    cerca(r.area(0) + r.area(nuevo), 6000.0, 1e-6);
    // El corte entra a 30,67 y sale a 38,67.
    cerca(r.area(0), 60.0 * (30.0 + 2.0 / 3.0 + 30.0 + 26.0 / 3.0) / 2.0, 1e-6);
    // Otro corte apoyado en el primero: el lote vecino gana un vértice, no una grieta.
    let q = girada(&[[35.0, 30.0], [120.0, 30.0]]);
    let tercero = r.cortar(nuevo, q[0], q[1]).unwrap();
    assert_eq!(r.lotes[0].len(), 5);
    assert_eq!(r.lados(0).iter().filter(|l| l.vecino.is_some()).count(), 2);
    r.unir(nuevo, tercero).unwrap();
    r.unir(0, nuevo).unwrap();
    assert_eq!((r.lotes.len(), r.vertices.len()), (1, 4));
    cerca(r.total(), 6000.0, 1e-6);
    assert!(r.cortar(0, [0.0, 0.0], [1.0, 0.0]).is_err());
    assert!(r.unir(0, 0).is_err() && r.unir(0, 7).is_err());
}

#[test]
fn mover_un_lindero_no_cambia_la_suma() {
    let mut r = manzana();
    let q = girada(&[[40.0, -5.0], [40.0, 70.0]]);
    r.cortar(0, q[0], q[1]).unwrap();
    let lindero = *(r.bordes().iter()).find(|[a, b]| *a >= 4 && *b >= 4).unwrap();
    for pedida in [2000.0, 3100.5, 5500.0, 300.0] {
        r.llevar_a(0, lindero, pedida).unwrap();
        cerca(r.area(0), pedida, 1e-6);
        cerca(r.total(), 6000.0, 1e-6);
        assert_eq!((r.lados(0).len(), r.lados(1).len()), (4, 4));
    }
    let antes = r.clone();
    assert!(r.llevar_a(0, lindero, 6500.0).unwrap_err().contains("llega a"));
    // Un lado de la manzana tiene esquinas en las puntas.
    assert!(r.llevar_a(0, [0, 3], 1000.0).is_err());
    // Un vértice afuera de su vecino cruzaría los linderos.
    assert!(r.mover(lindero[0], girada(&[[150.0, 30.0]])[0]).is_err());
    assert_eq!(r, antes);
    r.mover(lindero[0], girada(&[[20.0, 0.0]])[0]).unwrap();
    cerca(r.total(), 6000.0, 1e-6);
}

#[test]
fn terrenos_vecinos_y_encimados() {
    let mut r = manzana();
    // Pegado a la derecha, más corto: comparte el lado y no se pisan.
    let k = r
        .agregar(&girada(&[[100.0, 10.0], [150.0, 10.0], [150.0, 40.0], [100.0, 40.0]]))
        .unwrap();
    assert_eq!(r.lados(k).iter().filter(|l| l.vecino == Some(0)).count(), 1);
    cerca(r.total(), 7500.0, 1e-6);
    for malo in [
        [[50.0, 10.0], [60.0, 10.0], [60.0, 20.0], [50.0, 20.0]],
        [[-10.0, -10.0], [300.0, -10.0], [300.0, 90.0], [-10.0, 90.0]],
        [[90.0, 50.0], [110.0, 50.0], [110.0, 80.0], [90.0, 80.0]],
        [[200.0, 0.0], [220.0, 10.0], [220.0, 0.0], [200.0, 10.0]],
    ] {
        assert!(r.agregar(&girada(&malo)).is_err(), "{malo:?}");
    }
    assert_eq!(r.lotes.len(), 2);
}

#[test]
fn formas_en_l() {
    let ele = girada(&[
        [0.0, 0.0],
        [80.0, 0.0],
        [80.0, 30.0],
        [30.0, 30.0],
        [30.0, 90.0],
        [0.0, 90.0],
    ]);
    let c = centro(&ele);
    let mut r = Red::default();
    r.agregar(&ele).unwrap();
    let p = Pedido {
        fondo: Some(30.0),
        ..PEDIDO
    };
    let v = todos(r.lotear(0, 0, &p).unwrap());
    assert_eq!(v.len(), 7);
    cerca(r.total(), 80.0 * 30.0 + 30.0 * 60.0, 1e-6);
    // El rótulo cae adentro.
    let mut solo = Red::default();
    solo.agregar(&ele).unwrap();
    assert!(solo.agregar(&[c, [c[0] + 1.0, c[1]], [c[0], c[1] + 1.0]]).is_err());
    cerca(area(&ele), 4200.0, 1e-6);
}

/// Muchos cortes y uniones al azar: la suma no se mueve y la red queda siempre sana.
#[test]
fn la_suma_aguanta_cualquier_cosa() {
    let mut x = 11u64;
    let mut azar = || {
        x = x
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        #[allow(clippy::cast_precision_loss)]
        let v = (x >> 40) as f64 / f64::from(1 << 24);
        v
    };
    let mut r = manzana();
    let (mut cortes, mut uniones, mut movidos) = (0, 0, 0);
    for _ in 0..300 {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )]
        let (k, j, m) = (
            (azar() * r.lotes.len() as f64) as usize,
            (azar() * r.lotes.len() as f64) as usize,
            (azar() * r.vertices.len() as f64) as usize,
        );
        let q = girada(&[[azar() * 100.0, azar() * 60.0], [azar() * 100.0, azar() * 60.0]]);
        if r.lotes.len() < 25 {
            cortes += usize::from(r.cortar(k, q[0], q[1]).is_ok());
        }
        uniones += usize::from(azar() < 0.3 && r.unir(k, j).is_ok());
        let p = r.vertices[m.min(r.vertices.len() - 1)];
        let dentro = (0..r.lotes.len()).all(|i| {
            r.lados(i)
                .iter()
                .all(|l| l.vecino.is_some() || (l.desde != p && l.hasta != p))
        });
        if dentro && r.mover(m, [p[0] + azar() - 0.5, p[1] + azar() - 0.5]).is_ok() {
            movidos += 1;
        }
        r.revisar().unwrap();
        cerca(r.total(), 6000.0, 0.02);
    }
    assert!(
        cortes > 30 && uniones > 3 && movidos > 3,
        "{cortes} {uniones} {movidos}"
    );
}

#[test]
fn correr_un_lindero_donde_se_juntan_cuatro() {
    let mut r = manzana();
    let q = girada(&[[-5.0, 30.0], [120.0, 30.0], [50.0, -5.0], [50.0, 70.0]]);
    let abajo = r.cortar(0, q[0], q[1]).unwrap();
    let b = r.cortar(0, q[2], q[3]).unwrap();
    let c = r.cortar(abajo, q[2], q[3]).unwrap();
    // El corte de arriba y el de abajo se encuentran en el centro.
    for (lote, pedida) in [(0, 1800.0), (abajo, 900.0), (b, 2100.0), (c, 300.0)] {
        let lado = r.lados(lote).into_iter().find(|l| {
            let [x, y] = [l.hasta[0] - l.desde[0], l.hasta[1] - l.desde[1]];
            // Los que cruzan la manzana a lo ancho.
            l.vecino.is_some() && (x * 0.35_f64.cos() + y * 0.35_f64.sin()).abs() < 1e-6
        });
        r.llevar_a(lote, lado.unwrap().vertices, pedida).unwrap();
        cerca(r.area(lote), pedida, 1e-6);
        cerca(r.total(), 6000.0, 1e-6);
        // Ningún otro lindero se dobló: todos siguen siendo rectángulos.
        for i in 0..4 {
            let v = r.lados(i);
            let recto = |k: usize| {
                let (a, b) = (v[k], v[(k + 1) % v.len()]);
                (a.hasta[0] - a.desde[0]) * (b.hasta[0] - b.desde[0])
                    + (a.hasta[1] - a.desde[1]) * (b.hasta[1] - b.desde[1])
            };
            let esquinas = (0..v.len()).filter(|k| recto(*k).abs() < 1e-4).count();
            assert_eq!(esquinas, 4);
        }
    }
}

#[test]
fn quebrar_un_lindero_y_volver() {
    let mut r = manzana();
    let q = girada(&[[40.0, -5.0], [40.0, 70.0], [45.0, 30.0]]);
    r.cortar(0, q[0], q[1]).unwrap();
    let l = r.lados(0).into_iter().find(|l| l.vecino.is_some()).unwrap();
    let antes = r.clone();
    r.quebrar(l.vertices, q[2]).unwrap();
    // A los dos lados cambia lo mismo.
    cerca((r.area(0) - antes.area(0)).abs(), 60.0 * 5.0 / 2.0, 1e-6);
    cerca(r.total(), 6000.0, 1e-6);
    let v = r.vertices.iter().position(|v| *v == q[2]).unwrap();
    assert!(r.quitar(l.vertices[0]).is_err());
    r.quitar(v).unwrap();
    assert_eq!((r.vertices.len(), r.area(0)), (6, antes.area(0)));
}

#[test]
fn de_otro_programa_entran_los_que_no_se_pisan() {
    let caja = |x: f64, y: f64, l: f64| vec![[x, y], [x + l, y], [x + l, y + l], [x, y + l]];
    let mut v: Vec<_> = (0..30)
        .flat_map(|i| (0..30).map(move |j| (f64::from(i) * 10.0, f64::from(j) * 10.0)))
        // Con las diferencias de haber redondeado en cada programa.
        .map(|(x, y)| caja(x + 0.002 * (y / 10.0 % 2.0), y, 10.0))
        .collect();
    // Uno pisa a otros, uno se cruza a sí mismo y uno vecino no comparte vértices.
    v.insert(500, caja(55.0, 55.0, 30.0));
    v.insert(100, vec![[400.0, 0.0], [410.0, 10.0], [410.0, 0.0], [400.0, 10.0]]);
    v.push(vec![[-50.0, 13.0], [0.0, 13.0], [0.0, 47.0], [-50.0, 47.0]]);
    let mut r = Red::default();
    let t = std::time::Instant::now();
    let entraron = r.agregar_todos(&v, 0.01);
    println!("{:?}", t.elapsed());
    assert!(r.revisar().is_ok());
    // El que pisa a otros va antes que ellos: los que quedan afuera son los pisados.
    assert!(
        !entraron.contains(&100) && entraron.contains(&902),
        "{}",
        entraron.len()
    );
    let vecinos = r.lados(r.lotes.len() - 1);
    assert!(vecinos.iter().filter(|l| l.vecino.is_some()).count() >= 4);
    assert!(entraron.len() > 880, "{}", entraron.len());
}
