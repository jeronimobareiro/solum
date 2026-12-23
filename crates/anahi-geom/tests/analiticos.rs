// SPDX-License-Identifier: GPL-3.0-or-later
//! Casos con valor de referencia calculado aparte (propuesta, «Casos analíticos de volumen»).
#![allow(clippy::unwrap_used)]

use anahi_geom::{
    Atipico, Plataforma, Punto, Repetidos, Suelo, Tin, atipicos, cruce_propio, dentro, repetidos, unificar,
};

fn base() -> Plataforma {
    Plataforma {
        centro: [0.0, 0.0],
        largo: 40.0,
        ancho: 25.0,
        cota: 0.0,
        talud_corte: 1.5,
        talud_relleno: 1.5,
    }
}

fn cerca(a: f64, b: f64, rel: f64) {
    assert!((a - b).abs() <= rel * b.abs(), "{a} frente a {b}");
}

/// Plano inclinado como TIN de puntos dispersos.
fn plano(gx: f64, gy: f64, z0: f64) -> Tin {
    let mut p = Vec::new();
    for i in 0..=20 {
        for j in 0..=20 {
            let (x, y) = (
                f64::from(i) * 8.0 - 80.0 + f64::from((i * 7 + j * 3) % 5) * 0.3,
                f64::from(j) * 8.0 - 80.0,
            );
            p.push(Punto {
                x,
                y,
                z: z0 + gx * x + gy * y,
            });
        }
    }
    Tin::nuevo(&p, &[]).unwrap().0
}

#[test]
fn excavacion_en_terreno_plano() {
    let t = plano(0.0, 0.0, 5.0);
    let v = base().volumen(|x, y| t.cota(x, y), 20.0, 0.25);
    cerca(v.corte, 7812.5, 1e-4);
    assert_eq!((v.relleno, v.celdas_sin_terreno), (0.0, 0));
}

#[test]
fn excavacion_en_terreno_inclinado() {
    let t = plano(0.05, 0.02, 5.0);
    let v = base().volumen(|x, y| t.cota(x, y), 20.0, 0.25);
    cerca(v.corte, 7996.4835, 1e-4);
}

#[test]
fn media_ladera_con_dos_taludes() {
    let t = plano(0.1, 0.0, 0.0);
    let p = Plataforma {
        talud_corte: 1.0,
        ..base()
    };
    let v = p.volumen(|x, y| t.cota(x, y), 20.0, 0.25);
    cerca(v.corte, 588.4774, 5e-4);
    cerca(v.relleno, 643.5986, 5e-4);
}

#[test]
fn pie_de_talud_en_terreno_plano() {
    let t = plano(0.0, 0.0, 5.0);
    for s in base().taludes(|x, y| t.cota(x, y), 1.0) {
        let pie = s.pie.unwrap();
        assert!(s.corte);
        assert!((base().distancia(pie[0], pie[1]) - 7.5).abs() < 1e-9);
    }
}

#[test]
fn talud_que_sale_del_levantamiento_se_informa() {
    let t = plano(0.0, 0.0, 200.0);
    assert!(base().taludes(|x, y| t.cota(x, y), 5.0).iter().all(|s| s.pie.is_none()));
}

#[test]
fn curva_de_un_plano_es_una_recta() {
    let t = plano(0.1, 0.0, 0.0);
    let c = t.curva(2.0);
    assert_eq!(c.len(), 1);
    assert!(c[0].iter().all(|p| (p[0] - 20.0).abs() < 1e-9));
}

#[test]
fn curva_de_una_piramide_es_cerrada() {
    let p = [
        (-10.0, -10.0, 0.0),
        (10.0, -10.0, 0.0),
        (10.0, 10.0, 0.0),
        (-10.0, 10.0, 0.0),
        (0.0, 0.0, 10.0),
    ]
    .map(|(x, y, z)| Punto { x, y, z });
    let c = Tin::nuevo(&p, &[]).unwrap().0.curva(5.0);
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].first(), c[0].last());
    assert!(c[0].iter().all(|q| (q[0].abs().max(q[1].abs()) - 5.0).abs() < 1e-12));
}

fn malla(n: i32, z: impl Fn(f64, f64) -> f64) -> Vec<Punto> {
    (0..n * n)
        .map(|k| (f64::from(k % n) * 5.0, f64::from(k / n) * 5.0))
        .map(|(x, y)| Punto { x, y, z: z(x, y) })
        .collect()
}

#[test]
fn el_lado_maximo_abre_el_entrante_de_una_l() {
    // Una L de 50 × 50 m sin el cuarto de arriba a la derecha.
    let puntos: Vec<Punto> = malla(11, |x, _| x)
        .into_iter()
        .filter(|p| p.x <= 25.0 || p.y <= 25.0)
        .collect();
    let (mut tin, _) = Tin::nuevo(&puntos, &[]).unwrap();
    assert!(tin.estadisticas().area > 1900.0);
    assert!(tin.cota(30.0, 35.0).is_some());
    tin.limitar(Some(8.0));
    // Queda el triángulo del rincón, con hipotenusa de 7,07 m: 12,5 m² más que la L.
    cerca(tin.estadisticas().area, 1887.5, 1e-12);
    assert_eq!(tin.cota(30.0, 35.0), None);
    cerca(tin.cota(20.0, 40.0).unwrap(), 20.0, 1e-12);
    tin.limitar(None);
    assert!(tin.cota(30.0, 35.0).is_some());
}

#[test]
fn puntos_repetidos() {
    let p = |x: f64, z: f64| Punto { x, y: 0.0, z };
    let v = [p(0.0, 10.0), p(5.0, 1.0), p(0.0004, 12.0), p(-0.0004, 17.0)];
    assert_eq!(repetidos(&v, 0.001), [vec![0, 2, 3]]);
    for (regla, z) in [
        (Repetidos::Promedio, 13.0),
        (Repetidos::Primero, 10.0),
        (Repetidos::Ultimo, 17.0),
        (Repetidos::Minima, 10.0),
        (Repetidos::Maxima, 17.0),
    ] {
        assert_eq!(unificar(&v, 0.001, regla), [p(0.0, z), p(5.0, 1.0)]);
    }
}

#[test]
fn atipicos_en_una_ladera() {
    let mut v = malla(15, |x, y| 100.0 + 0.3 * x + 0.1 * y);
    assert_eq!(atipicos(&v), []);
    v[112].z += 900.0;
    v[50].z -= 40.0;
    v[51].z -= 40.0; // dos malos juntos
    v[0].z += 8.0; // y uno en la esquina
    v.push(Punto {
        x: 0.0,
        y: -7.0e6,
        z: 100.0,
    });
    let a = atipicos(&v);
    assert_eq!(a.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [0, 50, 51, 112, 225]);
    assert_eq!(a[4].1, Atipico::Lejos);
}

fn p(x: f64, y: f64, z: f64) -> Punto {
    Punto { x, y, z }
}

/// Números repetibles entre 0 y 1.
fn azar(semilla: u64) -> impl FnMut() -> f64 {
    let mut s = semilla;
    move || {
        s = s
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (s >> 40) as f64 / (1u64 << 24) as f64
    }
}

/// Terreno ondulado de puntos al azar en 100 × 100 m.
fn ondulado(n: usize, semilla: u64) -> Vec<Punto> {
    let mut a = azar(semilla);
    (0..n)
        .map(|_| {
            let (x, y) = (a() * 100.0, a() * 100.0);
            p(x, y, 10.0 + 3.0 * (x / 17.0).sin() + 2.0 * (y / 11.0).cos())
        })
        .collect()
}

/// ¿El segmento cruza por adentro el triángulo? Tocarlo en el borde no cuenta.
fn cruza(t: &[Punto; 3], a: Punto, b: Punto) -> bool {
    // Recorta el segmento contra los tres lados, metidos 1 µm hacia adentro.
    let (mut k0, mut k1) = (0.0_f64, 1.0_f64);
    let giro = (t[1].x - t[0].x) * (t[2].y - t[0].y) - (t[1].y - t[0].y) * (t[2].x - t[0].x);
    for i in 0..3 {
        let (u, v) = (t[i], t[(i + 1) % 3]);
        let l = (v.x - u.x).hypot(v.y - u.y) * giro.signum();
        let d = |q: Punto| ((v.x - u.x) * (q.y - u.y) - (v.y - u.y) * (q.x - u.x)) / l - 1e-6;
        let (da, db) = (d(a), d(b));
        if da < 0.0 && db < 0.0 {
            return false;
        }
        if da < 0.0 {
            k0 = k0.max(da / (da - db));
        } else if db < 0.0 {
            k1 = k1.min(da / (da - db));
        }
    }
    k1 - k0 > 1e-6
}

#[test]
fn ningun_triangulo_cruza_una_breakline() {
    for semilla in 0..30 {
        let mut a = azar(1000 + semilla);
        // Líneas largas al azar: se cruzan entre sí y algunas consigo mismas.
        let lineas: Vec<Vec<Punto>> = (0..6)
            .map(|_| (0..4).map(|_| p(a() * 100.0, a() * 100.0, a() * 5.0)).collect())
            .collect();
        let (tin, cruces) = Tin::nuevo(&ondulado(300, semilla), &lineas).unwrap();
        assert!(cruces.len() > 5);
        assert!(tin.vertices.iter().all(|v| v.z.is_finite()));
        for c in &tin.caras {
            let t = c.map(|i| tin.vertices[i]);
            for w in lineas.iter().flat_map(|l| l.windows(2)) {
                assert!(!cruza(&t, w[0], w[1]), "semilla {semilla}: {t:?} {w:?}");
            }
        }
    }
}

#[test]
fn un_cruce_toma_el_promedio_y_se_avisa() {
    let puntos = [
        p(0.0, 0.0, 0.0),
        p(10.0, 0.0, 0.0),
        p(10.0, 10.0, 0.0),
        p(0.0, 10.0, 0.0),
    ];
    let en_cruz = |z: f64| {
        let l = [
            vec![p(1.0, 5.0, 2.0), p(9.0, 5.0, 2.0)],
            vec![p(5.0, 1.0, z), p(5.0, 9.0, z)],
        ];
        Tin::nuevo(&puntos, &l).unwrap()
    };
    let (tin, cruces) = en_cruz(3.0);
    assert_eq!(cruces.len(), 1);
    assert_eq!((cruces[0].lugar, cruces[0].diferencia), ([5.0, 5.0], 1.0));
    assert!((tin.cota(5.0, 5.0).unwrap() - 2.5).abs() < 1e-12);
    // Menos de 5 cm también se promedia, pero no hace falta avisar.
    let (tin, cruces) = en_cruz(2.04);
    assert!(cruces.is_empty());
    assert!((tin.cota(5.0, 5.0).unwrap() - 2.02).abs() < 1e-12);
}

#[test]
fn el_recorte_no_deja_nada_afuera_ni_cambia_la_superficie() {
    // En L, con un lado que sale de lo medido; un hueco adentro y otro sobre el borde.
    let contorno = vec![
        [-20.0, 10.0],
        [90.0, 10.0],
        [90.0, 40.0],
        [50.0, 40.0],
        [50.0, 95.0],
        [-20.0, 95.0],
    ];
    let huecos = vec![
        vec![[20.0, 20.0], [35.0, 22.0], [30.0, 35.0]],
        vec![[80.0, 30.0], [95.0, 30.0], [95.0, 50.0], [80.0, 50.0]],
    ];
    for semilla in 0..20 {
        let puntos = ondulado(400, semilla);
        let entero = Tin::nuevo(&puntos, &[]).unwrap().0;
        let mut tin = Tin::nuevo(&puntos, &[]).unwrap().0;
        tin.recortar(vec![contorno.clone()], huecos.clone()).unwrap();
        let mut lados = huecos.clone();
        lados.push(contorno.clone());
        let mut integral = 0.0;
        for c in &tin.caras {
            let t = c.map(|i| tin.vertices[i]);
            for l in &lados {
                for i in 0..l.len() {
                    let [a, b] = [l[i], l[(i + 1) % l.len()]].map(|q| p(q[0], q[1], 0.0));
                    assert!(!cruza(&t, a, b));
                }
            }
            let area = ((t[1].x - t[0].x) * (t[2].y - t[0].y) - (t[2].x - t[0].x) * (t[1].y - t[0].y)).abs() / 2.0;
            if area < 1e-6 {
                continue;
            }
            // Cada triángulo entero adentro, y a la cota de siempre.
            let g = [(t[0].x + t[1].x + t[2].x) / 3.0, (t[0].y + t[1].y + t[2].y) / 3.0];
            assert!(dentro(&contorno, g) && !huecos.iter().any(|h| dentro(h, g)));
            let z = (t[0].z + t[1].z + t[2].z) / 3.0;
            assert!((entero.cota(g[0], g[1]).unwrap() - z).abs() < 1e-6);
            integral += area;
        }
        // Nada de lo medido adentro se pierde: se compara con una grilla de 0,1 m.
        let n = 1000;
        let celdas = (0..n * n)
            .filter(|k| {
                let q = [(f64::from(k % n) + 0.5) * 0.1, (f64::from(k / n) + 0.5) * 0.1];
                tin.cota(q[0], q[1]).is_some()
            })
            .count();
        cerca(integral, celdas as f64 * 0.01, 2e-3);
        cerca(tin.estadisticas().area, integral, 1e-6);
        assert!(tin.cota(28.0, 25.0).is_none() && tin.cota(70.0, 70.0).is_none() && tin.cota(40.0, 60.0).is_some());
        // Sin polígonos vuelve exactamente al terreno entero.
        tin.recortar(Vec::new(), Vec::new()).unwrap();
        assert!(tin.caras == entero.caras && tin.vertices == entero.vertices);
    }
}

#[test]
fn recortar_por_los_mismos_puntos_y_aristas() {
    // El contorno pasa por puntos de una grilla: todo coincide, nada se cruza.
    let g: Vec<Punto> = (0..121)
        .map(|k| p(f64::from(k % 11), f64::from(k / 11), f64::from(k % 7)))
        .collect();
    let mut tin = Tin::nuevo(&g, &[]).unwrap().0;
    let c = vec![[2.0, 2.0], [8.0, 2.0], [8.0, 8.0], [2.0, 8.0]];
    let h = vec![[4.0, 4.0], [6.0, 4.0], [6.0, 6.0], [4.0, 6.0]];
    tin.recortar(vec![c.clone()], vec![h]).unwrap();
    assert!((tin.estadisticas().area - 32.0).abs() < 1e-12);
    // Un contorno igual al hueco no deja nada.
    tin.recortar(vec![c.clone()], vec![c]).unwrap();
    assert!(tin.caras.is_empty());
    assert_eq!(tin.estadisticas(), anahi_geom::Estadisticas::default());
}

#[test]
fn poligonos_que_se_cruzan_a_si_mismos() {
    let ele = [[0.0, 0.0], [4.0, 0.0], [4.0, 2.0], [2.0, 2.0], [2.0, 4.0], [0.0, 4.0]];
    assert_eq!(cruce_propio(&ele), None);
    assert_eq!(
        cruce_propio(&[[0.0, 0.0], [4.0, 4.0], [4.0, 0.0], [0.0, 4.0]]),
        Some([2.0, 2.0])
    );
    // Toca un vértice propio, o vuelve sobre su lado.
    assert!(cruce_propio(&[[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [2.0, 0.0], [0.0, 4.0]]).is_some());
    assert!(cruce_propio(&[[0.0, 0.0], [4.0, 0.0], [2.0, 0.0]]).is_some());
}

#[test]
fn estadisticas_de_un_plano_inclinado() {
    let (gx, gy) = (0.03_f64, -0.04_f64);
    let e = plano(gx, gy, 100.0).estadisticas();
    cerca(e.pendiente_media, 0.05, 1e-9);
    cerca(e.pendiente_maxima, 0.05, 1e-6);
    cerca(e.area_real, e.area * (1.0 + 0.0025_f64).sqrt(), 1e-9);
}

/// Corte, relleno y área total sumando las piezas exactas de la superficie final.
fn piezas(f: &Plataforma, tin: &Tin) -> [f64; 3] {
    let mut s = [0.0; 3];
    for c in &tin.caras {
        f.partir(c.map(|i| tin.vertices[i]), |suelo, v| {
            for i in 1..v.len() - 1 {
                let t = [v[0], v[i], v[i + 1]];
                let area =
                    ((t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[2][0] - t[0][0]) * (t[1][1] - t[0][1])) / 2.0;
                assert!(area > -1e-9);
                let dz = t.iter().map(|p| p[3] - p[2]).sum::<f64>() / 3.0;
                s[2] += area;
                match suelo {
                    Suelo::Corte => s[0] -= area * dz,
                    Suelo::Relleno => s[1] += area * dz,
                    Suelo::Natural => assert_eq!(dz, 0.0),
                }
                // La misma superficie que da la fórmula punto a punto.
                let g: [f64; 4] = std::array::from_fn(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0);
                assert!((f.cota_final(g[0], g[1], g[2]) - g[3]).abs() < 1e-9);
            }
        });
    }
    s
}

#[test]
fn la_superficie_final_en_piezas_es_exacta() {
    // Excavación de 5 m en terreno plano: prismoide con ingletes.
    let f = base();
    let [corte, relleno, area] = piezas(&f, &plano(0.0, 0.0, 5.0));
    let m = 1.5 * 5.0;
    cerca(
        corte,
        5.0 * 40.0 * 25.0 + (40.0 + 25.0) * 5.0 * m + 4.0 * 5.0 * m * m / 3.0,
        1e-9,
    );
    assert_eq!(relleno, 0.0);
    cerca(area, plano(0.0, 0.0, 5.0).estadisticas().area, 1e-9);
    // En un terreno cualquiera, lo mismo que una grilla fina.
    let puntos: Vec<Punto> = ondulado(500, 3)
        .iter()
        .map(|q| p(q.x - 50.0, q.y - 50.0, q.z - 10.0))
        .collect();
    let tin = Tin::nuevo(&puntos, &[]).unwrap().0;
    let f = Plataforma {
        largo: 30.0,
        ancho: 20.0,
        ..f
    };
    let [corte, relleno, area] = piezas(&f, &tin);
    let v = f.volumen(|x, y| tin.cota(x, y), 45.0, 0.1);
    cerca(corte, v.corte, 1e-3);
    cerca(relleno, v.relleno, 1e-3);
    cerca(area, tin.estadisticas().area, 1e-9);
}
