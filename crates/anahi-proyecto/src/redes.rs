// SPDX-License-Identifier: GPL-3.0-or-later
//! Las redes de tuberías del proyecto, apoyadas en el terreno terminado: con sus plataformas y sus caminos.

use std::collections::HashMap;
use std::sync::Arc;

use anahi_formato::{landxml_redes, slm};
use anahi_redes::{Choque, Clase, Conducto, Falta, Lugar, Medida, Red, Revision, choques};
use serde::Serialize;

use crate::Proyecto;
use crate::ejes::CaraVisible;
use crate::numeros::num;

const TOPE: usize = 5000;
/// Un clic a menos de esto de una cámara o de un tubo se une a él.
const CERCA: f64 = 0.5;
/// Lado de la cuadrícula con que se busca una cara de los caminos.
const CELDA: f64 = 5.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Control {
    /// Una por red.
    pub revisiones: Vec<Revision>,
    pub choques: Vec<Choque>,
}

/// Red con sus números, para las tablas y la memoria. Cotas y medidas en metros.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Resumen {
    pub nombre: String,
    pub clase: Clase,
    pub largo: f64,
    pub zanja: f64,
    pub camaras: Vec<Camara>,
    pub tubos: Vec<Tubo>,
    /// Metros de cada medida.
    pub materiales: Vec<(String, f64)>,
    /// Cuántos hay de cada accesorio, si es a presión.
    pub accesorios: Vec<(String, usize)>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Camara {
    pub nombre: String,
    pub norte: f64,
    pub este: f64,
    pub tapa: Option<f64>,
    pub fondo: Option<f64>,
    pub profundidad: Option<f64>,
    /// Litros por segundo que entran ahí.
    pub caudal: f64,
    /// Lo que lleva el nudo, si es a presión.
    pub piezas: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tubo {
    pub desde: String,
    pub hasta: String,
    pub medida: String,
    pub diametro_interior: f64,
    pub largo: f64,
    /// En tanto por uno.
    pub pendiente: f64,
    pub cotas: [f64; 2],
    pub tapadas: Option<[f64; 2]>,
    pub zanja: f64,
    pub caudal: f64,
    pub llenado: Option<f64>,
    pub velocidad: Option<f64>,
    pub faltas: Vec<String>,
}

/// Lo que hay a lo largo de un recorrido de tubos, para dibujar su perfil.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Perfil {
    pub tubos: Vec<usize>,
    /// Distancia a la que está cada cámara: una más que los tubos.
    pub camaras: Vec<f64>,
    /// Distancia, cota del terreno natural y del terminado. Un tramo por cada parte con terreno.
    pub terreno: Vec<Vec<[f64; 3]>>,
    /// Los otros tubos que pasan por ahí.
    pub cruces: Vec<Cruce>,
}

/// Un tubo cortado por un plano vertical.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cruce {
    pub distancia: f64,
    /// Del eje del tubo.
    pub cota: f64,
    /// Por afuera.
    pub radio: f64,
    /// Red y tubo.
    pub tubo: [usize; 2],
}

/// Dónde se cortan dos segmentos, en partes de cada uno.
fn corte([a, b]: [Lugar; 2], [c, d]: [Lugar; 2]) -> Option<(f64, f64)> {
    let (u, v, w) = (
        [b[0] - a[0], b[1] - a[1]],
        [d[0] - c[0], d[1] - c[1]],
        [c[0] - a[0], c[1] - a[1]],
    );
    let det = u[0] * v[1] - u[1] * v[0];
    // Paralelos, o casi: no se cruzan en un lugar.
    if det.abs() < 1e-6 * u[0].hypot(u[1]) * v[0].hypot(v[1]) {
        return None;
    }
    let (s, t) = ((w[0] * v[1] - w[1] * v[0]) / det, (w[0] * u[1] - w[1] * u[0]) / det);
    ((0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t)).then_some((s, t))
}

pub fn nombre_de_clase(c: Clase) -> &'static str {
    match c {
        Clase::Cloacal => "Cloacal",
        Clase::Pluvial => "Pluvial",
        Clase::Agua => "Agua potable",
        Clase::Incendio => "Incendio",
    }
}

/// Qué no cumple, dicho para quien lo tiene que corregir.
pub fn escribir(f: &Falta) -> String {
    let m = |v: f64| num(v, 2);
    let por_ciento = |v: f64| num(v * 100.0, 2);
    match f {
        Falta::PocaPendiente(v) if *v <= 0.0 => "no baja a favor del agua".to_owned(),
        Falta::PocaPendiente(v) => format!("poca pendiente, {} %", por_ciento(*v)),
        Falta::MuchaPendiente(v) => format!("mucha pendiente, {} %", por_ciento(*v)),
        Falta::PocaTapada(v) if *v < 0.0 => format!("asoma {} m sobre el terreno terminado", m(-v)),
        Falta::PocaTapada(v) => format!("poca tapada, {} m", m(*v)),
        Falta::MuchaTapada(v) => format!("mucha tapada, {} m", m(*v)),
        Falta::MuyLargo(v) => format!("cámaras muy separadas, {} m", m(*v)),
        Falta::Caida(v) => format!("cae {} m en la cámara", m(*v)),
        Falta::LlegaBajo(v) => format!("llega {} m más abajo que el que sale", m(*v)),
        Falta::MasChico(v) => format!("es {} mm más chico que uno que llega", num(v * 1000.0, 0)),
        Falta::MuyLleno(v) if *v >= 1.0 => "no lleva el caudal".to_owned(),
        Falta::MuyLleno(v) => format!("muy lleno, {} % del diámetro", num(v * 100.0, 0)),
        Falta::MuyLento(v) => format!("agua lenta, {} m/s", m(*v)),
        Falta::MuyRapido(v) => format!("agua rápida, {} m/s", m(*v)),
        Falta::SinCodo(v) => format!("no hay codo para un giro de {}°", num(*v, 1)),
        Falta::SinTe => "la unión no es una te ni una cruz a 90°".to_owned(),
        Falta::MuchosTubos(n) => format!("se juntan {n} tubos en un nudo"),
        Falta::NoCoincide(v) => format!("su eje llega al nudo a {} m del de los otros", num(*v, 3)),
        Falta::SinTerreno => "no hay terreno encima de todo el tubo".to_owned(),
    }
}

pub(crate) fn de_archivo(d: slm::Redes, origen: [f64; 2]) -> Result<Vec<Red>, String> {
    let mut v = d.redes;
    for c in v.iter_mut().flat_map(|r| &mut r.camaras) {
        let [n, e] = c.lugar;
        c.lugar = [e - origen[0], n - origen[1]];
    }
    revisar(&v).map_err(|m| format!("Las redes del proyecto están dañadas. {m}"))?;
    Ok(v)
}

pub(crate) fn a_archivo(v: &[Red], origen: [f64; 2]) -> slm::Redes {
    let mut redes = v.to_vec();
    for c in redes.iter_mut().flat_map(|r| &mut r.camaras) {
        let [x, y] = c.lugar;
        c.lugar = [origen[1] + y, origen[0] + x];
    }
    slm::Redes { redes }
}

pub(crate) fn revisar(v: &[Red]) -> Result<(), String> {
    if v.iter().map(|r| r.tubos.len()).sum::<usize>() > TOPE {
        return Err(format!("Son demasiados tubos: hasta {}.", num(TOPE as f64, 0)));
    }
    if v.iter()
        .flat_map(|r| &r.camaras)
        .any(|c| c.lugar.iter().any(|v| v.abs() > 1.0e6))
    {
        return Err("Hay una cámara muy lejos del terreno.".to_owned());
    }
    v.iter().try_for_each(Red::sana)
}

/// Qué cambió, en una línea.
pub(crate) fn describir(a: &[Red], b: &[Red]) -> String {
    if a.len() < b.len() {
        return format!("Agregar {}", b.last().map_or("una red", |r| &r.nombre));
    }
    if a.len() > b.len() {
        let falta = a.iter().find(|r| !b.iter().any(|o| o.nombre == r.nombre));
        return format!("Borrar {}", falta.map_or("una red", |r| &r.nombre));
    }
    let Some((a, b)) = a.iter().zip(b).find(|(a, b)| a != b) else {
        return "Cambiar las redes".to_owned();
    };
    let n = &b.nombre;
    if a.nombre != b.nombre {
        format!("Llamar {n} a {}", a.nombre)
    } else if a.tubos.len() != b.tubos.len() {
        let que = if b.tubos.len() > a.tubos.len() {
            "Agregar"
        } else {
            "Sacar"
        };
        format!("{que} tubos de {n}")
    } else if a.criterios != b.criterios {
        format!("Cambiar los límites de {n}")
    } else if a.camaras != b.camaras {
        let c = a.camaras.iter().zip(&b.camaras).find(|(a, b)| a != b);
        let que = if b.clase.a_presion() { "el nudo" } else { "la cámara" };
        format!("Cambiar {que} {} de {n}", c.map_or("", |(_, c)| &c.nombre))
    } else {
        format!("Cambiar tubos de {n}")
    }
}

/// Las caras de los caminos, para saber la cota terminada de un lugar.
struct Caminos<'a> {
    caras: &'a [CaraVisible],
    celdas: HashMap<[i64; 2], Vec<usize>>,
}

#[allow(clippy::cast_possible_truncation)] // coordenadas locales
fn celda(v: f64) -> i64 {
    (v / CELDA).floor() as i64
}

impl<'a> Caminos<'a> {
    fn nuevos(caras: &'a [CaraVisible]) -> Self {
        let mut celdas: HashMap<[i64; 2], Vec<usize>> = HashMap::new();
        for (i, c) in caras.iter().enumerate() {
            let rango = |k: usize| {
                let v = || c.vertices.iter().map(|q| q[k]);
                celda(v().fold(f64::MAX, f64::min))..=celda(v().fold(f64::MIN, f64::max))
            };
            for x in rango(0) {
                for y in rango(1) {
                    celdas.entry([x, y]).or_default().push(i);
                }
            }
        }
        Self { caras, celdas }
    }

    fn cota(&self, [x, y]: Lugar) -> Option<f64> {
        let v = self.celdas.get(&[celda(x), celda(y)])?;
        v.iter().find_map(|i| {
            let v = &self.caras[*i].vertices;
            // En abanico desde el primero: las piezas son convexas.
            (2..v.len()).find_map(|k| {
                let (a, b, c) = (v[0], v[k - 1], v[k]);
                let det = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
                let u = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / det;
                let w = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / det;
                (u > -1e-9 && w > -1e-9 && u + w < 1.0 + 1e-9).then(|| u * a[2] + w * b[2] + (1.0 - u - w) * c[2])
            })
        })
    }
}

/// Los tubos de todas las redes, con lo que ocupan.
fn conductos(v: &[Red]) -> Vec<Conducto> {
    (v.iter().enumerate())
        .flat_map(|(k, r)| {
            r.tubos.iter().enumerate().map(move |(i, t)| {
                let medio = t.medida.interior / 2.0;
                Conducto {
                    de: [k, i],
                    puntas: [r.camaras[t.desde].lugar, r.camaras[t.hasta].lugar],
                    cotas: t.cotas.map(|z| z + medio),
                    radio: t.medida.exterior() / 2.0,
                    separacion: r.criterios.separacion,
                    camaras: [t.desde, t.hasta],
                }
            })
        })
        .collect()
}

impl Proyecto {
    /// Hace algo con la cota del terreno terminado: el camino, si pasa uno, y si no la explanación.
    pub fn con_terminado<T>(&self, f: impl FnOnce(anahi_redes::Terreno) -> T) -> T {
        let caminos = Caminos::nuevos(self.conjunto.as_ref().map_or(&[], |c| &c.caras));
        f(&|p| caminos.cota(p).or_else(|| self.cotas(p[0], p[1]).map(|c| c.1)))
    }

    pub(crate) fn controlar_redes(&mut self) {
        if self.redes.is_empty() {
            self.control_de_redes = Control::default();
            return;
        }
        self.control_de_redes = Control {
            revisiones: self.con_terminado(|z| self.redes.iter().map(|r| r.revisar(z)).collect()),
            choques: choques(&conductos(&self.redes)),
        };
    }

    /// Cambia las redes sin tocar lo demás.
    pub fn poner_redes(&mut self, v: Vec<Red>) -> Result<(), String> {
        revisar(&v)?;
        self.redes = Arc::new(v);
        self.controlar_redes();
        Ok(())
    }

    /// Red nueva, sin tubos. No entra en el proyecto hasta que se la traza.
    pub fn red_nueva(&self, clase: Clase) -> Red {
        let de = if clase.a_presion() { "de " } else { "" };
        let base = format!("Red {de}{}", nombre_de_clase(clase).to_lowercase());
        let libre = |n: &String| self.redes.iter().all(|r| r.nombre != *n);
        let nombre = std::iter::once(base.clone())
            .chain((2..).map(|k| format!("{base} {k}")))
            .find(libre);
        Red::nueva(nombre.unwrap_or(base), clase)
    }

    /// Traza tubos en una red del proyecto, o en una nueva, con cotas que cumplen sus límites.
    pub fn trazar_red(&self, red: &mut Red, v: &[Lugar], medida: Medida) -> Result<Vec<usize>, String> {
        self.con_terminado(|z| red.trazar(v, medida, CERCA, z))
    }

    /// Todas las cotas de nuevo, según los límites de la red.
    pub fn proponer_cotas(&self, red: &mut Red) -> Result<(), String> {
        let todos: Vec<usize> = (0..red.tubos.len()).collect();
        self.con_terminado(|z| red.proponer(&todos, z))
    }

    /// Las redes de un LandXML, a continuación de las que hay.
    pub fn traer_redes(&self, texto: &str) -> Result<(Vec<Red>, Vec<String>), String> {
        let (leidas, mut avisos) = landxml_redes::leer(texto)?;
        if leidas.is_empty() {
            avisos.push("El archivo no trae redes de tuberías.".to_owned());
            return Err(avisos.join("\n"));
        }
        let mut redes = Vec::clone(&self.redes);
        for mut r in de_archivo(slm::Redes { redes: leidas }, self.origen)? {
            let base = match r.nombre.trim() {
                "" => "Red".to_owned(),
                n => n.to_owned(),
            };
            r.nombre.clone_from(&base);
            let mut k = 2;
            while redes.iter().any(|o| o.nombre == r.nombre) {
                r.nombre = format!("{base} ({k})");
                k += 1;
            }
            redes.push(r);
        }
        revisar(&redes)?;
        Ok((redes, avisos))
    }

    pub fn resumen_de_red(&self, k: usize) -> Resumen {
        let (r, v) = (&self.redes[k], &self.control_de_redes.revisiones[k]);
        let mut materiales: Vec<(Medida, f64)> = Vec::new();
        for (i, t) in r.tubos.iter().enumerate() {
            match materiales.iter_mut().find(|(m, _)| *m == t.medida) {
                Some((_, l)) => *l += r.largo(i),
                None => materiales.push((t.medida, r.largo(i))),
            }
        }
        let mut accesorios: Vec<(String, usize)> = Vec::new();
        for a in v.piezas.iter().flatten() {
            match accesorios.iter_mut().find(|(n, _)| n == a) {
                Some((_, k)) => *k += 1,
                None => accesorios.push((a.clone(), 1)),
            }
        }
        accesorios.sort();
        materiales.sort_by(|a, b| a.0.interior.total_cmp(&b.0.interior));
        Resumen {
            nombre: r.nombre.clone(),
            clase: r.clase,
            largo: v.tramos.iter().map(|t| t.largo).sum(),
            zanja: v.tramos.iter().map(|t| t.zanja).sum(),
            camaras: (r.camaras.iter().enumerate())
                .map(|(i, c)| {
                    let (fondo, profundidad) = (r.fondo(i), v.profundidades[i]);
                    Camara {
                        nombre: c.nombre.clone(),
                        norte: self.origen[1] + c.lugar[1],
                        este: self.origen[0] + c.lugar[0],
                        tapa: fondo.zip(profundidad).map(|(a, b)| a + b),
                        fondo,
                        profundidad,
                        caudal: c.caudal,
                        piezas: v.piezas[i].clone(),
                    }
                })
                .collect(),
            tubos: (r.tubos.iter().zip(&v.tramos).enumerate())
                .map(|(i, (t, q))| {
                    let mut faltas: Vec<String> = q.faltas.iter().map(escribir).collect();
                    faltas.extend(self.choques_de(k, i));
                    Tubo {
                        desde: r.camaras[t.desde].nombre.clone(),
                        hasta: r.camaras[t.hasta].nombre.clone(),
                        medida: t.medida.nombre(),
                        diametro_interior: t.medida.interior,
                        largo: q.largo,
                        pendiente: q.pendiente,
                        cotas: t.cotas,
                        tapadas: q.tapadas,
                        zanja: q.zanja,
                        caudal: q.caudal,
                        llenado: q.flujo.map(|f| f.llenado),
                        velocidad: q.flujo.map(|f| f.velocidad),
                        faltas,
                    }
                })
                .collect(),
            materiales: materiales.into_iter().map(|(m, l)| (m.nombre(), l)).collect(),
            accesorios,
        }
    }

    /// Los tubos de todas las redes que cruza una sección recta.
    pub fn tubos_cortados(&self, seccion: [Lugar; 2]) -> Vec<Cruce> {
        let largo = (seccion[1][0] - seccion[0][0]).hypot(seccion[1][1] - seccion[0][1]);
        (conductos(&self.redes).iter())
            .filter_map(|c| {
                let (s, t) = corte(seccion, c.puntas)?;
                Some(Cruce {
                    distancia: s * largo,
                    cota: c.cotas[0] + (c.cotas[1] - c.cotas[0]) * t,
                    radio: c.radio,
                    tubo: c.de,
                })
            })
            .collect()
    }

    /// El terreno y los cruces a lo largo del recorrido del agua que pasa por un tubo.
    pub fn perfil_de_red(&self, red: usize, tubo: usize) -> Perfil {
        let r = &self.redes[red];
        let mut p = Perfil {
            tubos: r.recorrido(tubo),
            camaras: vec![0.0],
            ..Perfil::default()
        };
        self.con_terminado(|terminado| {
            let (mut antes, mut tramo) = (0.0, Vec::new());
            for i in &p.tubos {
                let (t, largo) = (&r.tubos[*i], r.largo(*i));
                let puntas = [r.camaras[t.desde].lugar, r.camaras[t.hasta].lugar];
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // acotado
                let n = largo.ceil().clamp(1.0, 2000.0) as usize;
                for j in 0..=n {
                    let k = j as f64 / n as f64;
                    let q = [0, 1].map(|c| puntas[0][c] + (puntas[1][c] - puntas[0][c]) * k);
                    match self.cotas(q[0], q[1]).map(|c| c.0).zip(terminado(q)) {
                        Some((a, b)) => tramo.push([antes + k * largo, a, b]),
                        None if tramo.is_empty() => {}
                        None => p.terreno.push(std::mem::take(&mut tramo)),
                    }
                }
                // Un tubo del recorrido o que sale de sus cámaras no es un cruce.
                let ajeno = |c: &Cruce| {
                    let [k, o] = c.tubo;
                    let o = &self.redes[k].tubos[o];
                    k != red || ![o.desde, o.hasta].iter().any(|c| [t.desde, t.hasta].contains(c))
                };
                for mut c in self.tubos_cortados(puntas).into_iter().filter(ajeno) {
                    c.distancia += antes;
                    p.cruces.push(c);
                }
                antes += largo;
                p.camaras.push(antes);
            }
            if !tramo.is_empty() {
                p.terreno.push(tramo);
            }
        });
        p
    }

    /// Los otros tubos que se tocan con ese, o pasan demasiado cerca.
    pub fn choques_de(&self, red: usize, tubo: usize) -> Vec<String> {
        (self.control_de_redes.choques.iter())
            .filter_map(|c| {
                let yo = c.tubos.iter().position(|t| *t == [red, tubo])?;
                let [k, i] = c.tubos[1 - yo];
                let (r, t) = (&self.redes[k], &self.redes[k].tubos[i]);
                let [a, b] = [t.desde, t.hasta].map(|c| &r.camaras[c].nombre);
                let otro = if k == red {
                    format!("{a} a {b}")
                } else {
                    format!("{a} a {b} de {}", r.nombre)
                };
                Some(if c.luz < 0.0 {
                    format!("choca con {otro}")
                } else {
                    format!("pasa a {} m de {otro}", num(c.luz, 2))
                })
            })
            .collect()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use anahi_redes::Material;

    use super::*;

    /// Un colector que cruza la plataforma del ejemplo y un ramal, y un pluvial que lo cruza.
    fn obra() -> Proyecto {
        let mut p = Proyecto::ejemplo().unwrap();
        let mut a = p.red_nueva(Clase::Cloacal);
        let tubo = Material::Pvc.medidas()[1];
        p.trazar_red(&mut a, &[[240.0, 150.0], [180.0, 155.0], [120.0, 150.0]], tubo)
            .unwrap();
        p.trazar_red(&mut a, &[[180.0, 185.0], [180.1, 155.1]], tubo).unwrap();
        a.camaras[0].caudal = 2.0;
        let mut b = p.red_nueva(Clase::Pluvial);
        p.trazar_red(
            &mut b,
            &[[150.0, 185.0], [150.0, 118.0]],
            Material::Hormigon.medidas()[1],
        )
        .unwrap();
        p.poner_redes(vec![a, b]).unwrap();
        p
    }

    #[test]
    fn controla_contra_el_terreno_terminado() {
        let mut p = obra();
        let faltas = |p: &Proyecto, k: usize| -> Vec<String> {
            p.resumen_de_red(k).tubos.into_iter().flat_map(|t| t.faltas).collect()
        };
        // Las cotas salieron del terreno con la plataforma.
        let antes: Vec<String> = faltas(&p, 0);
        assert!(
            antes.iter().all(|f| !f.contains("tapada") || f.contains("mucha")),
            "{antes:?}"
        );
        // Al bajar la plataforma, el tubo se queda sin tapada y Solum lo dice solo.
        let mut v = p.plataformas.clone();
        v[0].forma.cota -= 3.0;
        p.poner_plataformas(v).unwrap();
        assert!(
            faltas(&p, 0)
                .iter()
                .any(|f| f.contains("poca tapada") || f.contains("asoma"))
        );
        // Un camino por encima cambia la cota terminada.
        let antes = p.con_terminado(|z| z([130.0, 150.0])).unwrap();
        let k = p.agregar_eje(&[[130.0, 115.0], [130.0, 190.0]]).unwrap();
        let mut e = p.ejes.clone();
        e[k].rasante = [0.0, 75.0]
            .map(|distancia| slm::VerticeDeRasante {
                distancia,
                cota: antes + 1.5,
                largo: 0.0,
            })
            .to_vec();
        let calzada = vec![slm::Parte {
            nombre: "Calzada".to_owned(),
            ancho: 3.0,
            pendiente: -0.02,
            paquete: false,
            solo_corte: false,
            gira: true,
        }];
        e[k].tipo = Some(slm::SeccionTipo {
            izquierda: calzada.clone(),
            derecha: calzada,
            talud_corte: 1.0,
            talud_relleno: 1.5,
            ..slm::SeccionTipo::default()
        });
        p.poner_ejes(e).unwrap();
        let ahora = p.con_terminado(|z| z([130.0, 150.0])).unwrap();
        assert!((ahora - antes - 1.5).abs() < 0.2, "{antes} {ahora}");
    }

    #[test]
    fn se_guarda_y_sale_en_todo() {
        let mut p = obra();
        let q = Proyecto::desde(slm::leer(&slm::escribir(&p.documento()).unwrap()).unwrap(), "x").unwrap();
        assert_eq!(q.redes, p.redes);
        assert_eq!(q.control_de_redes, p.control_de_redes);
        // Por LandXML vuelve lo mismo, menos los caudales, que el formato no lleva así.
        let xml = p.landxml(["2026-12-24", "10:00:00"]);
        let (redes, avisos) = Proyecto::ejemplo().unwrap().traer_redes(&xml).unwrap();
        assert!(avisos.is_empty() && redes.len() == 2, "{avisos:?}");
        for (a, b) in redes.iter().zip(p.redes.iter()) {
            assert_eq!((&a.nombre, a.clase, &a.tubos), (&b.nombre, b.clase, &b.tubos));
            for (a, b) in a.camaras.iter().zip(&b.camaras) {
                assert!(a.nombre == b.nombre && (0..2).all(|k| (a.lugar[k] - b.lugar[k]).abs() < 1e-6));
            }
        }
        assert_eq!(p.csv_redes().lines().count(), 5);
        let dxf = String::from_utf8_lossy(&p.dxf().unwrap()).into_owned();
        assert!(dxf.contains("SOLUM-CLOACAL-CAMARAS") && dxf.contains("PVC 160"));
        let capas: Vec<String> = p.capas_gis().into_iter().map(|c| c.nombre).collect();
        assert!(capas.contains(&"Tubos".to_owned()) && capas.contains(&"Cámaras".to_owned()));
        let m = p.memoria(crate::fecha::local());
        assert!(m.capitulos.iter().any(|c| c.titulo == "Redes" && c.bloques.len() == 6));
    }

    /// Una de agua junto a la cloaca: con sus piezas, y por todos los formatos.
    #[test]
    fn una_red_a_presion() {
        let mut p = obra();
        let mut a = p.red_nueva(Clase::Agua);
        assert_eq!(a.nombre, "Red de agua potable");
        let medidas = Material::Pead.medidas();
        p.trazar_red(&mut a, &[[230.0, 175.0], [130.0, 175.0], [130.0, 130.0]], medidas[3])
            .unwrap();
        p.trazar_red(&mut a, &[[180.0, 175.0], [180.0, 160.0]], medidas[0])
            .unwrap();
        a.camaras[0].accesorio = Some(anahi_redes::Accesorio::Valvula);
        let mut v = Vec::clone(&p.redes);
        v.push(a);
        p.poner_redes(v).unwrap();
        let r = p.resumen_de_red(2);
        let cuenta: Vec<String> = r.accesorios.iter().map(|(n, k)| format!("{k} {n}")).collect();
        assert_eq!(
            cuenta,
            [
                "1 Codo 90° PEAD PN 10 110",
                "1 Tapón PEAD PN 10 110",
                "1 Tapón PEAD PN 10 63",
                "1 Te PEAD PN 10 110 × 63",
                "1 Válvula PEAD PN 10 110"
            ]
        );
        let q = Proyecto::desde(slm::leer(&slm::escribir(&p.documento()).unwrap()).unwrap(), "x").unwrap();
        assert_eq!((&q.redes, &q.control_de_redes), (&p.redes, &p.control_de_redes));
        let (redes, avisos) = Proyecto::ejemplo()
            .unwrap()
            .traer_redes(&p.landxml(["2026-12-24", "10:00:00"]))
            .unwrap();
        assert!(avisos.is_empty(), "{avisos:?}");
        assert_eq!((redes[2].clase, &redes[2].tubos), (Clase::Agua, &p.redes[2].tubos));
        let m = p.memoria(crate::fecha::local());
        let c = m.capitulos.iter().find(|c| c.titulo == "Redes").unwrap();
        assert_eq!(c.bloques.len(), 9);
    }

    #[test]
    fn dos_redes_que_se_chocan() {
        let mut p = obra();
        let mut v = Vec::clone(&p.redes);
        // El pluvial, a la altura del colector donde se cruzan.
        let z = v[0].tubos[1].cotas;
        v[1].tubos[0].cotas = [f64::midpoint(z[0], z[1]) + 0.3, f64::midpoint(z[0], z[1]) - 0.3];
        p.poner_redes(v).unwrap();
        assert_eq!(p.control_de_redes.choques.len(), 1);
        assert_eq!(p.choques_de(1, 0), ["choca con C2 a C3 de Red cloacal"]);
        assert!(p.choques_de(0, 0).is_empty());
        // En el perfil del colector, el pluvial aparece donde lo cruza y a su altura.
        let q = p.perfil_de_red(0, 0);
        assert_eq!((q.tubos.len(), q.camaras.len(), q.terreno.len()), (2, 3, 1));
        let [c] = q.cruces[..] else { panic!("{:?}", q.cruces) };
        let choque = p.control_de_redes.choques[0];
        assert_eq!(c.tubo, [1, 0]);
        assert!(
            (c.distancia - (q.camaras[1] + 30.0)).abs() < 0.2 && (c.cota - choque.cota).abs() < 0.3,
            "{c:?}"
        );
        // Y en una sección cualquiera se ven los dos.
        assert_eq!(p.tubos_cortados([[140.0, 130.0], [160.0, 175.0]]).len(), 2);
    }
}
