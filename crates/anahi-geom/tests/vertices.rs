// SPDX-License-Identifier: GPL-3.0-or-later
//! Plataformas donde cada vértice tiene su cota.
#![allow(clippy::unwrap_used)]

use anahi_geom::{Caida, Franja, Plataforma, Punto, Tin, control, explanar};

fn cerca(a: f64, b: f64, rel: f64) {
    assert!((a - b).abs() <= rel * b.abs(), "{a} frente a {b}");
}

fn terreno(z: impl Fn(f64, f64) -> f64) -> Tin {
    let v: Vec<Punto> = (0..41 * 41)
        .map(|k| (f64::from(k % 41) * 4.0 - 80.0, f64::from(k / 41) * 4.0 - 80.0))
        .map(|(x, y)| Punto { x, y, z: z(x, y) })
        .collect();
    Tin::nuevo(&v, &[]).unwrap().0
}

fn plataforma(vertices: Vec<[f64; 2]>, desniveles: Vec<f64>) -> Plataforma {
    Plataforma {
        vertices,
        desniveles,
        talud_corte: 1.0,
        talud_relleno: 2.0,
        ..Plataforma::default()
    }
}

/// Cierre de la 3.3: una plataforma inclinada coincide con su volumen analítico.
#[test]
fn el_volumen_de_una_inclinada_es_el_analitico() {
    let tin = terreno(|_, _| 0.0);
    // 20 × 10 m, a 1 m de alto en una punta y 2 m en la otra.
    let (largo, ancho, h0, h1) = (20.0, 10.0, 1.0, 2.0);
    for (signo, talud) in [(1.0, 2.0), (-1.0, 1.0)] {
        let f = plataforma(
            Plataforma::rectangulo([3.0, 1.0], largo, ancho),
            [h0, h1, h1, h0].map(|h| signo * h).to_vec(),
        );
        let v = explanar(&tin, &[f]).unwrap().total();
        let prisma = largo * ancho * (h0 + h1) / 2.0;
        // Los costados: un triángulo que crece de una punta a la otra.
        let costados = 2.0 * talud / 2.0 * largo * (h0 * h0 + h0 * h1 + h1 * h1) / 3.0;
        let puntas = talud / 2.0 * ancho * (h0 * h0 + h1 * h1);
        // En cada esquina, una pirámide de base cuadrada.
        let esquinas = 2.0 * talud * talud * (h0.powi(3) + h1.powi(3)) / 3.0;
        let (lleno, vacio) = if signo > 0.0 {
            (v.relleno, v.corte)
        } else {
            (v.corte, v.relleno)
        };
        cerca(lleno, prisma + costados + puntas + esquinas, 1e-9);
        assert!(vacio < 1e-9);
    }
}

/// Subir todos los vértices por igual es subir la cota, también con franjas y banquetas de por medio.
#[test]
fn todos_iguales_es_una_plataforma_a_nivel() {
    let tin = terreno(|x, y| 0.06 * x - 0.03 * y + 0.4 * (x / 9.0).sin());
    let l = vec![
        [-20.0, -15.0],
        [20.0, -15.0],
        [20.0, 2.0],
        [-2.0, 2.0],
        [-2.0, 18.0],
        [-20.0, 18.0],
    ];
    let mut a = plataforma(l, Vec::new());
    a.franjas = vec![Franja::Ancho {
        ancho: 1.5,
        pendiente: -0.02,
    }];
    a.cota = 0.7;
    let b = Plataforma {
        cota: 0.5,
        desniveles: vec![0.2; 6],
        ..a.clone()
    };
    let [a, b] = [a, b].map(|f| explanar(&tin, &[f]).unwrap().total());
    cerca(b.corte, a.corte, 1e-9);
    cerca(b.relleno, a.relleno, 1e-9);
}

/// Con rincones y una mezcla de corte y relleno, contra una grilla que no comparte el corte por piezas.
#[test]
fn los_rincones_coinciden_con_la_grilla() {
    let tin = terreno(|x, y| 0.05 * x + 0.02 * y);
    let l = vec![
        [-20.0, -15.0],
        [20.0, -15.0],
        [20.0, 2.0],
        [-2.0, 2.0],
        [-2.0, 18.0],
        [-20.0, 18.0],
    ];
    let u = vec![
        [-20.0, -15.0],
        [20.0, -15.0],
        [20.0, 18.0],
        [6.0, 18.0],
        [6.0, -2.0],
        [-4.0, -2.0],
        [-4.0, 18.0],
        [-20.0, 18.0],
    ];
    for (v, z) in [
        (l.clone(), vec![0.0, 1.0, 2.0, 0.5, 2.5, 3.0]),
        (l, vec![-1.0, -2.0, -3.0, -1.0, -3.0, -2.0]),
        (u.clone(), vec![0.0, 1.0, 2.0, 2.5, 0.8, 0.6, 1.5, 2.0]),
        (u, vec![-2.0, 1.0, -2.0, -2.5, -1.0, -1.2, 1.5, 2.0]),
    ] {
        let f = [plataforma(v, z)];
        let e = explanar(&tin, &f).unwrap();
        let (v, c) = (e.total(), control(&tin, &f, [-60.0, -60.0, 60.0, 60.0], 0.1).unwrap());
        let todo = v.corte + v.relleno;
        assert!((v.corte - c.corte).abs() < 0.004 * todo, "{v:?} {c:?}");
        assert!((v.relleno - c.relleno).abs() < 0.004 * todo, "{v:?} {c:?}");
        // Afuera de la plataforma no hay escalones: a un centímetro, la cota cambia poco.
        let fin = |x: f64, y: f64| tin.cota(x, y).unwrap() + e.en(x, y).map_or(0.0, |p| p.1);
        let mut peor: (f64, [f64; 2]) = (0.0, [0.0; 2]);
        for k in 0..300 * 300 {
            let (x, y) = (f64::from(k % 300) * 0.31 - 46.0, f64::from(k / 300) * 0.31 - 46.0);
            for (a, b) in [(0.01, 0.0), (0.0, 0.01)] {
                let dz = (fin(x + a, y + b) - fin(x, y)).abs();
                if dz > peor.0 {
                    peor = (dz, [x, y]);
                }
            }
        }
        assert!(peor.0 < 0.02, "{peor:?}");
    }
}

/// Un vértice en medio de un lado recto quiebra el borde, y con lados enfrentados en paralelo también sale.
#[test]
fn un_quiebre_en_medio_de_un_lado() {
    let tin = terreno(|_, _| 0.0);
    let v = vec![
        [-10.0, -5.0],
        [0.0, -5.0],
        [10.0, -5.0],
        [10.0, 5.0],
        [0.0, 5.0],
        [-10.0, 5.0],
    ];
    let f = plataforma(v, vec![1.0, 3.0, 1.0, 1.0, 3.0, 1.0]);
    let r = explanar(&tin, std::slice::from_ref(&f)).unwrap().total().relleno;
    // Dos rampas espalda con espalda, cada una con un costado que crece de 1 a 3 m.
    let costados = 4.0 * 10.0 * (1.0 + 3.0 + 9.0) / 3.0;
    cerca(r, 20.0 * 10.0 * 2.0 + costados + 2.0 * 10.0 + 4.0 * 4.0 / 3.0, 1e-9);
    assert!((f.cota_en([0.0, 0.0]) - 3.0).abs() < 1e-9 && (f.cota_en([5.0, 1.0]) - 2.0).abs() < 1e-9);
}

/// La caída dice lo mismo que las cotas de los vértices adentro de la plataforma.
#[test]
fn la_caida_es_un_caso_de_cotas_por_vertice() {
    let mut a = plataforma(Plataforma::rectangulo([5.0, 5.0], 30.0, 20.0), Vec::new());
    a.caida = Some(Caida {
        pendiente: 0.03,
        acimut: 65.0,
    });
    let z = a.vertices.iter().map(|v| a.cota_en(*v)).collect();
    let b = Plataforma {
        caida: None,
        desniveles: z,
        ..a.clone()
    };
    for p in [[5.0, 5.0], [-9.0, -4.0], [12.0, 13.0]] {
        assert!((a.cota_en(p) - b.cota_en(p)).abs() < 1e-9);
    }
}

#[test]
fn insertar_y_quitar_vertices() {
    let mut f = plataforma(Plataforma::rectangulo([0.0; 2], 20.0, 10.0), vec![0.0, 2.0, 2.0, 0.0]);
    f.insertar(1, [-5.0, -5.0]);
    assert_eq!(f.desniveles, [0.0, 0.5, 2.0, 2.0, 0.0]);
    f.insertar(5, [-10.0, 0.0]);
    assert_eq!(f.desniveles[5], 0.0);
    f.quitar(1);
    assert_eq!((f.vertices.len(), f.desniveles.len()), (5, 5));
}
