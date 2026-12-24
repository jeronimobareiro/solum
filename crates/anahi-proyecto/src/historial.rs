// SPDX-License-Identifier: GPL-3.0-or-later
//! Pasos de un proyecto: se puede volver a cualquiera y se ve qué se hizo en cada uno.

use anahi_formato::slm::{Clase, Edicion};

use crate::Estado;
use crate::numeros::{corto, num};

/// Pasos que se recuerdan. Cada uno son unas decenas de números, más los puntos excluidos.
const PASOS: usize = 200;

pub struct Historial {
    /// El primero no tiene nombre: es como estaba al abrir, o el más viejo que se recuerda.
    pasos: Vec<(String, Estado)>,
    actual: usize,
}

impl Historial {
    pub fn nuevo(e: Estado) -> Self {
        Self {
            pasos: vec![(String::new(), e)],
            actual: 0,
        }
    }

    /// Registra el estado como un paso, si cambió desde el anterior.
    pub fn anotar(&mut self, e: Estado) {
        let antes = &self.pasos[self.actual].1;
        if e != *antes {
            let nombre = describir(antes, &e);
            self.pasos.truncate(self.actual + 1);
            self.pasos.push((nombre, e));
            if self.pasos.len() > PASOS + 1 {
                self.pasos.remove(0);
                self.pasos[0].0.clear();
            }
            self.actual = self.pasos.len() - 1;
        }
    }

    pub fn puede(&self, adelante: bool) -> bool {
        if adelante {
            self.actual + 1 < self.pasos.len()
        } else {
            self.actual > 0
        }
    }

    /// Un paso atrás o adelante; devuelve el estado al que hay que ir.
    pub fn mover(&mut self, adelante: bool) -> Option<Estado> {
        self.puede(adelante)
            .then(|| if adelante { self.actual + 1 } else { self.actual - 1 })
            .and_then(|i| self.ir(i))
    }

    pub fn ir(&mut self, paso: usize) -> Option<Estado> {
        let e = self.pasos.get(paso)?.1.clone();
        self.actual = paso;
        Some(e)
    }

    pub fn actual(&self) -> usize {
        self.actual
    }

    /// Nombre de cada paso, del más viejo al más nuevo.
    pub fn nombres(&self) -> impl ExactSizeIterator<Item = &str> {
        self.pasos.iter().map(|(n, _)| n.as_str())
    }
}

/// Qué cambió entre dos estados, en una línea.
pub fn describir(a: &Estado, b: &Estado) -> String {
    if a.excluidos != b.excluidos {
        let (menos, mas) = (a.excluidos.len(), b.excluidos.len());
        let n = menos.abs_diff(mas);
        let puntos = |n: usize| {
            if n == 1 {
                "1 punto".to_owned()
            } else {
                format!("{} puntos", num(n as f64, 0))
            }
        };
        return match mas.cmp(&menos) {
            std::cmp::Ordering::Greater => format!("Dejar de usar {}", puntos(n)),
            std::cmp::Ordering::Less => format!("Volver a usar {}", puntos(n)),
            std::cmp::Ordering::Equal => "Cambiar los puntos en uso".to_owned(),
        };
    }
    if a.edicion != b.edicion {
        return edicion(&a.edicion, &b.edicion);
    }
    if a.lineas != b.lineas {
        let nombre = |c: Clase| match c {
            Clase::Breakline => "una breakline",
            Clase::Contorno => "un contorno",
            Clase::Hueco => "un hueco",
        };
        let distinta = |x: &Estado, y: &Estado| {
            let i = (0..x.lineas.len()).find(|i| y.lineas.get(*i) != Some(&x.lineas[*i]));
            i.map_or("una línea", |i| nombre(x.lineas[i].clase))
        };
        return match b.lineas.len().cmp(&a.lineas.len()) {
            std::cmp::Ordering::Greater => format!("Agregar {}", distinta(b, a)),
            std::cmp::Ordering::Less => format!("Borrar {}", distinta(a, b)),
            std::cmp::Ordering::Equal => format!("Cambiar {}", distinta(b, a)),
        };
    }
    if a.plataformas != b.plataformas {
        let falta = |x: &Estado, y: &Estado| {
            let o = x.plataformas.iter().find(|o| !y.plataformas.contains(o));
            o.map_or_else(String::new, |o| o.nombre.clone())
        };
        let (n, m) = (a.plataformas.len(), b.plataformas.len());
        if m > n {
            return format!("Agregar la plataforma {}", falta(b, a));
        }
        if m < n {
            return format!("Borrar la plataforma {}", falta(a, b));
        }
        let cambiada = a.plataformas.iter().zip(&b.plataformas).find(|(x, y)| x != y);
        let Some((x, y)) = cambiada else { return String::new() };
        let (f, g) = (&x.forma, &y.forma);
        return if x.nombre != y.nombre {
            format!("Llamar {} a la plataforma {}", y.nombre, x.nombre)
        } else if f.cota != g.cota {
            format!("Llevar {} a cota {}", y.nombre, num(g.cota, 2))
        } else if f.vertices != g.vertices {
            format!("Mover o cambiar la forma de {}", y.nombre)
        } else if f.desniveles != g.desniveles {
            format!("Cambiar las cotas de los vértices de {}", y.nombre)
        } else if f.caida != g.caida {
            format!("Cambiar la caída de {}", y.nombre)
        } else if f.franjas != g.franjas {
            format!("Cambiar las franjas de {}", y.nombre)
        } else if (f.banqueta_corte, f.banqueta_relleno) != (g.banqueta_corte, g.banqueta_relleno) {
            format!("Cambiar las banquetas de {}", y.nombre)
        } else {
            format!(
                "Taludes de {}: corte {}:1, relleno {}:1",
                y.nombre,
                corto(g.talud_corte),
                corto(g.talud_relleno)
            )
        };
    }
    if a.ejes != b.ejes {
        return crate::ejes::describir(&a.ejes, &b.ejes);
    }
    if a.lotes != b.lotes {
        return crate::lotes::describir(&a.lotes, &b.lotes);
    }
    if a.redes != b.redes {
        return crate::redes::describir(&a.redes, &b.redes);
    }
    if a.sistema != b.sistema {
        return format!("Coordenadas en {}", b.sistema);
    }
    if a.caratula != b.caratula {
        return "Cambiar los datos de la memoria".to_owned();
    }
    if a.factores != b.factores {
        let f = b.factores;
        return format!(
            "Factores: esponjamiento {}, compactación {}",
            corto(f.esponjamiento),
            corto(f.compactacion)
        );
    }
    if a.comparado != b.comparado {
        return b.comparado.as_ref().map_or_else(
            || "Quitar el otro levantamiento".to_owned(),
            |c| format!("Comparar con {}", c.fuente.archivo),
        );
    }
    if a.equidistancia != b.equidistancia {
        return format!("Curvas cada {} m", corto(b.equidistancia));
    }
    match b.lado_maximo {
        Some(l) => format!("Lado máximo de {} m", corto(l)),
        None => "Sin límite de lado".to_owned(),
    }
}

fn edicion(a: &Edicion, b: &Edicion) -> String {
    let cuantos = |n: usize, uno: &str, varios: &str| {
        if n == 1 {
            uno.to_owned()
        } else {
            format!("{} {varios}", num(n as f64, 0))
        }
    };
    if a.simplificados != b.simplificados {
        return match b.error_simplificado {
            Some(e) => format!("Simplificar con {} m de error", corto(e)),
            None => "Volver a usar los puntos simplificados".to_owned(),
        };
    }
    if a.geoide != b.geoide {
        return match &b.geoide {
            Some(g) => format!("Pasar las cotas con el geoide {}", g.modelo),
            None => "Volver a las cotas del GPS".to_owned(),
        };
    }
    if a.desplazamiento != b.desplazamiento {
        let d = b.desplazamiento - a.desplazamiento;
        let verbo = if d > 0.0 { "Subir" } else { "Bajar" };
        return format!("{verbo} el terreno {} m", num(d.abs(), 3));
    }
    if a.agregados.len() < b.agregados.len() {
        let n = b.agregados.len() - a.agregados.len();
        return format!("Agregar {}", cuantos(n, "un punto", "puntos"));
    }
    if a.cotas != b.cotas {
        let n = b
            .cotas
            .iter()
            .filter(|c| a.cotas.binary_search_by_key(&c.0, |c| c.0).map(|k| a.cotas[k].1) != Ok(c.1))
            .count();
        return format!("Cambiar {}", cuantos(n, "una cota", "cotas"));
    }
    "Voltear un lado".to_owned()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use super::*;
    use crate::{Obra, Proyecto};

    fn e(equidistancia: f64) -> Estado {
        Estado {
            edicion: Default::default(),
            excluidos: Vec::new(),
            lineas: Vec::new(),
            equidistancia,
            lado_maximo: None,
            plataformas: Vec::new(),
            factores: Default::default(),
            ejes: Vec::new(),
            lotes: Default::default(),
            redes: Default::default(),
            comparado: None,
            sistema: String::new(),
            caratula: Default::default(),
        }
    }

    #[test]
    fn deshacer_y_rehacer() {
        let mut a = Historial::nuevo(e(1.0));
        a.anotar(e(1.0));
        assert!(!a.puede(false));
        a.anotar(e(2.0));
        a.anotar(e(5.0));
        assert_eq!(a.mover(false), Some(e(2.0)));
        assert_eq!(a.mover(false), Some(e(1.0)));
        assert_eq!(a.mover(false), None);
        assert_eq!(a.mover(true), Some(e(2.0)));
        // Volver a un estado no es un paso nuevo; un cambio de verdad borra lo rehacible.
        a.anotar(e(2.0));
        assert!(a.puede(true));
        a.anotar(e(10.0));
        assert!(!a.puede(true));
        assert_eq!(a.mover(false), Some(e(2.0)));
        // No crece sin límite, y lo que queda sigue en orden.
        for k in 0..500 {
            a.anotar(e(f64::from(k) + 20.0));
        }
        assert_eq!(a.nombres().len(), PASOS + 1);
        assert_eq!(
            (a.nombres().next(), a.nombres().last()),
            (Some(""), Some("Curvas cada 519 m"))
        );
    }

    #[test]
    fn deshacer_todo_deja_el_proyecto_como_al_empezar() {
        let mut p = Proyecto::ejemplo().unwrap();
        let mut h = Historial::nuevo(p.estado());
        let (inicio, volumen, documento) = (p.estado(), p.volumen(), p.documento());
        let mut cambiar = |f: &dyn Fn(&mut Estado)| {
            let mut e = p.estado();
            f(&mut e);
            p.aplicar(e).unwrap();
            h.anotar(p.estado());
        };
        cambiar(&|e| e.excluidos = vec![3, 700]);
        cambiar(&|e| drop(e.lineas.pop()));
        cambiar(&|e| e.plataformas[0].forma.cota = 111.0);
        cambiar(&|e| {
            let mut forma = e.plataformas[0].forma.clone();
            forma.vertices.iter_mut().for_each(|v| v[0] -= 60.0);
            e.plataformas.push(Obra {
                nombre: "Playón".to_owned(),
                forma,
            });
        });
        cambiar(&|e| e.factores.compactacion = 1.1);
        cambiar(&|e| e.lado_maximo = Some(12.0));
        cambiar(&|e| drop(e.plataformas.remove(0)));
        cambiar(&|e| e.excluidos = vec![3]);
        assert_eq!(
            h.nombres().collect::<Vec<_>>(),
            [
                "",
                "Dejar de usar 2 puntos",
                "Borrar una breakline",
                "Llevar P1 a cota 111,00",
                "Agregar la plataforma Playón",
                "Factores: esponjamiento 1, compactación 1,1",
                "Lado máximo de 12 m",
                "Borrar la plataforma P1",
                "Volver a usar 1 punto",
            ]
        );
        assert_ne!(p.volumen(), volumen);
        while let Some(e) = h.mover(false) {
            p.aplicar(e).unwrap();
        }
        assert_eq!((p.estado(), p.volumen(), p.documento()), (inicio, volumen, documento));
    }
}
