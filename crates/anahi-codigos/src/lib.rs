// SPDX-License-Identifier: GPL-3.0-or-later
//! Líneas a partir de los códigos que se anotan en el campo.
//!
//! El código de un punto son palabras separadas por espacio, punto o guion. Una palabra es un elemento,
//! como `BC`, y puede llevar el número de línea pegado: `BC2`. Después pueden ir palabras de control:
//! empieza, termina, cierra o pasa por un arco. `BC1 I`, `BC1`, `BC1 A`, `BC1 F` es una línea de cuatro
//! puntos con un arco que pasa por el tercero. Un punto puede tener varios elementos: `BC1 VER2 I`.

use std::collections::BTreeMap;
use std::f64::consts::TAU;

/// Separación máxima entre un arco y las cuerdas que lo reemplazan, en metros.
const FLECHA: f64 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Punto<'a> {
    pub codigo: &'a str,
    /// Norte, este y cota.
    pub lugar: [f64; 3],
}

/// Palabras de control. No distinguen mayúsculas; una vacía no se usa.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Controles {
    pub empieza: String,
    pub termina: String,
    pub cierra: String,
    pub arco: String,
}

impl Default for Controles {
    fn default() -> Self {
        let [empieza, termina, cierra, arco] = ["I", "F", "C", "A"].map(str::to_owned);
        Self {
            empieza,
            termina,
            cierra,
            arco,
        }
    }
}

/// Un código que aparece en el levantamiento, sin el número de línea.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Codigo {
    pub nombre: String,
    pub puntos: usize,
    /// Alguna vez vino numerado o con un control.
    pub parece_linea: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertice {
    pub lugar: [f64; 3],
    /// Lugar en la lista de puntos; `None` en los intermedios de un arco.
    pub punto: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Linea {
    /// Sin el número.
    pub codigo: String,
    /// Una cerrada no repite el primero al final.
    pub vertices: Vec<Vertice>,
    pub cerrada: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Control {
    Empieza,
    Termina,
    Cierra,
    Arco,
}

/// Un elemento de un punto: código, número y controles.
struct Elemento {
    codigo: String,
    numero: String,
    controles: Vec<Control>,
}

fn elementos(codigo: &str, c: &Controles) -> Vec<Elemento> {
    let mut v: Vec<Elemento> = Vec::new();
    for palabra in codigo.split([' ', '\t', '.', '-']).filter(|p| !p.is_empty()) {
        let palabra = palabra.to_uppercase();
        let control = [
            (&c.empieza, Control::Empieza),
            (&c.termina, Control::Termina),
            (&c.cierra, Control::Cierra),
            (&c.arco, Control::Arco),
        ]
        .into_iter()
        .find(|(p, _)| p.trim().to_uppercase() == palabra)
        .map(|(_, k)| k);
        match (control, v.last_mut()) {
            // La primera palabra siempre es un elemento, aunque se llame como un control.
            (Some(k), Some(e)) => e.controles.push(k),
            _ => {
                let nombre = palabra.trim_end_matches(|c: char| c.is_ascii_digit());
                // Un código que es todo número no tiene número de línea.
                let corte = if nombre.is_empty() { palabra.len() } else { nombre.len() };
                v.push(Elemento {
                    codigo: palabra[..corte].to_owned(),
                    numero: palabra[corte..].to_owned(),
                    controles: Vec::new(),
                });
            }
        }
    }
    v
}

/// Los códigos del levantamiento, por orden alfabético.
pub fn codigos(puntos: &[Punto], c: &Controles) -> Vec<Codigo> {
    let mut mapa: BTreeMap<String, Codigo> = BTreeMap::new();
    for e in puntos.iter().flat_map(|p| elementos(p.codigo, c)) {
        let x = mapa.entry(e.codigo.clone()).or_insert_with(|| Codigo {
            nombre: e.codigo.clone(),
            puntos: 0,
            parece_linea: false,
        });
        x.puntos += 1;
        x.parece_linea |= !e.numero.is_empty() || !e.controles.is_empty();
    }
    mapa.into_values().collect()
}

/// Une los puntos de los códigos elegidos, en el orden en que se midieron.
///
/// También devuelve qué no se pudo dibujar.
pub fn lineas(puntos: &[Punto], c: &Controles, elegido: impl Fn(&str) -> bool) -> (Vec<Linea>, Vec<String>) {
    let mut hechas: Vec<(usize, Linea)> = Vec::new();
    let mut abiertas: BTreeMap<(String, String), Trazo> = BTreeMap::new();
    let mut avisos = Vec::new();
    for (i, p) in puntos.iter().enumerate() {
        for e in elementos(p.codigo, c).into_iter().filter(|e| elegido(&e.codigo)) {
            let clave = (e.codigo, e.numero);
            let tiene = |k| e.controles.contains(&k);
            if tiene(Control::Empieza)
                && let Some(t) = abiertas.remove(&clave)
            {
                t.terminar(&clave, false, &mut hechas, &mut avisos);
            }
            let t = abiertas.entry(clave.clone()).or_insert_with(|| Trazo::nuevo(i));
            t.agregar(i, p.lugar, tiene(Control::Arco));
            if (tiene(Control::Termina) || tiene(Control::Cierra))
                && let Some(t) = abiertas.remove(&clave)
            {
                t.terminar(&clave, tiene(Control::Cierra), &mut hechas, &mut avisos);
            }
        }
    }
    for (clave, t) in abiertas {
        t.terminar(&clave, false, &mut hechas, &mut avisos);
    }
    // En el orden en que se empezaron, que es el del croquis.
    hechas.sort_by_key(|(i, _)| *i);
    (hechas.into_iter().map(|(_, l)| l).collect(), avisos)
}

struct Trazo {
    desde: usize,
    vertices: Vec<Vertice>,
    /// El último vértice es el medio de un arco que todavía no tiene final.
    en_arco: bool,
}

impl Trazo {
    fn nuevo(desde: usize) -> Self {
        Self {
            desde,
            vertices: Vec::new(),
            en_arco: false,
        }
    }

    fn agregar(&mut self, i: usize, lugar: [f64; 3], arco: bool) {
        let nuevo = Vertice { lugar, punto: Some(i) };
        self.cerrar_arco(nuevo);
        self.vertices.push(nuevo);
        // Un arco necesita un punto antes. Dos medios seguidos encadenan dos arcos.
        self.en_arco = arco && self.vertices.len() > 1;
    }

    /// Reemplaza `anterior, medio` por las cuerdas del arco que pasa por los dos y llega a `fin`.
    fn cerrar_arco(&mut self, fin: Vertice) {
        let n = self.vertices.len();
        if self.en_arco && n >= 2 {
            let (a, m) = (self.vertices[n - 2], self.vertices[n - 1]);
            let primera = intermedios(a.lugar, m.lugar, fin.lugar, false);
            let segunda = intermedios(a.lugar, m.lugar, fin.lugar, true);
            let suelto = |lugar| Vertice { lugar, punto: None };
            self.vertices.truncate(n - 1);
            self.vertices.extend(primera.into_iter().map(suelto));
            self.vertices.push(m);
            self.vertices.extend(segunda.into_iter().map(suelto));
        }
        self.en_arco = false;
    }

    fn terminar(
        mut self,
        (codigo, numero): &(String, String),
        cerrada: bool,
        hechas: &mut Vec<(usize, Linea)>,
        avisos: &mut Vec<String>,
    ) {
        let medidos = self.vertices.len();
        if cerrada && let Some(primero) = self.vertices.first().copied() {
            self.cerrar_arco(primero);
        }
        if self.en_arco {
            avisos.push(format!(
                "{codigo}{numero}: el arco no tiene un punto después y queda recto."
            ));
        }
        if medidos < if cerrada { 3 } else { 2 } {
            avisos.push(format!(
                "{codigo}{numero}: tiene pocos puntos para una línea ({medidos})."
            ));
            return;
        }
        hechas.push((
            self.desde,
            Linea {
                codigo: codigo.clone(),
                vertices: self.vertices,
                cerrada,
            },
        ));
    }
}

/// Puntos entre `a` y `m` (o entre `m` y `b`) sobre la circunferencia que pasa por los tres.
/// La cota va pareja a lo largo del arco. Tres puntos en línea recta no agregan nada.
fn intermedios(a: [f64; 3], m: [f64; 3], b: [f64; 3], segunda: bool) -> Vec<[f64; 3]> {
    // Relativo al medio: con coordenadas UTM los cuadrados pierden los milímetros.
    let [(ax, ay), (bx, by)] = [a, b].map(|p| (p[1] - m[1], p[0] - m[0]));
    let d = 2.0 * (ax * by - ay * bx);
    let (a2, b2) = (ax * ax + ay * ay, bx * bx + by * by);
    let (cx, cy) = ((by * a2 - ay * b2) / d, (ax * b2 - bx * a2) / d);
    let radio = cx.hypot(cy);
    // Con más de 10 km de radio la flecha es de milímetros: es una recta.
    if !(1e-6..=1.0e4).contains(&radio) {
        return Vec::new();
    }
    let angulo = |x: f64, y: f64| (y - cy).atan2(x - cx);
    let (desde, medio, hasta) = (angulo(ax, ay), angulo(0.0, 0.0), angulo(bx, by));
    let antihorario = (medio - desde).rem_euclid(TAU) < (hasta - desde).rem_euclid(TAU);
    let giro = |p: f64, q: f64| {
        let g = (q - p).rem_euclid(TAU);
        if antihorario { g } else { g - TAU }
    };
    let (inicio, g, z) = if segunda {
        (medio, giro(medio, hasta), [m[2], b[2]])
    } else {
        (desde, giro(desde, medio), [a[2], m[2]])
    };
    let paso = 2.0 * (1.0 - (FLECHA / radio).min(1.0)).acos();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a lo sumo, unos miles
    let n = (g.abs() / paso).ceil().max(1.0) as u32;
    (1..n)
        .map(|k| {
            let f = f64::from(k) / f64::from(n);
            let (s, c) = (inicio + g * f).sin_cos();
            [m[0] + cy + radio * s, m[1] + cx + radio * c, z[0] + f * (z[1] - z[0])]
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use super::*;

    fn p(codigo: &str, norte: f64, este: f64, cota: f64) -> Punto<'_> {
        Punto {
            codigo,
            lugar: [norte, este, cota],
        }
    }

    fn numeros(l: &Linea) -> Vec<usize> {
        l.vertices.iter().filter_map(|v| v.punto).collect()
    }

    /// Una calle medida por secciones, un pozo que se cierra y árboles sueltos.
    #[test]
    fn un_levantamiento_codificado_da_su_croquis() {
        let v = [
            p("BC1 I", 0.0, 0.0, 1.0),
            p("EJE1", 0.0, 4.0, 1.1),
            p("bc2", 0.0, 8.0, 1.0),
            p("ARBOL", 3.0, 12.0, 1.0),
            p("BC2", 10.0, 8.0, 1.0),
            p("EJE1", 10.0, 4.0, 1.1),
            p("BC1", 10.0, 0.0, 1.0),
            p("POZO I", 20.0, 0.0, 1.0),
            p("POZO", 20.0, 2.0, 1.0),
            p("POZO C", 22.0, 1.0, 1.0),
            p("ARBOL", 5.0, 12.0, 1.0),
            p("BC1.F VER1", 20.0, 0.5, 1.0),
            p("BC1", 30.0, 0.0, 1.0),
            p("BC1", 40.0, 0.0, 1.0),
            p("", 1.0, 1.0, 1.0),
        ];
        let c = Controles::default();
        let cs = codigos(&v, &c);
        let lineales: Vec<&str> = cs
            .iter()
            .filter(|c| c.parece_linea)
            .map(|c| c.nombre.as_str())
            .collect();
        assert_eq!(lineales, ["BC", "EJE", "POZO", "VER"]);
        assert_eq!(
            cs[0],
            Codigo {
                nombre: "ARBOL".into(),
                puntos: 2,
                parece_linea: false
            }
        );
        let (l, avisos) = lineas(&v, &c, |n| n != "ARBOL");
        let dibujo: Vec<_> = l.iter().map(|l| (l.codigo.as_str(), numeros(l), l.cerrada)).collect();
        assert_eq!(
            dibujo,
            [
                ("BC", vec![0, 6, 11], false),
                ("EJE", vec![1, 5], false),
                ("BC", vec![2, 4], false),
                ("POZO", vec![7, 8, 9], true),
                ("BC", vec![12, 13], false),
            ]
        );
        assert_eq!(avisos, ["VER1: tiene pocos puntos para una línea (1)."]);
    }

    #[test]
    fn un_arco_sigue_la_circunferencia() {
        // Cuarto de vuelta de 10 m de radio en coordenadas UTM, y sigue recto.
        let (n, e, r2) = (7_240_000.0, 435_000.0, 10.0 * 0.5_f64.sqrt());
        let v = [
            p("CO1 I", n - 5.0, e + 10.0, 100.0),
            p("CO1", n, e + 10.0, 100.0),
            p("CO1 A", n + r2, e + r2, 101.0),
            p("CO1 F", n + 10.0, e, 102.0),
        ];
        let (l, avisos) = lineas(&v, &Controles::default(), |_| true);
        assert!(avisos.is_empty());
        let vs = &l[0].vertices;
        assert_eq!(numeros(&l[0]), [0, 1, 2, 3]);
        let radio = |q: &Vertice| (q.lugar[0] - n).hypot(q.lugar[1] - e);
        assert!(vs[1..].iter().all(|q| (radio(q) - 10.0).abs() < 1e-6));
        let largo: f64 = (vs[1..].windows(2))
            .map(|w| (w[0].lugar[0] - w[1].lugar[0]).hypot(w[0].lugar[1] - w[1].lugar[1]))
            .sum();
        assert!((largo - 10.0 * TAU / 4.0).abs() < 0.03, "{largo}");
        // La cota crece pareja con el arco: 2 m en un cuarto de vuelta.
        for q in &vs[1..] {
            let a = (q.lugar[0] - n).atan2(q.lugar[1] - e);
            assert!((q.lugar[2] - (100.0 + 2.0 * a / (TAU / 4.0))).abs() < 1e-6);
        }
    }

    #[test]
    fn un_circulo_se_cierra_con_arco() {
        let v = [
            p("T I", 0.0, 1.0, 5.0),
            p("T A", 1.0, 0.0, 5.0),
            p("T", 0.0, -1.0, 5.0),
            p("T A C", -1.0, 0.0, 5.0),
        ];
        let (l, _) = lineas(&v, &Controles::default(), |_| true);
        assert!(l[0].cerrada);
        assert!(
            l[0].vertices
                .iter()
                .all(|q| (q.lugar[0].hypot(q.lugar[1]) - 1.0).abs() < 1e-9)
        );
        let area: f64 = (0..l[0].vertices.len())
            .map(|i| {
                let [a, b] = [i, (i + 1) % l[0].vertices.len()].map(|i| l[0].vertices[i].lugar);
                (a[1] * b[0] - b[1] * a[0]) / 2.0
            })
            .sum();
        assert!((area.abs() - TAU / 2.0).abs() < 0.05, "{area}");
    }

    #[test]
    fn casos_raros() {
        let c = Controles::default();
        // Un arco sin final, uno al principio, y tres puntos en línea recta.
        let v = [p("X I", 0.0, 0.0, 0.0), p("X", 0.0, 5.0, 0.0), p("X A", 0.0, 9.0, 0.0)];
        assert_eq!(
            lineas(&v, &c, |_| true).1,
            ["X: el arco no tiene un punto después y queda recto."]
        );
        let v = [p("X A", 0.0, 0.0, 0.0), p("X A", 0.0, 5.0, 0.0), p("X", 0.0, 9.0, 0.0)];
        assert_eq!(lineas(&v, &c, |_| true).0[0].vertices.len(), 3);
        // «C» sola es un código: el control siempre va después. «12» no se parte.
        let v = [p("C", 0.0, 0.0, 0.0), p("C C", 0.0, 1.0, 0.0), p("12", 0.0, 1.0, 0.0)];
        assert_eq!(
            codigos(&v, &c).iter().map(|c| c.nombre.as_str()).collect::<Vec<_>>(),
            ["12", "C"]
        );
        // Un control vacío no convierte nada.
        let nada = Controles {
            arco: String::new(),
            ..c
        };
        assert_eq!(codigos(&[p("BC A", 0.0, 0.0, 0.0)], &nada).len(), 2);
    }
}
