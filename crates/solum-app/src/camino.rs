// SPDX-License-Identifier: GPL-3.0-or-later
//! Un eje de camino: sus propiedades y su dibujo en la planta.

use eframe::egui::{self, Align2, Color32, DragValue, Painter, Pos2, Rect, RichText, Shape, Stroke, Ui, vec2};

use anahi_eje::{Cara, Clase, Eje};
use anahi_formato::slm;
use anahi_proyecto::Proyecto;
use anahi_proyecto::ejes::Trazado;
use anahi_proyecto::norma::{self, Categoria, Relieve};

use crate::controles::{CAMPO, Resumen, ancho_de_texto, avisos, dato, etiqueta, plegable};
use crate::estilo::{Tema, corto, letra, media, num, semi};
use crate::planta::mezcla;
use crate::ventana::numero;

/// Lo que se pide desde las propiedades de un eje.
pub enum Pedido {
    Ejes(Vec<slm::Eje>),
    Borrar(usize),
}

/// Campo de progresiva para una distancia sobre el eje: acepta `0+120,5` y `120,5`.
pub fn progresiva<'a>(t: &'a Trazado, s: &'a mut f64) -> DragValue<'a> {
    DragValue::new(s)
        .speed(0.5)
        .custom_formatter(|s, _| t.escrita(s, 2))
        .custom_parser(|v| t.progresivas.distancias(anahi_eje::leer(v)?).first().copied())
}

fn chico(ui: &mut Ui, v: DragValue) -> bool {
    ui.add_sized(vec2(78.0, 24.0), v).changed()
}

fn parrafo(ui: &mut Ui, texto: impl Into<String>, color: Color32) {
    ui.scope(|ui| {
        ui.set_max_width(ancho_de_texto(ui));
        ui.label(RichText::new(texto).color(color));
    });
}

fn campo(ui: &mut Ui, t: &Tema, nombre: &str, v: &mut f64, unidad: &str, rango: std::ops::RangeInclusive<f64>) -> bool {
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size = vec2(CAMPO - 14.0, 26.0);
        etiqueta(ui, t, nombre);
        let campo = numero(v, 0.5).range(rango).suffix(unidad);
        ui.add(campo.custom_formatter(|n, _| num(n, 2))).changed()
    })
    .inner
}

fn titulos(ui: &mut Ui, t: &Tema, v: &[&str]) {
    for s in v {
        ui.label(RichText::new(*s).size(11.0).color(t.texto_3));
    }
    ui.end_row();
}

fn resumen_de_curvas(e: &slm::Eje) -> String {
    match e.vertices.len() {
        0..=2 => "Es una recta".to_owned(),
        n => {
            let con = e.vertices.iter().filter(|v| v.radio > 0.0).count();
            format!("{} vértices, {con} con curva", n - 2)
        }
    }
}

fn resumen_de_rasante(e: &slm::Eje) -> String {
    let g: Vec<f64> = (e.rasante.windows(2))
        .map(|w| (w[1].cota - w[0].cota) / (w[1].distancia - w[0].distancia).max(1e-6) * 100.0)
        .collect();
    let n = e.rasante.len();
    match g[..] {
        [] => "Sin definir".to_owned(),
        [a] => format!("{n} vértices, {} %", num(a, 2)),
        [a, b] => format!("{n} vértices, {} % y {} %", num(a, 2), num(b, 2)),
        _ => {
            let (a, b) = (g.iter()).fold((f64::MAX, f64::MIN), |(a, b), g| (a.min(*g), b.max(*g)));
            format!("{n} vértices, entre {} % y {} %", num(a, 2), num(b, 2))
        }
    }
}

fn resumen_de_tipo(s: &slm::SeccionTipo) -> String {
    let [i, d] = [&s.izquierda, &s.derecha].map(|v| v.iter().map(|p| p.ancho).sum::<f64>());
    let ancho = if (i - d).abs() < 1e-9 {
        format!("{} m por lado", num(d, 2))
    } else {
        format!("{} m a la izquierda y {} m a la derecha", num(i, 2), num(d, 2))
    };
    match s.capas.len() {
        0 => ancho,
        1 => format!("{ancho}, 1 capa"),
        n => format!("{ancho}, {n} capas"),
    }
}

fn resumen_de_taludes(s: &slm::SeccionTipo) -> String {
    let muros = if s.muro_corte.is_some() || s.muro_relleno.is_some() {
        ", con muros"
    } else {
        ""
    };
    format!(
        "Corte {} : 1, relleno {} : 1{muros}",
        corto(s.talud_corte),
        corto(s.talud_relleno)
    )
}

fn resumen_de_limites(e: &slm::Eje, trazado: &Trazado) -> Resumen {
    if e.diseno.is_none() {
        return "Sin definir".into();
    }
    let n = trazado.faltas().count();
    Resumen {
        texto: match n {
            0 if trazado.controles.is_empty() => "Sin nada que controlar".to_owned(),
            0 => "Cumple todos los límites".to_owned(),
            1 => "1 límite no cumple".to_owned(),
            n => format!("{n} límites no cumplen"),
        },
        mal: n > 0,
    }
}

pub fn editar(ui: &mut Ui, t: &Tema, p: &Proyecto, k: usize, rechazo: Option<&str>) -> Option<Pedido> {
    let mut lista = p.ejes.clone();
    let (e, trazado) = (lista.get_mut(k)?, p.trazados.get(k)?);
    let mut pedido = None;
    let nota = |ui: &mut Ui, s: &str| {
        parrafo(ui, s, t.texto_3);
    };
    avisos(
        ui,
        t,
        rechazo.into_iter().chain(trazado.avisos.iter().map(String::as_str)),
    );
    let mut cambio = false;

    let resumen = resumen_de_curvas(e);
    plegable(ui, t, "Curvas en planta", "Curvas en planta", resumen, false, |ui| {
        ui.horizontal(|ui| {
            etiqueta(ui, t, "Nombre");
            let campo = egui::TextEdit::singleline(&mut e.nombre).char_limit(40);
            cambio |= ui.add(campo.desired_width(130.0)).changed();
        });
        dato(ui, t, "Largo", &format!("{} m", num(trazado.eje.largo(), 3)));
        if e.vertices.len() < 3 {
            nota(ui, "Es una recta. Arrastrá el medio del eje para agregarle un vértice.");
        } else {
            cambio |= curvas(ui, t, e);
        }
    });

    let resumen = resumen_de_rasante(e);
    plegable(ui, t, "Rasante", "Rasante", resumen, true, |ui| {
        cambio |= rasante(ui, t, p, k, e, trazado);
    });

    let resumen = (e.tipo.as_ref()).map_or_else(|| "Sin definir".to_owned(), resumen_de_tipo);
    plegable(ui, t, "Sección tipo", "Sección tipo", resumen, true, |ui| {
        cambio |= seccion_tipo(ui, t, e, trazado);
        if e.tipo.is_some() {
            cambio |= guias(ui, t, p, k, e, trazado);
            if ui.button("Quitar la sección tipo").clicked() {
                e.tipo = None;
                cambio = true;
            }
        }
    });

    if let Some(s) = &mut e.tipo {
        let resumen = resumen_de_taludes(s);
        plegable(ui, t, "Taludes y muros", "Taludes y muros", resumen, false, |ui| {
            cambio |= taludes(ui, t, s, trazado, !p.plataformas.is_empty());
        });
    }

    if e.vertices.len() > 2 {
        let mayor = |v: &mut dyn Iterator<Item = f64>| v.fold(0.0, f64::max);
        let resumen = match (&e.peralte, &trazado.peralte) {
            (None, _) => "Sin definir".to_owned(),
            (_, None) => "Ninguna curva lo necesita".to_owned(),
            (_, Some(q)) => format!(
                "Hasta {} %",
                num(mayor(&mut q.curvas.iter().map(|c| c.peralte * 100.0)), 1)
            ),
        };
        plegable(ui, t, "Peralte", "Peralte", resumen, false, |ui| {
            cambio |= peralte(ui, t, e, trazado);
        });
        let resumen = match (&e.sobreancho, &trazado.sobreancho) {
            (None, _) => "Sin definir".to_owned(),
            (_, None) => "Ninguna curva lo necesita".to_owned(),
            (_, Some(q)) => format!("Hasta {} m", num(mayor(&mut q.curvas.iter().map(|c| c.ancho)), 2)),
        };
        plegable(ui, t, "Sobreancho", "Sobreancho", resumen, false, |ui| {
            cambio |= sobreancho(ui, t, e, trazado);
        });
    }

    let resumen = resumen_de_limites(e, trazado);
    plegable(
        ui,
        t,
        "Controles de diseño",
        "Controles de diseño",
        resumen,
        false,
        |ui| {
            cambio |= limites(ui, t, e, trazado);
        },
    );

    let mut resumen = format!("Cada {} m", corto(e.secciones.cada));
    if !e.bordes.is_empty() {
        resumen += &format!(", {} bordes", e.bordes.len());
    }
    plegable(
        ui,
        t,
        "Secciones y bordes",
        "Secciones y bordes",
        resumen,
        false,
        |ui| {
            let s = &mut e.secciones;
            cambio |= campo(ui, t, "Cada", &mut s.cada, " m", 0.5..=1000.0);
            cambio |= campo(ui, t, "A la izquierda", &mut s.izquierda, " m", 0.5..=500.0);
            cambio |= campo(ui, t, "A la derecha", &mut s.derecha, " m", 0.5..=500.0);
            if !p.plataformas.is_empty() && trazado.camino.is_none() {
                let v = trazado.total.prismoidal;
                dato(ui, t, "Corte", &format!("{} m³", num(v[0], 1)));
                dato(ui, t, "Relleno", &format!("{} m³", num(v[1], 1)));
                nota(
                    ui,
                    "Entre el terreno y las plataformas, dentro del ancho de las secciones.",
                );
            }
            ui.add_space(6.0);
            ui.label(RichText::new("Bordes").font(media(12.0)).color(t.texto_3));
            cambio |= bordes(ui, t, e, trazado);
        },
    );

    let resumen = format!("Desde {}", trazado.escrita(0.0, 2));
    plegable(ui, t, "Progresivas", "Progresivas", resumen, false, |ui| {
        cambio |= progresivas(ui, t, e, trazado);
    });
    let resumen = format!("{} vértices", e.vertices.len());
    plegable(ui, t, "Coordenadas", "Coordenadas", resumen, false, |ui| {
        nota(
            ui,
            "En la planta, arrastrá un vértice para moverlo o el medio de un lado para agregar uno. Clic derecho lo borra.",
        );
        for (i, v) in e.vertices.iter_mut().enumerate() {
            for (nombre, c) in [("N", &mut v.norte), ("E", &mut v.este)] {
                cambio |= campo(ui, t, &format!("{nombre} {}", i + 1), c, " m", f64::MIN..=f64::MAX);
            }
        }
    });
    ui.add_space(8.0);
    if ui.button("Borrar (Supr)").clicked() {
        pedido = Some(Pedido::Borrar(k));
    }
    if cambio {
        pedido = Some(Pedido::Ejes(lista));
    }
    pedido
}

/// Los campos de la curva de un vértice, al lado de ese vértice en la planta.
pub fn tarjeta(ui: &mut Ui, t: &Tema, p: &Proyecto, k: usize, i: usize, vertice: Pos2) -> Option<Vec<slm::Eje>> {
    let mut lista = p.ejes.clone();
    let v = lista.get_mut(k)?.vertices.get_mut(i)?;
    let zona = ui.max_rect().shrink(10.0);
    let r = Rect::from_min_size(vertice + vec2(26.0, -30.0), vec2(212.0, 140.0));
    // Si no entra a la derecha, del otro lado: nunca encima de su vértice.
    let r = if r.right() > zona.right() {
        r.translate(vec2(-r.width() - 52.0, 0.0))
    } else {
        r
    };
    if !zona.contains(vertice) {
        return None;
    }
    let r = crate::medidas::adentro(r, zona);
    // Tapa a la planta: tocar la tarjeta no elige lo que hay abajo.
    ui.interact(
        r,
        egui::Id::unique("tarjeta de la curva"),
        egui::Sense::click_and_drag(),
    );
    ui.painter()
        .rect(r, 7.0, t.panel, Stroke::new(1.0, t.acento), egui::StrokeKind::Inside);
    let base = egui::UiBuilder::new()
        .scope_id(egui::Id::unique(("campos de la curva", k, i)))
        .max_rect(r.shrink2(vec2(12.0, 8.0)));
    let cambio = ui.scope_builder(base, |ui| {
        ui.label(RichText::new(format!("Vértice {}", i + 1)).font(semi(13.0)));
        let [entrada, salida] = &mut v.clotoides;
        let mut cambio = false;
        for (nombre, v, paso, tope) in [
            ("Radio", &mut v.radio, 1.0, 1.0e5),
            ("Clot. entrada", entrada, 0.5, 5000.0),
            ("Clot. salida", salida, 0.5, 5000.0),
        ] {
            ui.horizontal(|ui| {
                let (q, _) = ui.allocate_exact_size(vec2(92.0, 24.0), egui::Sense::hover());
                let lugar = q.left_center();
                ui.painter()
                    .text(lugar, Align2::LEFT_CENTER, nombre, letra(13.0), t.texto_2);
                let campo = numero(v, paso)
                    .range(0.0..=tope)
                    .suffix(" m")
                    .update_while_editing(false);
                let campo = campo.custom_formatter(|n, _| num(n, 2));
                cambio |= ui.add_sized(vec2(88.0, 24.0), campo).changed();
            });
        }
        cambio
    });
    cambio.inner.then_some(lista)
}

/// Radio y clotoides de cada vértice que tiene curva.
fn curvas(ui: &mut Ui, t: &Tema, e: &mut slm::Eje) -> bool {
    let mut cambio = false;
    let ultimo = e.vertices.len() - 1;
    let puros: Vec<anahi_eje::Vertice> = (e.vertices.iter())
        .map(|v| anahi_eje::Vertice {
            punto: [v.este, v.norte],
            radio: v.radio,
            clotoides: v.clotoides,
        })
        .collect();
    let mut empalmes = Vec::new();
    egui::Grid::new("curvas")
        .num_columns(4)
        .spacing([6.0, 4.0])
        .show(ui, |ui| {
            titulos(ui, t, &["V", "Radio", "Clot. entrada", "Clot. salida"]);
            for i in 1..ultimo {
                let v = &mut e.vertices[i];
                ui.label(format!("{}", i + 1));
                let dos = |n: f64, _: std::ops::RangeInclusive<usize>| num(n, 2);
                cambio |= chico(ui, numero(&mut v.radio, 1.0).range(0.0..=1.0e5).custom_formatter(dos));
                for c in &mut v.clotoides {
                    cambio |= chico(ui, numero(c, 0.5).range(0.0..=5000.0).custom_formatter(dos));
                }
                ui.end_row();
                if i >= 2 && puros[i - 1].radio > 0.0 && v.clotoides[0] == 0.0 && puros[i - 1].clotoides[1] == 0.0 {
                    empalmes.extend(Eje::radio_de_empalme(&puros, i).map(|r| (i, r)));
                }
            }
        });
    for (i, r) in empalmes.into_iter().filter(|(i, r)| (puros[*i].radio - r).abs() > 1e-6) {
        let texto = format!("Unir la curva {} con la {}: radio {}", i, i + 1, num(r, 2));
        if ui
            .button(texto)
            .on_hover_text("Forma una curva compuesta: una empieza justo donde termina la otra, sin recta en el medio.")
            .clicked()
        {
            e.vertices[i].radio = r;
            cambio = true;
        }
    }
    cambio
}

fn rasante(ui: &mut Ui, t: &Tema, p: &Proyecto, k: usize, e: &mut slm::Eje, trazado: &Trazado) -> bool {
    let mut cambio = false;
    if e.rasante.is_empty() {
        let ayuda = "Sigue al terreno con pocos quiebres. Después la ajustás arrastrando sus vértices en el perfil.";
        if ui.button("Proponer una rasante").on_hover_text(ayuda).clicked()
            && let Some(v) = p.rasante_propuesta(k)
        {
            e.rasante = v;
            cambio = true;
        }
        return cambio;
    }
    let ultimo = e.rasante.len() - 1;
    let mut quitar = None;
    egui::Grid::new("rasante")
        .num_columns(4)
        .spacing([6.0, 4.0])
        .show(ui, |ui| {
            titulos(ui, t, &["Progresiva", "Cota", "Largo curva", ""]);
            for (i, v) in e.rasante.iter_mut().enumerate() {
                cambio |= chico(ui, progresiva(trazado, &mut v.distancia));
                let dos = |n: f64, _: std::ops::RangeInclusive<usize>| num(n, 2);
                cambio |= chico(ui, numero(&mut v.cota, 0.01).custom_formatter(dos));
                if i == 0 || i == ultimo {
                    ui.label("");
                } else {
                    cambio |= chico(ui, numero(&mut v.largo, 1.0).range(0.0..=5000.0).custom_formatter(dos));
                }
                if ultimo > 1 && ui.button("×").on_hover_text("Quitar este vértice").clicked() {
                    quitar = Some(i);
                }
                ui.end_row();
            }
        });
    if let Some(i) = quitar {
        e.rasante.remove(i);
        // Los extremos no llevan curva.
        let n = e.rasante.len() - 1;
        (e.rasante[0].largo, e.rasante[n].largo) = (0.0, 0.0);
        cambio = true;
    }
    for c in trazado.rasante.iter().flat_map(|r| r.curvas()) {
        let [a, b] = c.pendientes.map(|g| num(g * 100.0, 2));
        let tipo = if c.convexa() { "cresta" } else { "hondonada" };
        let texto = format!("V{}: {a} % a {b} %, {tipo}, K {}", c.quiebre + 1, num(c.k(), 1));
        ui.label(RichText::new(texto).color(t.texto_2));
    }
    ui.label(
        RichText::new("En el perfil: arrastrá un vértice, doble clic agrega uno y clic derecho lo borra.")
            .color(t.texto_3),
    );
    if ui.button("Quitar la rasante").clicked() {
        e.rasante.clear();
        cambio = true;
    }
    cambio
}

/// Medidas de arranque de un camino de dos carriles. Son para editar, no salen de ninguna norma.
fn tipo_inicial(ancho: f64) -> slm::SeccionTipo {
    let parte = |nombre: &str, ancho: f64, pendiente, paquete, solo_corte| slm::Parte {
        nombre: nombre.to_owned(),
        ancho: (ancho * 100.0).round() / 100.0,
        pendiente,
        paquete,
        solo_corte,
        gira: !solo_corte,
    };
    // Si las secciones son angostas, todo se achica parejo y queda lugar para los taludes.
    let k = (ancho / 11.0).min(1.0);
    let lado = vec![
        parte("Calzada", 3.5 * k, -0.02, true, false),
        parte("Banquina", 1.0 * k, -0.04, false, false),
        parte("Cuneta", 0.8 * k, -0.5, false, true),
    ];
    slm::SeccionTipo {
        izquierda: lado.clone(),
        derecha: lado,
        talud_corte: 1.0,
        talud_relleno: 1.5,
        ..slm::SeccionTipo::default()
    }
}

/// Lo que cambia en un talud según su altura.
fn reglas_de_talud(
    ui: &mut Ui,
    t: &Tema,
    que: &str,
    talud: f64,
    bajo: &mut Option<slm::TaludBajo>,
    banqueta: &mut Option<slm::Banqueta>,
) -> bool {
    let mut hay = bajo.is_some();
    let ayuda = "Donde el talud no pasa de esa altura usa esta inclinación, casi siempre más tendida.";
    let casilla = ui.checkbox(&mut hay, format!("Otro talud si el {que} es bajo"));
    let mut cambio = casilla.on_hover_text(ayuda).changed();
    if cambio {
        *bajo = hay.then_some(slm::TaludBajo {
            hasta: 2.0,
            talud: talud + 1.0,
        });
    }
    if let Some(b) = bajo {
        cambio |= campo(ui, t, "Hasta", &mut b.hasta, " m de alto", 0.1..=100.0);
        cambio |= campo(ui, t, "Talud", &mut b.talud, " : 1", 0.05..=20.0);
    }
    let mut hay = banqueta.is_some();
    if ui.checkbox(&mut hay, format!("Banquetas en {que}")).changed() {
        *banqueta = hay.then_some(slm::Banqueta { cada: 5.0, ancho: 2.0 });
        cambio = true;
    }
    if let Some(b) = banqueta {
        cambio |= campo(ui, t, "Cada", &mut b.cada, " m de alto", 0.5..=100.0);
        cambio |= campo(ui, t, "Ancho", &mut b.ancho, " m", 0.1..=100.0);
    }
    cambio
}

fn muro(ui: &mut Ui, t: &Tema, que: &str, m: &mut Option<slm::Muro>) -> bool {
    let mut hay = m.is_some();
    let mut cambio = ui.checkbox(&mut hay, format!("Muro en {que}")).changed();
    if cambio {
        *m = hay.then_some(slm::Muro { limite: 8.0, cara: 0.1 });
    }
    if let Some(m) = m {
        cambio |= campo(ui, t, "Hasta", &mut m.limite, " m del eje", 0.0..=1000.0);
        cambio |= campo(ui, t, "Cara", &mut m.cara, " : 1", 0.01..=1.0);
    }
    cambio
}

/// Un límite que se puede dejar sin controlar.
fn limite(
    ui: &mut Ui,
    t: &Tema,
    nombre: &str,
    v: &mut Option<f64>,
    [de_entrada, escala]: [f64; 2],
    unidad: &str,
) -> bool {
    ui.horizontal(|ui| {
        let mut va = v.is_some();
        ui.set_min_height(26.0);
        let izquierda = ui.cursor().left();
        let hasta = (ancho_de_texto(ui) - 110.0).clamp(158.0, 220.0);
        let mut cambio = ui.checkbox(&mut va, RichText::new(nombre).color(t.texto_2)).changed();
        if cambio {
            *v = va.then_some(de_entrada);
        }
        ui.add_space((izquierda + hasta - ui.cursor().left()).max(0.0));
        if let Some(v) = v {
            let mut visible = *v * escala;
            let campo = numero(&mut visible, 0.5).range(0.0..=1.0e5).suffix(unidad);
            if ui
                .add_sized(vec2(96.0, 24.0), campo.custom_formatter(|n, _| num(n, 2)))
                .changed()
            {
                *v = visible / escala;
                cambio = true;
            }
        }
        cambio
    })
    .inner
}

/// Qué línea dibujada sigue la calzada de cada lado.
fn guias(ui: &mut Ui, t: &Tema, p: &Proyecto, k: usize, e: &mut slm::Eje, trazado: &Trazado) -> bool {
    let mut cambio = false;
    let abierto = egui::CollapsingHeader::new("Seguir una línea").default_open(!e.guias.vacias());
    abierto.show(ui, |ui| {
        parrafo(
            ui,
            "El borde de la calzada va por una línea dibujada, como un cordón o una vereda que ya están.",
            t.texto_3,
        );
        let al_costado = p.lineas_al_costado(k);
        let anchos = trazado.anchos_de_guia();
        for (i, lado) in ["Izquierda", "Derecha"].into_iter().enumerate() {
            let guia = if i == 0 {
                &mut e.guias.izquierda
            } else {
                &mut e.guias.derecha
            };
            let nombre = |(j, d): &(usize, f64)| {
                let clase = match p.lineas[*j].clase {
                    slm::Clase::Breakline => "Breakline",
                    slm::Clase::Contorno => "Contorno",
                    slm::Clase::Hueco => "Hueco",
                };
                format!("{clase} a {} m", num(*d, 1))
            };
            let elegido = match anchos[i] {
                _ if guia.is_empty() => "Ninguna".to_owned(),
                Some([a, b]) => format!("De {} a {} m", num(a, 2), num(b, 2)),
                None => "No está al costado".to_owned(),
            };
            ui.horizontal(|ui| {
                etiqueta(ui, t, lado);
                egui::ComboBox::from_id_salt(("guia", i))
                    .width(130.0)
                    .selected_text(elegido)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(guia.is_empty(), "Ninguna").clicked() && !guia.is_empty() {
                            guia.clear();
                            cambio = true;
                        }
                        for l in &al_costado[i] {
                            let suya = p.como_guia(l.0);
                            if ui.selectable_label(*guia == suya, nombre(l)).clicked() && *guia != suya {
                                *guia = suya;
                                cambio = true;
                            }
                        }
                    });
            });
        }
        if al_costado.iter().all(Vec::is_empty) {
            parrafo(
                ui,
                "No hay líneas dibujadas al costado de este eje, dentro del ancho de las secciones.",
                t.texto_3,
            );
        }
    });
    cambio
}

fn sobreancho(ui: &mut Ui, t: &Tema, e: &mut slm::Eje, trazado: &Trazado) -> bool {
    let nota = |ui: &mut Ui, s: &str| {
        parrafo(ui, s, t.texto_3);
    };
    if e.tipo.is_none() {
        nota(ui, "Primero agregá la sección tipo: lo que se ensancha es su calzada.");
        return false;
    }
    let velocidad = e.diseno.as_ref().map_or(60.0, |d| d.velocidad);
    let Some(s) = &mut e.sobreancho else {
        let ayuda = "Ensancha la calzada del lado de adentro de cada curva, con la tabla del Manual de Carreteras del Paraguay para dos carriles.";
        if ui.button("Ensanchar las curvas").on_hover_text(ayuda).clicked() {
            e.sobreancho = Some(slm::Sobreancho { velocidad, largo: 40.0 });
            return true;
        }
        return false;
    };
    let mut cambio = campo(ui, t, "Velocidad", &mut s.velocidad, " km/h", 20.0..=140.0);
    cambio |= campo(ui, t, "Se gana en", &mut s.largo, " m", 1.0..=200.0);
    if let Some(q) = &trazado.sobreancho {
        egui::Grid::new("sobreanchos")
            .num_columns(4)
            .spacing([6.0, 4.0])
            .show(ui, |ui| {
                titulos(ui, t, &["V", "Sobreancho", "Lado", ""]);
                for c in &q.curvas {
                    let Some(v) = e.vertices.get_mut(c.vertice) else {
                        continue;
                    };
                    ui.label(format!("{}", c.vertice + 1));
                    let mut ancho = c.ancho;
                    let dos = |n: f64, _: std::ops::RangeInclusive<usize>| num(n, 2);
                    let campo = numero(&mut ancho, 0.05)
                        .range(0.0..=20.0)
                        .suffix(" m")
                        .custom_formatter(dos);
                    if chico(ui, campo) {
                        v.sobreancho = Some(ancho);
                        cambio = true;
                    }
                    ui.label(if c.signo > 0.0 { "Derecha" } else { "Izquierda" });
                    if v.sobreancho.is_some()
                        && ui
                            .button("Tabla")
                            .on_hover_text("Volver al sobreancho de la tabla")
                            .clicked()
                    {
                        v.sobreancho = None;
                        cambio = true;
                    }
                    ui.end_row();
                }
            });
    } else {
        nota(
            ui,
            "Con ese ancho de calzada y esa velocidad, ninguna curva necesita sobreancho.",
        );
    }
    if ui.button("Quitar el sobreancho").clicked() {
        e.sobreancho = None;
        cambio = true;
    }
    cambio
}

fn peralte(ui: &mut Ui, t: &Tema, e: &mut slm::Eje, trazado: &Trazado) -> bool {
    let nota = |ui: &mut Ui, s: &str| {
        parrafo(ui, s, t.texto_3);
    };
    let Some(tipo) = &mut e.tipo else {
        nota(ui, "Primero agregá la sección tipo: lo que se inclina es su calzada.");
        return false;
    };
    let velocidad = e.diseno.as_ref().map_or(60.0, |d| d.velocidad);
    let Some(p) = &mut e.peralte else {
        let ayuda =
            "Inclina la calzada en cada curva según su radio, con la tabla del Manual de Carreteras del Paraguay.";
        if ui.button("Peraltar las curvas").on_hover_text(ayuda).clicked() {
            let primaria = velocidad > 80.0 || e.diseno.as_ref().is_some_and(|d| d.norma.contains("primaria"));
            e.peralte = Some(slm::Peralte {
                red: if primaria {
                    slm::Red::Carreteras
                } else {
                    slm::Red::Caminos
                },
                borde: norma::borde(velocidad)[0],
                en_recta: 0.7,
            });
            // En un proyecto viejo ninguna parte dice si gira: giran la calzada y las banquinas.
            if !tipo.izquierda.iter().chain(&tipo.derecha).any(|p| p.gira) {
                for p in tipo.izquierda.iter_mut().chain(&mut tipo.derecha) {
                    p.gira = !p.solo_corte;
                }
            }
            return true;
        }
        return false;
    };
    let mut cambio = false;
    let nombre = |r: slm::Red| match r {
        slm::Red::Caminos => "Tabla de caminos, hasta 7 %",
        slm::Red::Carreteras => "Tabla de carreteras, hasta 8 %",
    };
    egui::ComboBox::from_id_salt("tabla de peralte")
        .width(250.0)
        .selected_text(nombre(p.red))
        .show_ui(ui, |ui| {
            for r in [slm::Red::Caminos, slm::Red::Carreteras] {
                cambio |= ui.selectable_value(&mut p.red, r, nombre(r)).changed();
            }
        });
    let mut borde = p.borde * 100.0;
    if campo(ui, t, "Giro del borde", &mut borde, " %", 0.1..=5.0) {
        p.borde = borde / 100.0;
        cambio = true;
    }
    let Some(q) = &trazado.peralte else {
        nota(
            ui,
            "Ninguna curva necesita peralte, o ninguna parte de la sección tipo gira.",
        );
        if ui.button("Quitar el peralte").clicked() {
            e.peralte = None;
            cambio = true;
        }
        return cambio;
    };
    egui::Grid::new("peraltes")
        .num_columns(4)
        .spacing([6.0, 4.0])
        .show(ui, |ui| {
            titulos(ui, t, &["V", "Peralte", "Completo", ""]);
            for c in &q.curvas {
                let Some(v) = e.vertices.get_mut(c.vertice) else {
                    continue;
                };
                ui.label(format!("{}", c.vertice + 1));
                let mut visible = c.peralte * 100.0;
                let uno = |n: f64, _: std::ops::RangeInclusive<usize>| num(n, 1);
                let campo = numero(&mut visible, 0.1)
                    .range(0.0..=15.0)
                    .suffix(" %")
                    .custom_formatter(uno);
                if chico(ui, campo) {
                    v.peralte = Some(visible / 100.0);
                    cambio = true;
                }
                ui.label(format!("{} m", num(c.completo[1] - c.completo[0], 1)));
                if v.peralte.is_some()
                    && ui
                        .button("Tabla")
                        .on_hover_text("Volver al peralte de la tabla")
                        .clicked()
                {
                    v.peralte = None;
                    cambio = true;
                }
                ui.end_row();
            }
        });
    if ui.button("Quitar el peralte").clicked() {
        e.peralte = None;
        cambio = true;
    }
    cambio
}

/// Elige la categoría, el terreno y la velocidad, y devuelve los límites del manual si se piden.
fn manual(ui: &mut Ui, t: &Tema, en_uso: &str) -> Option<(slm::Diseno, slm::Red)> {
    let id = egui::Id::unique("manual de carreteras");
    let mut q = ui
        .data(|d| d.get_temp(id))
        .unwrap_or((Categoria::Camino, Relieve::Ondulado, 60u32));
    let elegir = |ui: &mut Ui, nombre: &str, visible: &str, opciones: &mut dyn FnMut(&mut Ui)| {
        ui.horizontal(|ui| {
            // La red va sola en su línea: sus nombres son largos.
            let ancho = if nombre == "Red" { 250.0 } else { 148.0 };
            if nombre != "Red" {
                etiqueta(ui, t, nombre);
            }
            let lista = egui::ComboBox::from_id_salt(nombre).width(ancho);
            lista.selected_text(visible).show_ui(ui, |ui| opciones(ui));
        });
    };
    elegir(ui, "Red", q.0.nombre(), &mut |ui| {
        for c in Categoria::TODAS {
            ui.selectable_value(&mut q.0, c, c.nombre());
        }
    });
    if !q.0.velocidades().contains(&q.2) {
        q.2 = 80;
    }
    elegir(ui, "Terreno", q.1.nombre(), &mut |ui| {
        for r in Relieve::TODOS {
            ui.selectable_value(&mut q.1, r, r.nombre());
        }
    });
    elegir(ui, "Velocidad", &format!("{} km/h", q.2), &mut |ui| {
        for v in q.0.velocidades() {
            ui.selectable_value(&mut q.2, *v, format!("{v} km/h"));
        }
    });
    ui.data_mut(|d| d.insert_temp(id, q));
    let ayuda = "Manual de Carreteras del Paraguay, MOPC, revisión 2019, volumen 3.1.";
    let pedido = ui.button("Usar el manual de carreteras").on_hover_text(ayuda).clicked();
    if !en_uso.is_empty() {
        ui.label(RichText::new(format!("En uso: {en_uso}.")).color(t.texto_3));
    }
    if !pedido {
        return None;
    }
    norma::limites(q.0, q.1, q.2).map(|d| (d, q.0.red()))
}

fn limites(ui: &mut Ui, t: &Tema, e: &mut slm::Eje, trazado: &Trazado) -> bool {
    // El radio arranca en el que el eje ya tiene. Los demás son números de arranque, no de una norma.
    let radio = (trazado.eje.tramos().iter().filter(|q| q.clase() == Clase::Arco))
        .map(|q| 1.0 / q.curvatura[0].abs())
        .fold(f64::INFINITY, f64::min);
    let radio = if radio.is_finite() { radio.round() } else { 100.0 };
    let del_manual = manual(ui, t, e.diseno.as_ref().map_or("", |d| &d.norma));
    if let Some((d, red)) = del_manual {
        if let Some(p) = &mut e.peralte {
            (p.red, p.borde) = (red, norma::borde(d.velocidad)[0]);
        }
        e.diseno = Some(d);
        return true;
    }
    let Some(d) = &mut e.diseno else {
        let ayuda = "Radio, clotoides, pendientes y curvas verticales contra los límites que pongas.";
        if ui.button("Escribirlos a mano").on_hover_text(ayuda).clicked() {
            e.diseno = Some(slm::Diseno {
                velocidad: 60.0,
                radio: Some(radio),
                ..slm::Diseno::default()
            });
            return true;
        }
        return false;
    };
    let faltas: Vec<_> = trazado.faltas().collect();
    let demas = (faltas.len() > 8).then(|| format!("Y {} más, en la memoria.", faltas.len() - 8));
    avisos(ui, t, faltas.iter().take(8).map(|c| trazado.explicar(c)).chain(demas));
    let cumple = faltas.is_empty() && !trazado.controles.is_empty();
    let texto = if cumple { "Cumple todos los límites." } else { "" };
    ui.label(RichText::new(texto).color(t.texto_2));
    let antes = d.clone();
    campo(ui, t, "De diseño", &mut d.velocidad, " km/h", 0.0..=200.0);
    limite(ui, t, "Radio mínimo", &mut d.radio, [radio, 1.0], " m");
    limite(ui, t, "Largo de clotoide", &mut d.clotoide, [20.0, 1.0], " m");
    limite(ui, t, "Clotoide, A mínimo", &mut d.clotoide_a, [30.0, 1.0], "");
    ui.checkbox(&mut d.guiado_optico, RichText::new("A entre R/3 y R").color(t.texto_2))
        .on_hover_text("Guiado óptico. Si el radio pasa 1,2 veces el mínimo, pide también medio metro de retranqueo.");
    if d.clotoide.is_some() || d.clotoide_a.is_some() || d.guiado_optico {
        limite(
            ui,
            t,
            "Sin clotoide desde R",
            &mut d.radio_sin_clotoide,
            [radio * 5.0, 1.0],
            " m",
        );
    }
    limite(ui, t, "Pendiente máxima", &mut d.pendiente_maxima, [0.08, 100.0], " %");
    limite(ui, t, "Pendiente mínima", &mut d.pendiente_minima, [0.003, 100.0], " %");
    limite(ui, t, "K en cresta", &mut d.k_convexa, [10.0, 1.0], "");
    limite(ui, t, "K en hondonada", &mut d.k_concava, [10.0, 1.0], "");
    limite(ui, t, "Curva vertical", &mut d.curva_vertical, [20.0, 1.0], " m");
    limite(ui, t, "Distancia de frenado", &mut d.frenado, [70.0, 1.0], " m");
    if e.peralte.is_some() {
        limite(ui, t, "Peralte máximo", &mut d.peralte_maximo, [0.07, 100.0], " %");
        limite(ui, t, "Peralte completo", &mut d.completo_minimo, [15.0, 1.0], " m");
        limite(ui, t, "Giro del borde", &mut d.borde_maximo, [0.013, 100.0], " %");
        limite(ui, t, "Pend. combinada", &mut d.linea_maxima, [0.11, 100.0], " %");
    }
    if *d != antes {
        // Un valor tocado ya no es el de la norma.
        d.norma.clear();
    }
    let mut cambio = *d != antes;
    if ui.button("Quitar los límites").clicked() {
        e.diseno = None;
        cambio = true;
    }
    cambio
}

fn seccion_tipo(ui: &mut Ui, t: &Tema, e: &mut slm::Eje, trazado: &Trazado) -> bool {
    let mut cambio = false;
    let Some(s) = &mut e.tipo else {
        let ayuda =
            "Calzada, banquinas, cunetas y taludes, a la cota de la rasante. Con esto sale el volumen del camino.";
        if ui.button("Agregar la sección tipo").on_hover_text(ayuda).clicked() {
            e.tipo = Some(tipo_inicial(e.secciones.izquierda.min(e.secciones.derecha)));
            return true;
        }
        return false;
    };
    if let Some(c) = &trazado.camino {
        for a in &c.avisos {
            parrafo(ui, a, t.corte);
        }
        let ayuda = "Agrega un vértice a esta rasante en cada unión, a la cota del otro camino.";
        if !c.desniveles.is_empty()
            && ui
                .button("Igualar la rasante en la unión")
                .on_hover_text(ayuda)
                .clicked()
        {
            e.rasante = anahi_proyecto::ejes::pasar_por(&e.rasante, &c.desniveles);
            return true;
        }
    }
    let mut iguales = s.izquierda == s.derecha;
    let id = crate::tipo::separados();
    // Con los dos lados iguales pero separados, no se vuelven a juntar solos.
    let separados = ui.data(|d| d.get_temp(id)).unwrap_or(false);
    iguales &= !separados;
    if ui.checkbox(&mut iguales, "Igual a los dos lados").changed() {
        ui.data_mut(|d| d.insert_temp(id, !iguales));
        if iguales {
            s.izquierda = s.derecha.clone();
            cambio = true;
        }
    }
    if iguales {
        if partes(ui, t, "Del eje hacia afuera", &mut s.derecha) {
            s.izquierda = s.derecha.clone();
            cambio = true;
        }
    } else {
        cambio |= partes(ui, t, "Izquierda, del eje hacia afuera", &mut s.izquierda);
        cambio |= partes(ui, t, "Derecha, del eje hacia afuera", &mut s.derecha);
    }
    ui.label(RichText::new("Capas del paquete, de arriba hacia abajo").color(t.texto_2));
    let mut quitar = None;
    for (i, c) in s.capas.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            cambio |= ui
                .add_sized(
                    vec2(150.0, 24.0),
                    egui::TextEdit::singleline(&mut c.nombre).char_limit(40),
                )
                .changed();
            let dos = |n: f64, _: std::ops::RangeInclusive<usize>| num(n, 2);
            cambio |= chico(
                ui,
                numero(&mut c.espesor, 0.01)
                    .range(0.0..=5.0)
                    .suffix(" m")
                    .custom_formatter(dos),
            );
            if ui.button("×").on_hover_text("Quitar esta capa").clicked() {
                quitar = Some(i);
            }
        });
    }
    if let Some(i) = quitar {
        s.capas.remove(i);
        cambio = true;
    }
    if ui.button("Agregar una capa").clicked() {
        let nombre = ["Carpeta", "Base", "Subbase"]
            .get(s.capas.len())
            .copied()
            .unwrap_or("Capa");
        s.capas.push(slm::Capa {
            nombre: nombre.to_owned(),
            espesor: if s.capas.is_empty() { 0.05 } else { 0.15 },
        });
        cambio = true;
    }
    if let Some(c) = trazado.camino.as_ref().filter(|_| trazado.rasante.is_some()) {
        ui.add_space(6.0);
        ui.label(RichText::new("Volumen").font(media(12.0)).color(t.texto_3));
        let v = c.total.prismoidal;
        dato(ui, t, "Corte", &format!("{} m³", num(v[0], 1)));
        dato(ui, t, "Relleno", &format!("{} m³", num(v[1], 1)));
        for (c, v) in s.capas.iter().zip(&c.capas) {
            dato(ui, t, &c.nombre, &format!("{} m³", num(*v, 1)));
        }
        let nota = "Contra el terreno natural. Donde cruza una plataforma manda el camino, y el total de la obra está en Volúmenes. Donde van las capas se excava hasta debajo de ellas.";
        parrafo(ui, nota, t.texto_3);
    }
    cambio
}

fn taludes(ui: &mut Ui, t: &Tema, s: &mut slm::SeccionTipo, trazado: &Trazado, con_plataformas: bool) -> bool {
    let mut cambio = campo(ui, t, "Talud de corte", &mut s.talud_corte, " : 1", 0.05..=20.0);
    cambio |= campo(ui, t, "De relleno", &mut s.talud_relleno, " : 1", 0.05..=20.0);
    if con_plataformas || s.al_natural {
        ui.horizontal(|ui| {
            etiqueta(ui, t, "Llegan a");
            let opciones = [(false, "Plataformas y terreno"), (true, "Terreno natural")];
            egui::ComboBox::from_id_salt("apoyo-de-taludes")
                .selected_text(opciones[usize::from(s.al_natural)].1)
                .show_ui(ui, |ui| {
                    for (v, texto) in opciones {
                        cambio |= ui.selectable_value(&mut s.al_natural, v, texto).changed();
                    }
                });
        });
    }
    ui.add_space(6.0);
    ui.label(RichText::new("Según la altura").font(media(12.0)).color(t.texto_3));
    let (bajo, banqueta) = (&mut s.corte_bajo, &mut s.banqueta_corte);
    cambio |= reglas_de_talud(ui, t, "corte", s.talud_corte, bajo, banqueta);
    let (bajo, banqueta) = (&mut s.relleno_bajo, &mut s.banqueta_relleno);
    cambio |= reglas_de_talud(ui, t, "relleno", s.talud_relleno, bajo, banqueta);
    ui.add_space(6.0);
    ui.label(RichText::new("Muros").font(media(12.0)).color(t.texto_3));
    let nota = "Donde el talud no entra en el ancho disponible, Solum pone un muro con la altura justa.";
    parrafo(ui, nota, t.texto_3);
    cambio |= muro(ui, t, "corte", &mut s.muro_corte);
    cambio |= muro(ui, t, "relleno", &mut s.muro_relleno);
    for m in trazado.muros() {
        let texto = format!(
            "{}, en {}: de {} a {}, {} m de largo, hasta {} m de alto y {} m² de cara.",
            if m.derecha { "Derecha" } else { "Izquierda" },
            if m.corte { "corte" } else { "relleno" },
            trazado.escrita(m.desde, 0),
            trazado.escrita(m.hasta, 0),
            num(m.largo, 1),
            num(m.alto, 2),
            num(m.superficie, 1)
        );
        parrafo(ui, texto, t.texto_2);
    }
    cambio
}

fn partes(ui: &mut Ui, t: &Tema, titulo: &str, v: &mut Vec<slm::Parte>) -> bool {
    let (mut cambio, mut quitar) = (false, None);
    ui.push_id(titulo, |ui| {
        ui.label(RichText::new(titulo).color(t.texto_2));
        for (i, p) in v.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let nombre = egui::TextEdit::singleline(&mut p.nombre).char_limit(40);
                cambio |= ui.add_sized(vec2(118.0, 24.0), nombre).changed();
                let dos = |n: f64, _: std::ops::RangeInclusive<usize>| num(n, 2);
                let ancho = numero(&mut p.ancho, 0.05)
                    .range(0.0..=200.0)
                    .suffix(" m")
                    .custom_formatter(dos);
                cambio |= ui.add_sized(vec2(72.0, 24.0), ancho).on_hover_text("Ancho").changed();
                let mut por_ciento = p.pendiente * 100.0;
                let uno = |n: f64, _: std::ops::RangeInclusive<usize>| num(n, 1);
                let campo = numero(&mut por_ciento, 0.1)
                    .range(-500.0..=500.0)
                    .suffix(" %")
                    .custom_formatter(uno);
                let ayuda = "Pendiente hacia afuera. Negativa baja.";
                if ui.add_sized(vec2(72.0, 24.0), campo).on_hover_text(ayuda).changed() {
                    p.pendiente = por_ciento / 100.0;
                    cambio = true;
                }
                if ui.button("×").on_hover_text("Quitar esta parte").clicked() {
                    quitar = Some(i);
                }
            });
            ui.horizontal(|ui| {
                cambio |= ui.checkbox(&mut p.paquete, "Con capas").changed();
                cambio |= ui.checkbox(&mut p.solo_corte, "Solo en corte").changed();
                let ayuda = "Gira con el peralte en las curvas.";
                cambio |= ui.checkbox(&mut p.gira, "Gira").on_hover_text(ayuda).changed();
            });
        }
        if ui.button("Agregar una parte").clicked() {
            v.push(slm::Parte {
                nombre: "Vereda".to_owned(),
                ancho: 1.5,
                pendiente: -0.02,
                paquete: false,
                gira: false,
                solo_corte: false,
            });
            cambio = true;
        }
    });
    if let Some(i) = quitar {
        v.remove(i);
        cambio = true;
    }
    cambio
}

fn bordes(ui: &mut Ui, t: &Tema, e: &mut slm::Eje, trazado: &Trazado) -> bool {
    let (mut cambio, mut quitar) = (false, None);
    for (i, b) in e.bordes.iter_mut().enumerate() {
        let derecha = b.desvio >= 0.0;
        let mut ancho = b.desvio.abs();
        ui.horizontal(|ui| {
            let lado = if derecha { "Derecha" } else { "Izquierda" };
            etiqueta(ui, t, lado);
            let dos = |n: f64, _: std::ops::RangeInclusive<usize>| num(n, 2);
            let campo = numero(&mut ancho, 0.05)
                .range(0.01..=500.0)
                .suffix(" m")
                .custom_formatter(dos);
            if ui.add_sized(vec2(76.0, 24.0), campo).changed() {
                b.desvio = if derecha { ancho } else { -ancho };
                cambio = true;
            }
            if ui.button("Quitar").clicked() {
                quitar = Some(i);
            }
        });
        ui.push_id(("borde", i), |ui| {
            let mut fuera = None;
            for (j, q) in b.ensanches.iter_mut().enumerate() {
                ui.indent(j, |ui| {
                    ui.horizontal(|ui| {
                        cambio |= chico(ui, progresiva(trazado, &mut q.desde));
                        ui.label("a");
                        cambio |= chico(ui, progresiva(trazado, &mut q.hasta));
                        if ui.button("×").on_hover_text("Quitar este ensanche").clicked() {
                            fuera = Some(j);
                        }
                    });
                    cambio |= campo(ui, t, "Se ensancha", &mut q.ancho, " m", 0.0..=100.0);
                    cambio |= campo(ui, t, "Transición", &mut q.transicion, " m", 0.0..=1000.0);
                });
            }
            if let Some(j) = fuera {
                b.ensanches.remove(j);
                cambio = true;
            }
            if ui.button("Agregar un ensanche").clicked() {
                // En la primera curva, que es donde suele hacer falta.
                let arco = trazado.eje.tramos().iter().find(|t| t.clase() == Clase::Arco);
                let l = trazado.eje.largo();
                let (desde, hasta) = arco.map_or((l * 0.4, l * 0.6), |a| (a.desde, a.hasta()));
                b.ensanches.push(slm::Ensanche {
                    desde: desde.round(),
                    hasta: hasta.round(),
                    ancho: 0.6,
                    transicion: 10.0,
                });
                cambio = true;
            }
        });
        ui.add_space(4.0);
    }
    if let Some(i) = quitar {
        e.bordes.remove(i);
        cambio = true;
    }
    let ayuda = "Dos líneas que acompañan al eje, como los bordes de una calzada.";
    if ui.button("Agregar un par de bordes").on_hover_text(ayuda).clicked() {
        let d = e.bordes.iter().map(|b| b.desvio.abs()).fold(0.0, f64::max);
        let d = if d == 0.0 { 3.5 } else { d + 1.5 };
        e.bordes.extend([-d, d].map(|desvio| slm::Borde {
            desvio,
            ensanches: Vec::new(),
        }));
        cambio = true;
    }
    cambio
}

fn progresivas(ui: &mut Ui, t: &Tema, e: &mut slm::Eje, trazado: &Trazado) -> bool {
    let mut cambio = campo(ui, t, "Empieza en", &mut e.inicio, " m", -1.0e6..=1.0e7);
    let mut quitar = None;
    for (i, q) in e.ecuaciones.iter_mut().enumerate() {
        ui.label(format!("Cambio de progresiva {}", i + 1));
        cambio |= campo(ui, t, "Se leía", &mut q.atras, " m", -1.0e6..=1.0e7);
        cambio |= campo(ui, t, "Sigue desde", &mut q.adelante, " m", -1.0e6..=1.0e7);
        if ui.button("Quitar").clicked() {
            quitar = Some(i);
        }
    }
    if let Some(i) = quitar {
        e.ecuaciones.remove(i);
        cambio = true;
    }
    let ayuda =
        "Para cuando el kilometraje salta o se repite, por ejemplo al empalmar con un camino que ya está numerado.";
    if ui
        .button("Agregar un cambio de progresiva")
        .on_hover_text(ayuda)
        .clicked()
    {
        let l = trazado.eje.largo();
        let desde = trazado.progresivas.distancias(trazado.progresivas.en(l));
        let ultima = (e.ecuaciones.last())
            .and_then(|q| trazado.progresivas.distancias(q.adelante).last().copied())
            .unwrap_or(0.0);
        let s = f64::midpoint(ultima, desde.last().copied().unwrap_or(l)).round();
        let atras = trazado.progresivas.en(s);
        e.ecuaciones.push(slm::Ecuacion {
            atras,
            adelante: atras + 1000.0,
        });
        cambio = true;
    }
    cambio
}

/// El camino en la planta: el fondo de cada parte, los bordes y los pies de talud.
fn construido(g: &Painter, t: &Tema, trazado: &Trazado, xy: &impl Fn([f64; 2]) -> Pos2) {
    let mut fondo = egui::Mesh::default();
    for (cara, paquete, v) in trazado.malla().0 {
        let color = match cara {
            Cara::Corte | Cara::CorteAlto(_) => mezcla(t.panel, t.corte, 0.14),
            Cara::Relleno | Cara::RellenoAlto(_) => mezcla(t.panel, t.relleno, 0.14),
            Cara::Banqueta(_) => mezcla(t.panel, t.texto_3, 0.08),
            Cara::Muro => t.texto_2,
            Cara::Parte(_) if paquete => mezcla(t.panel, t.texto_3, 0.35),
            Cara::Parte(_) => mezcla(t.panel, t.texto_3, 0.16),
        };
        let k = fondo.vertices.len() as u32;
        for q in v {
            fondo.colored_vertex(xy([q[0], q[1]]), color);
        }
        fondo.add_triangle(k, k + 1, k + 2);
    }
    g.add(Shape::mesh(fondo));
    for (cara, a, b) in trazado.lineas() {
        let s = match cara {
            Cara::Muro => Stroke::new(3.0, t.texto),
            Cara::Corte => Stroke::new(1.6, t.corte),
            Cara::Relleno => Stroke::new(1.6, t.relleno),
            Cara::Parte(_) => Stroke::new(0.9, t.texto_2),
            Cara::CorteAlto(_) | Cara::RellenoAlto(_) | Cara::Banqueta(_) => Stroke::new(0.8, t.texto_3),
        };
        g.line_segment([xy(a), xy(b)], s);
    }
}

/// Punto en pantalla, y hacia dónde avanza el eje ahí.
fn en(t: &Trazado, s: f64, xy: &impl Fn([f64; 2]) -> Pos2) -> Option<(Pos2, egui::Vec2)> {
    let l = t.eje.en(s)?;
    let (sen, cos) = l.acimut.sin_cos();
    Some((xy(l.punto), vec2(sen as f32, -cos as f32)))
}

/// Dibuja el eje con sus bordes y sus progresivas. `marca` es la distancia que se señala en el perfil.
#[allow(clippy::too_many_arguments)]
pub fn dibujar(
    g: &Painter,
    r: Rect,
    t: &Tema,
    trazado: &Trazado,
    nombre: &str,
    xy: &impl Fn([f64; 2]) -> Pos2,
    escala: f64,
    elegido: bool,
    marca: Option<f64>,
    secciones: Option<(slm::Secciones, Option<usize>)>,
) {
    let linea = |v: &[[f64; 2]]| v.iter().map(|q| xy(*q)).collect::<Vec<Pos2>>();
    construido(g, t, trazado, xy);
    for guia in &trazado.guias {
        let v: Vec<Pos2> = guia.iter().map(|q| xy(*q)).collect();
        g.extend(Shape::dashed_line(&v, Stroke::new(2.0, t.texto), 6.0, 5.0));
    }
    for b in &trazado.bordes {
        g.add(Shape::line(linea(b), Stroke::new(1.3, t.texto_2)));
    }
    if let Some((ancho, elegida)) = secciones {
        for (i, s) in trazado.secciones.iter().enumerate() {
            let Some(l) = trazado.eje.en(s.distancia) else { continue };
            let extremos = [xy(l.al_costado(-ancho.izquierda)), xy(l.al_costado(ancho.derecha))];
            if Some(i) == elegida {
                g.line_segment(extremos, Stroke::new(2.0, t.acento));
            } else {
                g.line_segment(extremos, Stroke::new(0.8, t.borde_fuerte));
            }
        }
    }
    // Donde no cumple, una franja ancha por debajo del eje.
    for c in trazado.faltas() {
        let [a, b] = [c.desde, c.hasta].map(|s| s.clamp(0.0, trazado.eje.largo()));
        let pasos = ((b - a) / 5.0).ceil().clamp(1.0, 2000.0) as usize;
        let v: Vec<Pos2> = (0..=pasos)
            .filter_map(|i| trazado.eje.en(a + (b - a) * i as f64 / pasos as f64))
            .map(|l| xy(l.punto))
            .collect();
        if b - a < 0.01 {
            g.extend(
                v.first()
                    .map(|q| Shape::circle_filled(*q, 9.0, t.corte.gamma_multiply(0.45))),
            );
        } else {
            g.add(Shape::line(v, Stroke::new(12.0, t.corte.gamma_multiply(0.35))));
        }
    }
    let v = linea(&trazado.linea);
    let ancho = if elegido { 2.4 } else { 1.8 };
    // Trazo y punto, como se dibuja un eje.
    g.extend(Shape::dashed_line_with_offset(
        &v,
        Stroke::new(ancho, t.acento),
        &[14.0, 2.5],
        &[4.0, 4.0],
        0.0,
    ));
    // Una marca cada tantos metros, y escrita la que entra.
    let paso = [10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 5000.0]
        .into_iter()
        .find(|p| p * escala >= 14.0)
        .unwrap_or(10_000.0);
    let escrito = [1.0, 5.0, 10.0, 50.0].into_iter().find(|k| k * paso * escala >= 90.0);
    for s in trazado.progresivas.redondas(paso) {
        let Some((c, d)) = en(trazado, s, xy) else { continue };
        if !r.expand(60.0).contains(c) {
            continue;
        }
        let n = d.rot90();
        let q = trazado.progresivas.en(s) / (paso * escrito.unwrap_or(100.0));
        let mayor = (q - q.round()).abs() < 1e-6;
        let l = if mayor { 6.0 } else { 3.0 };
        g.line_segment([c - n * l, c + n * l], Stroke::new(1.2, t.acento));
        if mayor {
            rotulo(g, t, c - n * 15.0, d, &trazado.escrita(s, 0), t.acento_texto);
        }
    }
    // Donde la curvatura cambia, si se está editando.
    if elegido {
        for w in trazado.eje.tramos().windows(2) {
            if let Some((c, _)) = en(trazado, w[1].desde, xy) {
                g.circle(c, 2.6, t.panel, Stroke::new(1.3, t.acento));
            }
        }
        for a in trazado.eje.tramos().iter().filter(|a| a.clase() == Clase::Arco) {
            if a.largo * escala > 60.0
                && let Some((c, d)) = en(trazado, a.desde + a.largo / 2.0, xy)
            {
                let texto = format!("R {}", num(1.0 / a.curvatura[0].abs(), 2));
                // Las progresivas van del otro lado.
                rotulo(g, t, c + d.rot90() * 15.0, d, &texto, t.texto_2);
            }
        }
    }
    if let Some((c, d)) = en(trazado, 0.0, xy) {
        g.text(c - d * 12.0, Align2::CENTER_CENTER, nombre, semi(12.0), t.acento_texto);
    }
    if let Some((c, d)) = marca.and_then(|s| en(trazado, s, xy)) {
        g.line_segment([c - d.rot90() * 12.0, c + d.rot90() * 12.0], Stroke::new(1.5, t.acento));
        g.circle(c, 5.0, t.acento, Stroke::new(1.5, t.panel));
    }
}

/// Texto que acompaña la dirección del eje, siempre derecho para leer.
fn rotulo(g: &Painter, t: &Tema, centro: Pos2, d: egui::Vec2, texto: &str, color: Color32) {
    let d = if d.x < 0.0 { -d } else { d };
    let gal = g.layout_no_wrap(texto.to_owned(), letra(11.0), color);
    let m = gal.size() / 2.0;
    g.line_segment(
        [centro - d * (m.x + 2.0), centro + d * (m.x + 2.0)],
        Stroke::new(13.0, t.panel.gamma_multiply(0.85)),
    );
    let esquina = centro - d * m.x + d.rot90() * m.y;
    g.add(egui::epaint::TextShape::new(esquina, gal, color).with_angle(d.angle()));
}
