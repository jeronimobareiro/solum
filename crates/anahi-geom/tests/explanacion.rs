// SPDX-License-Identifier: GPL-3.0-or-later
//! Plataformas: casos con valor de referencia y polígonos al azar contra una grilla independiente.
#![allow(clippy::unwrap_used)]

use anahi_geom::{
    Distancias, Explanacion, Plataforma, Punto, Suelo, Tin, control, cruce_propio, equilibrio, explanar as intentar,
    se_superponen,
};

fn cerca(a: f64, b: f64, rel: f64) {
    assert!((a - b).abs() <= rel * b.abs(), "{a} frente a {b}");
}

fn azar(semilla: u64) -> impl FnMut() -> f64 {
    let mut s = semilla;
    move || {
        s = s
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (s >> 40) as f64 / (1u64 << 24) as f64
    }
}

/// Terreno de puntos dispersos en [-100, 100]² con la cota que diga `z`.
fn terreno(z: impl Fn(f64, f64) -> f64) -> Tin {
    let mut a = azar(5);
    let mut v = Vec::new();
    for i in 0..=25 {
        for j in 0..=25 {
            let mut corrido = |k: i32| f64::from(k) * 8.0 - 100.0 + if k % 25 == 0 { 0.0 } else { a() * 4.0 - 2.0 };
            let (x, y) = (corrido(i), corrido(j));
            v.push(Punto { x, y, z: z(x, y) });
        }
    }
    Tin::nuevo(&v, &[]).unwrap().0
}

fn plataforma(vertices: Vec<[f64; 2]>) -> Plataforma {
    Plataforma {
        vertices,
        cota: 0.0,
        talud_corte: 1.5,
        talud_relleno: 1.5,
        ..Plataforma::default()
    }
}

fn explanar(t: &Tin, f: &[Plataforma]) -> Explanacion {
    intentar(t, f).unwrap()
}

fn distancias(f: &Plataforma) -> Distancias {
    f.distancias([-101.0, -101.0, 101.0, 101.0]).unwrap()
}

fn base() -> Plataforma {
    plataforma(Plataforma::rectangulo([0.0; 2], 40.0, 25.0))
}

fn total(e: &Explanacion) -> (f64, f64) {
    e.volumenes
        .iter()
        .fold((0.0, 0.0), |(a, b), v| (a + v.corte, b + v.relleno))
}

/// Cota final punto a punto, por la definición: techo más bajo, piso más alto, manda el corte.
fn final_en(f: &[(&Plataforma, Distancias)], x: f64, y: f64, z: f64) -> f64 {
    let (mut techo, mut piso) = (f64::INFINITY, f64::NEG_INFINITY);
    for (f, d) in f {
        if f.contiene([x, y]) {
            return f.cota;
        }
        let d = d.en([x, y]).unwrap();
        techo = techo.min(f.cota + d / f.talud_corte);
        piso = piso.max(f.cota - d / f.talud_relleno);
    }
    z.max(piso).min(techo)
}

/// Corte y relleno por grilla, sin pasar por las piezas.
fn grilla(t: &Tin, f: &[Plataforma], paso: f64) -> (f64, f64) {
    let n = (200.0 / paso) as i32;
    let f: Vec<_> = f.iter().map(|f| (f, distancias(f))).collect();
    let (mut corte, mut relleno) = (0.0, 0.0);
    for k in 0..n * n {
        let (x, y) = (f64::from(k % n), f64::from(k / n));
        let (x, y) = ((x + 0.5) * paso - 100.0, (y + 0.5) * paso - 100.0);
        let Some(z) = t.cota(x, y) else { continue };
        let dz = final_en(&f, x, y, z) - z;
        if dz > 0.0 { relleno += dz } else { corte -= dz }
    }
    (corte * paso * paso, relleno * paso * paso)
}

/// Las piezas cubren el terreno una sola vez y nada queda sin decidir.
fn revisar(t: &Tin, e: &Explanacion) {
    let area = |v: &[[f64; 4]]| {
        (1..v.len() - 1)
            .map(|i| {
                let (a, b, c) = (v[0], v[i], v[i + 1]);
                ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0
            })
            .sum::<f64>()
    };
    let piezas: f64 = e.piezas.iter().map(|p| area(&p.vertices)).sum();
    let enteras: f64 = e
        .intactas
        .iter()
        .map(|i| area(&t.caras[*i].map(|k| [t.vertices[k].x, t.vertices[k].y, 0.0, 0.0])))
        .sum();
    cerca(piezas + enteras, t.estadisticas().area, 1e-7);
    for p in &e.piezas {
        for v in &p.vertices {
            let dz = v[3] - v[2];
            assert!(match p.suelo {
                Suelo::Natural => dz == 0.0,
                Suelo::Corte => dz <= 1e-9,
                Suelo::Relleno => dz >= -1e-9,
            });
        }
    }
}

#[test]
fn casos_analiticos() {
    let l = vec![
        [0.0, 0.0],
        [40.0, 0.0],
        [40.0, 15.0],
        [25.0, 15.0],
        [25.0, 25.0],
        [0.0, 25.0],
    ];
    let mut al_reves = l.clone();
    al_reves.reverse();
    let ladera = Plataforma {
        talud_corte: 1.0,
        ..base()
    };
    for (f, t, corte, relleno, tolerancia) in [
        (base(), terreno(|_, _| 5.0), 7812.5, 0.0, 1e-9),
        (base(), terreno(|x, y| 5.0 + 0.05 * x + 0.02 * y), 7996.4835, 0.0, 1e-7),
        (ladera, terreno(|x, _| 0.1 * x), 588.4774, 643.5986, 1e-6),
        // La L de 40 × 25 m de la propuesta, en los dos sentidos.
        (plataforma(l), terreno(|_, _| 5.0), 7062.5, 0.0, 1e-9),
        (plataforma(al_reves), terreno(|_, _| 5.0), 7062.5, 0.0, 1e-9),
        (base(), terreno(|_, _| -5.0), 0.0, 7812.5, 1e-9),
        (base(), terreno(|_, _| 0.0), 0.0, 0.0, 1e-9),
    ] {
        let e = explanar(&t, &[f]);
        cerca(e.volumenes[0].corte, corte, tolerancia);
        cerca(e.volumenes[0].relleno, relleno, tolerancia);
        assert!(e.abiertos.is_empty());
        revisar(&t, &e);
    }
}

/// Polígonos en estrella, con esquinas hacia adentro, y peines con brazos enfrentados.
fn irregulares() -> Vec<Vec<[f64; 2]>> {
    let mut v = Vec::new();
    for semilla in 0..40 {
        let mut a = azar(300 + semilla);
        let n = 5 + semilla as i32 % 8;
        let p: Vec<[f64; 2]> = (0..n)
            .map(|k| {
                let g = (f64::from(k) + 0.6 * a()) / f64::from(n) * std::f64::consts::TAU;
                let r = 8.0 + 22.0 * a();
                [r * g.cos(), r * g.sin()]
            })
            .collect();
        assert!(cruce_propio(&p).is_none());
        v.push(p);
    }
    v.push(vec![
        [-20.0, -15.0],
        [20.0, -15.0],
        [20.0, 15.0],
        [12.0, 15.0],
        [12.0, -5.0],
        [-12.0, -5.0],
        [-12.0, 18.0],
        [-20.0, 18.0],
    ]);
    v.push(vec![
        [-25.0, 0.0],
        [25.0, 0.0],
        [25.0, 20.0],
        [20.0, 20.0],
        [16.0, 5.0],
        [4.0, 5.0],
        [2.0, 22.0],
        [-3.0, 21.0],
        [-4.0, 5.0],
        [-20.0, 5.0],
        [-18.0, 17.0],
        [-25.0, 19.0],
    ]);
    // Un vértice en medio de un lado recto.
    v.push(vec![
        [-20.0, -10.0],
        [0.0, -10.0],
        [20.0, -10.0],
        [20.0, 10.0],
        [-20.0, 10.0],
    ]);
    v
}

#[test]
fn la_distancia_en_inglete_es_continua() {
    let mut a = azar(9);
    for (k, v) in irregulares().into_iter().enumerate() {
        let f = distancias(&plataforma(v));
        for _ in 0..4000 {
            let p = [a() * 160.0 - 80.0, a() * 160.0 - 80.0];
            let (g, r) = (a() * std::f64::consts::TAU, 0.05);
            let q = [p[0] + r * g.cos(), p[1] + r * g.sin()];
            let (d, e) = (f.en(p).unwrap(), f.en(q).unwrap());
            // Toda zona tiene un lado que la atiende, y al moverse 5 cm no cambia más que eso.
            assert!((d - e).abs() <= r * 1.000_001, "{k}: {p:?} {d} {q:?} {e}");
        }
    }
}

#[test]
fn poligonos_irregulares_contra_la_grilla() {
    let t = terreno(|x, y| 0.06 * x - 0.04 * y + 3.0 * (x / 23.0).sin() * (y / 31.0).cos());
    for (k, v) in irregulares().into_iter().enumerate() {
        let mut f = plataforma(v);
        f.cota = [1.5, -1.5, 0.0][k % 3];
        f.talud_corte = 1.0;
        let e = explanar(&t, std::slice::from_ref(&f));
        revisar(&t, &e);
        let (c, r) = grilla(&t, &[f], 0.25);
        let (corte, relleno) = total(&e);
        let escala = (c + r).max(1.0);
        assert!(
            (corte - c).abs() < 2e-3 * escala && (relleno - r).abs() < 2e-3 * escala,
            "{k}: {corte} {c} {relleno} {r}"
        );
    }
}

#[test]
fn varias_plataformas() {
    let t = terreno(|x, y| 3.0 + 0.03 * x + 0.02 * y);
    let en = |x: f64, cota: f64| Plataforma {
        cota,
        ..plataforma(Plataforma::rectangulo([x, 0.0], 20.0, 20.0))
    };
    // Separadas: lo mismo que cada una por su lado.
    let (a, b) = (en(-50.0, 0.0), en(50.0, 6.0));
    let juntas = explanar(&t, &[a.clone(), b.clone()]);
    for (k, f) in [a, b].iter().enumerate() {
        let sola = explanar(&t, std::slice::from_ref(f)).volumenes[0];
        cerca(juntas.volumenes[k].corte, sola.corte, 1e-9);
        cerca(juntas.volumenes[k].relleno, sola.relleno, 1e-9);
    }
    // Con los taludes tocándose, menos que la suma, igual que la grilla y sin importar el orden.
    for (za, zb) in [(-2.0, -2.0), (-2.0, -1.0), (9.0, 8.0), (-1.0, 6.0)] {
        let f = [en(-15.0, za), en(15.0, zb)];
        let e = explanar(&t, &f);
        revisar(&t, &e);
        let (corte, relleno) = total(&e);
        let (c, r) = grilla(&t, &f, 0.125);
        assert!(
            (corte - c).abs() < 1e-3 * (c + r) && (relleno - r).abs() < 1e-3 * (c + r),
            "{corte} {c} {relleno} {r}"
        );
        let solas = f.iter().map(|f| explanar(&t, std::slice::from_ref(f)).volumenes[0]);
        let suma = solas.fold(0.0, |s, v| s + v.corte + v.relleno);
        assert!(corte + relleno < suma);
        let (c2, r2) = total(&explanar(&t, &[f[1].clone(), f[0].clone()]));
        assert!((c2 - corte).abs() + (r2 - relleno).abs() < 1e-6);
        // Entre las dos hay 10 m: 6 m de desnivel a 1,5:1 no entran, 1 m sí.
        assert_eq!(e.apretadas.is_empty(), (za - zb).abs() < 5.0);
    }
}

#[test]
fn un_cerro_lejano_no_se_corta() {
    // La plataforma apenas toca el terreno; a 60 m hay un cerro más empinado que el talud.
    let t = terreno(|x, _| if x > 60.0 { (x - 60.0) * 3.0 } else { 0.5 });
    let e = explanar(&t, &[base()]);
    assert!(
        e.piezas
            .iter()
            .filter(|p| p.suelo != Suelo::Natural)
            .all(|p| p.vertices.iter().all(|v| v[0] < 30.0))
    );
    // Área, perímetro y esquinas, con medio metro de hondo.
    cerca(
        e.volumenes[0].corte,
        1000.0 * 0.5 + 130.0 * 1.5 * 0.125 + 4.0 * 2.25 * 0.125 / 3.0,
        1e-9,
    );
}

#[test]
fn talud_abierto() {
    let t = terreno(|_, _| 5.0);
    let e = explanar(&t, &[plataforma(Plataforma::rectangulo([85.0, 0.0], 20.0, 30.0))]);
    let largo: f64 = e
        .abiertos
        .iter()
        .map(|a| (a.tramo[0][0] - a.tramo[1][0]).hypot(a.tramo[0][1] - a.tramo[1][1]))
        .sum();
    // Faltan 5 m hasta el borde y el talud pide 7,5: se abre en 30 m más un inglete de 7,5 por lado.
    cerca(largo, 45.0, 1e-9);
    assert!(
        e.abiertos
            .iter()
            .all(|a| a.tramo.iter().all(|p| (p[0] - 100.0).abs() < 1e-9))
    );
}

#[test]
fn las_rayas_llegan_al_pie() {
    let t = terreno(|_, _| 5.0);
    let f = [base()];
    let rayas = explanar(&t, &f).taludes(&f, 1.0);
    assert!(rayas.len() > 100);
    for r in rayas {
        assert!(r.corte);
        let d = distancias(&f[0]).en(r.pie).unwrap();
        assert!((d - 7.5).abs() < 1e-6, "{d}");
    }
}

#[test]
fn la_grilla_de_control_converge() {
    let t = terreno(|x, y| 3.0 + 0.05 * x + 0.02 * y);
    let l = [
        [0.0, 0.0],
        [40.0, 0.0],
        [40.0, 15.0],
        [15.0, 15.0],
        [15.0, 25.0],
        [0.0, 25.0],
    ];
    let f = [
        plataforma(l.to_vec()),
        Plataforma {
            cota: 5.0,
            ..plataforma(Plataforma::rectangulo([-40.0, 10.0], 20.0, 30.0))
        },
    ];
    let exacto = total(&explanar(&t, &f));
    let error = |paso: f64| {
        let v = control(&t, &f, [-99.0, -99.0, 99.0, 99.0], paso).unwrap();
        (v.corte - exacto.0).abs() + (v.relleno - exacto.1).abs()
    };
    let (gruesa, fina) = (error(2.0), error(0.25));
    assert!(
        fina < gruesa / 4.0 && fina < 1e-3 * (exacto.0 + exacto.1),
        "{gruesa} {fina} {exacto:?}"
    );
}

#[test]
fn cota_de_equilibrio() {
    let t = terreno(|x, y| 100.0 + 0.04 * x - 0.03 * y);
    let mut f = vec![Plataforma {
        talud_corte: 1.5,
        ..plataforma(Plataforma::rectangulo([10.0, 5.0], 40.0, 26.0))
    }];
    f[0].talud_relleno = 1.5;
    // Rectángulo en un plano inclinado con taludes iguales: por simetría, la del centro.
    cerca(equilibrio(&t, &f, 0, 1.0).unwrap(), 100.0 + 0.4 - 0.15, 1e-6);
    // Con factor, más baja, y el corte cubre justo el relleno por su factor.
    let z = equilibrio(&t, &f, 0, 1.2).unwrap();
    f[0].cota = z;
    let v = explanar(&t, &f).total();
    assert!(z < 100.25);
    cerca(v.corte, 1.2 * v.relleno, 1e-4);
    // Otra plataforma que pide más relleno del que se puede cortar.
    f.push(Plataforma {
        cota: 130.0,
        talud_relleno: 0.5,
        ..plataforma(Plataforma::rectangulo([-60.0, 0.0], 60.0, 160.0))
    });
    f[0].vertices = Plataforma::rectangulo([60.0, 0.0], 2.0, 2.0);
    f[0].talud_corte = 0.1;
    assert!(equilibrio(&t, &f, 0, 1.0).is_none());
}

#[test]
fn plataformas_superpuestas() {
    let en = |x: f64| plataforma(Plataforma::rectangulo([x, 0.0], 20.0, 10.0));
    assert!(se_superponen(&en(0.0), &en(19.0)) && se_superponen(&en(0.0), &en(0.0)));
    assert!(!se_superponen(&en(0.0), &en(20.0)) && !se_superponen(&en(0.0), &en(50.0)));
    assert!((en(0.0).punta() - 2.0_f64.sqrt()).abs() < 1e-12);
}
