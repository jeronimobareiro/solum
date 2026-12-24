// SPDX-License-Identifier: GPL-3.0-or-later
//! Diagrama de masas: la tierra que se junta a lo largo del eje, y cuánto hay que llevarla.
//!
//! La curva sube donde sobra corte y baja donde hace falta relleno. Entre la curva y la línea de compensación
//! queda lo que se mueve dentro de la obra: su área es el transporte, en m³ por metro.

/// Menos que esto, en m³, es redondeo.
const NADA: f64 = 1e-9;
/// Niveles en que se mide cada compensación. Hasta acá, uno por vértice, y la cuenta es exacta.
const NIVELES: usize = 1500;

/// Tierra que se corta en un lugar y se pone en otro.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Acarreo {
    pub desde: f64,
    pub hasta: f64,
    pub volumen: f64,
    /// Volumen por distancia.
    pub momento: f64,
    /// Se lleva en el sentido del eje.
    pub adelante: bool,
    /// Lo que viaja más que la distancia libre, y su momento por encima de ella.
    pub largo: f64,
    pub momento_largo: f64,
}

impl Acarreo {
    pub fn distancia(&self) -> f64 {
        if self.volumen > 0.0 {
            self.momento / self.volumen
        } else {
            0.0
        }
    }
}

/// Tierra que sale de la obra o que hay que traer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Resto {
    pub desde: f64,
    pub hasta: f64,
    /// Positivo si sobra.
    pub volumen: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Masas {
    /// Distancia y volumen acumulado.
    pub curva: Vec<[f64; 2]>,
    /// Línea de compensación usada.
    pub linea: f64,
    /// Contra qué se compensa en cada lugar: la línea, y en las puntas lo que sobra o falta hasta llegar a ella.
    pub referencia: Vec<[f64; 2]>,
    /// Corte que rellena al costado, en el mismo tramo entre secciones.
    pub cruzado: f64,
    pub acarreos: Vec<Acarreo>,
    pub restos: Vec<Resto>,
}

/// Lugar, acumulado y referencia.
type Punto = [f64; 3];

/// La referencia va de `desde` a `hasta` lo más tarde que puede: acompaña a la curva solo cuando llega a un máximo nuevo.
fn referencia(curva: &[[f64; 2]], desde: f64, hasta: f64) -> Vec<Punto> {
    let signo = if hasta >= desde { 1.0 } else { -1.0 };
    let mut r = desde;
    let mut v: Vec<Punto> = curva.first().map(|q| [q[0], q[1], r]).into_iter().collect();
    for w in curva.windows(2) {
        let ([s0, a], [s1, b]) = (w[0], w[1]);
        let en = |m: f64| s0 + (s1 - s0) * (m - a) / (b - a);
        if signo * (hasta - r) > 0.0 && signo * (b - r) > 0.0 {
            if signo * (a - r) < 0.0 {
                v.push([en(r), r, r]);
            }
            if signo * (b - hasta) > 0.0 {
                r = hasta;
                v.push([en(r), r, r]);
            } else {
                r = b;
            }
        } else if (a - r) * (b - r) < 0.0 {
            v.push([en(r), r, r]);
        }
        v.push([s1, b, r]);
    }
    v
}

/// Mide una compensación: lo que hay entre la curva y la referencia, de un cero al siguiente.
fn medir(v: &[[f64; 2]], adelante: bool, libre: f64) -> Acarreo {
    let mut a = Acarreo {
        desde: v[0][0],
        hasta: v[v.len() - 1][0],
        adelante,
        ..Acarreo::default()
    };
    let mut niveles: Vec<f64> = v.iter().map(|q| q[1]).collect();
    niveles.sort_by(f64::total_cmp);
    niveles.dedup_by(|a, b| *a - *b < NADA);
    if niveles.len() > NIVELES {
        let ultimo = niveles.len() - 1;
        niveles = (0..=NIVELES).map(|i| niveles[i * ultimo / NIVELES]).collect();
    }
    let mut cruces: Vec<[f64; 2]> = Vec::new();
    for n in niveles.windows(2) {
        let (alto, medio) = (n[1] - n[0], f64::midpoint(n[0], n[1]));
        cruces.clear();
        for w in v.windows(2) {
            let ([s0, y0], [s1, y1]) = (w[0], w[1]);
            if (y0 - medio) * (y1 - medio) < 0.0 {
                cruces.push([n[0], n[1]].map(|y| s0 + (s1 - s0) * (y - y0) / (y1 - y0)));
            }
        }
        // La curva empieza y termina en cero: sube y baja la misma cantidad de veces.
        for c in cruces.chunks_exact(2) {
            let ancho = [c[1][0] - c[0][0], c[1][1] - c[0][1]];
            a.volumen += alto;
            a.momento += alto * f64::midpoint(ancho[0], ancho[1]);
            let (x, y) = (ancho[0].max(ancho[1]) - libre, ancho[0].min(ancho[1]) - libre);
            if y >= 0.0 {
                a.largo += alto;
                a.momento_largo += alto * f64::midpoint(x, y);
            } else if x > 0.0 {
                let parte = alto * x / (x - y);
                a.largo += parte;
                a.momento_largo += parte * x / 2.0;
            }
        }
    }
    a
}

impl Masas {
    /// `tramos` es el lugar de cada sección con el corte y el relleno desde la anterior, el relleno ya medido en
    /// tierra de corte. `linea` es la de compensación; si falta, la que pide menos transporte sin traer ni sacar de más.
    pub fn nuevas(tramos: &[[f64; 3]], linea: Option<f64>, libre: f64) -> Self {
        let mut m = Self::default();
        let mut acumulado = 0.0;
        for [s, corte, relleno] in tramos {
            acumulado += corte - relleno;
            m.cruzado += corte.min(*relleno);
            m.curva.push([*s, acumulado]);
        }
        let (Some(primero), Some(ultimo)) = (m.curva.first().copied(), m.curva.last().copied()) else {
            return m;
        };
        m.curva[0][1] = 0.0;
        // Lo que viniera antes de la primera sección no tiene largo donde repartirse.
        debug_assert!(primero[1].abs() < NADA);
        let (menor, mayor) = (m.curva.iter()).fold((0.0_f64, 0.0_f64), |(a, b), q| (a.min(q[1]), b.max(q[1])));
        m.linea = linea.map_or_else(|| m.menor_transporte(ultimo[1]), |l| l.clamp(menor, mayor));
        let puntos = m.puntos(m.linea);
        m.referencia = puntos.iter().map(|q| [q[0], q[2]]).collect();
        let mut vuelta: Vec<[f64; 2]> = Vec::new();
        for (i, [s, a, r]) in puntos.iter().enumerate() {
            let d = a - r;
            if let Some(antes) = i.checked_sub(1).map(|i| puntos[i])
                && (r - antes[2]).abs() > 0.0
            {
                let volumen = r - antes[2];
                match m.restos.last_mut() {
                    Some(u) if u.hasta == antes[0] && u.volumen * volumen > 0.0 => {
                        (u.hasta, u.volumen) = (*s, u.volumen + volumen);
                    }
                    _ => m.restos.push(Resto {
                        desde: antes[0],
                        hasta: *s,
                        volumen,
                    }),
                }
            }
            if d.abs() > NADA {
                if vuelta.is_empty() {
                    let antes = i.checked_sub(1).map_or(*s, |i| puntos[i][0]);
                    vuelta.push([antes, 0.0]);
                }
                vuelta.push([*s, d]);
            } else if !vuelta.is_empty() {
                let adelante = vuelta[1][1] > 0.0;
                vuelta.iter_mut().for_each(|q| q[1] = q[1].abs());
                vuelta.push([*s, 0.0]);
                let a = medir(&vuelta, adelante, libre);
                if a.volumen > NADA {
                    m.acarreos.push(a);
                }
                vuelta.clear();
            }
        }
        m
    }

    fn puntos(&self, linea: f64) -> Vec<Punto> {
        let v = &self.curva;
        let fin = v.last().map_or(0.0, |q| q[1]);
        // Último lugar donde la curva pasa por la línea: desde ahí ya no vuelve.
        let i = v.windows(2).rposition(|w| (w[0][1] - linea) * (w[1][1] - linea) <= 0.0);
        let Some(i) = i.filter(|_| linea != fin) else {
            return referencia(v, 0.0, linea);
        };
        let ([s0, a], [s1, b]) = (v[i], v[i + 1]);
        let s = if a == b {
            s1
        } else {
            s0 + (s1 - s0) * (linea - a) / (b - a)
        };
        let mut antes = v[..=i].to_vec();
        let mut despues = vec![[s, linea]];
        antes.push([s, linea]);
        despues.extend_from_slice(&v[i + 1..]);
        let mut p = referencia(&antes, 0.0, linea);
        p.extend(referencia(&despues, linea, fin).into_iter().skip(1));
        p
    }

    /// Área entre la curva y su referencia.
    fn transporte(&self, linea: f64) -> f64 {
        (self.puntos(linea).windows(2))
            .map(|w| (w[1][0] - w[0][0]) * f64::midpoint((w[0][1] - w[0][2]).abs(), (w[1][1] - w[1][2]).abs()))
            .sum()
    }

    /// Entre cero y el final, porque más afuera habría que traer tierra por una punta para sacarla por la otra.
    fn menor_transporte(&self, fin: f64) -> f64 {
        const PARTES: u32 = 24;
        let (mut a, mut b) = (fin.min(0.0), fin.max(0.0));
        let mut mejor = (f64::MAX, 0.0);
        for _ in 0..6 {
            let paso = (b - a) / f64::from(PARTES);
            for i in 0..=PARTES {
                let l = a + paso * f64::from(i);
                let t = self.transporte(l);
                if t < mejor.0 - 1e-9 * t {
                    mejor = (t, l);
                }
            }
            (a, b) = ((mejor.1 - paso).max(a), (mejor.1 + paso).min(b));
        }
        mejor.1
    }

    /// Lo que sobra al final, o lo que falta si es negativo.
    pub fn neto(&self) -> f64 {
        self.curva.last().map_or(0.0, |q| q[1])
    }

    /// Lo que hay que sacar de la obra y lo que hay que traer.
    pub fn sobra_y_falta(&self) -> [f64; 2] {
        (self.restos.iter()).fold([0.0; 2], |[a, b], r| {
            [a + r.volumen.max(0.0), b + (-r.volumen).max(0.0)]
        })
    }

    /// Todo lo que se lleva a lo largo del eje, junto.
    pub fn total(&self) -> Acarreo {
        (self.acarreos.iter()).fold(Acarreo::default(), |t, a| Acarreo {
            volumen: t.volumen + a.volumen,
            momento: t.momento + a.momento,
            largo: t.largo + a.largo,
            momento_largo: t.momento_largo + a.momento_largo,
            ..t
        })
    }

    pub fn en(&self, s: f64) -> Option<f64> {
        let v = &self.curva;
        let i = v.partition_point(|q| q[0] <= s).clamp(1, v.len().max(2) - 1);
        let (a, b) = (v.get(i - 1)?, v.get(i)?);
        (s >= a[0] - 1e-6 && s <= b[0] + 1e-6).then(|| a[1] + (b[1] - a[1]) * (s - a[0]) / (b[0] - a[0]))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn cerca(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6 * b.abs().max(1.0)
    }

    /// 100 m cortando 10 m³ por metro y 100 m rellenando lo mismo: 1.000 m³ que viajan 100 m en promedio.
    #[test]
    fn un_corte_que_llena_su_relleno() {
        let t = [[0.0, 0.0, 0.0], [100.0, 1000.0, 0.0], [200.0, 0.0, 1000.0]];
        let m = Masas::nuevas(&t, None, 50.0);
        assert_eq!((m.linea, m.neto(), m.acarreos.len(), m.restos.len()), (0.0, 0.0, 1, 0));
        let a = m.acarreos[0];
        assert!(a.adelante && cerca(a.volumen, 1000.0) && cerca(a.distancia(), 100.0));
        // Viajan más de 50 m los que están a más de 25 m del cambio: 750 m³, a 125 m en promedio, 75 de más.
        assert!(cerca(a.largo, 750.0) && cerca(a.momento_largo, 750.0 * 75.0), "{a:?}");
        // Al revés, la tierra vuelve.
        let r = [[0.0, 0.0, 0.0], [100.0, 0.0, 1000.0], [200.0, 1000.0, 0.0]];
        let a = Masas::nuevas(&r, None, 50.0).acarreos[0];
        assert!(!a.adelante && cerca(a.momento, 100_000.0));
    }

    /// Corte de 1.000 y relleno de 600: sobran 400, y conviene que sean los que están más lejos.
    #[test]
    fn lo_que_sobra_es_lo_mas_lejano() {
        let t = [[0.0, 0.0, 0.0], [100.0, 1000.0, 0.0], [160.0, 0.0, 600.0]];
        let m = Masas::nuevas(&t, Some(400.0), 0.0);
        // Los primeros 400 m³ salen de los primeros 40 m, y el resto viaja (60 + 60) / 2.
        assert_eq!(m.restos.len(), 1);
        let r = m.restos[0];
        assert!(cerca(r.desde, 0.0) && cerca(r.hasta, 40.0) && cerca(r.volumen, 400.0));
        assert!(cerca(m.acarreos[0].volumen, 600.0) && cerca(m.acarreos[0].distancia(), 60.0));
        // Es lo que menos transporte pide, y la automática lo encuentra. En cero, lo que sobra se saca igual del comienzo.
        assert!(cerca(Masas::nuevas(&t, None, 0.0).total().momento, 36_000.0));
        assert!(cerca(Masas::nuevas(&t, Some(0.0), 0.0).total().momento, 36_000.0));
    }

    #[test]
    fn las_cuentas_cierran_con_cualquier_linea() {
        // Una obra revuelta, con corte y relleno en el mismo tramo.
        let mut x = 7u64;
        let mut azar = || {
            x = x
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            #[allow(clippy::cast_precision_loss)]
            let v = (x >> 40) as f64 / f64::from(1 << 24);
            v
        };
        for caso in 0..60 {
            let mut t = vec![[0.0; 3]];
            for i in 1..40 {
                let onda = (f64::from(i) / 5.0 + f64::from(caso)).sin();
                let (a, b) = (azar() * 100.0, azar() * 100.0);
                t.push([f64::from(i) * 20.0, a * (1.0 + onda), b * (1.0 - onda)]);
            }
            let suma = |k: usize| t.iter().map(|q| q[k]).sum::<f64>();
            let auto = Masas::nuevas(&t, None, 100.0);
            for linea in [None, Some(0.0), Some(auto.neto()), Some(150.0), Some(-200.0)] {
                let m = Masas::nuevas(&t, linea, 100.0);
                let ([sobra, falta], total) = (m.sobra_y_falta(), m.total());
                assert!(cerca(m.cruzado + total.volumen + sobra, suma(1)), "{caso} {linea:?}");
                assert!(cerca(m.cruzado + total.volumen + falta, suma(2)), "{caso} {linea:?}");
                assert!(cerca(m.neto(), suma(1) - suma(2)) && cerca(sobra - falta, m.neto()));
                assert!(cerca(total.momento, m.transporte(m.linea)));
                assert!(total.largo <= total.volumen + 1e-6 && total.momento_largo <= total.momento + 1e-6);
                assert!(total.momento_largo >= total.momento - 100.0 * total.volumen - 1e-6);
                // Sin distancia libre, todo cuenta.
                let todo = Masas::nuevas(&t, Some(m.linea), 0.0).total();
                assert!(cerca(todo.largo, todo.volumen) && cerca(todo.momento_largo, todo.momento));
            }
            for linea in [0.0, auto.neto(), auto.neto() / 2.0, auto.neto() / 3.0] {
                assert!(auto.total().momento <= Masas::nuevas(&t, Some(linea), 0.0).total().momento * (1.0 + 1e-6));
            }
        }
    }

    #[test]
    fn sin_tierra_no_hay_nada() {
        assert_eq!(Masas::nuevas(&[], None, 0.0), Masas::default());
        let m = Masas::nuevas(&[[0.0; 3], [20.0, 0.0, 0.0]], None, 0.0);
        assert!(m.acarreos.is_empty() && m.restos.is_empty() && m.en(10.0) == Some(0.0));
    }
}
