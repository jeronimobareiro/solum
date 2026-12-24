// SPDX-License-Identifier: GPL-3.0-or-later
//! Lectura de las parcelas (`Parcel`) de un LandXML 1.2.

use std::collections::HashMap;
use std::f64::consts::TAU;

use quick_xml::Reader;
use quick_xml::events::Event;

use crate::landxml::{Forma, atributo, unidad};
use crate::landxml_ejes::{Lugar, Pieza, par};

/// Cuánto se aparta de una curva la poligonal que la reemplaza.
const FLECHA: f64 = 0.005;
/// Dos lados que se siguen se tocan a menos que esto.
const JUNTO: f64 = 0.01;

#[derive(Clone, Debug, PartialEq)]
pub struct ParcelaLeida {
    pub nombre: String,
    /// Norte y este, sin repetir el primero.
    pub borde: Vec<[f64; 2]>,
    pub con_curvas: bool,
}

enum Lado {
    Pieza(Pieza),
    /// Una poligonal con sus puntos escritos.
    Suelta(Vec<[f64; 2]>),
}

/// Los puntos de un arco, sin el primero.
fn arco(desde: [f64; 2], hasta: [f64; 2], centro: [f64; 2], derecha: bool) -> Vec<[f64; 2]> {
    let v = |p: [f64; 2]| [p[0] - centro[0], p[1] - centro[1]];
    let (a, b) = (v(desde), v(hasta));
    let r = a[0].hypot(a[1]);
    // En norte y este el ángulo crece hacia la derecha.
    let (a, b) = (a[1].atan2(a[0]), b[1].atan2(b[0]));
    let giro = if derecha {
        (b - a).rem_euclid(TAU)
    } else {
        -(a - b).rem_euclid(TAU)
    };
    let paso = 2.0 * (1.0 - FLECHA / r.max(2.0 * FLECHA)).acos();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // acotado
    let n = (giro.abs() / paso).ceil().clamp(1.0, 1000.0) as usize;
    (1..n)
        .map(|i| {
            let t = a + giro * i as f64 / n as f64;
            [centro[0] + r * t.cos(), centro[1] + r * t.sin()]
        })
        .chain([hasta])
        .collect()
}

fn armar(nombre: &str, lados: &[Lado], puntos: &HashMap<String, [f64; 2]>) -> Result<ParcelaLeida, String> {
    let mut borde: Vec<[f64; 2]> = Vec::new();
    let mut con_curvas = false;
    for l in lados {
        let v = match l {
            Lado::Suelta(v) => v.clone(),
            Lado::Pieza(p) => {
                let t = p.tramo(puntos)?;
                let mut v = vec![t.desde];
                match t.forma {
                    Forma::Recta => v.push(t.hasta),
                    Forma::Arco { centro, derecha, .. } => {
                        con_curvas = true;
                        v.extend(arco(t.desde, t.hasta, centro, derecha));
                    }
                    Forma::Clotoide { .. } => return Err("tiene una clotoide".to_owned()),
                }
                v
            }
        };
        let Some(primero) = v.first() else { continue };
        let sigue = (borde.last()).is_none_or(|u| (u[0] - primero[0]).hypot(u[1] - primero[1]) < JUNTO);
        if !sigue {
            return Err("tiene lados que no se siguen".to_owned());
        }
        borde.extend(&v[usize::from(!borde.is_empty())..]);
    }
    let vuelve = match borde[..] {
        [a, .., b] => (a[0] - b[0]).hypot(a[1] - b[1]) < JUNTO,
        _ => false,
    };
    if vuelve {
        borde.pop();
    }
    if borde.len() < 3 {
        return Err("no tiene tres lados".to_owned());
    }
    Ok(ParcelaLeida {
        nombre: nombre.to_owned(),
        borde,
        con_curvas,
    })
}

/// Las parcelas en metros, y qué pasó con las que no se pudieron armar.
pub fn leer(texto: &str) -> Result<(Vec<ParcelaLeida>, Vec<String>), String> {
    let mut xml = Reader::from_str(texto);
    let mut puntos: HashMap<String, [f64; 2]> = HashMap::new();
    let mut crudas: Vec<(String, Vec<Lado>)> = Vec::new();
    let mut k = 1.0;
    let mut pila: Vec<String> = Vec::new();
    let mut escrito = String::new();
    let mut punto = String::new();
    // Una parcela puede tener otras adentro: el nombre es de la última que se abrió.
    let mut nombres: Vec<String> = Vec::new();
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
                let en_parcela = pila.iter().any(|p| p == "Parcel");
                let ultimo = crudas.last_mut().filter(|_| en_parcela).and_then(|c| c.1.last_mut());
                match (que.as_str(), ultimo) {
                    ("Parcel", _) => {
                        nombres.pop();
                    }
                    ("CgPoint", _) => {
                        if let Some(p) = par(&escrito) {
                            puntos.insert(punto.clone(), p);
                        }
                    }
                    ("Start" | "End" | "Center", Some(Lado::Pieza(p))) => {
                        if let Some(v) = par(&escrito) {
                            p.lugares.insert(que, Lugar::Numeros(v));
                        }
                    }
                    ("PntList2D" | "PntList3D", Some(Lado::Suelta(v))) => {
                        let n: Vec<f64> = escrito.split_whitespace().filter_map(|n| n.parse().ok()).collect();
                        let de_a = if que == "PntList2D" { 2 } else { 3 };
                        v.extend(n.chunks_exact(de_a).map(|c| [c[0], c[1]]));
                    }
                    _ => {}
                }
                escrito.clear();
                continue;
            }
            Event::Eof => break,
            _ => continue,
        };
        escrito.clear();
        let que = e.local_name().as_ref().to_owned();
        let padre = pila.last().map_or("", String::as_str);
        let abuelo = pila.iter().rev().nth(1).map_or("", String::as_str);
        match (que.as_str(), padre) {
            ("Imperial", _) => k = unidad(&e)?.metros(),
            ("CgPoint", _) => punto = atributo(&e, "name").unwrap_or_default(),
            ("Parcel", _) if !vacio => nombres.push(atributo(&e, "name").unwrap_or_default()),
            ("CoordGeom", "Parcel") => crudas.push((nombres.last().cloned().unwrap_or_default(), Vec::new())),
            (_, "CoordGeom") if abuelo == "Parcel" => {
                if let Some(c) = crudas.last_mut() {
                    match que.as_str() {
                        "Line" | "Curve" | "Spiral" => c.1.push(Lado::Pieza(Pieza::nueva(&e, &que))),
                        "IrregularLine" => c.1.push(Lado::Suelta(Vec::new())),
                        _ => {}
                    }
                }
            }
            ("Start" | "End" | "Center", "Line" | "Curve") => {
                if let (Some(r), Some((_, l))) = (atributo(&e, "pntRef"), crudas.last_mut())
                    && let Some(Lado::Pieza(p)) = l.last_mut()
                {
                    p.lugares.insert(que.clone(), Lugar::Punto(r));
                }
            }
            _ => {}
        }
        if !vacio {
            pila.push(que);
        }
    }
    let (mut v, mut avisos) = (Vec::new(), Vec::new());
    for (nombre, lados) in &crudas {
        match armar(nombre, lados, &puntos) {
            Ok(mut p) => {
                p.borde.iter_mut().flatten().for_each(|c| *c *= k);
                v.push(p);
            }
            Err(e) => avisos.push(format!("La parcela «{nombre}» quedó afuera: {e}.")),
        }
    }
    Ok((v, avisos))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use super::*;

    #[test]
    fn lados_curvas_y_puntos_con_nombre() {
        let xml = r#"<LandXML><CgPoints><CgPoint name="A">100 0</CgPoint></CgPoints><Parcels>
          <Parcel name="Rincón"><Center>50 50</Center><CoordGeom>
            <Line><Start>0 0</Start><End pntRef="A"/></Line>
            <Curve rot="cw"><Start pntRef="A"/><Center>0 0</Center><End>0 100</End></Curve>
            <IrregularLine><Start>0 100</Start><End>0 0</End><PntList2D>0 100 0 50 0 0</PntList2D></IrregularLine>
          </CoordGeom></Parcel>
          <Parcel name="Rota"><CoordGeom><Line><Start>0 0</Start><End>1 1</End></Line>
            <Line><Start>5 5</Start><End>0 0</End></Line></CoordGeom></Parcel>
        </Parcels></LandXML>"#;
        let (v, avisos) = leer(xml).unwrap();
        assert_eq!((v.len(), avisos.len()), (1, 1));
        assert!(avisos[0].contains("Rota") && v[0].con_curvas && v[0].nombre == "Rincón");
        let b = &v[0].borde;
        let area: f64 = (0..b.len())
            .map(|i| (b[i], b[(i + 1) % b.len()]))
            .map(|(a, c)| a[0] * c[1] - c[0] * a[1])
            .sum::<f64>()
            / 2.0;
        // Un cuarto de círculo de 100 m de radio.
        assert!((area.abs() - 7853.98).abs() < 0.6, "{area}");
    }
}
