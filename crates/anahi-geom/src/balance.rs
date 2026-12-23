// SPDX-License-Identifier: GPL-3.0-or-later
//! Lo que se decide con los volúmenes: control por grilla y cota de equilibrio.

use std::collections::VecDeque;

use crate::Tin;
use crate::explanacion::{Explanacion, Plataforma, Volumen, explanar};
use crate::inglete::{Distancias, interior};
use crate::recortes::{caja, doble_area, en_convexo, se_tocan};

/// ¿Se pisan dos plataformas? Compartir un lado no es pisarse.
pub fn se_superponen(a: &Plataforma, b: &Plataforma) -> bool {
    if !se_tocan(&caja(&a.vertices), &caja(&b.vertices)) {
        return false;
    }
    let (de_a, de_b) = (interior(&a.vertices), interior(&b.vertices));
    let comun: f64 = de_a
        .iter()
        .flat_map(|t| de_b.iter().map(move |u| doble_area(&en_convexo(t, u)).abs() / 2.0))
        .sum();
    comun > 1e-4
}

/// Volumen total por una grilla de celdas de `paso` metros, para controlar el exacto.
///
/// No usa las piezas de [`explanar`]: en cada nodo toma la cota del terreno y los taludes por su
/// fórmula, y junta lo que está en contacto con alguna plataforma recorriendo las celdas vecinas.
/// `zona` es `[x0, y0, x1, y1]`. `None` si algún polígono no es válido.
pub fn control(tin: &Tin, plataformas: &[Plataforma], zona: [f64; 4], paso: f64) -> Option<Volumen> {
    let con: Vec<(&Plataforma, Distancias)> = plataformas
        .iter()
        .map(|f| {
            Some((
                f,
                f.distancias([zona[0] - paso, zona[1] - paso, zona[2] + paso, zona[3] + paso])?,
            ))
        })
        .collect::<Option<_>>()?;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // quien llama elige el paso
    let n = |a: f64, b: f64| ((b - a) / paso).ceil().max(1.0) as usize;
    let (columnas, filas) = (n(zona[0], zona[2]), n(zona[1], zona[3]));
    let mut dz = vec![0.0_f64; columnas * filas];
    let mut visto = vec![false; columnas * filas];
    let mut cola = VecDeque::new();
    for j in 0..filas {
        for i in 0..columnas {
            let p = [zona[0] + (i as f64 + 0.5) * paso, zona[1] + (j as f64 + 0.5) * paso];
            let Some(z) = tin.cota(p[0], p[1]) else { continue };
            let k = j * columnas + i;
            if let Some((f, _)) = con.iter().find(|(f, _)| f.contiene(p)) {
                dz[k] = f.cota - z;
                visto[k] = true;
                cola.push_back(k);
                continue;
            }
            let (techo, piso) = con
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(techo, piso), (f, d)| {
                    let d = d.en(p).unwrap_or(f64::INFINITY);
                    (
                        techo.min(f.cota + d / f.talud_corte),
                        piso.max(f.cota - d / f.talud_relleno),
                    )
                });
            dz[k] = z.max(piso).min(techo) - z;
        }
    }
    let mut v = Volumen::default();
    while let Some(k) = cola.pop_front() {
        let aporte = dz[k] * paso * paso;
        if aporte < 0.0 {
            v.corte -= aporte
        } else {
            v.relleno += aporte
        }
        let (i, j) = (k % columnas, k / columnas);
        let vecinas = [
            (i > 0).then(|| k - 1),
            (i + 1 < columnas).then(|| k + 1),
            (j > 0).then(|| k - columnas),
            (j + 1 < filas).then(|| k + columnas),
        ];
        for q in vecinas.into_iter().flatten() {
            // Un talud no pasa de corte a relleno sin tocar el terreno: ahí termina.
            if !visto[q] && dz[q] != 0.0 {
                visto[q] = true;
                cola.push_back(q);
            }
        }
    }
    Some(v)
}

/// Cota de la plataforma `k` con la que el corte de toda la obra alcanza justo para el relleno.
///
/// `factor` es cuánto corte pide cada m³ de relleno. `None` si ninguna cota lo logra.
pub fn equilibrio(tin: &Tin, plataformas: &[Plataforma], k: usize, factor: f64) -> Option<f64> {
    let mut f = plataformas.to_vec();
    let mut sobra = |cota: f64| -> Option<f64> {
        f[k].cota = cota;
        let t = explanar(tin, &f).ok()?.total();
        Some(t.corte - factor * t.relleno)
    };
    let e = tin.estadisticas();
    // Subir la plataforma siempre quita corte o agrega relleno: hay a lo sumo un cambio de signo.
    let (mut a, mut b) = (e.cota_min - 50.0, e.cota_max + 50.0);
    let (mut fa, mut fb) = (sobra(a)?, sobra(b)?);
    if fa < 0.0 || fb > 0.0 {
        return None;
    }
    // Regla falsa con la corrección de Illinois: converge rápido y no pierde el intervalo.
    let mut lado = 0;
    for _ in 0..60 {
        if b - a < 1e-7 || fa - fb <= 0.0 {
            break;
        }
        let c = (a * fb - b * fa) / (fb - fa);
        let fc = sobra(c)?;
        if fc.abs() < 1e-6 {
            return Some(c);
        }
        if fc > 0.0 {
            (a, fa) = (c, fc);
            if lado == 1 {
                fb /= 2.0;
            }
            lado = 1;
        } else {
            (b, fb) = (c, fc);
            if lado == -1 {
                fa /= 2.0;
            }
            lado = -1;
        }
    }
    Some(f64::midpoint(a, b))
}

impl Explanacion {
    pub fn total(&self) -> Volumen {
        self.volumenes.iter().fold(Volumen::default(), |t, v| Volumen {
            corte: t.corte + v.corte,
            relleno: t.relleno + v.relleno,
        })
    }
}
