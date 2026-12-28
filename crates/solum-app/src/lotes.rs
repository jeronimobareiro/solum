// SPDX-License-Identifier: GPL-3.0-or-later
//! Los lotes: sus propiedades y su dibujo en la planta.

use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;

use eframe::egui::{self, Align2, Color32, Galley, Painter, Pos2, Rect, RichText, Shape, Stroke, Ui, pos2, vec2};

use anahi_cogo::Poligonal;
use anahi_formato::slm::Clase;
use anahi_parcelas::{self as parcelas, Reparto};
use anahi_proyecto::lotes::Lotes;
use anahi_proyecto::{Proyecto, titulo};

use crate::controles::{CAMPO, ancho_de_texto, avisos, dato, etiqueta, plegable};
use crate::estilo::{Tema, corto, letra, media, num, semi};
use crate::medidas::{ALTO, Medida, libre};
use crate::trazo::Que;
use crate::ventana::numero;

/// Lo que se pide desde las propiedades de un lote.
pub enum Pedido {
    /// Los lotes como quedan, y cuál se elige.
    Poner(Lotes, usize),
    Rechazo(String),
    Dibujar(Que),
    /// Las parcelas de otro programa.
    Traer,
    /// Llevar la planta a un lugar.
    Mirar([f64; 2]),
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
    /// Se está cargando un terreno por sus rumbos y distancias.
    pub titulo: Option<Titulo>,
}

/// Lo escrito para cargar un terreno como está en su título.
pub struct Titulo {
    texto: String,
    /// Norte y este del primer vértice.
    pub desde: [f64; 2],
    /// Se suma a todos los rumbos: la declinación, si son magnéticos.
    giro: f64,
    repartir: bool,
}

impl Titulo {
    fn nuevo(p: &Proyecto) -> Self {
        let [x, y] = p.centro();
        let redondo = |v: f64| (v * 100.0).round() / 100.0;
        Self {
            texto: String::new(),
            desde: [redondo(p.origen[1] + y), redondo(p.origen[0] + x)],
            giro: 0.0,
            repartir: true,
        }
    }

    fn poligonal(&self) -> (Option<Poligonal>, Vec<String>) {
        let (mut lados, errores) = titulo::leer(&self.texto);
        lados.iter_mut().for_each(|l| l.0 += self.giro);
        (Poligonal::nueva(self.desde, &lados, self.repartir), errores)
    }

    /// En coordenadas locales.
    fn borde(&self, p: &Proyecto, l: &Poligonal) -> Vec<[f64; 2]> {
        l.vertices
            .iter()
            .map(|[n, e]| [e - p.origen[0], n - p.origen[1]])
            .collect()
    }

    /// El borde cerrado, para verlo en la planta mientras se escribe.
    pub fn vista(&self, p: &Proyecto) -> Vec<Vec<[f64; 2]>> {
        let Some(l) = self.poligonal().0 else { return Vec::new() };
        let mut v = self.borde(p, &l);
        v.extend(v.first().copied());
        vec![v]
    }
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
            titulo: None,
        }
    }
}

pub fn parrafo(ui: &mut Ui, texto: impl Into<String>, color: Color32) {
    ui.scope(|ui| {
        ui.set_max_width(ancho_de_texto(ui));
        ui.label(RichText::new(texto).color(color));
    });
}

fn campo(ui: &mut Ui, t: &Tema, nombre: &str, v: &mut f64, unidad: &str, rango: std::ops::RangeInclusive<f64>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size = vec2(CAMPO - 14.0, 26.0);
        etiqueta(ui, t, nombre);
        let campo = numero(v, 0.5).range(rango).suffix(unidad);
        ui.add(campo.custom_formatter(|n, _| num(n, 2)));
    });
}

/// Lo que se ve cuando todavía no hay ningún lote.
pub fn empezar(ui: &mut Ui, t: &Tema, p: &Proyecto, panel: &mut Panel, rechazo: Option<&str>) -> Option<Pedido> {
    if panel.titulo.is_some() {
        return cargar(ui, t, p, panel, rechazo);
    }
    let mut pedido = None;
    avisos(ui, t, rechazo);
    parrafo(ui, "Todavía no hay ningún terreno para dividir.", t.texto_2);
    if ui.button("Dibujar el terreno").clicked() {
        pedido = Some(Pedido::Dibujar(Que::Lote));
    }
    boton_de_titulo(ui, p, panel);
    pedido = pedido.or(boton_de_traer(ui));
    pedido = pedido.or(contornos(ui, p));
    let nota = "Marcás el borde del terreno o de la manzana y después lo dividís con líneas, o pedís un loteo con frente y superficie mínimos. Los linderos son compartidos: la suma de los lotes es siempre la del terreno.";
    parrafo(ui, nota, t.texto_3);
    pedido
}

fn boton_de_traer(ui: &mut Ui) -> Option<Pedido> {
    (ui.button("Traer de otro programa…"))
        .on_hover_text("Las parcelas de un SHP, un ZIP con SHP, un GeoJSON, un KML o KMZ de Google Earth, o un LandXML")
        .clicked()
        .then_some(Pedido::Traer)
}

fn boton_de_titulo(ui: &mut Ui, p: &Proyecto, panel: &mut Panel) {
    if (ui.button("Cargar rumbos y distancias"))
        .on_hover_text("El terreno como está descripto en su título o en el informe pericial")
        .clicked()
    {
        panel.titulo = Some(Titulo::nuevo(p));
    }
}

/// Un terreno por el rumbo y la distancia de cada lado.
fn cargar(ui: &mut Ui, t: &Tema, p: &Proyecto, panel: &mut Panel, rechazo: Option<&str>) -> Option<Pedido> {
    let q = panel.titulo.as_mut()?;
    let mut pedido = None;
    avisos(ui, t, rechazo);
    parrafo(ui, "Escribí o pegá un lado por renglón:", t.texto_2);
    let ejemplo = "N 45°30'20\" E  35,20\nS 44°29'40\" E  80,00\n…";
    ui.add(
        egui::TextEdit::multiline(&mut q.texto)
            .desired_rows(6)
            .desired_width(ancho_de_texto(ui) - 10.0)
            .hint_text(ejemplo),
    );
    let (l, errores) = q.poligonal();
    for e in errores.iter().take(4) {
        parrafo(ui, format!("{e}."), t.corte);
    }
    if errores.len() > 4 {
        parrafo(ui, format!("Y {} renglones más.", errores.len() - 4), t.corte);
    }
    if let Some(l) = &l {
        let superficie = parcelas::area(&q.borde(p, l)).abs();
        dato(ui, t, "Superficie", &format!("{} m²", num(superficie, 2)));
        dato(ui, t, "Perímetro", &format!("{} m", num(l.perimetro, 2)));
        if let Some((acimut, d)) = l.lado_que_falta() {
            let falta = format!(
                "Los lados no cierran. Solum agrega el que falta: {}, {} m. Si el título lo trae, revisá los demás.",
                anahi_cogo::rumbo(acimut),
                num(d, 2)
            );
            parrafo(ui, falta, t.corte);
        } else {
            let error = l.error();
            dato(ui, t, "Error de cierre", &format!("{} m", num(error, 3)));
            // Por debajo del milímetro es redondeo.
            if error >= 1e-3 {
                dato(ui, t, "Precisión", &format!("1:{}", num(l.perimetro / error, 0)));
            }
            ui.checkbox(&mut q.repartir, "Repartir el error")
                .on_hover_text("Entre todos los lados, según su largo. Si no, lo absorbe el último");
        }
    }
    ui.add_space(6.0);
    ui.label(
        RichText::new("Comienzo del primer lado")
            .font(media(12.0))
            .color(t.texto_3),
    );
    let [norte, este] = &mut q.desde;
    campo(ui, t, "Norte", norte, " m", f64::MIN..=f64::MAX);
    campo(ui, t, "Este", este, " m", f64::MIN..=f64::MAX);
    if ui.button("Marcarlo en la planta").clicked() {
        pedido = Some(Pedido::Dibujar(Que::Comienzo));
    }
    campo(ui, t, "Giro", &mut q.giro, "°", -180.0..=180.0);
    let nota = "El giro se suma a todos los rumbos. Si son magnéticos, es la declinación: negativa hacia el oeste.";
    parrafo(ui, nota, t.texto_3);
    ui.add_space(4.0);
    let mut cerrar = false;
    ui.horizontal(|ui| {
        let listo = l.as_ref().filter(|_| errores.is_empty());
        if ui
            .add_enabled(listo.is_some(), egui::Button::new("Agregar el terreno"))
            .clicked()
            && let Some(l) = listo
        {
            let mut lotes = Lotes::clone(&p.lotes);
            pedido = Some(match lotes.agregar(&q.borde(p, l)) {
                Ok(k) => {
                    cerrar = true;
                    Pedido::Poner(lotes, k)
                }
                Err(e) => Pedido::Rechazo(e),
            });
        }
        if let Some(l) = &l
            && ui
                .button("Ver")
                .on_hover_text("Lleva la planta hasta el terreno")
                .clicked()
        {
            pedido = Some(Pedido::Mirar(parcelas::centro(&q.borde(p, l))));
        }
        cerrar |= ui.button("Cancelar").clicked();
    });
    if cerrar {
        panel.titulo = None;
    }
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
    if panel.titulo.is_some() {
        return cargar(ui, t, p, panel, rechazo);
    }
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
    avisos(ui, t, rechazo);
    let (mut dividir, mut otro, mut traer) = (false, false, None);
    let resumen = format!("{} m²", num(area, 2));
    plegable(ui, t, "Datos del lote", "Datos del lote", resumen, true, |ui| {
        let mut nombre = p.lotes.nombres[k].clone();
        ui.horizontal(|ui| {
            etiqueta(ui, t, "Nombre");
            let campo = egui::TextEdit::singleline(&mut nombre).char_limit(40);
            if ui.add(campo.desired_width(130.0)).changed() {
                hacer(&|l| {
                    l.nombres[k].clone_from(&nombre);
                    Ok(k)
                });
            }
        });
        dato(ui, t, "Superficie", &format!("{} m²", num(area, 2)));
        dato(ui, t, "Perímetro", &format!("{} m", num(red.perimetro(k), 2)));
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
    });

    let resumen = match panel.lado {
        Some(i) => format!("{} lados, elegido el {}", lados.len(), i + 1),
        None => format!("{} lados", lados.len()),
    };
    plegable(ui, t, "Linderos", "Linderos", resumen, true, |ui| {
        egui::Grid::new("linderos")
            .num_columns(3)
            .spacing([14.0, 2.0])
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
        // El lado puede haber cambiado recién, en la lista de arriba.
        let Some((i, j)) = panel.lado.and_then(|i| Some((i, lados.get(i)?.vecino?))) else {
            return;
        };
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
    });

    let q = &panel.pedido;
    let resumen = format!("Frente {} m, área {} m²", corto(q.frente), corto(q.area));
    plegable(ui, t, "Lotear", "Lotear", resumen, true, |ui| {
        let Some(i) = panel.lado else {
            let nota = "Elegí un lado, acá o en la planta, para lotear con ese frente, correrlo o unir los dos lotes que separa.";
            parrafo(ui, nota, t.texto_3);
            return;
        };
        parrafo(ui, format!("Con frente al lado {}.", i + 1), t.texto_2);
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
    });

    let resumen = "Dibujarlos, cargarlos o traerlos";
    plegable(ui, t, "Más terrenos", "Más terrenos", resumen, false, |ui| {
        otro = ui.button("Dibujar otro terreno").clicked();
        boton_de_titulo(ui, p, panel);
        traer = boton_de_traer(ui);
    });
    ui.add_space(6.0);
    let nota = "En la planta, arrastrá un vértice para moverlo con todos los lotes que lo usan, o el medio de un lado para quebrarlo. Clic derecho saca un vértice.";
    parrafo(ui, nota, t.texto_3);
    if dividir {
        pedido = Some(Pedido::Dibujar(Que::Division));
    } else if otro {
        pedido = Some(Pedido::Dibujar(Que::Lote));
    }
    pedido.or(traer)
}

/// El lote de cerca, con lo que se pide para lotearlo escrito encima y cómo quedaría. Tocar un lado lo elige.
pub fn plano(ui: &mut Ui, t: &Tema, p: &Proyecto, k: usize, panel: &mut Panel) -> Option<Pedido> {
    let (r, resp) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click());
    let g = ui.painter_at(r);
    let red = &p.lotes.red;
    let (v, lados) = (red.poligono(k), red.lados(k));
    if v.is_empty() || r.width() < 260.0 || r.height() < 130.0 {
        return None;
    }
    let (a, b) = anahi_proyecto::extremos(&v);
    let (medio, lado) = (
        [0, 1].map(|i| f64::midpoint(a[i], b[i])),
        [0, 1].map(|i| (b[i] - a[i]).max(0.1)),
    );
    let zona = Rect::from_min_max(r.min + vec2(8.0, 40.0), r.max - vec2(8.0, 8.0));
    let escala = (f64::from(zona.width() - 210.0) / lado[0]).min(f64::from(zona.height() - 70.0) / lado[1]);
    let xy = |q: [f64; 2]| {
        let d = [0, 1].map(|i| ((q[i] - medio[i]) * escala) as f32);
        zona.center() + vec2(d[0], -d[1])
    };
    let elegido = panel.lado.filter(|i| *i < lados.len());
    let prueba = elegido.map(|i| {
        let mut l = Lotes::clone(&p.lotes);
        l.lotear(k, i, &panel.pedido).map(|n| (l, n))
    });
    dibujar(&g, t, p, &xy, Some((k, elegido)), &rotulos(&g, r, t, p, &xy, None));
    if let Some(Ok((l, _))) = &prueba {
        // Solo las divisiones nuevas: las que pasan por adentro del lote.
        for [a, b] in l.red.bordes().into_iter().map(|b| b.map(|i| l.red.vertices[i])) {
            let medio = [0, 1].map(|i| f64::midpoint(a[i], b[i]));
            if lados.iter().any(|q| a_lado(xy(medio), xy(q.desde), xy(q.hasta)) < 0.5) || red.en(medio) != Some(k) {
                continue;
            }
            g.extend(Shape::dashed_line(
                &[xy(a), xy(b)],
                Stroke::new(1.6, t.acento),
                5.0,
                3.0,
            ));
        }
    }
    if resp.clicked()
        && let Some(m) = resp.interact_pointer_pos()
    {
        let cerca = |l: &parcelas::Lado| a_lado(m, xy(l.desde), xy(l.hasta)) < 10.0;
        panel.lado = lados.iter().position(cerca);
    }
    let renglon = pos2(r.left() + 14.0, r.top() + 20.0);
    let decir = |s: &str, color| g.text(renglon, Align2::LEFT_CENTER, s, letra(12.0), color).right() + 12.0;
    let (Some(i), Some(prueba)) = (elegido, prueba) else {
        decir("Tocá el lado que da a la calle para lotear.", t.texto_2);
        return None;
    };
    let mut pedido = None;
    match prueba {
        Ok((l, n)) => {
            let texto = if n == 1 {
                "Sale 1 lote".to_owned()
            } else {
                format!("Salen {n} lotes")
            };
            let x = decir(&texto, t.texto);
            let caja = Rect::from_min_size(pos2(x, r.top() + 7.0), vec2(74.0, 26.0));
            let base = egui::UiBuilder::new()
                .scope_id(egui::Id::unique("lotear en el dibujo"))
                .max_rect(caja);
            if ui
                .scope_builder(base, |ui| ui.put(caja, egui::Button::new("Lotear")))
                .inner
                .clicked()
            {
                pedido = Some(Pedido::Poner(l, k));
            }
        }
        Err(e) => {
            decir(&e, t.corte);
        }
    }

    let calle = &lados[i];
    let centro_real = parcelas::centro(&v);
    let [desde, hasta, centro] = [calle.desde, calle.hasta, centro_real].map(xy);
    let largo = (hasta - desde).normalized();
    let mitad = desde.lerp(hasta, 0.5);
    // Para adentro del lote.
    let adentro = vec2(-largo.y, largo.x);
    let adentro = if adentro.dot(centro - mitad) < 0.0 {
        -adentro
    } else {
        adentro
    };
    let hondo = (panel.pedido.fondo.unwrap_or(lado[1]) * escala) as f32;
    let hondo = hondo.min(2.0 * (centro - mitad).dot(adentro).abs());
    let ancho = 88.0;
    // Separados del lado según para dónde mira: un campo es más ancho que alto.
    let afuera = |d: egui::Vec2| d * (d.x.abs() * ancho / 2.0 + d.y.abs() * ALTO / 2.0 + 8.0);
    let mut ocupado = Vec::new();
    let mut poner = |ui: &mut Ui, c: Pos2, id: &'static str, campo: Medida, v: &mut f64| {
        if let Some(r) = libre(Rect::from_center_size(c, vec2(ancho, ALTO)), &ocupado, zona) {
            ocupado.push(r);
            campo.poner(ui, t, ("lote", id), r, v);
        }
    };
    let campo = Medida::metros("Frente mínimo", 1.0..=1.0e5, 0.5);
    poner(ui, mitad + afuera(-adentro), "frente", campo, &mut panel.pedido.frente);
    if panel.pedido.fondo.is_some() {
        let campo = Medida::metros("Fondo", 1.0..=1.0e5, 0.5);
        // Del costado que no tiene un vecino, si hay uno.
        let libre_al_lado = |c: [f64; 2], hacia: f64| {
            let d = [0, 1].map(|i| (calle.hasta[i] - calle.desde[i]) / calle.largo().max(1e-6));
            let al_medio = [0, 1].map(|i| centro_real[i] - f64::midpoint(calle.desde[i], calle.hasta[i]));
            red.en([0, 1].map(|i| c[i] + al_medio[i] + hacia * d[i])).is_none()
        };
        let (punta, hacia) = if !libre_al_lado(calle.hasta, 1.0) && libre_al_lado(calle.desde, -1.0) {
            (desde, -largo)
        } else {
            (hasta, largo)
        };
        let lugar = punta + adentro * (hondo / 2.0) + afuera(hacia);
        poner(ui, lugar, "fondo", campo, &mut panel.fondo);
        panel.pedido.fondo = Some(panel.fondo);
    }
    let campo = Medida {
        unidad: " m²",
        ..Medida::metros("Área mínima", 0.0..=1.0e9, 5.0)
    };
    poner(
        ui,
        mitad + adentro * (hondo * 0.75),
        "área",
        campo,
        &mut panel.pedido.area,
    );
    pedido
}

/// Distancia de un punto a un segmento, en píxeles.
fn a_lado(m: Pos2, a: Pos2, b: Pos2) -> f32 {
    let d = b - a;
    let f = ((m - a).dot(d) / d.length_sq().max(1e-6)).clamp(0.0, 1.0);
    m.distance(a + d * f)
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
