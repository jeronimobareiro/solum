// SPDX-License-Identifier: GPL-3.0-or-later
//! La sección tipo de un camino apoyada en el terreno: calzada, cunetas y taludes.

use crate::secciones::{Areas, areas};

/// Franja de la sección tipo, del eje hacia afuera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Parte {
    pub ancho: f64,
    /// Tangente hacia afuera: −0,02 baja 2 %.
    pub pendiente: f64,
    /// Lleva las capas del paquete estructural.
    pub paquete: bool,
    /// Solo se construye donde el borde queda en corte, como una cuneta.
    pub solo_corte: bool,
    /// Gira con el peralte.
    pub gira: bool,
}

/// Cómo va el talud, además de su inclinación de siempre.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Regla {
    /// Hasta qué altura vale otra inclinación, y cuál: un talud bajo suele poder ser más tendido.
    pub bajo: Option<[f64; 2]>,
    /// Escalón horizontal: cada cuánta altura, y su ancho.
    pub banqueta: Option<[f64; 2]>,
    pub muro: Option<Muro>,
}

/// Un muro donde el talud no entra, con la altura justa. En corte va al borde del camino y el talud sigue
/// arriba; en relleno va al pie del talud.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Muro {
    /// Hasta qué distancia del eje se puede llegar.
    pub limite: f64,
    /// Inclinación de su cara, horizontal por vertical. Nunca cero: sería un escalón.
    pub cara: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tipo {
    /// Izquierda y derecha.
    pub lados: [Vec<Parte>; 2],
    /// Horizontal por vertical.
    pub talud_corte: f64,
    pub talud_relleno: f64,
    pub regla_corte: Regla,
    pub regla_relleno: Regla,
    /// Alto de todas las capas del paquete.
    pub espesor: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cara {
    /// Lugar en la lista de partes de su lado.
    Parte(usize),
    /// El talud que llega al terreno.
    Corte,
    Relleno,
    /// Talud entre dos banquetas, contado desde la calzada.
    CorteAlto(usize),
    RellenoAlto(usize),
    Banqueta(usize),
    Muro,
}

/// Quiebre de la sección. `cara` es lo que hay entre este y el anterior.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Nudo {
    /// Distancia al eje, siempre positiva.
    pub distancia: f64,
    pub cota: f64,
    pub cara: Cara,
}

/// Sección ya apoyada.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Armada {
    /// Izquierda y derecha, desde el eje hacia afuera.
    pub lados: [Vec<Nudo>; 2],
    /// Si el talud de cada lado llegó al terreno.
    pub cierra: [bool; 2],
    pub areas: Areas,
    /// Ancho que lleva paquete, y ese ancho por el desvío de su centro.
    pub paquete: [f64; 2],
}

fn cota(terreno: &[[f64; 2]], d: f64) -> Option<f64> {
    let (a, b) = (terreno.first()?, terreno.last()?);
    if terreno.len() < 2 || d < a[0] - 1e-9 || d > b[0] + 1e-9 {
        return None;
    }
    let i = terreno.partition_point(|q| q[0] <= d).clamp(1, terreno.len() - 1);
    let (p, q) = (terreno[i - 1], terreno[i]);
    let k = if q[0] > p[0] { (d - p[0]) / (q[0] - p[0]) } else { 0.0 };
    Some(p[1] + k * (q[1] - p[1]))
}

/// Primer lugar, de `d0` hacia afuera, donde una recta con esa pendiente toca el terreno.
fn llegar(terreno: &[[f64; 2]], d0: f64, z0: f64, pendiente: f64) -> Option<[f64; 2]> {
    let recta = |d: f64| z0 + pendiente * (d - d0);
    let mut antes = [d0, cota(terreno, d0)? - z0];
    for q in terreno.iter().filter(|q| q[0] > d0) {
        let h = q[1] - recta(q[0]);
        if antes[1] * h <= 0.0 {
            let k = if antes[1] == h { 0.0 } else { antes[1] / (antes[1] - h) };
            let d = antes[0] + k * (q[0] - antes[0]);
            return Some([d, recta(d)]);
        }
        antes = [q[0], h];
    }
    None
}

/// Pendiente de una parte que gira, con la calzada de su lado en `ahora` y su pendiente en recta en `recta`.
///
/// Lo que baja más que la calzada, como una banquina, la acompaña: del lado de adentro cuando el peralte la
/// alcanza, y del de afuera mientras la calzada se levanta, hasta quedar en el mismo plano.
fn girada(p: f64, recta: f64, ahora: f64) -> f64 {
    if (p - recta).abs() < 1e-9 {
        return ahora;
    }
    let bombeo = recta.abs();
    if ahora <= -bombeo || bombeo == 0.0 {
        return p.min(ahora);
    }
    let k = ((ahora + bombeo) / (2.0 * bombeo)).clamp(0.0, 1.0);
    p.min(-bombeo) * (1.0 - k) + ahora * k
}

/// Un lado, con el terreno medido desde el eje hacia afuera.
fn lado(partes: &[Parte], t: &Tipo, rasante: f64, peralte: Option<f64>, terreno: &[[f64; 2]]) -> (Vec<Nudo>, bool) {
    let recta = partes.iter().find(|p| p.gira).map(|p| p.pendiente);
    let primera = partes.iter().position(|p| !p.solo_corte).unwrap_or(0);
    let mut v = vec![Nudo {
        distancia: 0.0,
        cota: rasante,
        cara: Cara::Parte(primera),
    }];
    let (mut d, mut z) = (0.0, rasante);
    let mut poner = |v: &mut Vec<Nudo>, solo_corte: bool| {
        for (i, p) in partes
            .iter()
            .enumerate()
            .filter(|(_, p)| p.solo_corte == solo_corte && p.ancho > 0.0)
        {
            d += p.ancho;
            z += p.ancho
                * match (recta, peralte) {
                    (Some(recta), Some(ahora)) if p.gira => girada(p.pendiente, recta, ahora),
                    _ => p.pendiente,
                };
            v.push(Nudo {
                distancia: d,
                cota: z,
                cara: Cara::Parte(i),
            });
        }
        [d, z]
    };
    let [borde, z_borde] = poner(&mut v, false);
    let Some(suelo) = cota(terreno, borde) else {
        return (v, false);
    };
    let [mut d0, mut z0] = [borde, z_borde];
    if suelo > z_borde {
        [d0, z0] = poner(&mut v, true);
    }
    let Some(suelo) = cota(terreno, d0) else {
        return (v, false);
    };
    if (suelo - z0).abs() < 1e-9 {
        return (v, true);
    }
    let (cara, pendiente) = if suelo > z0 {
        (Cara::Corte, 1.0 / t.talud_corte)
    } else {
        (Cara::Relleno, -1.0 / t.talud_relleno)
    };
    let regla = if suelo > z0 { t.regla_corte } else { t.regla_relleno };
    let cierra = match regla.muro {
        Some(m) => con_muro(&mut v, terreno, cara, pendiente, regla, m),
        None => talud(&mut v, terreno, cara, pendiente, regla),
    };
    (v, cierra)
}

/// Sigue desde el último nudo hasta el terreno. Dice si llegó.
fn talud(v: &mut Vec<Nudo>, terreno: &[[f64; 2]], cara: Cara, pendiente: f64, regla: Regla) -> bool {
    /// Con esto alcanza para cualquier obra; más es un dato mal escrito.
    const BANQUETAS: usize = 200;
    let Some(borde) = v.last().copied() else { return false };
    let signo = pendiente.signum();
    let nudo = |[distancia, cota]: [f64; 2], cara| Nudo { distancia, cota, cara };
    if let Some([alto, talud]) = regla.bajo
        && let Some(pie) = llegar(terreno, borde.distancia, borde.cota, signo / talud)
        && (pie[1] - borde.cota).abs() <= alto
    {
        v.push(nudo(pie, cara));
        return true;
    }
    let [mut d, mut z] = [borde.distancia, borde.cota];
    for k in 0..BANQUETAS {
        let pie = llegar(terreno, d, z, pendiente);
        let Some([cada, ancho]) = regla.banqueta else {
            v.extend(pie.map(|q| nudo(q, cara)));
            return pie.is_some();
        };
        if let Some(q) = pie.filter(|q| (q[1] - z).abs() <= cada + 1e-9) {
            v.push(nudo(q, cara));
            return true;
        }
        [d, z] = [d + cada / pendiente.abs(), z + signo * cada];
        if cota(terreno, d).is_none() {
            return false;
        }
        let alto = if cara == Cara::Corte {
            Cara::CorteAlto(k)
        } else {
            Cara::RellenoAlto(k)
        };
        v.push(nudo([d, z], alto));
        // El terreno puede terminar el talud en la banqueta misma.
        if let Some(q) = llegar(terreno, d, z, 0.0).filter(|q| q[0] <= d + ancho) {
            v.push(nudo(q, cara));
            return true;
        }
        d += ancho;
        if cota(terreno, d).is_none() {
            return false;
        }
        v.push(nudo([d, z], Cara::Banqueta(k)));
    }
    false
}

/// Como [`talud`], con un muro si no entra. Si no hay terreno donde apoyarlo, queda el talud solo.
fn con_muro(v: &mut Vec<Nudo>, terreno: &[[f64; 2]], cara: Cara, pendiente: f64, regla: Regla, m: Muro) -> bool {
    let Some(borde) = v.last().copied() else { return false };
    let mut libre = v.clone();
    let cierra = talud(&mut libre, terreno, cara, pendiente, regla);
    let entra = |v: &[Nudo]| v.last().is_some_and(|n| n.distancia <= m.limite + 1e-9);
    if cierra && entra(&libre) {
        *v = libre;
        return true;
    }
    let muro = |[distancia, cota]: [f64; 2]| Nudo {
        distancia,
        cota,
        cara: Cara::Muro,
    };
    // Desde el borde del camino hasta el terreno, sin talud.
    let entero = llegar(terreno, borde.distancia, borde.cota, pendiente.signum() / m.cara);
    let armado = if cara == Cara::Corte {
        entero.map(|arriba| {
            let probar = |alto: f64| {
                let mut w = v.clone();
                w.push(muro([borde.distancia + alto * m.cara, borde.cota + alto]));
                let regla = Regla { bajo: None, ..regla };
                (talud(&mut w, terreno, cara, pendiente, regla) && entra(&w)).then_some(w)
            };
            let (mut poco, mut basta) = (0.0, arriba[1] - borde.cota);
            let mut mejor = [v.as_slice(), &[muro(arriba)]].concat();
            for _ in 0..50 {
                let medio = f64::midpoint(poco, basta);
                match probar(medio) {
                    Some(w) => (basta, mejor) = (medio, w),
                    None => poco = medio,
                }
            }
            mejor
        })
    } else {
        // El talud baja hasta la cara de un muro que se apoya en el límite.
        let pie = cota(terreno, m.limite).map(|z| [m.limite, z]);
        let afuera = |n: &Nudo, pie: [f64; 2]| n.distancia - pie[0] + (n.cota - pie[1]) * m.cara;
        match pie {
            Some(pie) if afuera(&borde, pie) < 0.0 => {
                if let Some(u) = libre.last().copied().filter(|_| !cierra) {
                    libre.push(Nudo {
                        distancia: u.distancia + 1e4,
                        cota: u.cota + 1e4 * pendiente,
                        cara,
                    });
                }
                let desde = v.len();
                (desde..libre.len()).find(|i| afuera(&libre[*i], pie) >= 0.0).map(|i| {
                    let (a, b) = (libre[i - 1], libre[i]);
                    let (p, q) = (afuera(&a, pie), afuera(&b, pie));
                    let k = p / (p - q);
                    let altos = (libre[desde..i].iter()).filter(|n| matches!(n.cara, Cara::RellenoAlto(_)));
                    let corte = Nudo {
                        distancia: a.distancia + k * (b.distancia - a.distancia),
                        cota: a.cota + k * (b.cota - a.cota),
                        // Ahí ya no llega al terreno.
                        cara: if b.cara == cara {
                            Cara::RellenoAlto(altos.count())
                        } else {
                            b.cara
                        },
                    };
                    [&libre[..i], &[corte, muro(pie)]].concat()
                })
            }
            _ => entero.map(|pie| [v.as_slice(), &[muro(pie)]].concat()),
        }
    };
    let hay = armado.is_some();
    *v = armado.unwrap_or(libre);
    hay || cierra
}

/// Apoya la sección tipo en el terreno, con la calzada a la pendiente de `peralte` de cada lado. El desvío del terreno es positivo a la derecha.
pub fn armar(t: &Tipo, rasante: f64, peralte: Option<[f64; 2]>, terreno: &[[f64; 2]]) -> Armada {
    let espejo: Vec<[f64; 2]> = terreno.iter().rev().map(|q| [-q[0], q[1]]).collect();
    let (izquierda, a) = lado(&t.lados[0], t, rasante, peralte.map(|p| p[0]), &espejo);
    let (derecha, b) = lado(&t.lados[1], t, rasante, peralte.map(|p| p[1]), terreno);
    let mut s = Armada {
        lados: [izquierda, derecha],
        cierra: [a, b],
        ..Armada::default()
    };
    for (i, signo) in [-1.0, 1.0].into_iter().enumerate() {
        for w in s.lados[i].windows(2) {
            if lleva_paquete(t, i, w[1].cara) {
                let ancho = w[1].distancia - w[0].distancia;
                s.paquete[0] += ancho;
                s.paquete[1] += signo * ancho * f64::midpoint(w[0].distancia, w[1].distancia);
            }
        }
    }
    s.areas = areas(terreno, &s.movimiento(t));
    s
}

impl Tipo {
    /// Las partes de cada lado que son calzada: lo que gira con ella y, si nada gira, lo primero que va siempre.
    fn partes_de_calzada(&self, lado: usize) -> Vec<usize> {
        let v = &self.lados[lado];
        match v.iter().find(|p| p.gira).map(|p| p.pendiente) {
            Some(q) => (0..v.len()).filter(|i| v[*i].gira && v[*i].pendiente == q).collect(),
            None => v.iter().position(|p| !p.solo_corte).into_iter().collect(),
        }
    }

    pub fn ancho_de_calzada(&self) -> f64 {
        (0..2)
            .flat_map(|i| self.partes_de_calzada(i).into_iter().map(move |k| (i, k)))
            .map(|(i, k)| self.lados[i][k].ancho)
            .sum()
    }

    /// Del eje al borde de afuera de la calzada, y cuánto de eso es la última parte, la que se ensancha.
    pub fn borde_de_calzada(&self, lado: usize) -> Option<[f64; 2]> {
        let k = *self.partes_de_calzada(lado).last()?;
        let hasta = &self.lados[lado][..=k];
        let ancho = hasta.iter().filter(|p| !p.solo_corte).map(|p| p.ancho).sum();
        Some([ancho, hasta[k].ancho])
    }

    /// La misma sección con la calzada más ancha a la izquierda y a la derecha, o más angosta si es negativo.
    pub fn ensanchada(&self, mas: [f64; 2]) -> Self {
        let mut t = self.clone();
        for (i, mas) in mas.into_iter().enumerate() {
            if let Some(k) = self.partes_de_calzada(i).last() {
                let a = &mut t.lados[i][*k].ancho;
                *a = (*a + mas).max(0.0);
            }
        }
        t
    }

    /// Pendiente en recta de lo que gira, a cada lado, y ancho de la calzada desde el eje. `None` si nada gira.
    pub fn calzada(&self) -> Option<([f64; 2], f64)> {
        let recta = |v: &[Parte]| v.iter().find(|p| p.gira).map(|p| p.pendiente);
        let pendientes = [recta(&self.lados[0]), recta(&self.lados[1])];
        let ancho = |i: usize| -> f64 {
            // Lo que va antes de la calzada, como un cantero, también corre el borde.
            let v = &self.lados[i];
            let es = |p: &Parte| p.gira && Some(p.pendiente) == pendientes[i];
            let ultima = v.iter().rposition(es).map_or(0, |k| k + 1);
            v[..ultima].iter().map(|p| p.ancho).sum()
        };
        let ancho = ancho(0).max(ancho(1));
        (ancho > 0.0).then(|| (pendientes.map(|p| p.unwrap_or(0.0)), ancho))
    }
}

fn lleva_paquete(t: &Tipo, lado: usize, c: Cara) -> bool {
    matches!(c, Cara::Parte(i) if t.lados[lado].get(i).is_some_and(|p| p.paquete))
}

impl Armada {
    /// La superficie terminada, de izquierda a derecha, como `[desvío, cota]`.
    pub fn superficie(&self) -> Vec<[f64; 2]> {
        let izquierda = self.lados[0].iter().skip(1).rev().map(|n| [-n.distancia, n.cota]);
        izquierda
            .chain(self.lados[1].iter().map(|n| [n.distancia, n.cota]))
            .collect()
    }

    /// Hasta dónde se mueve tierra: la superficie, más abajo donde va el paquete.
    pub fn movimiento(&self, t: &Tipo) -> Vec<[f64; 2]> {
        let mitad = |i: usize, signo: f64| {
            let mut v: Vec<[f64; 2]> = Vec::new();
            for w in self.lados[i].windows(2) {
                let baja = if lleva_paquete(t, i, w[1].cara) { t.espesor } else { 0.0 };
                for n in w {
                    let q = [signo * n.distancia, n.cota - baja];
                    if v.last() != Some(&q) {
                        v.push(q);
                    }
                }
            }
            v
        };
        let mut v = mitad(0, -1.0);
        v.reverse();
        let derecha = mitad(1, 1.0);
        let repetido = v.last().is_some() && v.last() == derecha.first();
        v.extend(derecha.into_iter().skip(usize::from(repetido)));
        v
    }
}
