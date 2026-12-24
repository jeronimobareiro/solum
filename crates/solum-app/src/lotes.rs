// SPDX-License-Identifier: GPL-3.0-or-later
//! Los lotes: sus propiedades y su dibujo en la planta.

use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;

use eframe::egui::{self, Align2, Color32, Galley, Painter, Pos2, Rect, RichText, Shape, Stroke, Ui, vec2};

use anahi_formato::slm::Clase;
use anahi_parcelas::{self as parcelas, Reparto};
use anahi_proyecto::Proyecto;
use anahi_proyecto::lotes::Lotes;

use crate::controles::{dato, etiqueta};
use crate::estilo::{Tema, letra, media, num, semi};
use crate::trazo::Que;
use crate::ventana::numero;

/// Lo que se pide desde las propiedades de un lote.
pub enum Pedido {
    /// Los lotes como quedan, y cuál se elige.
    Poner(Lotes, usize),
    Rechazo(String),
    Dibujar(Que),
}

/// Lo que se va escribiendo en el panel, que no es parte del proyecto.
pub struct Panel {
    /// Lado elegido del lote, contado como en [`parcelas::Red::lados`].
    pub lado: Option<usize>,
    pub pedido: parcelas::Pedido,
    /// Fondo que se usa cuando el pedido lo lleva.
    fondo: f64,
    /// Superficie a la que se lleva el lote corriendo un lindero.
    superficie: f64,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            lado: None,
            pedido: parcelas::Pedido {
                frente: 12.0,
                area: 360.0,
                fondo: Some(30.0),
                angulo: FRAC_PI_2,
                reparto: Reparto::Parejo,
            },
            fondo: 30.0,
            superficie: 360.0,
        }
    }
}

fn parrafo(ui: &mut Ui, texto: impl Into<String>, color: Color32) {
    ui.scope(|ui| {
        ui.set_max_width(250.0);
        ui.label(RichText::new(texto).color(color));
    });
}

fn campo(ui: &mut Ui, t: &Tema, nombre: &str, v: &mut f64, unidad: &str, rango: std::ops::RangeInclusive<f64>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size = vec2(110.0, 26.0);
        etiqueta(ui, t, nombre);
        let campo = numero(v, 0.5).range(rango).suffix(unidad);
        ui.add(campo.custom_formatter(|n, _| num(n, 2)));
    });
}

/// Lo que se ve cuando todavía no hay ningún lote.
pub fn empezar(ui: &mut Ui, t: &Tema, p: &Proyecto, rechazo: Option<&str>) -> Option<Pedido> {
    let mut pedido = None;
    if let Some(r) = rechazo {
        parrafo(ui, r, t.corte);
    }
    parrafo(ui, "Todavía no hay ningún terreno para dividir.", t.texto_2);
    if ui.button("Dibujar el terreno").clicked() {
        pedido = Some(Pedido::Dibujar(Que::Lote));
    }
    pedido = pedido.or(contornos(ui, p));
    let nota = "Marcás el borde del terreno o de la manzana y después lo dividís con líneas, o pedís un loteo con frente y superficie mínimos. Los linderos son compartidos: la suma de los lotes es siempre la del terreno.";
    parrafo(ui, nota, t.texto_3);
    pedido
}

/// Un botón por contorno del levantamiento, para usarlo como terreno.
fn contornos(ui: &mut Ui, p: &Proyecto) -> Option<Pedido> {
    let mut pedido = None;
    let contornos = (p.lineas.iter().zip(&p.trazos)).filter(|(l, _)| l.clase == Clase::Contorno);
    for (i, (_, v)) in contornos.enumerate().take(5) {
        let texto = if i == 0 {
            "Usar el contorno del levantamiento".to_owned()
        } else {
            format!("Usar el contorno {}", i + 1)
        };
        if ui.button(texto).clicked() {
            let borde: Vec<_> = v.iter().map(|(_, q)| [q.x, q.y]).collect();
            let mut l = Lotes::clone(&p.lotes);
            pedido = Some(match l.agregar(&borde) {
                Ok(k) => Pedido::Poner(l, k),
                Err(e) => Pedido::Rechazo(e),
            });
        }
    }
    pedido
}

pub fn editar(
    ui: &mut Ui,
    t: &Tema,
    p: &Proyecto,
    k: usize,
    panel: &mut Panel,
    rechazo: Option<&str>,
) -> Option<Pedido> {
    let red = &p.lotes.red;
    let linderos = p.lotes.linderos(k, p.origen);
    let lados = red.lados(k);
    let area = red.area(k);
    panel.lado = panel.lado.filter(|i| *i < lados.len());
    let mut pedido = None;
    let mut hacer = |cambio: &dyn Fn(&mut Lotes) -> Result<usize, String>| {
        let mut l = Lotes::clone(&p.lotes);
        pedido = Some(match cambio(&mut l) {
            Ok(k) => Pedido::Poner(l, k),
            Err(e) => Pedido::Rechazo(e),
        });
    };
    let grupo = |ui: &mut Ui, s: &str| {
        ui.add_space(6.0);
        ui.label(RichText::new(s).font(media(12.0)).color(t.texto_3));
    };
    if let Some(r) = rechazo {
        parrafo(ui, r, t.corte);
    }
    let mut nombre = p.lotes.nombres[k].clone();
    ui.horizontal(|ui| {
        etiqueta(ui, t, "Nombre");
        let campo = egui::TextEdit::singleline(&mut nombre).char_limit(40);
        if ui.add(campo.desired_width(110.0)).changed() {
            hacer(&|l| {
                l.nombres[k].clone_from(&nombre);
                Ok(k)
            });
        }
    });
    dato(ui, t, "Superficie", &format!("{} m²", num(area, 2)));
    dato(ui, t, "Perímetro", &format!("{} m", num(red.perimetro(k), 2)));
    ui.add_space(2.0);
    let (mut dividir, mut otro) = (false, false);
    ui.horizontal(|ui| {
        dividir = (ui.button("Dividir con una línea"))
            .on_hover_text("Tocá dos lugares: el lote se corta por la recta que los une")
            .clicked();
        if ui.button("Borrar (Supr)").clicked() {
            hacer(&|l| {
                l.borrar(k);
                Ok(0)
            });
        }
    });

    grupo(ui, "Linderos");
    egui::Grid::new("linderos")
        .num_columns(3)
        .spacing([10.0, 2.0])
        .show(ui, |ui| {
            for (i, l) in linderos.iter().enumerate() {
                let elegido = panel.lado == Some(i);
                let texto = format!("{}  {}", i + 1, l.rumbo);
                if ui.selectable_label(elegido, RichText::new(texto).size(12.0)).clicked() {
                    panel.lado = (!elegido).then_some(i);
                }
                ui.label(RichText::new(num(l.distancia, 2)).size(12.0));
                let vecino = l.linda_con.as_deref().unwrap_or("Afuera");
                ui.label(RichText::new(vecino).size(12.0).color(t.texto_3));
                ui.end_row();
            }
        });

    if let Some(i) = panel.lado {
        if let Some(j) = lados[i].vecino {
            grupo(ui, &format!("Lindero {} con {}", i + 1, p.lotes.nombres[j]));
            let suma = area + red.area(j);
            campo(ui, t, "Superficie", &mut panel.superficie, " m²", 0.01..=1.0e9);
            ui.horizontal(|ui| {
                if (ui.button("Correr el lindero"))
                    .on_hover_text("Lo mueve paralelo a sí mismo hasta que este lote mida eso")
                    .clicked()
                {
                    let pedida = panel.superficie;
                    hacer(&|l| l.red.llevar_a(k, lados[i].vertices, pedida).map(|()| k));
                }
                if ui.button("Unir los dos").clicked() {
                    hacer(&|l| l.unir(k, j));
                }
            });
            parrafo(ui, format!("Los dos juntos miden {} m².", num(suma, 2)), t.texto_3);
        }
        grupo(ui, &format!("Lotear con frente al lado {}", i + 1));
        let q = &mut panel.pedido;
        campo(ui, t, "Frente mínimo", &mut q.frente, " m", 1.0..=1.0e5);
        campo(ui, t, "Área mínima", &mut q.area, " m²", 0.0..=1.0e9);
        let mut con_fondo = q.fondo.is_some();
        ui.checkbox(&mut con_fondo, "Con un fondo fijo")
            .on_hover_text("Lo que queda detrás es otro lote, que se puede lotear desde la otra calle");
        if con_fondo {
            campo(ui, t, "Fondo", &mut panel.fondo, " m", 1.0..=1.0e5);
        }
        q.fondo = con_fondo.then_some(panel.fondo);
        let mut grados = q.angulo.to_degrees();
        campo(ui, t, "Ángulo a la calle", &mut grados, "°", 20.0..=160.0);
        q.angulo = grados.to_radians();
        let mut parejo = q.reparto == Reparto::Parejo;
        ui.checkbox(&mut parejo, "Repartir lo que sobra")
            .on_hover_text("Si no, todos salen con lo mínimo y el último se queda con lo que sobra");
        q.reparto = if parejo { Reparto::Parejo } else { Reparto::AlFinal };
        if ui.button("Lotear").clicked() {
            let q = *q;
            hacer(&|l| l.lotear(k, i, &q).map(|_| k));
        }
    } else {
        let nota =
            "Elegí un lado, acá o en la planta, para lotear con ese frente, correrlo o unir los dos lotes que separa.";
        parrafo(ui, nota, t.texto_3);
    }

    grupo(ui, "Más terrenos");
    otro |= ui.button("Dibujar otro terreno").clicked();
    let nota = "En la planta, arrastrá un vértice para moverlo con todos los lotes que lo usan, o el medio de un lado para quebrarlo. Clic derecho saca un vértice.";
    parrafo(ui, nota, t.texto_3);
    if dividir {
        pedido = Some(Pedido::Dibujar(Que::Division));
    } else if otro {
        pedido = Some(Pedido::Dibujar(Que::Lote));
    }
    pedido
}

/// Linderos y sus rótulos. El lote elegido va con fondo, y su lado elegido, más grueso.
pub fn dibujar(
    g: &Painter,
    t: &Tema,
    p: &Proyecto,
    xy: &impl Fn([f64; 2]) -> Pos2,
    elegido: Option<(usize, Option<usize>)>,
    rotulos: &[Rotulo],
) {
    let red = &p.lotes.red;
    let linea = |a: [f64; 2], b: [f64; 2], s: Stroke| {
        g.line_segment([xy(a), xy(b)], s);
    };
    if let Some((k, _)) = elegido {
        // Por triángulos: un lote puede no ser convexo.
        for c in parcelas::triangulos(&red.poligono(k)) {
            let fondo = t.acento.gamma_multiply(0.16);
            g.add(Shape::convex_polygon(c.map(xy).to_vec(), fondo, Stroke::NONE));
        }
    }
    for [a, b] in red.bordes() {
        linea(red.vertices[a], red.vertices[b], Stroke::new(1.5, t.texto));
    }
    if let Some((k, lado)) = elegido {
        for (i, l) in red.lados(k).iter().enumerate() {
            let ancho = if lado == Some(i) { 5.0 } else { 2.2 };
            linea(l.desde, l.hasta, Stroke::new(ancho, t.acento));
        }
    }
    for (lugar, texto, color) in rotulos {
        g.galley(lugar.min, texto.clone(), *color);
    }
}

/// Un texto ya ubicado.
type Rotulo = (Rect, Arc<Galley>, Color32);

/// Nombre y superficie de cada lote donde entran. Se calculan antes que el resto, para que nada se escriba encima.
pub fn rotulos(
    g: &Painter,
    r: Rect,
    t: &Tema,
    p: &Proyecto,
    xy: &impl Fn([f64; 2]) -> Pos2,
    elegido: Option<(usize, Option<usize>)>,
) -> Vec<Rotulo> {
    let red = &p.lotes.red;
    let mut salida = Vec::new();
    for (k, nombre) in p.lotes.nombres.iter().enumerate() {
        let v = red.poligono(k);
        let caja = v.iter().fold(Rect::NOTHING, |c, q| c.union(Rect::from_pos(xy(*q))));
        if !caja.intersects(r) || caja.width() < 34.0 || caja.height() < 20.0 {
            continue;
        }
        let c = xy(parcelas::centro(&v));
        let color = if elegido.is_some_and(|(e, _)| e == k) {
            t.acento_texto
        } else {
            t.texto
        };
        let nombre = g.layout_no_wrap(nombre.clone(), semi(12.0), color);
        if nombre.size().x > caja.width() - 4.0 {
            continue;
        }
        let area = format!("{} m²", num(red.area(k), 2));
        let area = g.layout_no_wrap(area, letra(11.0), t.texto_2);
        let con_area = area.size().x < caja.width() - 4.0 && caja.height() > 38.0;
        let y = if con_area { -8.0 } else { 0.0 };
        let lugar = |y: f32, g: &Galley| Align2::CENTER_CENTER.anchor_size(c + vec2(0.0, y), g.size());
        salida.push((lugar(y, &nombre), nombre, color));
        if con_area {
            salida.push((lugar(8.0, &area), area, t.texto_2));
        }
    }
    salida
}
