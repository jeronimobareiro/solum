// SPDX-License-Identifier: GPL-3.0-or-later
//! De un DXF, una nube o una grilla a los puntos y líneas de un proyecto.

use std::collections::HashMap;

use anahi_coord::{Datum, Geografica, Hemisferio, Utm};
use anahi_dxf::Coordenada;
use anahi_dxf::leer::{Lectura as Dibujo, Resumen};
use anahi_dxf::terreno::{Uso, proponer, reunir};
use anahi_formato::slm::{Clase, Linea, Tipo, Vertice};
use anahi_formato::{Lectura, PuntoLeido, Triangulos};
use anahi_grilla::{Grilla, Zona, nodos};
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
                tipo: Tipo::Normal,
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
                tipo: Tipo::Normal,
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
            pasado_de: None,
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

/// Sistema de los puntos de una grilla. Una en latitud y longitud se pasa a la zona UTM de su centro.
pub fn sistema_de_grilla(g: &Grilla) -> Result<Option<Utm>, String> {
    if !g.geografica {
        return Ok(g.epsg.and_then(|e| Utm::desde_epsg(e).ok()));
    }
    let datum = match g.epsg {
        None | Some(4326 | 4979) => Datum::Wgs84,
        Some(4674) => Datum::Sirgas2000,
        Some(e) => {
            return Err(format!(
                "La grilla está en latitud y longitud con un datum que Solum no conoce (EPSG {e})."
            ));
        }
    };
    let [latitud, longitud] = g.lugar(g.filas / 2, g.columnas / 2);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // entre 1 y 60
    let zona = (((longitud + 180.0) / 6.0).floor().rem_euclid(60.0) + 1.0) as u8;
    let hemisferio = if latitud < 0.0 {
        Hemisferio::Sur
    } else {
        Hemisferio::Norte
    };
    Utm::nuevo(datum, zona, hemisferio).map(Some)
}

/// Un nodo de cada `salto`, unidos de a dos triángulos por celda: así los huecos de la grilla siguen siendo
/// huecos. `planta` y `cota` dicen cuántos metros miden las unidades del archivo.
pub fn de_grilla(g: &Grilla, zona: Zona, salto: usize, planta: f64, cota: f64) -> Result<Lectura, String> {
    let sistema = if g.geografica { sistema_de_grilla(g)? } else { None };
    let (filas, columnas) = (nodos(zona.filas, salto), nodos(zona.columnas, salto));
    let mut puntos = Vec::with_capacity(filas.len() * columnas.len());
    let mut lugares = vec![None; filas.len() * columnas.len()];
    for (i, f) in filas.iter().enumerate() {
        for (j, c) in columnas.iter().enumerate() {
            let Some(z) = g.cota(*f, *c) else { continue };
            let [a, b] = g.lugar(*f, *c);
            let (norte, este) = match sistema {
                Some(u) => {
                    let p = u.a_plana(Geografica {
                        latitud: a,
                        longitud: b,
                    })?;
                    (p.norte, p.este)
                }
                None => (a * planta, b * planta),
            };
            let n = puntos.len() + 1;
            lugares[i * columnas.len() + j] = Some(n - 1);
            puntos.push(PuntoLeido {
                linea: n,
                nombre: n.to_string(),
                norte,
                este,
                cota: z * cota,
                codigo: String::new(),
            });
        }
    }
    let mut caras = Vec::new();
    for i in 1..filas.len() {
        for j in 1..columnas.len() {
            let k = i * columnas.len() + j;
            // En orden: noroeste, suroeste, sureste, noreste.
            let e = [k - columnas.len() - 1, k - 1, k, k - columnas.len()].map(|k| lugares[k]);
            match e {
                [Some(a), Some(b), Some(c), Some(d)] => {
                    let z = |p: usize| puntos[p].cota;
                    // La diagonal que menos sube sigue mejor los filos y los fondos.
                    if (z(a) - z(c)).abs() <= (z(b) - z(d)).abs() {
                        caras.extend([[a, b, c], [a, c, d]]);
                    } else {
                        caras.extend([[a, b, d], [b, c, d]]);
                    }
                }
                _ => {
                    let v: Vec<usize> = e.into_iter().flatten().collect();
                    if let [a, b, c] = v[..] {
                        caras.push([a, b, c]);
                    }
                }
            }
        }
    }
    if caras.is_empty() {
        return Err("En esa zona la grilla no tiene cotas.".to_owned());
    }
    Ok(Lectura {
        pasado_de: None,
        puntos,
        errores: Vec::new(),
        superficie: Some(Triangulos {
            nombre: "Grilla".to_owned(),
            caras,
            otras: 0,
        }),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use anahi_dxf::leer::leer;
    use anahi_formato::slm::{Fuente, Origen};
    use anahi_geom::Repetidos;

    use super::*;
    use crate::Proyecto;

    /// El plano del plan de funciones: en grilla y en puntos sueltos da el mismo volumen.
    #[test]
    fn una_grilla_da_el_volumen_de_los_triangulos() {
        let cota = |n: f64, e: f64| 100.0 + 0.03 * (n - 7_240_000.0) - 0.05 * (e - 435_000.0);
        let (columnas, filas) = (61, 41);
        let mut g = Grilla {
            columnas,
            filas,
            origen: [7_240_080.0, 435_000.0],
            paso: [2.0, 2.0],
            cotas: Vec::new(),
            geografica: false,
            epsg: Some(32721),
            metros: Some(1.0),
            metros_cota: None,
        };
        #[allow(clippy::cast_possible_truncation)]
        let cotas = (0..filas * columnas).map(|k| {
            let [n, e] = g.lugar(k / columnas, k % columnas);
            cota(n, e) as f32
        });
        g.cotas = cotas.collect();
        let armar = |lectura: Lectura| {
            let sueltos = lectura.superficie.is_none();
            let mut p = armar(Traido {
                lectura,
                ..Traido::default()
            });
            assert_eq!(p.fuente.caras.is_empty(), sueltos);
            let c = p.centro();
            let v = [[-20.0, -15.0], [20.0, -15.0], [20.0, 15.0], [-20.0, 15.0]];
            p.agregar_plataforma(v.map(|q| [c[0] + q[0], c[1] + q[1]]).to_vec())
                .unwrap();
            p
        };
        let en_grilla = armar(de_grilla(&g, g.toda(), 1, 1.0, 1.0).unwrap());
        assert_eq!(en_grilla.tin.caras.len(), 2 * 60 * 40);
        // Cuatro esquinas bastan para el mismo plano.
        let mut l = de_grilla(&g, g.toda(), 1000, 1.0, 1.0).unwrap();
        l.superficie = None;
        assert_eq!(l.puntos.len(), 4);
        let en_puntos = armar(l);
        let (a, b) = (en_grilla.volumen(), en_puntos.volumen());
        assert!(a.corte > 50.0 && a.relleno > 50.0, "{a:?}");
        assert!(
            (a.corte - b.corte).abs() < 0.02 && (a.relleno - b.relleno).abs() < 0.02,
            "{a:?} {b:?}"
        );
        // Un hueco de la grilla sigue siendo un hueco.
        g.cotas[20 * columnas + 30] = f32::NAN;
        let p = armar_sola(de_grilla(&g, g.toda(), 1, 1.0, 1.0).unwrap());
        assert!(
            (p.resumen.area - (120.0 * 80.0 - 4.0 * 2.0)).abs() < 1e-6,
            "{}",
            p.resumen.area
        );
        // En grados se pasa a la zona que corresponde.
        (g.geografica, g.epsg, g.origen, g.paso) = (true, Some(4326), [-25.0, -57.0], [1e-4, 1e-4]);
        assert_eq!(sistema_de_grilla(&g).unwrap().unwrap().nombre(), "WGS 84 / UTM 21S");
        let l = de_grilla(&g, g.toda(), 1, 1.0, 1.0).unwrap();
        // El meridiano 57° O es el central de la zona 21.
        assert!((l.puntos[0].este - 500_000.0).abs() < 1e-6 && (l.puntos[0].norte - 7_235_000.0).abs() < 5e3);
    }

    fn armar_sola(lectura: Lectura) -> Proyecto {
        armar(Traido {
            lectura,
            ..Traido::default()
        })
    }

    fn armar(t: Traido) -> Proyecto {
        let fuente = Fuente {
            archivo: "obra.dxf".to_owned(),
            original: Vec::new(),
            origen: Origen::Dxf,
            sistema_original: None,
            puntos: t.lectura.puntos.into(),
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
