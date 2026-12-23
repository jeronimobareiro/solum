// SPDX-License-Identifier: GPL-3.0-or-later
//! De un DXF o una nube a los puntos y líneas de un proyecto.

use std::collections::HashMap;

use anahi_dxf::Coordenada;
use anahi_dxf::leer::{Lectura as Dibujo, Resumen};
use anahi_dxf::terreno::{Uso, proponer, reunir};
use anahi_formato::slm::{Clase, Linea, Vertice};
use anahi_formato::{Lectura, PuntoLeido, Triangulos};
use anahi_nube::{Aligerado, nombre_clase};

/// Lo que se trajo de un archivo, en metros y con las coordenadas del archivo.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Traido {
    pub lectura: Lectura,
    pub lineas: Vec<Linea>,
    /// Línea del archivo, si se conoce, y qué conviene revisar.
    pub avisos: Vec<(usize, String)>,
}

/// Para qué usar cada capa, por su nombre y lo que tiene.
pub fn proponer_usos(capas: &[Resumen]) -> Vec<Uso> {
    let en_planta = |c: &Resumen| c.cotas.is_none_or(|[a, b]| a == 0.0 && b == 0.0);
    let mut usos: Vec<Uso> = capas
        .iter()
        .map(|c| match proponer(&c.capa) {
            _ if c.caras > 0 && c.lineas == 0 && !en_planta(c) => Uso::Triangulos,
            // Los nombres no alcanzan: hace falta que haya algo que usar, y con cota.
            Uso::Triangulos => Uso::Ignorar,
            u @ (Uso::Contorno | Uso::Hueco) if c.lineas > 0 => u,
            _ if en_planta(c) => Uso::Ignorar,
            u => u,
        })
        .collect();
    if usos.contains(&Uso::Triangulos) {
        // La superficie hecha ya tiene adentro todo lo demás.
        for u in usos.iter_mut().filter(|u| **u != Uso::Triangulos) {
            *u = Uso::Ignorar;
        }
    } else if usos.iter().all(|u| *u == Uso::Ignorar) {
        for (u, _) in (usos.iter_mut().zip(capas)).filter(|(_, c)| c.puntos > 0 && !en_planta(c)) {
            *u = Uso::Puntos;
        }
    }
    usos
}

/// Arma los puntos y las líneas con las capas elegidas. `metros` es cuánto mide la unidad del dibujo.
pub fn de_dxf(dibujo: &Dibujo, uso: impl Fn(&str) -> Uso, metros: f64) -> Traido {
    let t = reunir(dibujo, uso);
    let mut avisos = t.avisos;
    let mut puntos: Vec<PuntoLeido> = Vec::new();
    let mut lugares: HashMap<[i64; 3], usize> = HashMap::new();
    // Las líneas que comparten un vértice comparten el punto: si se corrige o se excluye, es uno solo.
    let mut punto = |c: &Coordenada, codigo: &str| {
        let [norte, este, cota] = [c.norte, c.este, c.cota].map(|v| v * metros);
        #[allow(clippy::cast_possible_truncation)] // a la centésima de milímetro
        let clave = [norte, este, cota].map(|v| (v * 1e5).round() as i64);
        *lugares.entry(clave).or_insert_with(|| {
            let n = puntos.len() + 1;
            puntos.push(PuntoLeido {
                linea: n,
                nombre: n.to_string(),
                norte,
                este,
                cota,
                codigo: codigo.to_owned(),
            });
            n - 1
        })
    };
    let caras: Vec<[usize; 3]> = t
        .caras
        .iter()
        .map(|c| c.each_ref().map(|v| punto(v, "")))
        .filter(|[a, b, c]| a != b && b != c && a != c)
        .collect();
    let mut lineas = Vec::new();
    if caras.is_empty() {
        for p in &t.puntos {
            punto(p, "");
        }
        for l in &t.breaklines {
            let vertices = l
                .iter()
                .map(|c| Vertice {
                    norte: c.norte * metros,
                    este: c.este * metros,
                    cota: c.cota * metros,
                    punto: Some(punto(c, "")),
                })
                .collect();
            lineas.push(Linea {
                clase: Clase::Breakline,
                vertices,
            });
        }
    } else if !t.puntos.is_empty() || !t.breaklines.is_empty() {
        let texto =
            "El dibujo trae una superficie hecha: se usan sus triángulos y no las curvas, breaklines ni puntos.";
        avisos.push((0, texto.to_owned()));
    }
    for (clase, poligonos) in [(Clase::Contorno, &t.contornos), (Clase::Hueco, &t.huecos)] {
        for l in poligonos {
            lineas.push(Linea {
                clase,
                vertices: (l.iter())
                    .map(|c| Vertice {
                        norte: c.norte * metros,
                        este: c.este * metros,
                        cota: 0.0,
                        punto: None,
                    })
                    .collect(),
            });
        }
    }
    Traido {
        lectura: Lectura {
            puntos,
            errores: Vec::new(),
            superficie: (!caras.is_empty()).then(|| Triangulos {
                nombre: "Caras del dibujo".to_owned(),
                caras,
                otras: 0,
            }),
        },
        lineas,
        avisos,
    }
}

/// Puntos de una nube aligerada. `planta` y `cota` dicen cuántos metros miden las unidades del archivo.
pub fn de_nube(a: &Aligerado, planta: f64, cota: f64) -> Vec<PuntoLeido> {
    (a.puntos.iter().zip(1..))
        .map(|(p, n)| PuntoLeido {
            linea: n,
            nombre: n.to_string(),
            norte: p.norte * planta,
            este: p.este * planta,
            cota: p.cota * cota,
            codigo: if p.clase == 0 {
                String::new()
            } else {
                nombre_clase(p.clase).to_owned()
            },
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use anahi_dxf::leer::leer;
    use anahi_formato::slm::{Fuente, Origen};
    use anahi_geom::Repetidos;

    use super::*;
    use crate::Proyecto;

    fn armar(t: Traido) -> Proyecto {
        let fuente = Fuente {
            archivo: "obra.dxf".to_owned(),
            original: Vec::new(),
            origen: Origen::Dxf,
            sistema_original: None,
            puntos: t.lectura.puntos,
            caras: t.lectura.superficie.map_or_else(Vec::new, |s| s.caras),
        };
        Proyecto::importado(fuente, Vec::new(), t.lineas, Repetidos::Promedio, "").unwrap()
    }

    /// Lo exportado vuelve a entrar y da la misma superficie y los mismos volúmenes.
    #[test]
    fn el_dxf_exportado_trae_la_misma_obra() {
        let p = Proyecto::ejemplo().unwrap();
        let d = leer(&p.dxf().unwrap()).unwrap();
        let capas = d.capas();
        let usos = proponer_usos(&capas);
        let usadas: Vec<_> = (capas.iter().zip(&usos))
            .filter(|(_, u)| **u != Uso::Ignorar)
            .map(|(c, _)| c.capa.as_str())
            .collect();
        assert_eq!(usadas, ["SOLUM-TRIANGULOS"]);
        let uso = |c: &str| usos[capas.iter().position(|r| r.capa == c).unwrap()];
        let mut q = armar(de_dxf(&d, uso, 1.0));
        assert_eq!(q.tin.caras.len(), p.tin.caras.len());
        assert!((q.resumen.area_real - p.resumen.area_real).abs() < 1e-3);
        q.poner_plataformas(p.plataformas.clone()).unwrap();
        assert!((q.volumen().corte - p.volumen().corte).abs() < 0.01);
        // Los puntos con sus breaklines dan otra vez el mismo terreno.
        let uso = |c: &str| match c {
            "SOLUM-PUNTOS" => Uso::Puntos,
            "SOLUM-BREAKLINES" => Uso::Breaklines,
            _ => Uso::Ignorar,
        };
        let q = armar(de_dxf(&d, uso, 1.0));
        assert_eq!((q.lineas.len(), q.en_uso()), (4, p.en_uso() + 4 * 24));
        assert!((q.resumen.area_real - p.resumen.area_real).abs() < 1e-3);
    }

    #[test]
    fn curvas_en_milimetros_con_contorno() {
        let linea = |capa: &str, z: f64, v: &[[f64; 2]], cerrada: u8| {
            let mut s = format!("0\nLWPOLYLINE\n8\n{capa}\n90\n{}\n70\n{cerrada}\n38\n{z}\n", v.len());
            for [x, y] in v {
                s += &format!("10\n{x}\n20\n{y}\n");
            }
            s
        };
        let mut s = "0\nSECTION\n2\nENTITIES\n".to_owned();
        for k in 0..5 {
            let x = f64::from(k) * 1e4;
            s += &linea("CURVAS", 1e5 + f64::from(k) * 500.0, &[[x, 0.0], [x, 2e4], [x, 4e4]], 0);
        }
        s += &linea("LIMITE", 0.0, &[[5e3, 5e3], [35e3, 5e3], [35e3, 35e3], [5e3, 35e3]], 1);
        s += "0\nENDSEC\n0\nEOF\n";
        let d = leer(s.as_bytes()).unwrap();
        assert_eq!(proponer_usos(&d.capas()), [Uso::Curvas, Uso::Contorno]);
        let p = armar(de_dxf(&d, proponer, 0.001));
        assert!((p.resumen.area - 900.0).abs() < 1e-6, "{}", p.resumen.area);
        let [x, y] = [5.0 - p.origen[0] + 10.0, 20.0 - p.origen[1]];
        assert!((p.tin.cota(x, y).unwrap() - 100.75).abs() < 1e-9);
    }
}
