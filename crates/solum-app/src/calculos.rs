// SPDX-License-Identifier: GPL-3.0-or-later
//! Panel de cálculos con puntos: distancia, radiación, intersecciones y cotas entre dos puntos.

use anahi_cogo::{
    Angular, distancia_y_distancia, en_cota, entre, inversa, radiar, rumbo, rumbo_y_distancia, rumbo_y_rumbo,
};
use anahi_formato::{PuntoLeido, texto};
use anahi_proyecto::{Proyecto, sistema};
use eframe::egui::{ComboBox, RichText, TextEdit, Ui};

use crate::config;
use crate::controles::{dato, etiqueta};
use crate::estilo::{Tema, media, num};

const ANGULOS: &str = "angulos.txt";

#[derive(Clone, Copy, PartialEq)]
enum Cual {
    Distancia,
    Radiar,
    RumboRumbo,
    RumboDistancia,
    DistanciaDistancia,
    Entre,
    EnCota,
}

impl Cual {
    const TODOS: [(Self, &'static str); 7] = [
        (Self::Distancia, "Distancia y rumbo"),
        (Self::Radiar, "Punto por acimut y distancia"),
        (Self::RumboRumbo, "Cruce de dos acimutes"),
        (Self::RumboDistancia, "Cruce de acimut y distancia"),
        (Self::DistanciaDistancia, "Cruce de dos distancias"),
        (Self::Entre, "Cota en un lugar entre dos puntos"),
        (Self::EnCota, "Lugar de una cota entre dos puntos"),
    ];
}

/// Datos como se escriben. Los que un cálculo no usa quedan para el siguiente.
pub struct Calculos {
    cual: Cual,
    puntos: [String; 2],
    /// Cuál de los dos toma el próximo punto que se toque en la planta.
    turno: usize,
    acimutes: [String; 2],
    distancias: [String; 2],
    desnivel: String,
    cota: String,
    /// Cota del punto nuevo, si no se quiere la del terreno.
    cota_nueva: String,
    nombre: String,
    angular: Angular,
}

/// Lo que da el panel en cada cuadro.
#[derive(Default)]
pub struct Salida {
    pub agregar: Option<PuntoLeido>,
    /// Para dibujar en la planta, en coordenadas locales.
    pub trazos: Vec<Vec<[f64; 2]>>,
}

impl Calculos {
    pub fn nuevo() -> Self {
        let guardado = config::leer(ANGULOS);
        let angular = (Angular::TODOS.iter()).find(|(_, n)| guardado.as_deref().map(str::trim) == Some(n));
        Self {
            cual: Cual::Distancia,
            puntos: Default::default(),
            turno: 0,
            acimutes: Default::default(),
            distancias: Default::default(),
            desnivel: String::new(),
            cota: String::new(),
            cota_nueva: String::new(),
            nombre: String::new(),
            angular: angular.map_or(Angular::default(), |(a, _)| *a),
        }
    }

    /// Un punto que se tocó en la planta o en la tabla.
    pub fn tomar(&mut self, p: &Proyecto, i: usize) {
        self.puntos[self.turno].clone_from(&p.fichas[i].nombre);
        self.turno = if self.cual == Cual::Radiar { 0 } else { 1 - self.turno };
    }

    pub fn mostrar(&mut self, ui: &mut Ui, t: &Tema, p: &Proyecto) -> Salida {
        ComboBox::from_id_salt("calculo")
            .width(ui.available_width() - 8.0)
            .selected_text(Cual::TODOS.iter().find(|(c, _)| *c == self.cual).map_or("", |(_, n)| n))
            .show_ui(ui, |ui| {
                for (c, n) in Cual::TODOS {
                    ui.selectable_value(&mut self.cual, c, n);
                }
            });
        if self.cual == Cual::Radiar {
            self.turno = 0;
        }
        let nota = "Escribí el nombre de cada punto o tocalo en la planta.";
        ui.label(RichText::new(nota).color(t.texto_3));
        let (con_acimut, con_distancia) = match self.cual {
            Cual::Distancia | Cual::EnCota => ([false; 2], [false; 2]),
            Cual::Radiar => ([true, false], [true, false]),
            Cual::RumboRumbo => ([true; 2], [false; 2]),
            Cual::RumboDistancia => ([true, false], [false, true]),
            Cual::DistanciaDistancia => ([false; 2], [true; 2]),
            Cual::Entre => ([false; 2], [true, false]),
        };
        let mut l: [Option<[f64; 3]>; 2] = [None; 2];
        for k in 0..if self.cual == Cual::Radiar { 1 } else { 2 } {
            let rotulo = ["Desde", "Hasta"][k];
            let rotulo = match self.cual {
                Cual::RumboRumbo | Cual::RumboDistancia | Cual::DistanciaDistancia => ["Punto 1", "Punto 2"][k],
                _ => rotulo,
            };
            let r = escribir(ui, t, rotulo, &mut self.puntos[k], "");
            if r.has_focus() {
                self.turno = k;
            }
            let nombre = self.puntos[k].trim();
            let i = (!nombre.is_empty()).then(|| p.fichas.iter().position(|f| f.nombre == nombre));
            match i {
                Some(Some(i)) => l[k] = Some([p.fichas[i].norte, p.fichas[i].este, p.fichas[i].cota]),
                Some(None) => aviso(ui, t, "No hay ningún punto con ese nombre."),
                None => {}
            }
            if con_acimut[k] {
                escribir(ui, t, "Acimut", &mut self.acimutes[k], "45 30 20 o N 45 30 E");
            }
            if con_distancia[k] {
                escribir(ui, t, "Distancia", &mut self.distancias[k], "metros");
            }
        }
        match self.cual {
            Cual::Radiar => drop(escribir(ui, t, "Desnivel", &mut self.desnivel, "si lo mediste")),
            Cual::EnCota => drop(escribir(ui, t, "Cota buscada", &mut self.cota, "metros")),
            _ => {}
        }
        if con_acimut[0] || self.cual == Cual::Distancia {
            let antes = self.angular;
            ui.horizontal(|ui| {
                etiqueta(ui, t, "Ángulos en");
                let nombre = Angular::TODOS.iter().find(|(a, _)| *a == self.angular);
                ComboBox::from_id_salt("angulos")
                    .width(150.0)
                    .selected_text(nombre.map_or("", |(_, n)| n))
                    .show_ui(ui, |ui| {
                        for (a, n) in Angular::TODOS {
                            ui.selectable_value(&mut self.angular, a, n);
                        }
                    });
            });
            if antes != self.angular {
                let nombre = Angular::TODOS.iter().find(|(a, _)| *a == self.angular);
                // Si no se puede guardar, la próxima vez se elige de nuevo.
                let _ = config::escribir(ANGULOS, nombre.map_or("", |(_, n)| n));
            }
        }
        ui.add_space(6.0);
        let local = |q: [f64; 2]| [q[1] - p.origen[0], q[0] - p.origen[1]];
        let desde = l.map(|q| q.map(|q| local([q[0], q[1]])));
        if self.cual == Cual::Distancia {
            let [Some(a), Some(b)] = l else {
                return Salida::default();
            };
            self.distancia(ui, t, p, a, b);
            return Salida {
                trazos: vec![desde.into_iter().flatten().collect()],
                agregar: None,
            };
        }
        let (puntos, vacio) = self.calcular(l);
        let Some(puntos) = puntos else { return Salida::default() };
        if puntos.is_empty() {
            aviso(ui, t, vacio);
        }
        let mut s = Salida::default();
        for (k, q) in puntos.iter().enumerate() {
            let lugar = [q.0[0], q.0[1]];
            s.trazos.extend(desde.iter().flatten().map(|d| vec![*d, local(lugar)]));
            ui.label(
                RichText::new(if puntos.len() == 1 {
                    "Punto nuevo".to_owned()
                } else {
                    format!("Punto nuevo, opción {}", k + 1)
                })
                .font(media(12.0))
                .color(t.texto_3),
            );
            dato(ui, t, "Norte", &num(lugar[0], 3));
            dato(ui, t, "Este", &num(lugar[1], 3));
            let [x, y] = local(lugar);
            let terreno = p.tin.cota(x, y);
            if let Some(z) = q.1 {
                dato(ui, t, "Cota", &num(z, 3));
            }
            match terreno {
                Some(z) => dato(ui, t, "Terreno ahí", &num(z, 3)),
                None => dato(ui, t, "Terreno ahí", "Fuera del levantamiento"),
            }
            let cota = numero(&self.cota_nueva).or(q.1).or(terreno);
            let nombre = match self.nombre.trim() {
                "" => p.nombre_libre(),
                n => n.to_owned(),
            };
            let boton = eframe::egui::Button::new(format!("Agregar como {nombre}"));
            if ui.add_enabled(cota.is_some(), boton).clicked()
                && let Some(cota) = cota
            {
                self.nombre.clear();
                self.cota_nueva.clear();
                s.agregar = Some(PuntoLeido {
                    linea: 0,
                    nombre,
                    // Al décimo de milímetro: lo que sobra es ruido de la cuenta.
                    norte: (lugar[0] * 1e4).round() / 1e4,
                    este: (lugar[1] * 1e4).round() / 1e4,
                    cota: (cota * 1e4).round() / 1e4,
                    codigo: String::new(),
                });
            }
            ui.add_space(4.0);
        }
        if !puntos.is_empty() {
            escribir(ui, t, "Nombre", &mut self.nombre, &p.nombre_libre());
            escribir(ui, t, "Otra cota", &mut self.cota_nueva, "opcional");
        }
        s
    }

    fn distancia(&self, ui: &mut Ui, t: &Tema, p: &Proyecto, a: [f64; 3], b: [f64; 3]) {
        let i = inversa(a, b);
        let m = |v: f64| format!("{} m", num(v, 3));
        dato(ui, t, "En planta", &m(i.distancia));
        dato(ui, t, "Desnivel", &m(i.desnivel));
        dato(ui, t, "Inclinada", &m(i.inclinada));
        if let Some(q) = i.pendiente {
            dato(ui, t, "Pendiente", &format!("{} %", num(q * 100.0, 2)));
        }
        if let Some(a) = i.acimut {
            dato(ui, t, "Acimut", &self.angular.texto(a));
            dato(ui, t, "Rumbo", &rumbo(a));
        }
        let plana = |q: [f64; 3]| anahi_coord::Plana {
            norte: q[0],
            este: q[1],
        };
        let altura = f64::midpoint(a[2], b[2]);
        let real = sistema::utm(&p.sistema).and_then(|u| anahi_coord::a_terreno(u, plana(a), plana(b), altura).ok());
        if let Some(d) = real {
            dato(ui, t, "Con cinta", &m(d));
        }
    }

    /// Los puntos que salen, con su cota si el cálculo la da, y qué decir si no sale ninguno.
    /// `None` mientras falten datos.
    #[allow(clippy::type_complexity)]
    fn calcular(&self, [a, b]: [Option<[f64; 3]>; 2]) -> (Option<Vec<([f64; 2], Option<f64>)>>, &'static str) {
        let az = |k: usize| self.angular.leer(&self.acimutes[k]);
        let d = |k: usize| numero(&self.distancias[k]).filter(|d| *d > 0.0);
        let plano = |q: [f64; 3]| [q[0], q[1]];
        let sin_cota = |v: Vec<[f64; 2]>| v.into_iter().map(|q| (q, None)).collect();
        let con_cota = |v: Option<[f64; 3]>| v.into_iter().map(|q| (plano(q), Some(q[2]))).collect();
        let r = || {
            let a = a?;
            Some(match self.cual {
                Cual::Radiar => {
                    let cota = numero(&self.desnivel).map(|h| a[2] + h);
                    vec![(radiar(plano(a), az(0)?, d(0)?), cota)]
                }
                Cual::RumboRumbo => sin_cota(rumbo_y_rumbo(plano(a), az(0)?, plano(b?), az(1)?).into_iter().collect()),
                Cual::RumboDistancia => sin_cota(rumbo_y_distancia(plano(a), az(0)?, plano(b?), d(1)?)),
                Cual::DistanciaDistancia => sin_cota(distancia_y_distancia(plano(a), d(0)?, plano(b?), d(1)?)),
                Cual::Entre => con_cota(entre(a, b?, d(0)?)),
                Cual::EnCota => con_cota(en_cota(a, b?, numero(&self.cota)?)),
                Cual::Distancia => return None,
            })
        };
        let vacio = match self.cual {
            Cual::RumboRumbo => "Las dos direcciones son paralelas: no se cruzan.",
            Cual::RumboDistancia => "Esa recta no pasa tan cerca del segundo punto.",
            Cual::DistanciaDistancia => "Con esas distancias los dos círculos no se tocan.",
            Cual::EnCota => "Entre esos puntos no se pasa por esa cota.",
            _ => "Los dos puntos están en el mismo lugar.",
        };
        (r(), vacio)
    }
}

/// Con coma o con punto decimal.
fn numero(s: &str) -> Option<f64> {
    let s = s.trim().trim_end_matches(['m', ' ']);
    texto::numero(s, true)
        .or_else(|| s.parse().ok())
        .filter(|v: &f64| v.is_finite())
}

fn escribir(ui: &mut Ui, t: &Tema, nombre: &str, v: &mut String, ayuda: &str) -> eframe::egui::Response {
    ui.horizontal(|ui| {
        etiqueta(ui, t, nombre);
        ui.add(TextEdit::singleline(v).hint_text(ayuda).desired_width(150.0))
    })
    .inner
}

fn aviso(ui: &mut Ui, t: &Tema, texto: &str) {
    ui.label(RichText::new(texto).color(t.corte));
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use super::*;

    #[test]
    fn de_lo_escrito_al_punto() {
        let mut c = Calculos::nuevo();
        c.angular = Angular::Sexagesimal;
        c.cual = Cual::Radiar;
        let a = Some([7_200_000.0, 440_000.0, 100.0]);
        assert!(c.calcular([a, None]).0.is_none());
        c.acimutes[0] = "N 90 E".to_owned();
        c.distancias[0] = "1.250,5 m".to_owned();
        c.desnivel = "-0,25".to_owned();
        let v = c.calcular([a, None]).0.unwrap();
        assert!((v[0].0[1] - 441_250.5).abs() < 1e-6 && v[0].1 == Some(99.75), "{v:?}");
        c.cual = Cual::DistanciaDistancia;
        c.distancias = ["10".to_owned(), "10".to_owned()];
        let b = |e: f64| Some([7_200_000.0, 440_000.0 + e, 100.0]);
        assert_eq!(c.calcular([a, b(12.0)]).0.unwrap().len(), 2);
        assert_eq!(c.calcular([a, b(30.0)]).0.unwrap().len(), 0);
    }
}
