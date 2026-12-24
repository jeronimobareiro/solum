// SPDX-License-Identifier: GPL-3.0-or-later
//! Breaklines, contornos y huecos que salen de los códigos de campo.

use anahi_codigos::{Codigo, Controles, Punto, codigos, lineas};
use anahi_formato::slm::{Clase, Linea, Tipo, Vertice};

use crate::Proyecto;

impl Proyecto {
    /// Los puntos en uso, en el orden del archivo, y su lugar en la fuente.
    fn codificados(&self) -> (Vec<usize>, Vec<Punto<'_>>) {
        (self.fichas.iter().enumerate())
            .filter(|(i, _)| self.usado[*i])
            .map(|(i, p)| {
                (
                    i,
                    Punto {
                        codigo: &p.codigo,
                        lugar: [p.norte, p.este, p.cota],
                    },
                )
            })
            .unzip()
    }

    pub fn codigos(&self, c: &Controles) -> Vec<Codigo> {
        codigos(&self.codificados().1, c)
    }

    /// Líneas nuevas según el uso de cada código. Las que ya están en el proyecto no se repiten.
    pub fn por_codigo(&self, c: &Controles, uso: impl Fn(&str) -> Option<Clase>) -> (Vec<Linea>, Vec<String>) {
        let (lugares, puntos) = self.codificados();
        let (l, mut avisos) = lineas(&puntos, c, |n| uso(n).is_some());
        let mut v = Vec::new();
        for l in l {
            let Some(clase) = uso(&l.codigo) else { continue };
            if clase != Clase::Breakline && !l.cerrada && l.vertices.len() < 3 {
                avisos.push(format!("{}: un contorno necesita al menos tres puntos.", l.codigo));
                continue;
            }
            let de_breakline = clase == Clase::Breakline;
            let mut vertices: Vec<Vertice> = (l.vertices.iter())
                .map(|v| Vertice {
                    norte: v.lugar[0],
                    este: v.lugar[1],
                    cota: if de_breakline { v.lugar[2] } else { 0.0 },
                    punto: v.punto.filter(|_| de_breakline).map(|i| lugares[i]),
                })
                .collect();
            if de_breakline && l.cerrada {
                vertices.extend(vertices.first().copied());
            }
            let nueva = Linea {
                clase,
                tipo: Tipo::Normal,
                vertices,
            };
            if !self.lineas.contains(&nueva) {
                v.push(nueva);
            }
        }
        (v, avisos)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use anahi_formato::PuntoLeido;
    use anahi_formato::slm::{Fuente, Origen};
    use anahi_geom::Repetidos;

    use super::*;
    use crate::Estado;

    /// Una vereda 15 cm más alta que la calle: sin la línea del cordón, los triángulos la suavizan.
    #[test]
    fn el_cordon_codificado_queda_en_el_terreno() {
        let mut puntos = Vec::new();
        let mut poner = |norte: f64, este: f64, cota: f64, codigo: &str| {
            let n = puntos.len() + 1;
            puntos.push(PuntoLeido {
                linea: n,
                nombre: n.to_string(),
                norte: 7_240_000.0 + norte,
                este: 435_000.0 + este,
                cota,
                codigo: codigo.to_owned(),
            });
        };
        for k in 0..6 {
            let y = f64::from(k) * 10.0;
            // Pares e impares corridos, para que Delaunay no acierte de casualidad.
            let corrido = f64::from(k % 2) * 4.0;
            poner(y, 0.0, 100.0, "TN");
            poner(y + corrido, 6.0, 100.0, "PC1");
            poner(y, 6.2, 100.15, "BC1");
            poner(y, 9.0, 100.15, "TN");
        }
        let fuente = Fuente {
            archivo: "calle.csv".to_owned(),
            original: Vec::new(),
            origen: Origen::LandXml,
            sistema_original: None,
            puntos: puntos.into(),
            caras: Vec::new(),
        };
        let mut p = Proyecto::importado(fuente, vec![2], Vec::new(), Repetidos::Promedio, "").unwrap();
        let c = Controles::default();
        let uso = |n: &str| (n != "TN").then_some(Clase::Breakline);
        let (l, avisos) = p.por_codigo(&c, uso);
        assert_eq!((l.len(), avisos.len()), (2, 0));
        // El punto excluido no entra en la línea.
        assert_eq!(
            l[1].vertices.iter().map(|v| v.punto.unwrap()).collect::<Vec<_>>(),
            [6, 10, 14, 18, 22]
        );
        let lineas = [p.lineas.clone(), l].concat();
        p.aplicar(Estado { lineas, ..p.estado() }).unwrap();
        let en = |x: f64, y: f64| {
            p.tin
                .cota(435_000.0 + x - p.origen[0], 7_240_000.0 + y - p.origen[1])
                .unwrap()
        };
        for y in [12.0, 21.0, 33.0, 47.0] {
            assert!((en(5.99, y) - 100.0).abs() < 1e-6 && (en(6.21, y) - 100.15).abs() < 1e-6);
        }
        // Pedirlo otra vez no agrega nada.
        assert!(p.por_codigo(&c, uso).0.is_empty());
    }
}
