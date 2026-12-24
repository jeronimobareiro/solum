// SPDX-License-Identifier: GPL-3.0-or-later
//! Ejes del proyecto: planta, rasante, perfil del terreno, secciones y su volumen.

use anahi_eje::{Areas, Clase, Ecuacion, Eje, Progresivas, Quiebre, Rasante, Vertice, Volumen, areas, texto, volumen};
use anahi_formato::{landxml, slm};
use anahi_geom::{Cortador, Corte};

use crate::Proyecto;
use crate::numeros::num;

/// Cuánto se puede apartar de la curva el dibujo, y cuánto la línea por donde se corta el terreno.
const FLECHA: f64 = 0.005;
/// Más secciones que esto no se miran: es un dato mal puesto.
const SECCIONES: f64 = 20_000.0;

/// Corte a escuadra del eje. A la derecha, el desvío es positivo.
pub struct Seccion {
    pub distancia: f64,
    pub progresiva: f64,
    /// Desvío, terreno y superficie final. Más de uno, si el terreno tiene un hueco.
    pub cortes: Vec<Corte>,
    pub areas: Areas,
    /// Desde la sección anterior.
    pub volumen: Volumen,
}

/// Un eje ya calculado sobre el terreno.
pub struct Trazado {
    pub eje: Eje,
    pub progresivas: Progresivas,
    pub rasante: Option<Rasante>,
    pub linea: Vec<[f64; 2]>,
    pub bordes: Vec<Vec<[f64; 2]>>,
    /// Distancia sobre el eje, terreno y superficie final.
    pub perfil: Vec<Corte>,
    /// El terreno por el borde izquierdo y por el derecho de las secciones.
    pub costados: [Vec<Corte>; 2],
    pub secciones: Vec<Seccion>,
    pub total: Volumen,
    pub avisos: Vec<String>,
}

/// Lo que no depende del terreno.
struct Base {
    eje: Eje,
    progresivas: Progresivas,
    rasante: Option<Rasante>,
    bordes: Vec<Vec<[f64; 2]>>,
}

fn vertices(e: &slm::Eje, origen: [f64; 2]) -> Vec<Vertice> {
    (e.vertices.iter())
        .map(|v| Vertice {
            punto: [v.este - origen[0], v.norte - origen[1]],
            radio: v.radio,
            clotoides: v.clotoides,
        })
        .collect()
}

/// Lo que se aparta un borde a `s` metros del comienzo.
pub fn desvio(b: &slm::Borde, s: f64) -> f64 {
    let extra = b.ensanches.iter().map(|e| {
        // Cuánto falta para llegar a la zona de ancho completo.
        let falta = (e.desde - s).max(s - e.hasta).max(0.0);
        if falta == 0.0 {
            e.ancho
        } else if falta < e.transicion {
            e.ancho * (1.0 - falta / e.transicion)
        } else {
            0.0
        }
    });
    b.desvio + extra.sum::<f64>().copysign(b.desvio)
}

fn quiebres(v: &[slm::VerticeDeRasante]) -> Vec<Quiebre> {
    (v.iter())
        .map(|q| Quiebre {
            distancia: q.distancia,
            cota: q.cota,
            largo: q.largo,
        })
        .collect()
}

/// La misma rasante, con las curvas verticales achicadas si no entran.
pub fn ajustar_rasante(v: &[slm::VerticeDeRasante]) -> Vec<slm::VerticeDeRasante> {
    let mut q = quiebres(v);
    Rasante::ajustar(&mut q);
    (v.iter().zip(q))
        .map(|(v, q)| slm::VerticeDeRasante { largo: q.largo, ..*v })
        .collect()
}

fn rasante(e: &slm::Eje) -> Result<Option<Rasante>, String> {
    let quiebres = quiebres(&e.rasante);
    if quiebres.is_empty() {
        return Ok(None);
    }
    Rasante::nueva(&quiebres).map(Some)
}

fn base(e: &slm::Eje, origen: [f64; 2]) -> Result<Base, String> {
    let con = |m: String| format!("{}: {m}", e.nombre);
    if e.vertices.len() > 5000 || e.rasante.len() > 5000 || e.bordes.len() > 100 {
        return Err(con("tiene demasiados vértices.".to_owned()));
    }
    let v = vertices(e, origen);
    if v.iter().flat_map(|v| v.punto).any(|c| c.abs() > 1.0e6) {
        return Err(con("tiene un vértice a más de 1.000 km de la obra.".to_owned()));
    }
    let eje = Eje::nuevo(&v).map_err(|m| con(m.to_string()))?;
    let ecuaciones: Vec<Ecuacion> = (e.ecuaciones.iter())
        .map(|q| Ecuacion {
            atras: q.atras,
            adelante: q.adelante,
        })
        .collect();
    let progresivas = Progresivas::nuevas(e.inicio, &ecuaciones, eje.largo()).map_err(|i| {
        let p = texto(e.ecuaciones[i].atras, 2);
        con(format!(
            "la ecuación de progresiva en {p} no cae sobre el eje o está fuera de orden."
        ))
    })?;
    let rasante = rasante(e).map_err(con)?;
    let s = e.secciones;
    if !(s.cada >= 0.5 && eje.largo() / s.cada <= SECCIONES) {
        return Err(con("las secciones tienen que ir cada medio metro o más.".to_owned()));
    }
    let ancho = 0.1..=1000.0;
    if !(ancho.contains(&s.izquierda) && ancho.contains(&s.derecha)) {
        return Err(con("el ancho de las secciones va de 0,1 a 1.000 m por lado.".to_owned()));
    }
    let mut bordes = Vec::new();
    for b in &e.bordes {
        let quiebres =
            (b.ensanches.iter()).flat_map(|e| [e.desde - e.transicion, e.desde, e.hasta, e.hasta + e.transicion]);
        let linea = borde(&eje, b, quiebres).ok_or_else(|| {
            let d = num(b.desvio.abs(), 2);
            con(format!(
                "el borde a {d} m se cruza a sí mismo en una curva: es más ancho que el radio."
            ))
        })?;
        bordes.push(linea);
    }
    Ok(Base {
        eje,
        progresivas,
        rasante,
        bordes,
    })
}

/// Va por partes, para que el quiebre de cada ensanche quede como vértice.
fn borde(eje: &Eje, b: &slm::Borde, quiebres: impl Iterator<Item = f64>) -> Option<Vec<[f64; 2]>> {
    let mut cortes: Vec<f64> = quiebres.filter(|s| *s > 0.0 && *s < eje.largo()).collect();
    cortes.extend([0.0, eje.largo()]);
    cortes.sort_by(f64::total_cmp);
    cortes.dedup_by(|a, b| *a - *b < 1e-6);
    let mut v: Vec<[f64; 2]> = Vec::new();
    for w in cortes.windows(2) {
        v.extend(eje.borde([w[0], w[1]], |s| desvio(b, s), FLECHA)?);
    }
    v.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6);
    Some(v)
}

/// Dice qué eje no se puede armar, y por qué.
pub(crate) fn revisar(ejes: &[slm::Eje], origen: [f64; 2]) -> Result<(), String> {
    ejes.iter().try_for_each(|e| base(e, origen).map(|_| ()))
}

/// Une los cortes de cada tramo de una línea. La distancia pasa a medirse sobre el eje.
fn a_lo_largo(c: &Cortador, puntos: &[(f64, [f64; 2])]) -> Vec<Corte> {
    let mut salida: Vec<Corte> = Vec::new();
    for w in puntos.windows(2) {
        let [(s0, a), (s1, b)] = [w[0], w[1]];
        let cuerda = (b[0] - a[0]).hypot(b[1] - a[1]);
        for mut corte in c.cortar(a, b) {
            for q in &mut corte {
                q[0] = s0 + q[0] / cuerda * (s1 - s0);
            }
            match salida.last_mut() {
                Some(v) if v.last().is_some_and(|u| corte[0][0] - u[0] < 1e-6) => v.extend(corte.drain(1..)),
                _ => salida.push(corte),
            }
        }
    }
    salida
}

fn cortar(c: &Cortador, eje: &Eje, s: f64, ancho: slm::Secciones) -> (Vec<Corte>, Areas, f64) {
    let Some(l) = eje.en(s) else {
        return (Vec::new(), Areas::default(), 0.0);
    };
    let mut cortes = c.cortar(l.al_costado(-ancho.izquierda), l.al_costado(ancho.derecha));
    let mut total = Areas::default();
    for q in &mut cortes {
        for p in q.iter_mut() {
            p[0] -= ancho.izquierda;
        }
        let linea = |k: usize| q.iter().map(|p| [p[0], p[k]]).collect::<Vec<_>>();
        let a = areas(&linea(1), &linea(2));
        total.corte += a.corte;
        total.relleno += a.relleno;
        total.momento = [0, 1].map(|i| total.momento[i] + a.momento[i]);
    }
    (cortes, total, l.curvatura)
}

fn trazar(c: &Cortador, e: &slm::Eje, b: Base) -> Trazado {
    let Base {
        eje,
        progresivas,
        rasante,
        bordes,
    } = b;
    let marcas = eje.marcas(FLECHA);
    let corrida = |d: f64| -> Vec<(f64, [f64; 2])> {
        (marcas.iter())
            .filter_map(|s| eje.en(*s).map(|l| (*s, l.al_costado(d))))
            .collect()
    };
    let centro = corrida(0.0);
    let ancho = e.secciones;
    // Las redondas, los extremos y donde cambia la curva.
    let mut lugares = progresivas.redondas(ancho.cada);
    lugares.extend(eje.tramos().iter().map(|t| t.desde));
    lugares.push(eje.largo());
    lugares.sort_by(f64::total_cmp);
    lugares.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    let mut secciones: Vec<Seccion> = Vec::with_capacity(lugares.len());
    let mut anterior: Option<(f64, Areas)> = None;
    let mut total = Volumen::default();
    for s in lugares {
        // La curvatura salta donde empieza un arco: cada tramo usa la de su lado.
        let (cortes, a, _) = cortar(c, &eje, s, ancho);
        let mut v = Volumen::default();
        if let Some((s0, a0)) = anterior {
            let largo = s - s0;
            let k = |x: f64| eje.en(s0 + x * largo).map_or(0.0, |l| l.curvatura);
            let (_, medio, km) = cortar(c, &eje, s0 + largo / 2.0, ancho);
            v = volumen([(a0, k(1e-6)), (medio, km), (a, k(1.0 - 1e-6))], largo);
            for i in 0..2 {
                total.area_media[i] += v.area_media[i];
                total.prismoidal[i] += v.prismoidal[i];
            }
        }
        anterior = Some((s, a));
        secciones.push(Seccion {
            distancia: s,
            progresiva: progresivas.en(s),
            cortes,
            areas: a,
            volumen: v,
        });
    }
    let mut avisos = Vec::new();
    // Del lado de adentro de la curva, dos secciones no pueden cruzarse.
    let cruza = eje.tramos().iter().find(|t| {
        let k = t
            .curvatura
            .iter()
            .fold((0.0f64, 0.0f64), |(a, b), k| (a.max(*k), b.max(-k)));
        k.0 * ancho.derecha >= 1.0 || k.1 * ancho.izquierda >= 1.0
    });
    if let Some(t) = cruza {
        avisos.push(format!(
            "Desde {} las secciones son más anchas que el radio y se cruzan: achicá el ancho para que el volumen valga.",
            texto(progresivas.en(t.desde), 2)
        ));
    }
    if secciones.iter().any(|s| s.cortes.is_empty()) {
        avisos.push("Una parte del eje queda fuera del terreno.".to_owned());
    }
    Trazado {
        linea: centro.iter().map(|(_, p)| *p).collect(),
        perfil: a_lo_largo(c, &centro),
        costados: [
            a_lo_largo(c, &corrida(-ancho.izquierda)),
            a_lo_largo(c, &corrida(ancho.derecha)),
        ],
        eje,
        progresivas,
        rasante,
        bordes,
        secciones,
        total,
        avisos,
    }
}

impl Trazado {
    /// Terreno y superficie final en el eje, a `s` metros del comienzo.
    pub fn cotas(&self, s: f64) -> Option<[f64; 2]> {
        en_corte(&self.perfil, s)
    }

    /// Cota de la rasante o, si no hay, la del terreno. Cero, donde no hay ninguna.
    pub fn altura(&self, s: f64) -> f64 {
        let rasante = self.rasante.as_ref().and_then(|r| r.en(s)).map(|q| q[0]);
        rasante.or_else(|| self.cotas(s).map(|q| q[0])).unwrap_or(0.0)
    }

    pub(crate) fn landxml<'a>(&self, e: &'a slm::Eje, origen: [f64; 2]) -> landxml::Eje<'a> {
        let absoluto = |[x, y]: [f64; 2]| [origen[1] + y, origen[0] + x];
        let tramos = (self.eje.tramos().iter())
            .filter_map(|t| {
                let (a, b) = (t.punto, self.eje.en(t.hasta() - 1e-9)?);
                let derecha = t.curvatura[0] + t.curvatura[1] > 0.0;
                let forma = match t.clase() {
                    Clase::Recta => landxml::Forma::Recta,
                    Clase::Arco => landxml::Forma::Arco {
                        centro: absoluto(self.eje.en(t.desde)?.al_costado(1.0 / t.curvatura[0])),
                        radio: 1.0 / t.curvatura[0].abs(),
                        derecha,
                    },
                    Clase::Clotoide => {
                        // Desde el comienzo por su tangente, hasta la tangente del final.
                        let ((sa, ca), (sb, cb)) = (t.acimut.sin_cos(), b.acimut.sin_cos());
                        let [dx, dy] = [b.punto[0] - a[0], b.punto[1] - a[1]];
                        let d = (dx * cb - dy * sb) / (sa * cb - ca * sb);
                        landxml::Forma::Clotoide {
                            radios: t.curvatura.map(|k| (k != 0.0).then(|| 1.0 / k.abs())),
                            corte: absoluto([a[0] + d * sa, a[1] + d * ca]),
                            derecha,
                        }
                    }
                };
                Some(landxml::Tramo {
                    desde: absoluto(a),
                    hasta: absoluto(b.punto),
                    largo: t.largo,
                    forma,
                })
            })
            .collect();
        // La numeración corrida, sin ecuaciones, que es la que LandXML llama interna.
        let mut anterior = [0.0, e.inicio];
        let ecuaciones = (e.ecuaciones.iter())
            .map(|q| {
                anterior = [anterior[0] + q.atras - anterior[1], q.adelante];
                [e.inicio + anterior[0], q.atras, q.adelante]
            })
            .collect();
        landxml::Eje {
            nombre: &e.nombre,
            inicio: e.inicio,
            largo: self.eje.largo(),
            tramos,
            ecuaciones,
            terreno: (self.perfil.iter().flatten())
                .map(|q| [e.inicio + q[0], q[1]])
                .collect(),
            rasante: (self.rasante.iter().flat_map(|r| r.quiebres()))
                .map(|q| [e.inicio + q.distancia, q.cota, q.largo])
                .collect(),
        }
    }

    /// Progresiva escrita, como `1+234,56`.
    pub fn escrita(&self, s: f64, decimales: usize) -> String {
        texto(self.progresivas.en(s), decimales)
    }
}

/// Interpola las dos cotas de un corte.
pub fn en_corte(cortes: &[Corte], s: f64) -> Option<[f64; 2]> {
    let c = (cortes.iter()).find(|c| {
        let extremos = c.first().zip(c.last());
        extremos.is_some_and(|(a, b)| s >= a[0] - 1e-6 && s <= b[0] + 1e-6)
    })?;
    let i = c.partition_point(|q| q[0] <= s).clamp(1, c.len() - 1);
    let (a, b) = (c[i - 1], c[i]);
    let k = if b[0] > a[0] { (s - a[0]) / (b[0] - a[0]) } else { 0.0 };
    Some([1, 2].map(|j| a[j] + k * (b[j] - a[j])))
}

impl Proyecto {
    pub(crate) fn recorrer_ejes(&mut self) {
        self.trazados.clear();
        if self.ejes.is_empty() {
            return;
        }
        let c = Cortador::nuevo(&self.tin, &self.explanacion);
        // Ya se revisaron antes de llegar acá.
        self.trazados = (self.ejes.iter())
            .filter_map(|e| base(e, self.origen).ok().map(|b| trazar(&c, e, b)))
            .collect();
    }

    /// Cambia los ejes sin tocar lo demás. Si no se puede, deja los que estaban.
    pub fn poner_ejes(&mut self, v: Vec<slm::Eje>) -> Result<(), String> {
        revisar(&v, self.origen)?;
        let anteriores = std::mem::replace(&mut self.ejes, v);
        // Si solo cambió la rasante, el terreno no se vuelve a cortar: así se la puede arrastrar.
        let sin_rasante = |e: &slm::Eje| slm::Eje {
            nombre: String::new(),
            rasante: Vec::new(),
            ..e.clone()
        };
        let igual = anteriores.len() == self.ejes.len()
            && self.trazados.len() == self.ejes.len()
            && (anteriores.iter().zip(&self.ejes)).all(|(a, b)| sin_rasante(a) == sin_rasante(b));
        if igual {
            for (t, e) in self.trazados.iter_mut().zip(&self.ejes) {
                t.rasante = rasante(e)?;
            }
        } else {
            self.recorrer_ejes();
        }
        Ok(())
    }

    /// Eje nuevo por esos lugares, con curvas donde entran. Devuelve su lugar en la lista.
    pub fn agregar_eje(&mut self, lugares: &[[f64; 2]]) -> Result<usize, String> {
        let nombre = (1..)
            .map(|k| format!("Eje {k}"))
            .find(|n| self.ejes.iter().all(|o| o.nombre != *n))
            .unwrap_or_default();
        let lado = |i: usize| {
            let (a, b) = (lugares[i], lugares[i + 1]);
            (b[0] - a[0]).hypot(b[1] - a[1])
        };
        let vertices: Vec<_> = (lugares.iter().enumerate())
            .map(|(i, q)| {
                let mut v = slm::VerticeDeEje {
                    // Al milímetro, como un punto replanteado.
                    norte: ((self.origen[1] + q[1]) * 1000.0).round() / 1000.0,
                    este: ((self.origen[0] + q[0]) * 1000.0).round() / 1000.0,
                    radio: 0.0,
                    clotoides: [0.0; 2],
                };
                if i > 0 && i + 1 < lugares.len() {
                    v.radio = radio_inicial([lugares[i - 1], *q, lugares[i + 1]], lado(i - 1).min(lado(i)));
                }
                v
            })
            .collect();
        // Más anchas que el radio, las secciones se cruzarían en la curva.
        let radios = vertices
            .iter()
            .map(|v: &slm::VerticeDeEje| v.radio)
            .filter(|r| *r > 0.0);
        let ancho = radios.fold(15.0, |a: f64, r| a.min((0.8 * r).floor().max(1.0)));
        let mut v = self.ejes.clone();
        v.push(slm::Eje {
            nombre,
            vertices,
            inicio: 0.0,
            ecuaciones: Vec::new(),
            rasante: Vec::new(),
            bordes: Vec::new(),
            secciones: slm::Secciones {
                cada: 20.0,
                izquierda: ancho,
                derecha: ancho,
            },
        });
        self.poner_ejes(v)?;
        Ok(self.ejes.len() - 1)
    }

    /// Rasante de arranque: sigue al terreno con pocos quiebres, uno cada tantos metros.
    pub fn rasante_propuesta(&self, k: usize) -> Option<Vec<slm::VerticeDeRasante>> {
        let t = self.trazados.get(k)?;
        let (a, b) = (t.perfil.first()?.first()?[0], t.perfil.last()?.last()?[0]);
        let partes = ((b - a) / 100.0).round().clamp(2.0, 200.0);
        let paso = (b - a) / partes;
        let mut v = Vec::new();
        let mut i = 0.0;
        while i <= partes {
            let s = (a + i * paso).min(b);
            // El promedio alrededor: un pozo suelto no decide la rasante. En las puntas, el terreno.
            let alrededor: Vec<f64> = if i == 0.0 || i == partes {
                t.cotas(s).into_iter().map(|q| q[0]).collect()
            } else {
                (-5..=5)
                    .filter_map(|j| t.cotas(s + f64::from(j) * paso / 12.0).map(|q| q[0]))
                    .collect()
            };
            if !alrededor.is_empty() {
                let z = alrededor.iter().sum::<f64>() / alrededor.len() as f64;
                let extremo = i == 0.0 || i == partes;
                v.push(slm::VerticeDeRasante {
                    distancia: (s * 100.0).round() / 100.0,
                    cota: (z * 100.0).round() / 100.0,
                    largo: if extremo { 0.0 } else { (paso * 0.4 / 5.0).floor() * 5.0 },
                });
            }
            i += 1.0;
        }
        (v.len() >= 2).then_some(v)
    }
}

/// Radio redondo que ocupa a lo sumo 0,4 del lado más corto.
fn radio_inicial([a, b, c]: [[f64; 2]; 3], corto: f64) -> f64 {
    let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
    let giro = (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]).abs();
    if !(0.01..=3.0).contains(&giro) {
        return 0.0;
    }
    let maximo = 0.4 * corto / (giro / 2.0).tan();
    let paso = 10f64.powf(maximo.max(1.0).log10().floor()) / 2.0;
    ((maximo / paso).floor() * paso).min(1000.0)
}

pub(crate) fn describir(a: &[slm::Eje], b: &[slm::Eje]) -> String {
    let falta = |x: &[slm::Eje], y: &[slm::Eje]| {
        let o = x.iter().find(|o| !y.contains(o));
        o.map_or_else(String::new, |o| o.nombre.clone())
    };
    if b.len() > a.len() {
        return format!("Agregar {}", falta(b, a));
    }
    if b.len() < a.len() {
        return format!("Borrar {}", falta(a, b));
    }
    let Some((x, y)) = a.iter().zip(b).find(|(x, y)| x != y) else {
        return String::new();
    };
    let n = &y.nombre;
    if x.nombre != y.nombre {
        format!("Llamar {n} a {}", x.nombre)
    } else if x.vertices != y.vertices {
        format!("Cambiar el trazado de {n}")
    } else if x.rasante != y.rasante {
        format!("Cambiar la rasante de {n}")
    } else if x.bordes != y.bordes {
        format!("Cambiar los bordes de {n}")
    } else if x.secciones != y.secciones {
        format!("Cambiar las secciones de {n}")
    } else {
        format!("Cambiar las progresivas de {n}")
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use super::*;

    fn con_eje(lugares: &[[f64; 2]]) -> Proyecto {
        let mut p = Proyecto::ejemplo().unwrap();
        let c = p.centro();
        let v: Vec<[f64; 2]> = lugares.iter().map(|q| [c[0] + q[0], c[1] + q[1]]).collect();
        p.agregar_eje(&v).unwrap();
        p
    }

    #[test]
    fn el_volumen_por_secciones_converge_al_exacto() {
        // Una curva que pasa por la plataforma, con secciones que la abarcan entera.
        let mut p = con_eje(&[[-70.0, -10.0], [0.0, -12.0], [70.0, 15.0]]);
        let mut v = p.plataformas.clone();
        v[0].forma.vertices = anahi_geom::Plataforma::rectangulo(p.centro(), 24.0, 14.0);
        v[0].forma.cota = 109.6;
        p.poner_plataformas(v).unwrap();
        let exacto = p.volumen();
        assert!(exacto.corte > 40.0 && exacto.relleno > 40.0, "{exacto:?}");
        let mut errores = Vec::new();
        for cada in [10.0, 2.5, 0.5] {
            let mut e = p.ejes.clone();
            e[0].secciones = slm::Secciones {
                cada,
                izquierda: 38.0,
                derecha: 38.0,
            };
            e[0].vertices[1].radio = 80.0;
            p.poner_ejes(e).unwrap();
            let t = &p.trazados[0];
            assert!(t.avisos.is_empty(), "{:?}", t.avisos);
            let error = |v: [f64; 2]| {
                (v[0] / exacto.corte - 1.0)
                    .abs()
                    .max((v[1] / exacto.relleno - 1.0).abs())
            };
            errores.push([error(t.total.area_media), error(t.total.prismoidal)]);
        }
        assert!(errores[2][0] < 2e-3 && errores[2][1] < 1e-3, "{errores:?}");
        assert!(
            errores[2][0] < errores[0][0] && errores[2][1] < errores[0][1],
            "{errores:?}"
        );
    }

    #[test]
    fn perfil_y_secciones_coinciden_con_la_superficie() {
        let p = con_eje(&[[-60.0, -20.0], [0.0, 10.0], [60.0, -5.0]]);
        let t = &p.trazados[0];
        assert_eq!(t.perfil.len(), 1);
        for q in &t.perfil[0] {
            let l = t.eje.en(q[0]).unwrap();
            let (z, fin) = p.cotas(l.punto[0], l.punto[1]).unwrap();
            // La cuerda se aparta del eje a lo sumo medio centímetro.
            assert!((q[1] - z).abs() < 5e-3 && (q[2] - fin).abs() < 1e-2, "{q:?} {z} {fin}");
        }
        for s in &t.secciones {
            let l = t.eje.en(s.distancia).unwrap();
            for q in s.cortes.iter().flatten() {
                let [x, y] = l.al_costado(q[0]);
                // Justo en el borde del terreno puede no haber cota.
                if let Some((z, fin)) = p.cotas(x, y) {
                    assert!((q[1] - z).abs() < 1e-6 && (q[2] - fin).abs() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn guardar_y_abrir_conserva_los_ejes() {
        let mut p = con_eje(&[[-60.0, -20.0], [0.0, 10.0], [60.0, -5.0]]);
        let mut e = p.ejes.clone();
        e[0].inicio = 1000.0;
        e[0].ecuaciones = vec![slm::Ecuacion {
            atras: 1050.0,
            adelante: 2000.0,
        }];
        e[0].rasante = p.rasante_propuesta(0).unwrap();
        e[0].bordes = vec![slm::Borde {
            desvio: -3.5,
            ensanches: vec![slm::Ensanche {
                desde: 40.0,
                hasta: 60.0,
                ancho: 1.5,
                transicion: 10.0,
            }],
        }];
        p.poner_ejes(e).unwrap();
        let d = slm::leer(&slm::escribir(&p.documento()).unwrap()).unwrap();
        assert_eq!(d.ejes, p.ejes);
        let q = Proyecto::desde(d, "x").unwrap();
        assert_eq!(q.estado(), p.estado());
        assert_eq!(q.trazados[0].total, p.trazados[0].total);
        assert_eq!(q.trazados[0].bordes, p.trazados[0].bordes);
        // El borde ensancha en su lugar y vuelve.
        let b = &p.ejes[0].bordes[0];
        assert_eq!(
            [20.0, 35.0, 50.0, 80.0].map(|s| desvio(b, s)),
            [-3.5, -4.25, -5.0, -3.5]
        );
        // Un eje imposible no entra y deja todo como estaba.
        let mut malo = p.ejes.clone();
        malo[0].vertices[1].radio = 5000.0;
        let m = p.poner_ejes(malo).unwrap_err();
        assert!(m.starts_with("Eje 1: Entre los vértices 1 y 2 faltan"), "{m}");
        assert_eq!(p.estado(), q.estado());
    }

    #[test]
    fn landxml_y_dxf_llevan_los_ejes() {
        let mut p = con_eje(&[[-60.0, -20.0], [0.0, 10.0], [60.0, -5.0]]);
        let mut e = p.ejes.clone();
        e[0].inicio = 1000.0;
        e[0].vertices[1].clotoides = [8.0, 12.0];
        e[0].ecuaciones = vec![slm::Ecuacion {
            atras: 1050.0,
            adelante: 2000.0,
        }];
        e[0].rasante = p.rasante_propuesta(0).unwrap();
        p.poner_ejes(e).unwrap();
        let x = p.trazados[0].landxml(&p.ejes[0], p.origen);
        assert_eq!(x.tramos.len(), 5);
        assert_eq!(x.ecuaciones, [[1050.0, 1050.0, 2000.0]]);
        let lejos = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        for w in x.tramos.windows(2) {
            assert!(lejos(w[0].hasta, w[1].desde) < 1e-6);
        }
        for t in &x.tramos {
            match t.forma {
                landxml::Forma::Recta => assert!((lejos(t.desde, t.hasta) - t.largo).abs() < 1e-6),
                landxml::Forma::Arco { centro, radio, .. } => {
                    assert!((lejos(centro, t.desde) - radio).abs() < 1e-6);
                    assert!((lejos(centro, t.hasta) - radio).abs() < 1e-6);
                }
                landxml::Forma::Clotoide { radios, corte, .. } => {
                    // La tangente larga queda del lado de la recta: dos tercios del largo, más o menos.
                    let (a, b) = (lejos(corte, t.desde), lejos(corte, t.hasta));
                    let (larga, corta) = if radios[0].is_none() { (a, b) } else { (b, a) };
                    assert!((larga / t.largo - 2.0 / 3.0).abs() < 0.01 && (corta / t.largo - 1.0 / 3.0).abs() < 0.01);
                }
            }
        }
        let t = p.landxml(["2026-12-24", "10:00:00"]);
        assert!(
            t.contains("<Alignment name=\"Eje 1\"") && t.contains("radiusStart=\"INF\"") && t.contains("<ParaCurve ")
        );
        // Los puntos y las superficies se leen igual que antes.
        let sin = Proyecto::ejemplo().unwrap().landxml(["2026-12-24", "10:00:00"]);
        assert_eq!(landxml::leer(&t).unwrap().puntos, landxml::leer(&sin).unwrap().puntos);
        let d = String::from_utf8_lossy(&p.dxf().unwrap()).into_owned();
        assert!(d.contains("SOLUM-EJES") && d.contains("1+020") && d.contains("2+020"));
    }

    #[test]
    fn el_historial_dice_que_cambio() {
        let p = con_eje(&[[-60.0, -20.0], [60.0, -5.0]]);
        let mut otro = p.ejes.clone();
        otro[0].secciones.cada = 10.0;
        assert_eq!(describir(&[], &p.ejes), "Agregar Eje 1");
        assert_eq!(describir(&p.ejes, &[]), "Borrar Eje 1");
        assert_eq!(describir(&p.ejes, &otro), "Cambiar las secciones de Eje 1");
    }
}
