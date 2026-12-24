// SPDX-License-Identifier: GPL-3.0-or-later
//! Cotas que cumplen los límites con la menor excavación.

use crate::{Red, Terreno, entre};

/// Cada cuánto se mira el terreno sobre un tubo.
pub(crate) const PASO: f64 = 1.0;

/// Distancia desde el comienzo y cota del terreno sobre el tubo.
pub(crate) fn perfil(r: &Red, tubo: usize, terreno: Terreno) -> Vec<(f64, f64)> {
    let ([a, b], largo) = (r.puntas(tubo), r.largo(tubo));
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // acotado
    let n = (largo / PASO).ceil().clamp(1.0, 5000.0) as usize;
    (0..=n)
        .filter_map(|i| {
            let k = i as f64 / n as f64;
            Some((k * largo, terreno(entre(a, b, k))?))
        })
        .collect()
}

/// Cuánto pesa que un tubo termine alto frente a lo que se excava en él, según el largo de los que siguen.
const PESOS: [f64; 4] = [0.0, 0.35, 0.7, 1.0];

impl Red {
    /// Pone las cotas de esos tubos, del más alto al más bajo por donde va el agua. Los demás no se tocan.
    pub fn proponer(&mut self, tubos: &[usize], terreno: Terreno) -> Result<(), String> {
        if self.clase.a_presion() {
            self.enterrar(tubos, terreno);
            return Ok(());
        }
        let c = self.criterios;
        let orden: Vec<usize> = (self.orden()?.into_iter()).filter(|i| tubos.contains(i)).collect();
        // El fondo no puede pasar de acá para que quede la tapada.
        let techos: Vec<Vec<(f64, f64)>> = (orden.iter())
            .map(|i| {
                let m = self.tubos[*i].medida;
                (perfil(self, *i, terreno).into_iter())
                    .map(|(s, z)| (s, z - c.tapada_minima - m.interior - m.espesor))
                    .collect()
            })
            .collect();
        // Un tubo que ahorra bajando mucho entierra a todos los que siguen: se prueba con distinto cuidado.
        let mut mejor: Option<(f64, Self)> = None;
        for peso in PESOS {
            let mut r = self.clone();
            for (i, techo) in orden.iter().zip(&techos) {
                r.acomodar(*i, techo, peso)?;
            }
            for (i, techo) in orden.iter().zip(&techos).rev() {
                r.evitar_caida(*i, techo);
            }
            let excava = -orden.iter().map(|i| r.altura(*i)).sum::<f64>();
            if mejor.as_ref().is_none_or(|(e, _)| excava < e - 1e-6) {
                mejor = Some((excava, r));
            }
        }
        if let Some((_, r)) = mejor {
            *self = r;
        }
        Ok(())
    }

    /// Pone los nudos a presión lo más arriba que deja la tapada. Los que tienen algún tubo ajeno no se mueven.
    fn enterrar(&mut self, tubos: &[usize], terreno: Terreno) {
        let c = self.criterios;
        // Hasta dónde puede subir el eje de cada tubo.
        let techos: Vec<(usize, Vec<(f64, f64)>)> = (tubos.iter())
            .map(|i| {
                let baja = c.tapada_minima + self.tubos[*i].medida.exterior() / 2.0;
                let v = perfil(self, *i, terreno).into_iter().map(|(s, z)| (s, z - baja));
                (*i, v.collect())
            })
            .collect();
        let libre: Vec<bool> = (0..self.camaras.len())
            .map(|n| self.llegan(n).chain(self.salen(n)).all(|i| tubos.contains(&i)))
            .collect();
        let mut eje: Vec<f64> = (0..self.camaras.len())
            .map(|n| {
                if libre[n] {
                    f64::MAX
                } else {
                    self.eje(n).unwrap_or(f64::MAX)
                }
            })
            .collect();
        for (i, techo) in &techos {
            let t = &self.tubos[*i];
            for (n, punta) in [(t.desde, techo.first()), (t.hasta, techo.last())] {
                if let Some((_, z)) = punta.filter(|_| libre[n]) {
                    eje[n] = eje[n].min(*z);
                }
            }
        }
        // Fuera del terreno, como el más bajo de los que sí se saben.
        let suelto = eje.iter().copied().fold(f64::MAX, f64::min);
        let suelto = if suelto == f64::MAX { 0.0 } else { suelto };
        eje.iter_mut().filter(|z| **z == f64::MAX).for_each(|z| *z = suelto);
        // Bajar un nudo nunca le saca tapada a otro tubo: con una pasada alcanza.
        for (i, techo) in &techos {
            let (a, b, largo) = (self.tubos[*i].desde, self.tubos[*i].hasta, self.largo(*i));
            let asoma = |eje: &[f64]| {
                let z = |s: f64| eje[a] + (eje[b] - eje[a]) * s / largo;
                techo.iter().map(|(s, t)| z(*s) - t).fold(0.0, f64::max)
            };
            let falta = asoma(&eje);
            match (libre[a], libre[b]) {
                (false, false) => {}
                (true, true) => {
                    eje[a] -= falta;
                    eje[b] -= falta;
                }
                (mueve_a, _) => {
                    // Con una punta fija, la otra baja lo que haga falta, hasta donde se puede.
                    let (n, fija) = if mueve_a { (a, eje[b]) } else { (b, eje[a]) };
                    let desde_la_fija = |s: f64| if mueve_a { largo - s } else { s };
                    let hace_falta = (techo.iter().map(|(s, t)| (desde_la_fija(*s), *t)))
                        .filter(|(s, _)| *s > 1.0)
                        .map(|(s, t)| fija + (t - fija) * largo / s);
                    let piso = eje[n] - c.tapada_maxima;
                    eje[n] = hace_falta.fold(eje[n], f64::min).max(piso);
                }
            }
        }
        for (n, z) in eje.into_iter().enumerate().filter(|(n, _)| libre[*n]) {
            self.poner_eje(n, (z * 100.0 + 1e-6).floor() / 100.0);
        }
        // Un tubo nuevo entre nudos que no se mueven toma su cota.
        for n in (0..self.camaras.len()).filter(|n| !libre[*n]) {
            let viejo =
                (self.llegan(n).map(|i| (i, 1)).chain(self.salen(n).map(|i| (i, 0)))).find(|(i, _)| !tubos.contains(i));
            if let Some((i, punta)) = viejo {
                let z = self.tubos[i].cotas[punta] + self.tubos[i].medida.interior / 2.0;
                self.poner_eje(n, z);
            }
        }
    }

    /// Altura media de un tubo por lo que ocupa su zanja: cuanto más, menos se excava.
    fn altura(&self, i: usize) -> f64 {
        let t = &self.tubos[i];
        let ancho = t.medida.exterior() + 2.0 * self.criterios.sobreancho;
        f64::midpoint(t.cotas[0], t.cotas[1]) * self.largo(i) * ancho
    }

    /// Baja un tubo que llega demasiado alto a su cámara, si puede sin pasarse de pendiente ni de tapada.
    fn evitar_caida(&mut self, i: usize, techo: &[(f64, f64)]) {
        let c = self.criterios;
        let largo = self.largo(i);
        let sale = self.salen(self.tubos[i].hasta).map(|k| self.tubos[k].cotas[0]);
        let Some(sale) = sale.min_by(f64::total_cmp) else {
            return;
        };
        let [z0, z1] = self.tubos[i].cotas;
        let llega = ((sale + c.caida_maxima) * 100.0 + 1e-6).floor() / 100.0;
        if z1 <= llega {
            return;
        }
        // Al centímetro, y sin pasarse de pendiente por el redondeo.
        let empieza = z0.min(((llega + c.pendiente_maxima * largo) * 100.0 + 1e-6).floor() / 100.0);
        let baja = (empieza - llega) / largo;
        let hondo = techo.iter().map(|(s, t)| t - (empieza - baja * s)).fold(0.0, f64::max);
        if hondo + c.tapada_minima <= c.tapada_maxima {
            self.tubos[i].cotas = [empieza, llega];
        }
    }

    /// Las cotas de un tubo, sin mirar cuánto cae en la cámara a la que llega.
    fn acomodar(&mut self, i: usize, techo: &[(f64, f64)], peso: f64) -> Result<(), String> {
        let c = self.criterios;
        let (m, largo) = (self.tubos[i].medida, self.largo(i));
        // Ni el fondo ni el lomo pueden quedar más altos que los que llegan.
        let tope = (self.llegan(self.tubos[i].desde))
            .map(|k| &self.tubos[k])
            .map(|q| q.cotas[1].min(q.cotas[1] + q.medida.interior - m.interior))
            .fold(f64::MAX, f64::min);
        // Con esa pendiente, lo más alto que puede empezar.
        let empieza = |p: f64| techo.iter().map(|(s, t)| t + p * s).fold(tope, f64::min);
        let sigue: f64 = self.salen(self.tubos[i].hasta).map(|k| self.largo(k)).sum();
        // Cóncava: el máximo se encuentra achicando el intervalo. A igual excavación, menos pendiente.
        let conviene = |p: f64| {
            let z = empieza(p);
            largo * (z - p * largo / 2.0) + peso * sigue * (z - p * largo) - 1e-6 * p
        };
        let (mut a, mut b) = (c.pendiente_minima, c.pendiente_maxima.max(c.pendiente_minima));
        // Más abajo que esto, el que llega necesita un dispositivo de caída. Si no hay forma, que caiga.
        let llega = (self.llegan(self.tubos[i].desde)).map(|k| self.tubos[k].cotas[1]);
        let piso = llega.fold(f64::MIN, f64::max) - c.caida_maxima;
        let piso = piso.min(tope);
        if empieza(a) < piso && empieza(b) >= piso {
            let mut c = b;
            for _ in 0..60 {
                let m = f64::midpoint(a, c);
                if empieza(m) < piso { a = m } else { c = m }
            }
            a = c;
        }
        for _ in 0..60 {
            let (p, q) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
            if conviene(p) < conviene(q) {
                a = p;
            } else {
                b = q;
            }
        }
        let mut z = empieza(f64::midpoint(a, b));
        if z == f64::MAX {
            let camara = &self.camaras[self.tubos[i].desde];
            z = camara.tapa.ok_or_else(|| {
                format!(
                    "El tubo que sale de {} no pasa por el terreno: no hay de dónde sacar sus cotas.",
                    camara.nombre
                )
            })? - c.tapada_minima
                - m.interior
                - m.espesor;
        }
        // Al centímetro, para abajo: es lo que se replantea.
        let abajo = |z: f64| (z * 100.0 + 1e-6).floor() / 100.0;
        z = abajo(z);
        let hace_falta = (techo.iter().filter(|(s, _)| *s > 0.0)).map(|(s, t)| (z - t) / s);
        let pendiente = hace_falta.fold(c.pendiente_minima, f64::max);
        self.tubos[i].cotas = [z, abajo(z - pendiente * largo)];
        Ok(())
    }
}
