// SPDX-License-Identifier: GPL-3.0-or-later
//! Lectura de los ejes (`Alignment`) de un LandXML 1.2: planta, ecuaciones de progresiva y rasante.

use std::collections::HashMap;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::landxml::{Eje, Forma, Tramo, atributo, unidad};

/// Un radio más grande que esto es una recta: algunos programas escriben un número enorme en vez de `INF`.
const RECTO: f64 = 1.0e7;

pub struct EjeLeido {
    pub eje: Eje,
    /// Por qué no se puede armar.
    pub problema: Option<String>,
    /// Lo que no se leyó tal cual.
    pub avisos: Vec<String>,
}

/// Coordenadas, o el punto del archivo que las tiene.
pub(crate) enum Lugar {
    Numeros([f64; 2]),
    Punto(String),
}

#[derive(Default)]
pub(crate) struct Pieza {
    clase: String,
    datos: HashMap<&'static str, String>,
    pub(crate) lugares: HashMap<String, Lugar>,
}

#[derive(Default)]
struct Crudo {
    nombre: String,
    inicio: Option<f64>,
    largo: Option<f64>,
    piezas: Vec<Pieza>,
    /// Interna, atrás y adelante.
    ecuaciones: Vec<(Option<f64>, Option<f64>, Option<f64>)>,
    rasante: Vec<[f64; 3]>,
    rasantes: usize,
    problema: Option<String>,
    avisos: Vec<String>,
}

fn numero(e: &BytesStart, nombre: &str) -> Option<f64> {
    atributo(e, nombre)?.trim().parse().ok().filter(|v: &f64| v.is_finite())
}

/// Los dos primeros números. Un tercero sería la cota, que en planta no hace falta.
pub(crate) fn par(s: &str) -> Option<[f64; 2]> {
    let mut v = s
        .split_whitespace()
        .map(|n| n.parse().ok().filter(|v: &f64| v.is_finite()));
    Some([v.next()??, v.next()??])
}

impl Pieza {
    pub(crate) fn nueva(e: &BytesStart, clase: &str) -> Self {
        let datos = ["radius", "length", "rot", "radiusStart", "radiusEnd", "spiType"];
        Self {
            clase: clase.to_owned(),
            datos: (datos.iter()).filter_map(|n| Some((*n, atributo(e, n)?))).collect(),
            lugares: HashMap::new(),
        }
    }

    fn numero(&self, nombre: &str) -> Option<f64> {
        self.datos.get(nombre)?.trim().parse().ok()
    }

    /// Nada, si es recto en esa punta.
    fn radio(&self, nombre: &str) -> Option<f64> {
        self.numero(nombre).map(f64::abs).filter(|r| *r > 0.0 && *r < RECTO)
    }

    pub(crate) fn lugar(&self, nombre: &str, puntos: &HashMap<String, [f64; 2]>) -> Result<[f64; 2], String> {
        match self.lugares.get(nombre) {
            Some(Lugar::Numeros(p)) => Ok(*p),
            Some(Lugar::Punto(p)) => puntos
                .get(p)
                .copied()
                .ok_or_else(|| format!("usa el punto «{p}», que no está en el archivo")),
            None => Err(format!("a un tramo le falta {nombre}")),
        }
    }

    pub(crate) fn tramo(&self, puntos: &HashMap<String, [f64; 2]>) -> Result<Tramo, String> {
        let (desde, hasta) = (self.lugar("Start", puntos)?, self.lugar("End", puntos)?);
        let cuerda = (hasta[0] - desde[0]).hypot(hasta[1] - desde[1]);
        let derecha = || match self.datos.get("rot").map(String::as_str) {
            Some("cw") => Ok(true),
            Some("ccw") => Ok(false),
            _ => Err("una curva no dice para qué lado dobla".to_owned()),
        };
        let (forma, largo) = match self.clase.as_str() {
            "Line" => (Forma::Recta, Some(cuerda)),
            "Curve" => {
                let derecha = derecha()?;
                let centro = match self.lugar("Center", puntos) {
                    Ok(c) => c,
                    Err(e) => {
                        // Con el radio y las puntas alcanza, si la curva gira menos de media vuelta.
                        let r = self.radio("radius").ok_or(e)?;
                        let [dn, de] = [hasta[0] - desde[0], hasta[1] - desde[1]];
                        let h = (r * r - cuerda * cuerda / 4.0).max(0.0).sqrt() / cuerda.max(1e-9);
                        let h = if derecha { h } else { -h };
                        [
                            (desde[0] + hasta[0]) / 2.0 - de * h,
                            (desde[1] + hasta[1]) / 2.0 + dn * h,
                        ]
                    }
                };
                let radio = (centro[0] - desde[0]).hypot(centro[1] - desde[1]);
                let radio = self.radio("radius").unwrap_or(radio);
                let forma = Forma::Arco { centro, radio, derecha };
                (forma, self.numero("length"))
            }
            _ => {
                if let Some(t) = self.datos.get("spiType").filter(|t| *t != "clothoid") {
                    return Err(format!(
                        "trae una transición de tipo «{t}», y Solum solo arma clotoides"
                    ));
                }
                let radios = [self.radio("radiusStart"), self.radio("radiusEnd")];
                let corte = self.lugar("PI", puntos)?;
                let largo = self.numero("length").filter(|l| *l > 0.0);
                let largo = largo.ok_or("una clotoide no dice su largo")?;
                let forma = Forma::Clotoide {
                    radios,
                    corte,
                    derecha: derecha()?,
                };
                (forma, Some(largo))
            }
        };
        let largo = largo.unwrap_or(cuerda);
        Ok(Tramo {
            desde,
            hasta,
            largo,
            forma,
        })
    }
}

impl Crudo {
    /// Las medidas pasan a metros.
    fn terminar(mut self, puntos: &HashMap<String, [f64; 2]>, k: f64) -> EjeLeido {
        let mut problema = self.problema.take();
        let mut tramos = Vec::with_capacity(self.piezas.len());
        for p in &self.piezas {
            match p.tramo(puntos) {
                Ok(t) => tramos.push(t),
                Err(e) => {
                    problema.get_or_insert(e);
                }
            }
        }
        if tramos.is_empty() {
            problema.get_or_insert("no trae su geometría en planta".to_owned());
        }
        let par = |p: [f64; 2]| p.map(|v| v * k);
        for t in &mut tramos {
            (t.desde, t.hasta, t.largo) = (par(t.desde), par(t.hasta), t.largo * k);
            match &mut t.forma {
                Forma::Recta => {}
                Forma::Arco { centro, radio, .. } => (*centro, *radio) = (par(*centro), *radio * k),
                Forma::Clotoide { radios, corte, .. } => {
                    (*radios, *corte) = (radios.map(|r| r.map(|r| r * k)), par(*corte));
                }
            }
        }
        let inicio = self.inicio.unwrap_or(0.0) * k;
        // Si falta la lectura de atrás, sale de seguir la numeración anterior.
        let mut anterior = [inicio, inicio];
        let mut ecuaciones = Vec::new();
        for (interna, atras, adelante) in self.ecuaciones {
            let (Some(interna), Some(adelante)) = (interna, adelante) else {
                self.avisos
                    .push("una ecuación de progresiva está incompleta y no se trajo".to_owned());
                continue;
            };
            let (interna, adelante) = (interna * k, adelante * k);
            let atras = atras.map_or(anterior[1] + interna - anterior[0], |a| a * k);
            ecuaciones.push([interna, atras, adelante]);
            anterior = [interna, adelante];
        }
        if self.rasantes > 1 {
            self.avisos
                .push("trae más de una rasante: se tomó la primera".to_owned());
        }
        let largo = self
            .largo
            .map_or_else(|| tramos.iter().map(|t| t.largo).sum(), |l| l * k);
        EjeLeido {
            eje: Eje {
                nombre: self.nombre,
                inicio,
                largo,
                tramos,
                ecuaciones,
                terreno: Vec::new(),
                secciones: Vec::new(),
                rasante: self.rasante.iter().map(|q| q.map(|v| v * k)).collect(),
            },
            problema,
            avisos: self.avisos,
        }
    }

    fn abrir(&mut self, e: &BytesStart, que: &str) {
        match que {
            "Line" | "Curve" | "Spiral" => {
                self.piezas.push(Pieza::nueva(e, que));
            }
            _ => {
                self.problema
                    .get_or_insert_with(|| format!("trae un tramo de tipo «{que}», que Solum no lee"));
            }
        }
    }
}

/// Todos los ejes del archivo, en metros. Los que no se pueden armar vienen con su problema.
pub fn leer(texto: &str) -> Result<Vec<EjeLeido>, String> {
    let mut xml = Reader::from_str(texto);
    let mut puntos: HashMap<String, [f64; 2]> = HashMap::new();
    let mut ejes: Vec<Crudo> = Vec::new();
    let mut k = 1.0;
    // Elementos abiertos, y el texto del último.
    let mut pila: Vec<String> = Vec::new();
    let mut escrito = String::new();
    // Dato del elemento abierto: nombre del punto, o los largos de la curva vertical.
    let mut nombre = String::new();
    let mut largos = [0.0; 2];
    loop {
        let suceso = xml.read_event().map_err(|e| format!("El XML está dañado: {e}"))?;
        let (e, vacio) = match suceso {
            Event::Start(e) => (e, false),
            Event::Empty(e) => (e, true),
            Event::Text(t) => {
                escrito.push_str(&t);
                continue;
            }
            Event::End(_) => {
                let Some(que) = pila.pop() else { continue };
                let padre = pila.last().map_or("", String::as_str);
                cerrar(&que, padre, &pila, &escrito, &nombre, largos, &mut puntos, &mut ejes);
                escrito.clear();
                continue;
            }
            Event::Eof => break,
            _ => continue,
        };
        escrito.clear();
        let que = e.local_name().as_ref().to_owned();
        let padre = pila.last().map_or("", String::as_str);
        let en_eje = pila.iter().any(|p| p == "Alignment");
        match (que.as_str(), padre) {
            ("Imperial", _) => k = unidad(&e)?.metros(),
            ("CgPoint", _) => nombre = atributo(&e, "name").unwrap_or_default(),
            ("Alignment", _) => ejes.push(Crudo {
                nombre: atributo(&e, "name").unwrap_or_default(),
                inicio: numero(&e, "staStart"),
                largo: numero(&e, "length"),
                ..Crudo::default()
            }),
            _ if !en_eje => {}
            (_, "CoordGeom") if que != "Feature" => {
                if let Some(c) = ejes.last_mut() {
                    c.abrir(&e, &que);
                }
            }
            ("Start" | "End" | "Center" | "PI", "Line" | "Curve" | "Spiral") => {
                if let (Some(r), Some(p)) = (atributo(&e, "pntRef"), pieza(&mut ejes)) {
                    p.lugares.insert(que.clone(), Lugar::Punto(r));
                }
            }
            ("StaEquation", _) => {
                if let Some(c) = ejes.last_mut() {
                    if atributo(&e, "staIncrement").as_deref() == Some("decreasing") {
                        c.avisos.push(
                            "la numeración va para atrás desde una ecuación, y se trajo hacia adelante".to_owned(),
                        );
                    }
                    let [i, a, b] = ["staInternal", "staBack", "staAhead"].map(|n| numero(&e, n));
                    c.ecuaciones.push((i, a, b));
                }
            }
            ("ProfAlign", _) => {
                if let Some(c) = ejes.last_mut() {
                    c.rasantes += 1;
                }
            }
            ("PVI", "ProfAlign") => largos = [0.0; 2],
            ("ParaCurve" | "CircCurve", "ProfAlign") => largos = [numero(&e, "length").unwrap_or(0.0) / 2.0; 2],
            ("UnsymParaCurve", "ProfAlign") => {
                largos = ["lengthIn", "lengthOut"].map(|n| numero(&e, n).unwrap_or(0.0));
            }
            _ => {}
        }
        if !vacio {
            pila.push(que);
        }
    }
    Ok(ejes.into_iter().map(|e| e.terminar(&puntos, k)).collect())
}

fn pieza(ejes: &mut [Crudo]) -> Option<&mut Pieza> {
    ejes.last_mut()?.piezas.last_mut()
}

#[allow(clippy::too_many_arguments)] // es la mitad de `leer`
fn cerrar(
    que: &str,
    padre: &str,
    pila: &[String],
    escrito: &str,
    nombre: &str,
    largos: [f64; 2],
    puntos: &mut HashMap<String, [f64; 2]>,
    ejes: &mut [Crudo],
) {
    match (que, padre) {
        ("CgPoint", _) => {
            if let Some(p) = par(escrito) {
                puntos.insert(nombre.to_owned(), p);
            }
        }
        _ if !pila.iter().any(|p| p == "Alignment") => {}
        ("Start" | "End" | "Center" | "PI", "Line" | "Curve" | "Spiral") => {
            if let (Some(v), Some(p)) = (par(escrito), pieza(ejes)) {
                p.lugares.insert(que.to_owned(), Lugar::Numeros(v));
            }
        }
        ("PVI" | "ParaCurve" | "CircCurve" | "UnsymParaCurve", "ProfAlign") => {
            let Some(c) = ejes.last_mut().filter(|c| c.rasantes == 1) else {
                return;
            };
            let Some([s, z]) = par(escrito) else {
                c.avisos
                    .push("un vértice de la rasante es ilegible y no se trajo".to_owned());
                return;
            };
            let en = || format!("{s:.2}").replace('.', ",");
            if largos[0] != largos[1] {
                c.avisos.push(format!(
                    "la curva vertical de {} es asimétrica: se trajo simétrica, con el lado más corto",
                    en()
                ));
            } else if que == "CircCurve" {
                c.avisos.push(format!(
                    "la curva vertical de {} es circular: se trajo como parábola del mismo largo",
                    en()
                ));
            }
            c.rasante.push([s, z, 2.0 * largos[0].min(largos[1])]);
        }
        _ => {}
    }
}
