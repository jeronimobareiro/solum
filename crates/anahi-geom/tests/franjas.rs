// SPDX-License-Identifier: GPL-3.0-or-later
//! Banquetas y franjas contra sus volúmenes exactos en terreno plano y contra una grilla en uno con relieve.
#![allow(clippy::unwrap_used)]

use anahi_geom::{
    Banqueta, Caida, Franja, Plataforma, Punto, Suelo, Tin, control, equilibrio, explanar, se_superponen,
};

const LADO: f64 = 20.0;

fn terreno(z: impl Fn(f64, f64) -> f64) -> Tin {
    let mut v = Vec::new();
    for i in 0..=30 {
        for j in 0..=30 {
            let (x, y) = (f64::from(i) * 5.0 - 75.0, f64::from(j) * 5.0 - 75.0);
            v.push(Punto { x, y, z: z(x, y) });
        }
    }
    Tin::nuevo(&v, &[]).unwrap().0
}

fn cuadrado(cota: f64) -> Plataforma {
    Plataforma {
        vertices: Plataforma::rectangulo([0.0; 2], LADO, LADO),
        cota,
        talud_corte: 1.0,
        talud_relleno: 1.5,
        ..Plataforma::default()
    }
}

/// Tronco de pirámide entre dos cuadrados a `a` y `b` metros del borde.
fn tronco(a: f64, b: f64, alto: f64) -> f64 {
    let (p, q) = (LADO + 2.0 * a, LADO + 2.0 * b);
    alto * (p * p + p * q + q * q) / 3.0
}

fn volumen(t: &Tin, f: &[Plataforma]) -> [f64; 2] {
    let v = explanar(t, f).unwrap().total();
    [v.corte, v.relleno]
}

fn casi(a: [f64; 2], b: [f64; 2]) {
    for k in 0..2 {
        assert!((a[k] - b[k]).abs() < 1e-6 * b[k].abs().max(1.0), "{a:?} frente a {b:?}");
    }
}

#[test]
fn banquetas_en_terreno_plano() {
    let t = terreno(|_, _| 0.0);
    let banqueta = Some(Banqueta { cada: 3.0, ancho: 2.0 });
    // Siete metros de corte 1:1: dos tramos de 3 m con su banqueta y uno de 1 m.
    let f = Plataforma {
        banqueta_corte: banqueta,
        ..cuadrado(-7.0)
    };
    let e = explanar(&t, std::slice::from_ref(&f)).unwrap();
    let total = e.total();
    let exacto = tronco(0.0, 3.0, 3.0) + tronco(5.0, 8.0, 3.0) + tronco(10.0, 11.0, 1.0);
    casi([total.corte, total.relleno], [exacto, 0.0]);
    // Los bordes son cuatro cuadrados: a 3, 5, 8 y 10 m.
    let largo: f64 = e.bordes.iter().map(|[a, b]| (a[0] - b[0]).hypot(a[1] - b[1])).sum();
    let esperado: f64 = [3.0, 5.0, 8.0, 10.0].iter().map(|d| 4.0 * (LADO + 2.0 * d)).sum();
    assert!((largo - esperado).abs() < 1e-3, "{largo} {esperado}");
    // En relleno, a 1,5:1.
    let f = Plataforma {
        banqueta_relleno: banqueta,
        ..cuadrado(7.0)
    };
    let exacto = tronco(0.0, 4.5, 3.0) + tronco(6.5, 11.0, 3.0) + tronco(13.0, 14.5, 1.0);
    casi(volumen(&t, &[f]), [0.0, exacto]);
    // Un talud que no llega a la altura no lleva banqueta.
    let f = Plataforma {
        banqueta_corte: Some(Banqueta { cada: 3.0, ancho: 2.0 }),
        ..cuadrado(-3.0)
    };
    casi(volumen(&t, &[f]), [tronco(0.0, 3.0, 3.0), 0.0]);
}

#[test]
fn cada_criterio_da_su_formula() {
    let t = terreno(|_, _| 0.0);
    let con = |cota: f64, franjas: Vec<Franja>| {
        let f = Plataforma {
            franjas,
            ..cuadrado(cota)
        };
        volumen(&t, &[f])
    };
    // Hasta una cota: del fondo a −2 con talud 2:1, y de ahí al terreno a 1:1.
    let exacto = tronco(0.0, 6.0, 3.0) + tronco(6.0, 8.0, 2.0);
    casi(
        con(-5.0, vec![Franja::HastaCota { cota: -2.0, talud: 2.0 }]),
        [exacto, 0.0],
    );
    // Una diferencia de cota de 3 m es lo mismo.
    casi(
        con(-5.0, vec![Franja::Desnivel { sube: 3.0, talud: 2.0 }]),
        [exacto, 0.0],
    );
    // Una distancia: 6 m que suben al 50 %.
    let ancho = Franja::Ancho {
        ancho: 6.0,
        pendiente: 0.5,
    };
    casi(con(-5.0, vec![ancho]), [exacto, 0.0]);
    // Un terraplén que baja 1 m y sigue bajando con su talud.
    let baja = Franja::Desnivel { sube: -1.0, talud: 4.0 };
    casi(
        con(3.0, vec![baja]),
        [0.0, tronco(0.0, 4.0, 1.0) + tronco(4.0, 7.0, 2.0)],
    );
}

#[test]
fn una_excavacion_en_dos_niveles_es_la_suma_de_sus_partes() {
    let t = terreno(|_, _| 0.0);
    // Zapata a −4 con talud 0,5:1 hasta −2, un piso de 3 m y el talud de la excavación grande.
    let f = Plataforma {
        franjas: vec![
            Franja::HastaCota { cota: -2.0, talud: 0.5 },
            Franja::Ancho {
                ancho: 3.0,
                pendiente: 0.0,
            },
        ],
        ..cuadrado(-4.0)
    };
    let grande = Plataforma {
        vertices: Plataforma::rectangulo([0.0; 2], LADO + 8.0, LADO + 8.0),
        ..cuadrado(-2.0)
    };
    let [arriba, _] = volumen(&t, &[grande]);
    casi(volumen(&t, &[f]), [arriba + tronco(0.0, 1.0, 2.0), 0.0]);
}

#[test]
fn en_relieve_coincide_con_la_grilla() {
    let t = terreno(|x, y| 6.0 * (x / 23.0).sin() + 5.0 * (y / 19.0).cos());
    let forma = vec![[-15.0, -12.0], [14.0, -10.0], [9.0, 2.0], [16.0, 13.0], [-4.0, 9.0]];
    let f = Plataforma {
        vertices: forma,
        cota: 1.0,
        desniveles: Vec::new(),
        caida: Some(Caida {
            pendiente: 0.03,
            acimut: 130.0,
        }),
        talud_corte: 0.8,
        talud_relleno: 1.3,
        franjas: vec![
            Franja::Ancho {
                ancho: 2.0,
                pendiente: -0.02,
            },
            Franja::Desnivel { sube: 1.5, talud: 1.0 },
        ],
        banqueta_corte: Some(Banqueta { cada: 1.5, ancho: 1.2 }),
        banqueta_relleno: Some(Banqueta { cada: 2.0, ancho: 1.0 }),
    };
    let otra = Plataforma {
        vertices: Plataforma::rectangulo([38.0, 5.0], 14.0, 16.0),
        cota: -3.0,
        ..f.clone()
    };
    let f = [f, otra];
    assert!(!se_superponen(&f[0], &f[1]));
    let exacto = volumen(&t, &f);
    let g = control(&t, &f, [-75.0, -75.0, 75.0, 75.0], 0.1).unwrap();
    for (a, b) in exacto.into_iter().zip([g.corte, g.relleno]) {
        assert!((a - b).abs() < 0.003 * b, "{a} {b}");
    }
    // Las piezas cubren todo lo que tocan una sola vez y casan entre ellas: el equilibrio también da cero.
    let z = equilibrio(&t, &f, 0, 1.0).unwrap();
    let v = volumen(
        &t,
        &[
            Plataforma {
                cota: z,
                ..f[0].clone()
            },
            f[1].clone(),
        ],
    );
    assert!((v[0] - v[1]).abs() < 0.5, "{v:?}");
    let e = explanar(&t, &f).unwrap();
    assert!(e.piezas.iter().any(|p| p.banqueta && p.suelo == Suelo::Corte));
    // Con franjas de 20 m más ya se pisan.
    let mut g = f.clone();
    g[0].franjas.push(Franja::Ancho {
        ancho: 20.0,
        pendiente: 0.0,
    });
    assert!(se_superponen(&g[0], &g[1]) && se_superponen(&g[1], &g[0]));
}

#[test]
fn una_plataforma_inclinada_da_su_volumen_analitico() {
    let t = terreno(|_, _| 0.0);
    // Rampa de 20 × 20 al 10 % que baja hacia el este, toda en corte: de −3 en el oeste a −5 en el este.
    let f = Plataforma {
        caida: Some(Caida {
            pendiente: 0.1,
            acimut: 90.0,
        }),
        ..cuadrado(-4.0)
    };
    assert!((f.cota_en([-10.0, 3.0]) + 3.0).abs() < 1e-12 && (f.cota_en([10.0, 0.0]) + 5.0).abs() < 1e-12);
    // La plataforma sola quita su área por la cota del centro. Los taludes siguen a la plataforma a 1:1:
    // en el lado norte y sur llegan al terreno a la profundidad del borde; a lo largo de x, con 1 ± 0,1.
    let paso = 0.01;
    let n = (60.0 / paso) as i32;
    let mut taludes = 0.0;
    for i in 0..n {
        // Franja de ancho dx a lo largo de y: integral exacta de un triángulo en y.
        let x = -30.0 + (f64::from(i) + 0.5) * paso;
        let fuera = (x.abs() - 10.0).max(0.0);
        let hondo = 4.0 + 0.1 * x;
        // Altura que falta en y = 10 y más afuera: el inglete no sube hasta pasar la distancia en x.
        let queda = (hondo - fuera).max(0.0);
        // Adentro de |y| ≤ 10 + fuera la distancia es la de x; después sube 1 por metro.
        let centro = if fuera > 0.0 { queda * (20.0 + 2.0 * fuera) } else { 0.0 };
        taludes += (centro + queda * queda) * paso;
    }
    let [corte, relleno] = volumen(&t, &[f]);
    assert_eq!(relleno, 0.0);
    let exacto = 400.0 * 4.0 + taludes;
    assert!((corte / exacto - 1.0).abs() < 1e-5, "{corte} {exacto}");
}
