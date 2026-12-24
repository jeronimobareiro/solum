// SPDX-License-Identifier: GPL-3.0-or-later
//! Las tablas del dibujo: volúmenes, curvas, materiales, lotes y puntos, para las láminas y el DXF.
//!
//! No se guardan: se arman del modelo cada vez que se dibujan, así que ninguna puede quedar vieja.

use anahi_formato::slm;
use anahi_memoria::{Bloque, Celda, Tabla};

use crate::Proyecto;
use crate::numeros::num;
use crate::salidas::Resultados;

// Medidas en alturas de letra. Los anchos son una cuenta por carácter: acá no hay letras que medir.
const RENGLON: f64 = 1.9;
const TITULO: f64 = 2.6;
const AIRE: f64 = 0.8;
const ENTRE: [f64; 2] = [3.5, 3.0];
/// Una tabla que se parte deja por lo menos estos renglones de cada lado.
const MINIMO: usize = 3;

/// Dibujo de una tabla, desde arriba a la izquierda y hacia abajo.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Pieza {
    Linea {
        puntas: [[f64; 2]; 2],
        fuerte: bool,
    },
    Texto {
        /// Mitad de la altura del texto.
        en: [f64; 2],
        /// Termina en `en`, en vez de empezar ahí.
        termina: bool,
        texto: String,
        tam: f64,
        negrita: bool,
    },
}

pub(crate) fn largo(texto: &str, tam: f64, letra: f64) -> f64 {
    texto.chars().count() as f64 * letra * tam
}

fn escrita(c: &Celda) -> String {
    match c {
        Celda::Texto(s) => s.clone(),
        Celda::Numero(v, d) => num(*v, *d),
    }
}

/// Las tablas de los bloques que tienen uno de esos títulos, con el nombre de quien son adelante.
fn elegir(bloques: Vec<Bloque>, de: &str, titulos: &[&str]) -> Vec<Tabla> {
    let de_ahi = bloques.into_iter().filter_map(|b| match b {
        Bloque::Tabla(t) if titulos.contains(&t.titulo.as_str()) => Some(t),
        _ => None,
    });
    de_ahi
        .map(|mut t| {
            if !de.is_empty() {
                t.titulo = format!("{de}: {}", t.titulo.to_lowercase());
            }
            t
        })
        .collect()
}

impl Proyecto {
    /// Las que se eligieron y tienen algo que decir.
    pub fn tablas(&self) -> Vec<Tabla> {
        let q = self.caratula.laminas.tablas;
        if q == slm::Tablas::ninguna() {
            return Vec::new();
        }
        let r = self.resultados_sin_control();
        let mut v = Vec::new();
        if q.volumenes {
            v.extend(self.de_tierra(&r));
        }
        for (c, (e, t)) in r.caminos.iter().zip(self.ejes.iter().zip(&self.trazados)) {
            let mut titulos = Vec::new();
            if q.curvas {
                titulos.extend(["Alineación horizontal", "Rasante", "Peralte", "Sobreancho"]);
            }
            if q.volumenes {
                titulos.push("Secciones y volumen");
            }
            if q.materiales {
                titulos.extend(["Capas del paquete", "Muros"]);
            }
            v.extend(elegir(crate::memoria::camino(c, e, t), &c.nombre, &titulos));
        }
        if q.materiales {
            v.extend(de_redes(&r));
        }
        if q.lotes {
            let lotes = self.de_lotes(&r).map_or_else(Vec::new, |c| c.bloques);
            v.extend(elegir(lotes, "Lotes", &["Superficies", "Linderos"]));
        }
        if q.puntos {
            v.extend(elegir(self.lista_de_puntos().bloques, "Puntos", &["Coordenadas"]));
        }
        v.retain(|t| !t.filas.is_empty());
        v
    }

    fn de_tierra(&self, r: &Resultados) -> Vec<Tabla> {
        let mut v = Vec::new();
        if !r.plataformas.is_empty() {
            let mut t = crate::memoria::tabla_de_plataformas(r);
            t.titulo = "Plataformas: corte y relleno, en m³".to_owned();
            v.push(t);
        }
        if let Some(o) = &r.obra {
            let mut t = crate::memoria::tabla_de_la_obra(r, o);
            t.titulo = "Toda la obra: corte y relleno, en m³".to_owned();
            v.push(t);
        }
        v
    }
}

/// Metros de tubo de cada medida, y accesorios.
fn de_redes(r: &Resultados) -> Vec<Tabla> {
    let mut v = Vec::new();
    for q in &r.redes {
        v.push(Tabla {
            titulo: format!("{}: tubos", q.nombre),
            columnas: vec!["Tubo".to_owned(), "Largo (m)".to_owned()],
            filas: (q.materiales.iter())
                .map(|(n, l)| vec![n.as_str().into(), Celda::Numero(*l, 2)])
                .collect(),
            total: Some(vec!["Total".into(), Celda::Numero(q.largo, 2)]),
            nota: String::new(),
        });
        v.push(Tabla {
            titulo: format!("{}: accesorios", q.nombre),
            columnas: vec!["Accesorio".to_owned(), "Cantidad".to_owned()],
            filas: (q.accesorios.iter())
                .map(|(n, k)| vec![n.as_str().into(), Celda::Numero(*k as f64, 0)])
                .collect(),
            ..Tabla::default()
        });
    }
    v
}

/// Una tabla con sus celdas ya escritas y el ancho de cada columna.
struct Medida {
    titulo: String,
    columnas: Vec<String>,
    /// Si la columna es de números, que van a la derecha.
    derecha: Vec<bool>,
    filas: Vec<Vec<String>>,
    total: Option<Vec<String>>,
    anchos: Vec<f64>,
    tam: f64,
}

impl Medida {
    fn nueva(t: &Tabla, tam: f64, letra: f64, maximo: f64) -> Self {
        let filas: Vec<Vec<String>> = t.filas.iter().map(|f| f.iter().map(escrita).collect()).collect();
        let total: Option<Vec<String>> = t.total.as_ref().map(|f| f.iter().map(escrita).collect());
        let derecha = (0..t.columnas.len())
            .map(|i| t.filas.iter().any(|f| matches!(f.get(i), Some(Celda::Numero(..)))))
            .collect();
        let mut anchos: Vec<f64> = (t.columnas.iter().enumerate())
            .map(|(i, c)| {
                let celdas = filas.iter().chain(&total).filter_map(|f| f.get(i));
                let mayor = celdas.chain([c]).map(|s| largo(s, tam, letra)).fold(0.0, f64::max);
                mayor + 2.0 * AIRE * tam
            })
            .collect();
        // El título también tiene que entrar, con lugar para decir que sigue.
        let falta = largo(&t.titulo, tam * 1.15, letra) + 6.0 * tam - anchos.iter().sum::<f64>();
        if falta > 0.0 {
            let n = anchos.len().max(1) as f64;
            anchos.iter_mut().for_each(|a| *a += falta / n);
        }
        // Una tabla más ancha que la hoja se achica entera.
        let k = (maximo / anchos.iter().sum::<f64>()).min(1.0);
        anchos.iter_mut().for_each(|a| *a *= k);
        Self {
            titulo: t.titulo.clone(),
            columnas: t.columnas.clone(),
            derecha,
            filas,
            total,
            anchos,
            tam: tam * k,
        }
    }

    fn ancho(&self) -> f64 {
        self.anchos.iter().sum()
    }

    fn alto(&self, renglones: usize) -> f64 {
        (TITULO + RENGLON * (1 + renglones) as f64) * self.tam
    }

    /// Dibuja esos renglones, con el título y el encabezado. El último trozo lleva el total.
    fn dibujar(&self, v: &mut Vec<Pieza>, [x, y]: [f64; 2], renglones: std::ops::Range<usize>) {
        let h = self.tam;
        let titulo = if renglones.start == 0 {
            self.titulo.clone()
        } else {
            format!("{} (sigue)", self.titulo)
        };
        v.push(Pieza::Texto {
            en: [x, y + TITULO * h / 2.0],
            termina: false,
            texto: titulo,
            tam: h * 1.15,
            negrita: true,
        });
        let arriba = y + TITULO * h;
        let ultimo = renglones.end == self.filas.len();
        let cuerpo = self.filas[renglones].iter().map(|f| (f, false));
        let total = self.total.iter().filter(|_| ultimo).map(|f| (f, true));
        let mut abajo = arriba;
        let raya = |v: &mut Vec<Pieza>, puntas: [[f64; 2]; 2], fuerte: bool| v.push(Pieza::Linea { puntas, fuerte });
        // Las verticales primero, para que no corten las rayas fuertes.
        let fondo = y + self.alto(cuerpo.len() + total.clone().count());
        let mut corre = x;
        for ancho in std::iter::once(&0.0).chain(&self.anchos) {
            corre += ancho;
            raya(v, [[corre, arriba], [corre, fondo]], false);
        }
        raya(v, [[x, arriba], [x + self.ancho(), arriba]], true);
        for (i, (fila, negrita)) in std::iter::once((&self.columnas, true))
            .chain(cuerpo)
            .chain(total)
            .enumerate()
        {
            let medio = abajo + RENGLON * h / 2.0;
            let mut izquierda = x;
            for ((texto, ancho), derecha) in fila.iter().zip(&self.anchos).zip(&self.derecha) {
                if !texto.trim().is_empty() {
                    let en = if *derecha {
                        izquierda + ancho - AIRE * h
                    } else {
                        izquierda + AIRE * h
                    };
                    v.push(Pieza::Texto {
                        en: [en, medio],
                        termina: *derecha,
                        texto: texto.clone(),
                        tam: h,
                        negrita,
                    });
                }
                izquierda += ancho;
            }
            abajo += RENGLON * h;
            raya(v, [[x, abajo], [x + self.ancho(), abajo]], i == 0);
        }
    }
}

/// Acomoda las tablas en columnas, y en tantas hojas como haga falta.
///
/// `letra` es el ancho medio de un carácter, en alturas de letra.
pub(crate) fn acomodar(tablas: &[Tabla], tam: f64, letra: f64, [ancho, alto]: [f64; 2]) -> Vec<Vec<Pieza>> {
    let mut hojas: Vec<Vec<Pieza>> = Vec::new();
    let mut hoja = Vec::new();
    // Dónde va la próxima, y hasta dónde llega la columna.
    let (mut x, mut y, mut borde) = (0.0, 0.0, 0.0f64);
    for t in tablas {
        let m = Medida::nueva(t, tam, letra, ancho);
        let con_total = usize::from(m.total.is_some());
        let mut hechos = 0;
        while hechos < m.filas.len() {
            let faltan = m.filas.len() - hechos;
            let entran = ((alto - y) / m.tam - TITULO) / RENGLON - 1.0;
            let entran = (entran + 1e-6).max(0.0) as usize;
            let toman = if faltan + con_total <= entran {
                faltan
            } else {
                // Al total lo acompaña por lo menos un renglón.
                entran.min(faltan - con_total)
            };
            let comienzo = y == 0.0;
            let entra_ahi = x == 0.0 || x + m.ancho() <= ancho + 1e-9;
            if !entra_ahi || (toman < faltan.min(MINIMO) && !comienzo) {
                if entra_ahi && borde + ENTRE[0] * tam + m.ancho() <= ancho + 1e-9 {
                    (x, y) = (borde + ENTRE[0] * tam, 0.0);
                } else {
                    hojas.push(std::mem::take(&mut hoja));
                    (x, y, borde) = (0.0, 0.0, 0.0);
                }
                continue;
            }
            // En una hoja donde no entra ni un renglón se avanza igual, aunque se corte.
            let toman = toman.max(1);
            m.dibujar(&mut hoja, [x, y], hechos..hechos + toman);
            hechos += toman;
            borde = borde.max(x + m.ancho());
            let ultimo = if hechos == m.filas.len() { con_total } else { 0 };
            y += m.alto(toman + ultimo) + ENTRE[1] * tam;
        }
    }
    if !hoja.is_empty() {
        hojas.push(hoja);
    }
    hojas
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use super::*;

    fn tabla(titulo: &str, filas: usize, total: bool) -> Tabla {
        Tabla {
            titulo: titulo.to_owned(),
            columnas: vec!["Punto".to_owned(), "Norte (m)".to_owned()],
            filas: (0..filas)
                .map(|i| vec![format!("{titulo}{i}").into(), Celda::Numero(i as f64, 3)])
                .collect(),
            total: total.then(|| vec!["Total".into(), Celda::Numero(filas as f64, 3)]),
            nota: String::new(),
        }
    }

    #[test]
    fn ninguna_fila_se_pierde_ni_se_sale() {
        for (filas, total) in [(1, true), (7, false), (29, true), (30, true), (31, true), (400, true)] {
            let v = [tabla("a", 5, false), tabla("b", filas, total), tabla("c", 12, true)];
            let area = [200.0, 130.0];
            let hojas = acomodar(&v, 2.0, 0.6, area);
            let mut textos = Vec::new();
            for h in &hojas {
                assert!(!h.is_empty());
                for p in h {
                    let lugares = match p {
                        Pieza::Linea { puntas, .. } => puntas.to_vec(),
                        Pieza::Texto { en, texto, .. } => {
                            textos.push(texto.as_str());
                            vec![*en]
                        }
                    };
                    for [x, y] in lugares {
                        assert!(
                            x > -1e-6 && x < area[0] + 1e-6 && y > -1e-6 && y < area[1] + 1e-6,
                            "{filas} {x} {y}"
                        );
                    }
                }
            }
            for t in &v {
                for f in &t.filas {
                    let nombre = escrita(&f[0]);
                    assert_eq!(textos.iter().filter(|t| **t == nombre).count(), 1, "{filas} {nombre}");
                }
            }
            let totales = textos.iter().filter(|t| **t == "Total").count();
            assert_eq!(totales, v.iter().filter(|t| t.total.is_some()).count());
        }
    }

    #[test]
    fn una_tabla_ancha_se_achica() {
        let mut t = tabla("a", 3, false);
        t.columnas = vec!["Una columna con un nombre muy largo".to_owned(); 9];
        t.filas = vec![vec!["x".into(); 9]; 3];
        let hojas = acomodar(&[t], 2.0, 0.6, [150.0, 100.0]);
        let ancho = (hojas[0].iter())
            .filter_map(|p| match p {
                Pieza::Linea { puntas, .. } => Some(puntas[1][0]),
                Pieza::Texto { .. } => None,
            })
            .fold(0.0, f64::max);
        assert!((ancho - 150.0).abs() < 1e-6, "{ancho}");
    }

    #[test]
    fn al_cambiar_el_modelo_cambian_las_tablas() {
        let mut p = Proyecto::ejemplo().unwrap();
        let volumen = |p: &Proyecto| {
            let t = &p.tablas()[0];
            assert!(t.titulo.starts_with("Plataformas"));
            let v = p.volumen();
            // El total de la tabla es el de la ventana en ese momento.
            assert_eq!(t.total.as_ref().unwrap()[3], Celda::Numero(v.corte, 1));
            assert_eq!(t.total.as_ref().unwrap()[4], Celda::Numero(v.relleno, 1));
            // Y es lo que se escribe en las láminas y en el DXF.
            let corte = num(v.corte, 1);
            let l = p.laminas(crate::fecha::local()).unwrap();
            let hoja = l.laminas.iter().find(|l| l.titulo.starts_with("Tablas")).unwrap();
            assert!(format!("{:?}", hoja.trazos).contains(&format!("{corte:?}")));
            assert!(String::from_utf8_lossy(&p.dxf().unwrap()).contains(&corte));
            corte
        };
        let antes = volumen(&p);
        let mut v = p.plataformas.clone();
        v[0].forma.cota += 0.7;
        p.poner_plataformas(v).unwrap();
        assert_ne!(volumen(&p), antes);
        p.caratula.laminas.tablas = slm::Tablas::ninguna();
        assert!(p.tablas().is_empty());
        assert!(!String::from_utf8_lossy(&p.dxf().unwrap()).contains("SOLUM-TABLAS"));
        let l = p.laminas(crate::fecha::local()).unwrap();
        assert!(l.laminas.iter().all(|l| !l.titulo.starts_with("Tablas")));
        p.caratula.laminas.tablas.puntos = true;
        assert_eq!(p.tablas()[0].filas.len(), p.en_uso());
    }
}
