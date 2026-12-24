// SPDX-License-Identifier: GPL-3.0-or-later
//! Ejes del proyecto: planta, rasante, perfil del terreno, secciones y su volumen.

use anahi_eje::{
    Areas, Armada, Cara, Clase, Control, Ecuacion, Eje, Giro, Limites, Nudo, Parte, Peralte, Progresivas, Quiebre,
    Rasante, Regla, Sobreancho, Tipo, Vertice, Volumen, areas, armar, controlar, despeje, texto, volumen,
};
use anahi_formato::{landxml, slm};
use anahi_geom::{Cortador, Corte};

use crate::norma;
use crate::numeros::num;
use crate::{Proyecto, salidas};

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
    /// El camino en esta sección, si hay sección tipo y rasante, y su volumen desde la anterior.
    pub camino: Option<Armada>,
    pub volumen_camino: Volumen,
}

/// El camino construido: la sección tipo llevada por el eje a la cota de la rasante.
#[derive(Default)]
pub struct Camino {
    pub tipo: Tipo,
    pub total: Volumen,
    /// Volumen de cada capa del paquete.
    pub capas: Vec<f64>,
    /// Secciones más seguidas que las de la tabla, para dibujar: distancia y sección.
    pub tramos: Vec<(f64, Armada)>,
    pub avisos: Vec<String>,
}

/// Triángulo del camino: qué es, si lleva paquete y sus vértices.
pub type CaraDeCamino = (Cara, bool, [[f64; 3]; 3]);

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
    /// El giro de la calzada, si el eje lo pide y la sección tipo tiene qué girar.
    pub peralte: Option<Peralte>,
    pub sobreancho: Option<Sobreancho>,
    /// Contra los límites de diseño, cumplan o no.
    pub controles: Vec<Control>,
    pub camino: Option<Camino>,
    /// El terreno en el medio de cada tramo entre secciones.
    medios: Vec<Vec<Corte>>,
    /// El terreno en las secciones con que se dibuja el camino.
    seguidos: Vec<(f64, Vec<Corte>)>,
    /// Lo mismo donde la rasante cambia: aparte, porque cambia sin volver a cortar lo demás.
    quiebres: Vec<(f64, Vec<Corte>)>,
    ancho: slm::Secciones,
}

/// Cómo se llama lo que controla una regla.
pub fn nombre(r: Regla) -> &'static str {
    match r {
        Regla::Radio => "Radio",
        Regla::Clotoide => "Clotoide",
        Regla::ParametroMinimo | Regla::ParametroMaximo => "Clotoide, parámetro A",
        Regla::PendienteMaxima | Regla::PendienteMinima => "Pendiente",
        Regla::KConvexa => "K en cresta",
        Regla::KConcava => "K en hondonada",
        Regla::CurvaVertical => "Curva vertical",
        Regla::PeralteMinimo | Regla::PeralteMaximo => "Peralte",
        Regla::PeralteCompleto => "Largo con el peralte completo",
        Regla::Borde => "Giro del borde de la calzada",
        Regla::LineaMaxima => "Pendiente combinada con el peralte",
        Regla::Visibilidad => "Lugar libre para ver en la curva",
    }
}

fn corta(r: Regla) -> &'static str {
    if r == Regla::CurvaVertical { "largo" } else { "K" }
}

pub fn medida(r: Regla, v: f64) -> String {
    match r {
        Regla::PendienteMaxima
        | Regla::PendienteMinima
        | Regla::PeralteMinimo
        | Regla::PeralteMaximo
        | Regla::Borde
        | Regla::LineaMaxima => format!("{} %", num(v * 100.0, 2)),
        Regla::KConvexa | Regla::KConcava | Regla::ParametroMinimo | Regla::ParametroMaximo => num(v, 1),
        _ => format!("{} m", num(v, 2)),
    }
}

/// Toda la tierra de la obra, sin contar dos veces donde un camino cruza una plataforma: ahí manda el camino.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conjunto {
    /// Lo que cada plataforma movería donde al final va un camino.
    pub comun: anahi_geom::Volumen,
    /// Uno por eje, en el mismo orden. `None` si todavía no tiene rasante o sección tipo.
    pub caminos: Vec<Option<anahi_geom::Volumen>>,
    pub total: anahi_geom::Volumen,
}

/// Volumen de cada pieza entre el terreno y la superficie final: es plana, así que alcanza con su centro.
fn de_las_piezas<'a>(piezas: impl Iterator<Item = &'a [[f64; 4]]>) -> anahi_geom::Volumen {
    let mut v = anahi_geom::Volumen::default();
    for p in piezas {
        for w in p.windows(2).skip(1) {
            let (a, b, c) = (p[0], w[0], w[1]);
            let area = ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0;
            let dz = [a, b, c].iter().map(|q| q[3] - q[2]).sum::<f64>() / 3.0;
            v.corte += area * (-dz).max(0.0);
            v.relleno += area * dz.max(0.0);
        }
    }
    v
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
    if let Some(t) = &e.tipo {
        let ancho = |v: &[slm::Parte]| v.iter().map(|p| p.ancho).sum::<f64>();
        let sensata = [t.talud_corte, t.talud_relleno]
            .iter()
            .all(|t| (0.01..=100.0).contains(t))
            && t.izquierda.iter().chain(&t.derecha).all(|p| p.pendiente.abs() <= 10.0)
            && t.izquierda.len().max(t.derecha.len()) <= 50;
        if !sensata {
            return Err(con("la sección tipo tiene medidas fuera de lo razonable.".to_owned()));
        }
        if ancho(&t.izquierda) >= s.izquierda || ancho(&t.derecha) >= s.derecha {
            return Err(con(
                "la calzada es más ancha que las secciones: agrandá el ancho de las secciones.".to_owned(),
            ));
        }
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
    let mut medios = Vec::new();
    let mut anterior: Option<(f64, Areas)> = None;
    let mut total = Volumen::default();
    for s in lugares {
        // La curvatura salta donde empieza un arco: cada tramo usa la de su lado.
        let (cortes, a, _) = cortar(c, &eje, s, ancho);
        let mut v = Volumen::default();
        if let Some((s0, a0)) = anterior {
            let largo = s - s0;
            let k = |x: f64| eje.en(s0 + x * largo).map_or(0.0, |l| l.curvatura);
            let (corte, medio, km) = cortar(c, &eje, s0 + largo / 2.0, ancho);
            medios.push(corte);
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
            camino: None,
            volumen_camino: Volumen::default(),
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
    let seguidos = if e.tipo.is_some() {
        let mut s: Vec<f64> = eje.marcas(0.05);
        s.extend(secciones.iter().map(|q| q.distancia));
        let mut k = 0.0;
        // Con caminos muy largos, un paso mayor: esto es solo dibujo.
        let paso = (eje.largo() / 4000.0).max(5.0);
        while k < eje.largo() {
            s.push(k);
            k += paso;
        }
        s.retain(|s| *s >= 0.0 && *s <= eje.largo());
        s.sort_by(f64::total_cmp);
        s.dedup_by(|a, b| *a - *b < 0.05);
        let mut v: Vec<(f64, Vec<Corte>)> = (s.into_iter()).map(|s| (s, cortar(c, &eje, s, ancho).0)).collect();
        // Donde el camino entra o sale de una plataforma el talud cambia de golpe: ahí van más juntas.
        let toca = |c: &[Corte]| c.iter().flatten().any(|q| (q[2] - q[1]).abs() > 1e-6);
        let mas: Vec<f64> = (v.windows(2))
            .filter(|w| toca(&w[0].1) || toca(&w[1].1))
            .flat_map(|w| {
                let (a, largo) = (w[0].0, w[1].0 - w[0].0);
                let n = (largo / (paso / 10.0)).ceil().max(1.0);
                (1..n as usize).map(move |k| a + largo * k as f64 / n)
            })
            .collect();
        v.extend(mas.into_iter().map(|s| (s, cortar(c, &eje, s, ancho).0)));
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v
    } else {
        Vec::new()
    };
    let mut t = Trazado {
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
        peralte: None,
        sobreancho: None,
        controles: Vec::new(),
        camino: None,
        medios,
        seguidos,
        quiebres: Vec::new(),
        ancho,
    };
    t.peraltar(e);
    t.quebrar(c, e);
    t.construir(e);
    t.controlar(e);
    t
}

fn tipo(t: &slm::SeccionTipo) -> Tipo {
    let partes = |v: &[slm::Parte]| {
        (v.iter())
            .map(|p| Parte {
                ancho: p.ancho,
                pendiente: p.pendiente,
                paquete: p.paquete,
                solo_corte: p.solo_corte,
                gira: p.gira,
            })
            .collect()
    };
    Tipo {
        lados: [partes(&t.izquierda), partes(&t.derecha)],
        talud_corte: t.talud_corte,
        talud_relleno: t.talud_relleno,
        espesor: t.capas.iter().map(|c| c.espesor).sum(),
    }
}

impl Trazado {
    fn controlar(&mut self, e: &slm::Eje) {
        self.controles = e.diseno.as_ref().map_or_else(Vec::new, |d| {
            let limites = Limites {
                radio: d.radio,
                clotoide: d.clotoide,
                clotoide_a: d.clotoide_a,
                guiado_optico: d.guiado_optico,
                radio_sin_clotoide: d.radio_sin_clotoide,
                pendiente_maxima: d.pendiente_maxima,
                pendiente_minima: d.pendiente_minima,
                k_convexa: d.k_convexa,
                k_concava: d.k_concava,
                curva_vertical: d.curva_vertical,
                peralte_maximo: d.peralte_maximo,
                borde_maximo: d.borde_maximo,
                completo_minimo: d.completo_minimo,
                linea_maxima: d.linea_maxima,
            };
            let mut v = controlar(&self.eje, self.rasante.as_ref(), self.peralte.as_ref(), &limites);
            if let (Some(p), Some(q)) = (&e.peralte, &self.peralte) {
                // Solo cuando el peralte se escribió a mano: el otro sale de la misma tabla.
                v.extend(q.curvas.iter().filter_map(|c| {
                    e.vertices.get(c.vertice)?.peralte?;
                    Some(Control {
                        regla: Regla::PeralteMinimo,
                        desde: c.completo[0],
                        hasta: c.completo[1],
                        vale: c.peralte,
                        limite: norma::peralte(p.red, c.radio)?,
                    })
                }));
            }
            v.extend(self.visibilidad(d));
            v
        });
    }

    /// Gira y ensancha la calzada en cada curva según el peralte y el sobreancho del eje.
    fn peraltar(&mut self, e: &slm::Eje) {
        self.peralte = e.peralte.as_ref().zip(e.tipo.as_ref()).and_then(|(p, t)| {
            let (recta, ancho) = tipo(t).calzada()?;
            let giro = Giro {
                recta,
                ancho,
                borde: p.borde,
                en_recta: p.en_recta,
            };
            let bombeo = recta[0].abs().max(recta[1].abs());
            let pedido = |i: usize, radio: f64| match e.vertices.get(i).and_then(|v| v.peralte) {
                Some(q) => Some(q),
                None => norma::peralte(p.red, radio).map(|q| q.max(bombeo)),
            };
            Some(Peralte::nuevo(&self.eje, &giro, pedido)).filter(|p| !p.curvas.is_empty())
        });
        self.sobreancho = e.sobreancho.as_ref().zip(e.tipo.as_ref()).and_then(|(s, t)| {
            let calzada = tipo(t).ancho_de_calzada();
            let pedido = |i: usize, radio: f64| match e.vertices.get(i).and_then(|v| v.sobreancho) {
                Some(a) => Some(a),
                None => norma::sobreancho(calzada, s.velocidad, radio),
            };
            Some(Sobreancho::nuevo(&self.eje, s.largo, pedido)).filter(|s| !s.curvas.is_empty())
        });
    }

    /// El lugar libre hacia adentro de cada curva contra el que pide la distancia de frenado: uno por curva, el peor.
    fn visibilidad(&self, d: &slm::Diseno) -> Vec<Control> {
        /// Media entre los ojos de quien maneja, a 1,10 m, y un obstáculo de 0,20 m: así cruza la visual en el medio.
        const VISUAL: f64 = 0.65;
        let (Some(frenado), Some(camino), Some(rasante)) = (d.frenado, &self.camino, &self.rasante) else {
            return Vec::new();
        };
        let Some((_, ancho)) = camino.tipo.calzada() else {
            return Vec::new();
        };
        // Del borde del carril a quien maneja: 2 m en uno de 3,5 y 1,75 m en uno de 3.
        let recorrido = |ancho: f64| ancho - (0.5 * ancho.min(3.5) + 0.25).min(ancho / 2.0 + 0.25);
        let mut salida: Vec<(usize, Control)> = Vec::new();
        for (s, a) in &camino.tramos {
            let Some(l) = self.eje.en(*s) else { continue };
            // Las clotoides se controlan con su arco, desde donde la curva ya se nota.
            let Some(t) = (self.eje.tramos().iter()).find(|t| *s <= t.hasta() + 1e-9 && t.curvatura != [0.0; 2]) else {
                continue;
            };
            if *s < t.desde || l.curvatura.abs() < 1e-5 {
                continue;
            }
            let lado = usize::from(l.curvatura > 0.0);
            let desvio = recorrido(ancho);
            // Bajando se frena en más largo.
            let baja = rasante.en(*s).map_or(0.0, |q| q[1].abs());
            let distancia = match d.friccion {
                Some(f) if f - baja > 0.05 => {
                    frenado + d.velocidad * d.velocidad / 254.0 * (1.0 / (f - baja) - 1.0 / f)
                }
                _ => frenado,
            };
            let signo = if lado == 1 { 1.0 } else { -1.0 };
            let pide = despeje(&self.eje, *s, signo * desvio, distancia);
            // La superficie hacia adentro, y el terreno más allá del pie del talud.
            let nudos = &a.lados[lado];
            let cota_en = |x: f64| {
                let i = nudos.partition_point(|n| n.distancia < x);
                match (i.checked_sub(1).map(|i| nudos[i]), nudos.get(i)) {
                    (Some(p), Some(q)) => {
                        Some(p.cota + (x - p.distancia) / (q.distancia - p.distancia).max(1e-9) * (q.cota - p.cota))
                    }
                    (None, Some(q)) => Some(q.cota),
                    _ => None,
                }
            };
            let Some(ojos) = cota_en(desvio).map(|z| z + VISUAL) else {
                continue;
            };
            let mut linea: Vec<[f64; 2]> = (nudos.iter().filter(|n| n.distancia > desvio))
                .map(|n| [n.distancia, n.cota])
                .collect();
            let pie = nudos.last().map_or(0.0, |n| n.distancia);
            if a.cierra[lado] {
                let terreno = (self.en_orden().into_iter()).find(|(q, _)| q == s);
                let mut lejos: Vec<[f64; 2]> = (terreno.iter().flat_map(|(_, c)| c.iter().flatten()))
                    .map(|q| [signo * q[0], q[2]])
                    .filter(|q| q[0] > pie)
                    .collect();
                lejos.sort_by(|a, b| a[0].total_cmp(&b[0]));
                linea.extend(lejos);
            }
            let mut antes = [desvio, ojos - VISUAL];
            let mut libre = None;
            for q in linea {
                if q[1] > ojos {
                    let k = (ojos - antes[1]) / (q[1] - antes[1]);
                    libre = Some(antes[0] + k * (q[0] - antes[0]) - desvio);
                    break;
                }
                antes = q;
            }
            // Si nada tapa hasta el borde de la sección, no hay con qué comparar.
            let Some(libre) = libre else { continue };
            let c = Control {
                regla: Regla::Visibilidad,
                desde: *s,
                hasta: *s,
                vale: libre,
                limite: pide,
            };
            match salida.last_mut().filter(|(v, _)| *v == t.vertice) {
                Some((_, peor)) => {
                    if c.vale - c.limite < peor.vale - peor.limite {
                        *peor = c;
                    }
                }
                None => salida.push((t.vertice, c)),
            }
        }
        salida.into_iter().map(|(_, c)| c).collect()
    }

    /// Los controles que no se cumplen.
    pub fn faltas(&self) -> impl Iterator<Item = &Control> {
        self.controles.iter().filter(|c| !c.cumple())
    }

    /// Una falta dicha en palabras, con su lugar.
    pub fn explicar(&self, c: &Control) -> String {
        let [vale, limite] = [c.vale, c.limite].map(|v| medida(c.regla, v));
        let donde = if c.hasta - c.desde < 0.01 {
            format!("en {}", self.escrita(c.desde, 2))
        } else {
            format!("de {} a {}", self.escrita(c.desde, 2), self.escrita(c.hasta, 2))
        };
        let sin = c.vale == 0.0;
        match c.regla {
            Regla::Clotoide if sin => format!("Falta la clotoide {donde}, de {limite} como mínimo."),
            Regla::ParametroMinimo if sin => format!("Falta la clotoide {donde}, con A de {limite} como mínimo."),
            Regla::KConvexa | Regla::KConcava | Regla::CurvaVertical if sin => {
                format!(
                    "Falta la curva vertical {donde}, con {} de {limite} como mínimo.",
                    corta(c.regla)
                )
            }
            r => {
                let tope = if r.es_maximo() { "máximo" } else { "mínimo" };
                format!("{} de {vale} {donde}: el {tope} es {limite}.", nombre(r))
            }
        }
    }

    /// Corta el terreno donde empieza, quiebra y termina cada curva de la rasante.
    fn quebrar(&mut self, c: &Cortador, e: &slm::Eje) {
        self.quiebres = (e.rasante.iter())
            .filter(|_| e.tipo.is_some())
            .flat_map(|q| [-0.5, 0.0, 0.5].map(|k| q.distancia + k * q.largo))
            .chain((self.peralte.iter()).flat_map(|p| p.puntos().iter().map(|q| q.0)))
            .chain((self.sobreancho.iter()).flat_map(|s| s.curvas.iter().flat_map(|c| c.lugares)))
            .filter(|s| *s >= 0.0 && *s <= self.eje.largo())
            .map(|s| (s, cortar(c, &self.eje, s, self.ancho).0))
            .collect();
    }

    /// Todas las secciones para dibujar, en orden.
    fn en_orden(&self) -> Vec<&(f64, Vec<Corte>)> {
        let mut v: Vec<_> = self.seguidos.iter().chain(&self.quiebres).collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v.dedup_by(|a, b| a.0 - b.0 < 0.05);
        v
    }

    /// Apoya la sección tipo en el terreno ya cortado.
    fn construir(&mut self, e: &slm::Eje) {
        self.camino = None;
        for s in &mut self.secciones {
            (s.camino, s.volumen_camino) = (None, Volumen::default());
        }
        let Some(datos) = &e.tipo else { return };
        let mut camino = Camino {
            tipo: tipo(datos),
            capas: vec![0.0; datos.capas.len()],
            ..Camino::default()
        };
        let Some(rasante) = &self.rasante else {
            camino
                .avisos
                .push("Falta la rasante: el camino va a esa cota.".to_owned());
            self.camino = Some(camino);
            return;
        };
        let en = |s: f64, cortes: &[Corte]| -> Option<Armada> {
            // La rasante se escribe al centímetro: que no falte camino en la punta por el redondeo.
            let z = [s, s - 0.011, s + 0.011].into_iter().find_map(|s| rasante.en(s))?[0];
            // El pedazo de terreno que pasa por el eje.
            let q = (cortes.iter()).find(|c| c[0][0] <= 1e-6 && c[c.len() - 1][0] >= -1e-6)?;
            // El talud busca la superficie con las plataformas, pero la tierra se cuenta desde el terreno natural.
            let [natural, apoyo] = [1, 2].map(|i| q.iter().map(|p| [p[0], p[i]]).collect::<Vec<_>>());
            let giro = self.peralte.as_ref().and_then(|p| p.en(s));
            let ancha = (self.sobreancho.as_ref()).map(|q| camino.tipo.ensanchada(q.en(s)));
            let tipo = ancha.as_ref().unwrap_or(&camino.tipo);
            let mut a = armar(tipo, z, giro, &apoyo);
            if natural != apoyo {
                a.areas = areas(&natural, &a.movimiento(tipo));
            }
            Some(a)
        };
        let armadas: Vec<Option<Armada>> = (self.secciones.iter()).map(|s| en(s.distancia, &s.cortes)).collect();
        let mut total = Volumen::default();
        for i in 1..self.secciones.len() {
            let (s0, s1) = (self.secciones[i - 1].distancia, self.secciones[i].distancia);
            let largo = s1 - s0;
            let k = |x: f64| self.eje.en(s0 + x * largo).map_or(0.0, |l| l.curvatura);
            let medio = en(s0 + largo / 2.0, &self.medios[i - 1]);
            let (Some(a), Some(m), Some(b)) = (&armadas[i - 1], &medio, &armadas[i]) else {
                continue;
            };
            let ks = [k(1e-6), k(0.5), k(1.0 - 1e-6)];
            let v = volumen([(a.areas, ks[0]), (m.areas, ks[1]), (b.areas, ks[2])], largo);
            for j in 0..2 {
                total.area_media[j] += v.area_media[j];
                total.prismoidal[j] += v.prismoidal[j];
            }
            let ancho = |a: &Armada, k: f64| a.paquete[0] - k * a.paquete[1];
            let superficie = largo * (ancho(a, ks[0]) + 4.0 * ancho(m, ks[1]) + ancho(b, ks[2])) / 6.0;
            for (v, c) in camino.capas.iter_mut().zip(&datos.capas) {
                *v += superficie * c.espesor;
            }
            self.secciones[i].volumen_camino = v;
        }
        camino.total = total;
        let apretada = (self.sobreancho.iter().flat_map(|s| &s.curvas)).find(|c| {
            c.radio < norma::RADIO_CON_SOBREANCHO && e.vertices.get(c.vertice).is_some_and(|v| v.sobreancho.is_none())
        });
        if let Some(c) = apretada {
            camino.avisos.push(format!(
                "La tabla de sobreanchos empieza en un radio de {} m: en el vértice {}, con {} m, puede hacer falta más.",
                num(norma::RADIO_CON_SOBREANCHO, 0),
                c.vertice + 1,
                num(c.radio, 0)
            ));
        }
        let abiertas: Vec<f64> = (self.secciones.iter().zip(&armadas))
            .filter(|(_, a)| a.as_ref().is_some_and(|a| a.cierra != [true, true]))
            .map(|(s, _)| s.distancia)
            .collect();
        if let Some(s) = abiertas.first() {
            camino.avisos.push(format!(
                "Volumen parcial: en {} de {} secciones el talud no llega al terreno, la primera en {}. Probá con secciones más anchas.",
                abiertas.len(),
                self.secciones.len(),
                self.escrita(*s, 2)
            ));
        }
        let sin = armadas.iter().filter(|a| a.is_none()).count();
        if sin > 0 {
            let donde = if sin == 1 {
                "una sección".to_owned()
            } else {
                format!("{sin} secciones")
            };
            camino.avisos.push(format!(
                "En {donde} no hay terreno o no llega la rasante: ahí no hay camino."
            ));
        }
        camino.tramos = (self.en_orden().into_iter())
            .filter_map(|(s, c)| en(*s, c).map(|a| (*s, a)))
            .collect();
        for (s, a) in self.secciones.iter_mut().zip(armadas) {
            s.camino = a;
        }
        self.camino = Some(camino);
    }

    /// Secciones seguidas. Donde falta una en el medio, el camino se interrumpe.
    fn pares(&self) -> Vec<[&(f64, Armada); 2]> {
        let todas: Vec<f64> = self.en_orden().into_iter().map(|(s, _)| *s).collect();
        (self.camino.iter().flat_map(|c| c.tramos.windows(2)))
            .filter(|w| todas.get(todas.partition_point(|s| *s < w[0].0) + 1) == Some(&w[1].0))
            .map(|w| [&w[0], &w[1]])
            .collect()
    }

    /// Bordes de cada parte y pies de talud, de una sección a la siguiente.
    pub fn lineas(&self) -> Vec<(Cara, [f64; 2], [f64; 2])> {
        let mut salida = Vec::new();
        for [(s0, u), (s1, v)] in self.pares() {
            let (Some(a), Some(b)) = (self.eje.en(*s0), self.eje.en(*s1)) else {
                continue;
            };
            for (i, signo) in [-1.0, 1.0].into_iter().enumerate() {
                for m in &u.lados[i][1..] {
                    // Un borde sigue mientras las dos secciones tengan esa misma parte.
                    if let Some(n) = v.lados[i][1..].iter().find(|n| n.cara == m.cara) {
                        let (p, q) = (a.al_costado(signo * m.distancia), b.al_costado(signo * n.distancia));
                        salida.push((m.cara, p, q));
                    }
                }
            }
        }
        salida
    }

    /// Superficie del camino en triángulos, y el terreno que ocupa.
    pub fn malla(&self) -> (Vec<CaraDeCamino>, Vec<[[f64; 2]; 3]>) {
        let (mut caras, mut huella) = (Vec::new(), Vec::new());
        let Some(camino) = &self.camino else {
            return (caras, huella);
        };
        for [(s0, a), (s1, b)] in self.pares() {
            let (Some(p), Some(q)) = (self.eje.en(*s0), self.eje.en(*s1)) else {
                continue;
            };
            for (i, signo) in [-1.0, 1.0].into_iter().enumerate() {
                let punto = |l: &anahi_eje::Lugar, n: &Nudo| {
                    let [x, y] = l.al_costado(signo * n.distancia);
                    [x, y, n.cota]
                };
                let (u, v) = (&a.lados[i], &b.lados[i]);
                let lleva =
                    |c: Cara| matches!(c, Cara::Parte(k) if camino.tipo.lados[i].get(k).is_some_and(|p| p.paquete));
                let (mut j, mut k) = (0, 0);
                while j + 1 < u.len() || k + 1 < v.len() {
                    // Avanza el que queda más cerca del eje: así los bordes de la calzada se unen entre sí.
                    let primero = match (u.get(j + 1), v.get(k + 1)) {
                        (Some(m), Some(n)) => m.distancia <= n.distancia,
                        (m, _) => m.is_some(),
                    };
                    let (cara, t) = if primero {
                        (
                            u[j + 1].cara,
                            [punto(&p, &u[j]), punto(&p, &u[j + 1]), punto(&q, &v[k])],
                        )
                    } else {
                        (
                            v[k + 1].cara,
                            [punto(&p, &u[j]), punto(&q, &v[k + 1]), punto(&q, &v[k])],
                        )
                    };
                    if primero {
                        j += 1;
                    } else {
                        k += 1;
                    }
                    huella.push(t.map(|v| [v[0], v[1]]));
                    caras.push((cara, lleva(cara), t));
                }
            }
        }
        (caras, huella)
    }

    /// Terreno y superficie final en el eje, a `s` metros del comienzo.
    pub fn cotas(&self, s: f64) -> Option<[f64; 2]> {
        en_corte(&self.perfil, s)
    }

    /// Cota de la rasante o, si no hay, la del terreno. Cero, donde no hay ninguna.
    pub fn altura(&self, s: f64) -> f64 {
        let rasante = self.rasante.as_ref().and_then(|r| r.en(s)).map(|q| q[0]);
        rasante.or_else(|| self.cotas(s).map(|q| q[0])).unwrap_or(0.0)
    }

    pub(crate) fn resultados(&self, e: &slm::Eje, origen: [f64; 2]) -> salidas::Camino {
        let camino = self.camino.as_ref().filter(|_| self.rasante.is_some());
        let total = camino.map_or(self.total, |c| c.total).prismoidal;
        let radio = |k: f64| (k.abs() > 1e-9).then(|| 1.0 / k);
        let mut avisos = self.avisos.clone();
        avisos.extend(self.faltas().map(|c| self.explicar(c)));
        avisos.extend(self.camino.iter().flat_map(|c| c.avisos.iter().cloned()));
        salidas::Camino {
            nombre: e.nombre.clone(),
            largo: self.eje.largo(),
            alineacion: (self.eje.tramos().iter())
                .map(|t| salidas::Tramo {
                    clase: match t.clase() {
                        Clase::Recta => "Recta",
                        Clase::Arco => "Arco",
                        Clase::Clotoide => "Clotoide",
                    },
                    progresiva: self.escrita(t.desde, 3),
                    largo: t.largo,
                    radios: t.curvatura.map(radio),
                    norte: origen[1] + t.punto[1],
                    este: origen[0] + t.punto[0],
                    acimut: t.acimut.to_degrees().rem_euclid(360.0),
                })
                .collect(),
            rasante: (e.rasante.iter().enumerate())
                .map(|(i, q)| salidas::VerticeDeRasante {
                    progresiva: self.escrita(q.distancia, 2),
                    cota: q.cota,
                    largo_de_curva: q.largo,
                    pendiente: (e.rasante.get(i + 1)).map(|r| (r.cota - q.cota) / (r.distancia - q.distancia)),
                })
                .collect(),
            peraltes: (self.peralte.iter().flat_map(|p| &p.curvas))
                .map(|c| salidas::PeralteDeCurva {
                    vertice: c.vertice + 1,
                    radio: c.radio,
                    derecha: c.signo > 0.0,
                    peralte: c.peralte,
                    desde: self.escrita(c.completo[0], 2),
                    hasta: self.escrita(c.completo[1], 2),
                })
                .collect(),
            giro: (self.peralte.iter().flat_map(Peralte::puntos))
                .filter(|q| q.0 >= 0.0 && q.0 <= self.eje.largo())
                .map(|(s, p)| (self.escrita(*s, 2), *p))
                .collect(),
            sobreanchos: (self.sobreancho.iter().flat_map(|s| &s.curvas))
                .map(|c| salidas::SobreanchoDeCurva {
                    vertice: c.vertice + 1,
                    radio: c.radio,
                    derecha: c.signo > 0.0,
                    ancho: c.ancho,
                    lugares: c.lugares.map(|s| self.escrita(s.clamp(0.0, self.eje.largo()), 2)),
                })
                .collect(),
            controles: (self.controles.iter())
                .map(|c| salidas::ControlDeDiseno {
                    regla: nombre(c.regla),
                    desde: self.escrita(c.desde, 2),
                    hasta: self.escrita(c.hasta, 2),
                    vale: medida(c.regla, c.vale),
                    limite: format!(
                        "{} {}",
                        if c.regla.es_maximo() { "máx." } else { "mín." },
                        medida(c.regla, c.limite)
                    ),
                    cumple: c.cumple(),
                })
                .collect(),
            con_seccion_tipo: camino.is_some(),
            secciones: (self.secciones.iter())
                .map(|s| {
                    let (a, v) = match (camino, &s.camino) {
                        (Some(_), Some(c)) => (c.areas, s.volumen_camino),
                        (Some(_), None) => Default::default(),
                        _ => (s.areas, s.volumen),
                    };
                    salidas::Seccion {
                        progresiva: self.escrita(s.distancia, 2),
                        area_corte: a.corte,
                        area_relleno: a.relleno,
                        corte: v.prismoidal[0],
                        relleno: v.prismoidal[1],
                    }
                })
                .collect(),
            corte: total[0],
            relleno: total[1],
            capas: (e.tipo.iter().flat_map(|t| &t.capas))
                .zip(camino.iter().flat_map(|c| &c.capas))
                .map(|(c, v)| salidas::Capa {
                    nombre: c.nombre.clone(),
                    espesor: c.espesor,
                    volumen: *v,
                })
                .collect(),
            avisos,
        }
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
        self.conjunto = None;
        if self.ejes.is_empty() {
            return;
        }
        let c = Cortador::nuevo(&self.tin, &self.explanacion);
        // Ya se revisaron antes de llegar acá.
        self.trazados = (self.ejes.iter())
            .filter_map(|e| base(e, self.origen).ok().map(|b| trazar(&c, e, b)))
            .collect();
        self.sumar_caminos();
    }

    fn sumar_caminos(&mut self) {
        self.conjunto = None;
        let caminos: Vec<Option<anahi_geom::Volumen>> = (self.trazados.iter())
            .map(|t| {
                let c = t.camino.as_ref().filter(|c| !c.tramos.is_empty())?;
                let [corte, relleno] = c.total.prismoidal;
                Some(anahi_geom::Volumen { corte, relleno })
            })
            .collect();
        if caminos.iter().all(Option::is_none) {
            return;
        }
        let de = self.volumen();
        let mut comun = anahi_geom::Volumen::default();
        if !self.plataformas.is_empty() {
            let huella: Vec<_> = self.trazados.iter().flat_map(|t| t.malla().1).collect();
            let piezas = || (self.explanacion.piezas.iter()).map(|p| p.vertices.as_slice());
            let afuera = anahi_geom::restar(piezas(), &huella);
            let afuera = de_las_piezas(afuera.iter().map(|(_, p)| p.as_slice()));
            // Contra la misma suma, y no contra el total: así un camino que no toca nada descuenta cero justo.
            let todo = de_las_piezas(piezas());
            comun.corte = (todo.corte - afuera.corte).max(0.0);
            comun.relleno = (todo.relleno - afuera.relleno).max(0.0);
        }
        let suma =
            |f: fn(&anahi_geom::Volumen) -> f64| f(&de) - f(&comun) + caminos.iter().flatten().map(f).sum::<f64>();
        self.conjunto = Some(Conjunto {
            total: anahi_geom::Volumen {
                corte: suma(|v| v.corte),
                relleno: suma(|v| v.relleno),
            },
            comun,
            caminos,
        });
    }

    /// Cambia los ejes sin tocar lo demás. Si no se puede, deja los que estaban.
    pub fn poner_ejes(&mut self, v: Vec<slm::Eje>) -> Result<(), String> {
        revisar(&v, self.origen)?;
        let anteriores = std::mem::replace(&mut self.ejes, v);
        // Si solo cambió la rasante, la sección tipo o un límite, el terreno no se vuelve a cortar: así se la puede arrastrar.
        let sin_rasante = |e: &slm::Eje| slm::Eje {
            nombre: String::new(),
            rasante: Vec::new(),
            diseno: None,
            // Alcanza con saber si hay: las medidas se apoyan sobre lo ya cortado.
            tipo: e.tipo.as_ref().map(|_| slm::SeccionTipo::default()),
            peralte: None,
            sobreancho: None,
            vertices: (e.vertices.iter()).map(sin_medidas).collect(),
            ..e.clone()
        };
        let igual = anteriores.len() == self.ejes.len()
            && self.trazados.len() == self.ejes.len()
            && (anteriores.iter().zip(&self.ejes)).all(|(a, b)| sin_rasante(a) == sin_rasante(b));
        self.version_ejes += 1;
        if igual {
            let c = (self.ejes.iter().any(|e| e.tipo.is_some())).then(|| Cortador::nuevo(&self.tin, &self.explanacion));
            for (t, e) in self.trazados.iter_mut().zip(&self.ejes) {
                t.rasante = rasante(e)?;
                t.peraltar(e);
                if let Some(c) = &c {
                    t.quebrar(c, e);
                }
                t.construir(e);
                t.controlar(e);
            }
            self.sumar_caminos();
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
                    peralte: None,
                    sobreancho: None,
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
            tipo: None,
            diseno: None,
            peralte: None,
            sobreancho: None,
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

/// Solo lo que hace a la planta.
fn sin_medidas(v: &slm::VerticeDeEje) -> slm::VerticeDeEje {
    slm::VerticeDeEje {
        peralte: None,
        sobreancho: None,
        ..*v
    }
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
    } else if !(x.vertices.iter().map(sin_medidas)).eq(y.vertices.iter().map(sin_medidas)) {
        format!("Cambiar el trazado de {n}")
    } else if x.rasante != y.rasante {
        format!("Cambiar la rasante de {n}")
    } else if x.bordes != y.bordes {
        format!("Cambiar los bordes de {n}")
    } else if x.peralte != y.peralte
        || x.vertices
            .iter()
            .map(|v| v.peralte)
            .ne(y.vertices.iter().map(|v| v.peralte))
    {
        format!("Cambiar el peralte de {n}")
    } else if x.sobreancho != y.sobreancho || x.vertices != y.vertices {
        format!("Cambiar el sobreancho de {n}")
    } else if x.diseno != y.diseno {
        format!("Cambiar los límites de diseño de {n}")
    } else if x.tipo != y.tipo {
        format!("Cambiar la sección tipo de {n}")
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

    fn calle() -> slm::SeccionTipo {
        let parte = |nombre: &str, ancho, pendiente, paquete, solo_corte| slm::Parte {
            nombre: nombre.to_owned(),
            ancho,
            pendiente,
            paquete,
            solo_corte,
            gira: !solo_corte,
        };
        let lado = vec![
            parte("Calzada", 3.0, -0.02, true, false),
            parte("Cuneta", 0.8, -0.4, false, true),
        ];
        slm::SeccionTipo {
            izquierda: lado.clone(),
            derecha: lado,
            talud_corte: 1.0,
            talud_relleno: 1.5,
            capas: vec![slm::Capa {
                nombre: "Base".to_owned(),
                espesor: 0.2,
            }],
        }
    }

    /// Corte menos relleno, sumando la altura del terreno sobre cada triángulo del camino.
    fn neto_por_malla(p: &Proyecto, caras: &[CaraDeCamino]) -> f64 {
        let mut neto = 0.0;
        for (_, paquete, v) in caras {
            let doble = (v[1][0] - v[0][0]) * (v[2][1] - v[0][1]) - (v[2][0] - v[0][0]) * (v[1][1] - v[0][1]);
            // Seis puntos por triángulo.
            let mut altura = 0.0;
            const N: u32 = 6;
            for i in 0..N {
                for j in 0..N - i {
                    let (a, b) = (
                        (f64::from(i) + 1.0 / 3.0) / f64::from(N),
                        (f64::from(j) + 1.0 / 3.0) / f64::from(N),
                    );
                    let q = [0, 1, 2].map(|k| v[0][k] + a * (v[1][k] - v[0][k]) + b * (v[2][k] - v[0][k]));
                    altura += p.tin.cota(q[0], q[1]).unwrap_or(q[2]) - q[2] + if *paquete { 0.2 } else { 0.0 };
                }
            }
            neto += altura / f64::from(N * (N + 1) / 2) * doble.abs() / 2.0;
        }
        neto
    }

    #[test]
    fn el_camino_se_apoya_en_el_terreno() {
        let mut p = con_eje(&[[-60.0, -20.0], [0.0, 10.0], [60.0, -5.0]]);
        let mut e = p.ejes.clone();
        e[0].tipo = Some(calle());
        p.poner_ejes(e.clone()).unwrap();
        assert!(p.trazados[0].camino.as_ref().unwrap().avisos[0].starts_with("Falta la rasante"));
        e[0].rasante = p.rasante_propuesta(0).unwrap();
        p.poner_ejes(e.clone()).unwrap();
        let t = &p.trazados[0];
        let c = t.camino.as_ref().unwrap();
        assert!(c.avisos.is_empty(), "{:?}", c.avisos);
        assert!(c.total.prismoidal.iter().all(|v| *v > 1.0));
        // La calzada es simétrica: la base ocupa largo por ancho por espesor, también en la curva.
        assert!((c.capas[0] - t.eje.largo() * 6.0 * 0.2).abs() < 1e-6);
        // Los pies están sobre la superficie que había: el terreno o la plataforma.
        for (s, a) in &c.tramos {
            let l = t.eje.en(*s).unwrap();
            for (n, signo) in [(a.lados[0].last().unwrap(), -1.0), (a.lados[1].last().unwrap(), 1.0)] {
                let [x, y] = l.al_costado(signo * n.distancia);
                assert!((p.cotas_de(x, y, false).unwrap().1 - n.cota).abs() < 1e-6);
            }
        }
        // El volumen de la malla contra el terreno, con otro método, da lo mismo.
        let (caras, _) = t.malla();
        let neto = neto_por_malla(&p, &caras);
        let v = c.total.prismoidal;
        assert!((neto - (v[0] - v[1])).abs() < 0.03 * (v[0] + v[1]), "{neto} {v:?}");
        // En LandXML va como una superficie más, con sus vértices compartidos.
        let xml = p.landxml(["2026-12-24", "10:00:00"]);
        let camino = &xml[xml.find("name=\"Camino Eje 1\"").unwrap()..];
        let camino = &camino[..camino.find("</Surface>").unwrap()];
        assert!(camino.matches("<F>").count() + 20 > caras.len());
        assert!(camino.matches("<P ").count() < caras.len());
        // Mover solo la rasante da lo mismo que calcular todo de nuevo.
        let mut otra = e.clone();
        otra[0].rasante[1].cota += 0.5;
        p.poner_ejes(otra.clone()).unwrap();
        let rapido = p.trazados[0].camino.as_ref().unwrap().total;
        p.poner_ejes(Vec::new()).unwrap();
        p.poner_ejes(otra).unwrap();
        assert_eq!(p.trazados[0].camino.as_ref().unwrap().total, rapido);
    }

    #[test]
    fn el_peralte_gira_la_calzada_y_la_malla_da_el_mismo_volumen() {
        let mut p = con_eje(&[[-60.0, -20.0], [0.0, 10.0], [60.0, -5.0]]);
        let mut e = p.ejes.clone();
        e[0].tipo = Some(calle());
        e[0].rasante = p.rasante_propuesta(0).unwrap();
        e[0].peralte = Some(slm::Peralte {
            red: slm::Red::Caminos,
            borde: 0.01,
            en_recta: 0.7,
        });
        p.poner_ejes(e.clone()).unwrap();
        let t = &p.trazados[0];
        let q = t.peralte.as_ref().unwrap();
        assert!((q.curvas[0].peralte - 0.07).abs() < 1e-9);
        // En el medio de la curva, un solo plano al 7 %: 3 m a cada lado del eje.
        let medio = f64::midpoint(q.curvas[0].completo[0], q.curvas[0].completo[1]);
        let (_, a) = (t.camino.as_ref().unwrap().tramos.iter())
            .min_by(|a, b| (a.0 - medio).abs().total_cmp(&(b.0 - medio).abs()))
            .unwrap();
        let dz = a.lados[0][1].cota - a.lados[1][1].cota;
        assert!((dz - q.curvas[0].signo * 0.42).abs() < 1e-9, "{dz}");
        let v = t.camino.as_ref().unwrap().total.prismoidal;
        let neto = neto_por_malla(&p, &t.malla().0);
        assert!((neto - (v[0] - v[1])).abs() < 0.03 * (v[0] + v[1]), "{neto} {v:?}");
        // Escribir otro peralte lo cambia sin cortar de nuevo, y da lo mismo que calcular todo.
        e[0].vertices[1].peralte = Some(0.04);
        p.poner_ejes(e.clone()).unwrap();
        let rapido = p.trazados[0].camino.as_ref().unwrap().total;
        assert!((p.trazados[0].peralte.as_ref().unwrap().curvas[0].peralte - 0.04).abs() < 1e-9);
        p.poner_ejes(Vec::new()).unwrap();
        p.poner_ejes(e.clone()).unwrap();
        assert_eq!(p.trazados[0].camino.as_ref().unwrap().total, rapido);
        // Menos peralte que el de la tabla no cumple.
        e[0].diseno = norma::limites(norma::Categoria::Camino, norma::Relieve::Llano, 40);
        p.poner_ejes(e.clone()).unwrap();
        let faltan = |p: &Proyecto, r| p.trazados[0].faltas().any(|c| c.regla == r);
        assert!(faltan(&p, Regla::PeralteMinimo) && !faltan(&p, Regla::PeralteMaximo));
        // Con la rasante hundida, el talud de corte tapa la visual en la curva; a nivel del terreno, no.
        assert!(!faltan(&p, Regla::Visibilidad));
        for q in &mut e[0].rasante {
            q.cota -= 4.0;
        }
        e[0].tipo.as_mut().unwrap().talud_corte = 0.2;
        p.poner_ejes(e).unwrap();
        assert!(faltan(&p, Regla::Visibilidad));
        let t = &p.trazados[0];
        let c = t.faltas().find(|c| c.regla == Regla::Visibilidad).unwrap();
        // De quien maneja al borde, 1,75 m; cuneta de 0,8 m; y el talud hasta la altura de la visual.
        assert!(c.vale > 2.5 && c.vale < 3.2 && c.limite > c.vale, "{c:?}");
    }

    #[test]
    fn el_camino_se_empalma_con_la_plataforma() {
        let mut p = con_eje(&[[-60.0, -4.0], [60.0, 3.0]]);
        let mut e = p.ejes.clone();
        e[0].tipo = Some(calle());
        e[0].tipo.as_mut().unwrap().capas.clear();
        e[0].rasante = p.rasante_propuesta(0).unwrap();
        // La rasante termina un poco arriba, para que cruce la plataforma con talud.
        for q in &mut e[0].rasante {
            q.cota += 0.8;
        }
        p.poner_ejes(e).unwrap();
        let c = p.conjunto.clone().unwrap();
        assert!(c.comun.corte + c.comun.relleno > 1.0, "{c:?}");
        // Cada pie toca la superficie que hay ahí: la plataforma, o el terreno donde no la hay.
        let t = &p.trazados[0];
        for (s, a) in &t.camino.as_ref().unwrap().tramos {
            let l = t.eje.en(*s).unwrap();
            for (n, signo) in [(a.lados[0].last().unwrap(), -1.0), (a.lados[1].last().unwrap(), 1.0)] {
                let [x, y] = l.al_costado(signo * n.distancia);
                let (natural, fin) = p.cotas_de(x, y, false).unwrap();
                assert!((fin - n.cota).abs() < 1e-6, "{s} {natural} {fin} {}", n.cota);
            }
        }
        // El total contra una grilla que solo mira la superficie de más arriba en cada lugar.
        let (caras, _) = t.malla();
        let mut suma = [0.0f64; 2];
        let paso = 0.5;
        let c0 = p.centro();
        let [x0, y0, x1, y1] = [c0[0] - 75.0, c0[1] - 75.0, c0[0] + 75.0, c0[1] + 75.0];
        let mut y = y0;
        while y < y1 {
            let mut x = x0;
            while x < x1 {
                if let Some((natural, fin)) = p.cotas_de(x, y, false) {
                    let en_el_camino = caras.iter().find_map(|(_, _, [a, b, c])| {
                        let doble = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
                        let u = ((x - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (y - a[1])) / doble;
                        let w = ((b[0] - a[0]) * (y - a[1]) - (x - a[0]) * (b[1] - a[1])) / doble;
                        (doble.abs() > 1e-9 && u >= 0.0 && w >= 0.0 && u + w <= 1.0)
                            .then(|| a[2] + u * (b[2] - a[2]) + w * (c[2] - a[2]))
                    });
                    let dz = en_el_camino.unwrap_or(fin) - natural;
                    suma[usize::from(dz > 0.0)] += dz.abs() * paso * paso;
                }
                x += paso;
            }
            y += paso;
        }
        for (grilla, v) in suma.into_iter().zip([c.total.corte, c.total.relleno]) {
            assert!((grilla - v).abs() < 0.02 * (suma[0] + suma[1]), "{suma:?} {c:?}");
        }
        // Sin plataformas no hay nada en común.
        p.poner_plataformas(Vec::new()).unwrap();
        assert_eq!(p.conjunto.as_ref().unwrap().comun, anahi_geom::Volumen::default());
    }

    #[test]
    fn el_sobreancho_ensancha_el_camino() {
        let mut p = con_eje(&[[-60.0, -20.0], [0.0, 10.0], [60.0, -5.0]]);
        let mut e = p.ejes.clone();
        e[0].tipo = Some(calle());
        e[0].vertices[1].radio = 70.0;
        p.poner_ejes(e.clone()).unwrap();
        e[0].rasante = p.rasante_propuesta(0).unwrap();
        p.poner_ejes(e.clone()).unwrap();
        let antes = p.trazados[0].camino.as_ref().unwrap().capas[0];
        e[0].sobreancho = Some(slm::Sobreancho {
            velocidad: 50.0,
            largo: 20.0,
        });
        p.poner_ejes(e.clone()).unwrap();
        let t = &p.trazados[0];
        let c = t.sobreancho.as_ref().unwrap().curvas[0];
        assert!((c.ancho - 3.8).abs() < 1e-9 && c.signo > 0.0);
        // La base crece lo que mide el ensanche, con su centro del lado de adentro, que recorre menos.
        let [a, b, d, f] = c.lugares;
        let espesor = 0.2;
        let arco = (d - b) * c.ancho * (1.0 - (3.0 + c.ancho / 2.0) / c.radio);
        let puntas = (b - a + f - d) / 2.0 * c.ancho;
        let camino = t.camino.as_ref().unwrap();
        let crece = camino.capas[0] - antes;
        assert!(
            (crece / (espesor * (arco + puntas)) - 1.0).abs() < 0.05,
            "{crece} {}",
            espesor * (arco + puntas)
        );
        let v = camino.total.prismoidal;
        let neto = neto_por_malla(&p, &t.malla().0);
        assert!((neto - (v[0] - v[1])).abs() < 0.03 * (v[0] + v[1]), "{neto} {v:?}");
        // Escrito a mano manda sobre la tabla, y da lo mismo que calcular todo de nuevo.
        let anterior = p.ejes.clone();
        e[0].vertices[1].sobreancho = Some(1.0);
        assert!(describir(&anterior, &e).starts_with("Cambiar el sobreancho"));
        p.poner_ejes(e.clone()).unwrap();
        let rapido = p.trazados[0].camino.as_ref().unwrap().total;
        assert!((p.trazados[0].sobreancho.as_ref().unwrap().curvas[0].ancho - 1.0).abs() < 1e-9);
        p.poner_ejes(Vec::new()).unwrap();
        p.poner_ejes(e.clone()).unwrap();
        assert_eq!(p.trazados[0].camino.as_ref().unwrap().total, rapido);
        let d = slm::leer(&slm::escribir(&p.documento()).unwrap()).unwrap();
        assert_eq!(d.ejes, p.ejes);
        // Un radio más chico que los de la tabla se avisa.
        e[0].vertices[1].radio = 40.0;
        e[0].vertices[1].sobreancho = None;
        p.poner_ejes(e).unwrap();
        let avisos = &p.trazados[0].camino.as_ref().unwrap().avisos;
        assert!(avisos.iter().any(|a| a.contains("tabla de sobreanchos")), "{avisos:?}");
    }

    #[test]
    fn los_limites_se_controlan_sin_mover_nada() {
        let mut p = con_eje(&[[-60.0, -20.0], [0.0, 10.0], [60.0, -5.0]]);
        let mut e = p.ejes.clone();
        let radio = e[0].vertices[1].radio;
        e[0].diseno = Some(slm::Diseno {
            velocidad: 40.0,
            radio: Some(radio + 5.0),
            clotoide: Some(20.0),
            ..slm::Diseno::default()
        });
        p.poner_ejes(e.clone()).unwrap();
        let t = &p.trazados[0];
        let v: Vec<String> = t.faltas().map(|c| t.explicar(c)).collect();
        assert_eq!(v.len(), 3, "{v:?}");
        assert!(
            v[0].starts_with("Radio de ") && v[1].starts_with("Falta la clotoide en 0+"),
            "{v:?}"
        );
        // Los avisos llegan a los resultados, y el radio justo cumple.
        assert_eq!(p.resultados().caminos[0].avisos.len(), 3);
        e[0].diseno.as_mut().unwrap().radio = Some(radio);
        p.poner_ejes(e).unwrap();
        assert_eq!(p.trazados[0].faltas().count(), 2);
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
