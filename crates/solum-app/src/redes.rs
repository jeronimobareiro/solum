// SPDX-License-Identifier: GPL-3.0-or-later
//! Las redes de tuberías: sus propiedades y su dibujo en la planta.

use eframe::egui::{self, Align2, Color32, Painter, Pos2, Rect, RichText, Shape, Stroke, Ui, Vec2, epaint, vec2};

use anahi_proyecto::Proyecto;
use anahi_proyecto::redes::{escribir, nombre_de_clase};
use anahi_redes::{Accesorio, Clase, Criterios, Material, Medida, Red, Tramo};

use crate::controles::{Resumen, avisos, dato, etiqueta, plegable};
use crate::estilo::{Tema, corto, letra, media, num, semi};
use crate::lotes::parrafo;
use crate::ventana::{campo, numero};

/// Lo que se eligió de una red.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Elegido {
    #[default]
    Nada,
    Camara(usize),
    Tubo(usize),
}

pub enum Pedido {
    /// Las redes como quedan, y qué se elige.
    Poner(Vec<Red>, Elegido),
    /// Trazar tubos en la red elegida, o en una nueva de esa clase.
    Trazar(Option<Clase>),
    /// Las redes de otro programa.
    Traer,
    Rechazo(String),
    Elegir(Elegido),
}

/// Lo que se elige en el panel y no es parte del proyecto.
pub struct Panel {
    pub elegido: Elegido,
    /// Con qué tubo se traza por gravedad y a presión.
    medidas: [Medida; 2],
    /// Lo próximo que se trace es una red nueva.
    pub nueva: Option<Clase>,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            elegido: Elegido::Nada,
            medidas: [Material::Pvc.medidas()[1], Material::PvcPresion.medidas()[4]],
            nueva: None,
        }
    }
}

impl Panel {
    pub fn medida(&mut self, c: Clase) -> &mut Medida {
        &mut self.medidas[usize::from(c.a_presion())]
    }
}

const NOTA_TRAZAR: &str = "Marcás las cámaras en el sentido en que corre el agua, o los giros si es a presión, y Solum propone las cotas con la menor excavación.";

pub const TRAER: &str = "Las redes de un LandXML. Tienen que estar en el mismo sistema de coordenadas.";

/// Color de cada clase de red. Ninguno se usa para otra cosa en el mismo dibujo.
pub fn color(t: &Tema, c: Clase) -> Color32 {
    match (c, t.oscuro) {
        (Clase::Pluvial, _) => t.relleno,
        (Clase::Cloacal, false) => Color32::from_rgb(0x6F, 0x4B, 0x9B),
        (Clase::Cloacal, true) => Color32::from_rgb(0xBB, 0x9D, 0xE8),
        (Clase::Agua, false) => Color32::from_rgb(0x2F, 0x7D, 0x4F),
        (Clase::Agua, true) => Color32::from_rgb(0x7F, 0xCB, 0x9C),
        (Clase::Incendio, false) => Color32::from_rgb(0xB0, 0x30, 0x7A),
        (Clase::Incendio, true) => Color32::from_rgb(0xF2, 0x8F, 0xC4),
    }
}

/// «C1 a C2».
pub fn nombre_de_tubo(r: &Red, i: usize) -> String {
    let t = &r.tubos[i];
    format!("{} a {}", r.camaras[t.desde].nombre, r.camaras[t.hasta].nombre)
}

/// Todo lo que no cumple un tubo, con sus choques.
pub fn faltas(p: &Proyecto, red: usize, tubo: usize) -> Vec<String> {
    let v = &p.control_de_redes.revisiones[red].tramos[tubo].faltas;
    v.iter().map(escribir).chain(p.choques_de(red, tubo)).collect()
}

fn con_problema(p: &Proyecto, red: usize, tubo: usize) -> bool {
    let c = &p.control_de_redes;
    !c.revisiones[red].tramos[tubo].faltas.is_empty() || c.choques.iter().any(|c| c.tubos.contains(&[red, tubo]))
}

fn grupo(ui: &mut Ui, t: &Tema, s: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(s).font(media(12.0)).color(t.texto_3));
}

fn elegir_medida(ui: &mut Ui, t: &Tema, id: &str, clase: Clase, m: &mut Medida) -> bool {
    let antes = *m;
    ui.horizontal(|ui| {
        etiqueta(ui, t, "Tubo");
        egui::ComboBox::from_id_salt(id)
            .width(130.0)
            .selected_text(m.nombre())
            .show_ui(ui, |ui| {
                for q in Material::de(clase).iter().flat_map(|m| m.medidas()) {
                    ui.selectable_value(m, q, q.nombre())
                        .on_hover_text(format!("{} mm por adentro", num(q.interior * 1000.0, 1)));
                }
            });
    });
    *m != antes
}

fn nuevas(ui: &mut Ui, t: &Tema, panel: &mut Panel) -> Option<Pedido> {
    let mut pedido = None;
    for (titulo, id, clases) in [
        ("Por gravedad", "tubo por gravedad", [Clase::Cloacal, Clase::Pluvial]),
        ("A presión", "tubo a presión", [Clase::Agua, Clase::Incendio]),
    ] {
        grupo(ui, t, titulo);
        elegir_medida(ui, t, id, clases[0], panel.medida(clases[0]));
        ui.horizontal(|ui| {
            for c in clases {
                if (ui.button(nombre_de_clase(c)))
                    .on_hover_text("Trazar una red nueva")
                    .clicked()
                {
                    pedido = Some(Pedido::Trazar(Some(c)));
                }
            }
        });
    }
    ui.add_space(4.0);
    if ui.button("Traer de un LandXML…").on_hover_text(TRAER).clicked() {
        pedido = Some(Pedido::Traer);
    }
    pedido
}

/// Lo que se ve cuando todavía no hay ninguna red.
pub fn empezar(ui: &mut Ui, t: &Tema, panel: &mut Panel, rechazo: Option<&str>) -> Option<Pedido> {
    avisos(ui, t, rechazo);
    parrafo(ui, "Elegí qué red vas a trazar.", t.texto_2);
    let pedido = nuevas(ui, t, panel);
    parrafo(ui, NOTA_TRAZAR, t.texto_3);
    parrafo(
        ui,
        "Las cotas se controlan contra el terreno terminado, con las plataformas y los caminos.",
        t.texto_3,
    );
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
    let mut r = p.redes[k].clone();
    let revision = &p.control_de_redes.revisiones[k];
    let (mut cambio, mut pedido) = (false, None);
    let presion = r.clase.a_presion();
    avisos(ui, t, rechazo);
    match panel.elegido {
        Elegido::Tubo(i) if i < r.tubos.len() => {
            let titulo = format!("Tubo {}", nombre_de_tubo(&r, i));
            let faltas = faltas(p, k, i);
            let u = &r.tubos[i];
            let resumen = Resumen {
                texto: format!("{}, {} %", u.medida.nombre(), num(r.pendiente(i) * 100.0, 2)),
                mal: !faltas.is_empty(),
            };
            plegable(ui, t, "Tubo", &titulo, resumen, true, |ui| {
                avisos(ui, t, faltas.iter().map(|f| mayuscula(f)));
                cambio |= tubo(ui, t, &mut r, i);
                ui.horizontal(|ui| {
                    if (ui.button("Proponer cotas"))
                        .on_hover_text("Solo las de este tubo: la menor excavación que cumple los límites")
                        .clicked()
                    {
                        match p.con_terminado(|z| r.proponer(&[i], z)) {
                            Ok(()) => cambio = true,
                            Err(e) => pedido = Some(Pedido::Rechazo(e)),
                        }
                    }
                    if !presion
                        && (ui.button("Invertir"))
                            .on_hover_text("Que el agua corra para el otro lado")
                            .clicked()
                    {
                        r.invertir(i);
                        cambio = true;
                    }
                });
            });
            let q = &revision.tramos[i];
            let resumen = match (&q.flujo, presion) {
                (Some(f), _) => format!("{} % lleno, {} m/s", num(f.llenado * 100.0, 0), num(f.velocidad, 2)),
                (None, true) => format!("Zanja de {} m³", num(q.zanja, 1)),
                (None, false) => "Falta el caudal".to_owned(),
            };
            plegable(ui, t, "Cómo trabaja", "Cómo trabaja", resumen, true, |ui| {
                como_trabaja(ui, t, q, presion);
            });
            ui.add_space(6.0);
            if ui.button("Borrar (Supr)").clicked() {
                r.borrar_tubo(i);
                panel.elegido = Elegido::Nada;
                cambio = true;
            }
            ui.add_space(8.0);
        }
        Elegido::Camara(c) if c < r.camaras.len() => {
            let titulo = format!("{} {}", if presion { "Nudo" } else { "Cámara" }, r.camaras[c].nombre);
            let resumen = (r.fondo(c)).map_or_else(|| "Sin tubos".to_owned(), |z| format!("Fondo {}", num(z, 2)));
            plegable(ui, t, "Cámara", &titulo, resumen, true, |ui| {
                cambio |= camara(ui, t, p, &mut r, c, revision.profundidades[c]);
                if presion {
                    cambio |= nudo(ui, t, &mut r, c);
                }
            });
            ui.add_space(6.0);
            if (ui.button("Borrar (Supr)"))
                .on_hover_text("Si es de paso, los dos tubos quedan en uno")
                .clicked()
            {
                r.borrar_camara(c);
                panel.elegido = Elegido::Nada;
                cambio = true;
            }
            ui.add_space(8.0);
        }
        _ => {}
    }

    // Lo elegido se pudo borrar recién: las revisiones son las de antes.
    let suma = |f: fn(&Tramo) -> f64| revision.tramos.iter().map(f).sum::<f64>();
    let malos: Vec<usize> = (0..p.redes[k].tubos.len()).filter(|i| con_problema(p, k, *i)).collect();
    let resumen = Resumen {
        texto: match malos.len() {
            0 => format!("{} tubos, {} m", p.redes[k].tubos.len(), num(suma(|t| t.largo), 2)),
            1 => "1 tubo para corregir".to_owned(),
            n => format!("{n} tubos para corregir"),
        },
        mal: !malos.is_empty(),
    };
    let sola = panel.elegido == Elegido::Nada;
    plegable(ui, t, "Toda la red", "Toda la red", resumen, sola, |ui| {
        cambio |= general(ui, t, &mut r);
        dato(ui, t, "Largo", &format!("{} m", num(suma(|t| t.largo), 2)));
        dato(ui, t, "Zanja", &format!("{} m³", num(suma(|t| t.zanja), 1)));
        dato(
            ui,
            t,
            if presion { "Nudos" } else { "Cámaras" },
            &num(p.redes[k].camaras.len() as f64, 0),
        );
        if malos.is_empty() {
            parrafo(ui, "Todos los tubos cumplen los límites.", t.texto_2);
        } else {
            grupo(ui, t, "Para corregir");
        }
        for i in malos.iter().take(8) {
            let v = faltas(p, k, *i);
            let texto = format!("{}: {}", nombre_de_tubo(&p.redes[k], *i), v.join("; "));
            let texto = RichText::new(texto).size(12.0).color(t.corte);
            let boton = egui::Button::new(texto).frame(false).wrap();
            if ui.add(boton).on_hover_text("Elegir este tubo").clicked() {
                pedido = Some(Pedido::Elegir(Elegido::Tubo(*i)));
            }
        }
        if malos.len() > 8 {
            parrafo(ui, format!("Y {} tubos más, en la tabla.", malos.len() - 8), t.corte);
        }
        if (ui.button("Proponer todas las cotas"))
            .on_hover_text("Cambia las cotas de todos los tubos por las de menor excavación que cumplen los límites")
            .clicked()
        {
            match p.proponer_cotas(&mut r) {
                Ok(()) => cambio = true,
                Err(e) => pedido = Some(Pedido::Rechazo(e)),
            }
        }
    });

    if presion {
        let accesorios = p.resumen_de_red(k).accesorios;
        let n: usize = accesorios.iter().map(|(_, n)| *n).sum();
        plegable(ui, t, "Accesorios", "Accesorios", format!("{n} piezas"), false, |ui| {
            for (nombre, n) in accesorios {
                parrafo(ui, format!("{n} × {nombre}"), t.texto_2);
            }
        });
    }

    let resumen = panel.medida(r.clase).nombre();
    plegable(ui, t, "Seguir la red", "Seguir la red", resumen, true, |ui| {
        elegir_medida(ui, t, "tubo nuevo", r.clase, panel.medida(r.clase));
        if ui.button("Trazar más tubos").clicked() {
            pedido = Some(Pedido::Trazar(None));
        }
        parrafo(
            ui,
            if presion {
                "En la planta, arrastrá un nudo para moverlo. Clic derecho lo saca."
            } else {
                "En la planta, arrastrá una cámara para moverla. Clic derecho la saca."
            },
            t.texto_3,
        );
    });
    let c = &r.criterios;
    let resumen = if presion {
        format!("Tapada de {} a {} m", corto(c.tapada_minima), corto(c.tapada_maxima))
    } else {
        format!(
            "Pendiente mínima {} %, tapada mínima {} m",
            corto(c.pendiente_minima * 100.0),
            corto(c.tapada_minima)
        )
    };
    plegable(ui, t, "Límites", "Límites", resumen, false, |ui| {
        cambio |= limites(ui, t, r.clase, &mut r.criterios);
    });
    plegable(
        ui,
        t,
        "Otra red",
        "Otra red",
        "Trazarla o traerla de un LandXML",
        false,
        |ui| {
            if let Some(q) = nuevas(ui, t, panel) {
                pedido = Some(q);
            }
        },
    );
    ui.add_space(8.0);
    let mut v = Vec::clone(&p.redes);
    if ui.button("Borrar esta red").clicked() {
        v.remove(k);
        return Some(Pedido::Poner(v, Elegido::Nada));
    }
    if cambio {
        v[k] = r;
        return Some(Pedido::Poner(v, panel.elegido));
    }
    pedido
}

pub fn mayuscula(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or_else(String::new, |p| p.to_uppercase().collect::<String>() + c.as_str())
}

fn nombre(ui: &mut Ui, t: &Tema, s: &mut String) -> bool {
    ui.horizontal(|ui| {
        etiqueta(ui, t, "Nombre");
        let campo = egui::TextEdit::singleline(s).char_limit(40);
        ui.add(campo.desired_width(130.0)).changed()
    })
    .inner
}

fn general(ui: &mut Ui, t: &Tema, r: &mut Red) -> bool {
    let mut cambio = nombre(ui, t, &mut r.nombre);
    ui.horizontal(|ui| {
        etiqueta(ui, t, "Clase");
        let antes = r.clase;
        // Por gravedad y a presión se proyectan distinto: no se pasa de una a otra.
        let suyas = Clase::TODAS.into_iter().filter(|c| c.a_presion() == antes.a_presion());
        for c in suyas {
            // «Agua potable» no entra al lado de «Incendio».
            let texto = if c == Clase::Agua { "Agua" } else { nombre_de_clase(c) };
            cambio |= ui.selectable_value(&mut r.clase, c, texto).changed();
        }
        // Los límites de fábrica acompañan a la clase; los que se tocaron quedan.
        if r.clase != antes && r.criterios == Criterios::de(antes) {
            r.criterios = Criterios::de(r.clase);
        }
    });
    cambio
}

/// Baja la llegada del tubo hasta esa pendiente; la salida queda.
pub fn poner_pendiente(r: &mut Red, i: usize, por_ciento: f64) {
    let largo = r.largo(i);
    let u = &mut r.tubos[i];
    u.cotas[1] = ((u.cotas[0] - por_ciento / 100.0 * largo) * 1000.0).round() / 1000.0;
}

/// Lo que resulta de las cotas y del caudal del tubo.
fn como_trabaja(ui: &mut Ui, t: &Tema, q: &Tramo, presion: bool) {
    if let Some([a, b]) = q.tapadas {
        dato(ui, t, "Tapada", &format!("{} a {} m", num(a, 2), num(b, 2)));
    }
    dato(ui, t, "Zanja", &format!("{} m³", num(q.zanja, 1)));
    if presion {
        return;
    }
    dato(ui, t, "Caudal", &format!("{} l/s", num(q.caudal, 2)));
    if let Some(f) = q.flujo {
        dato(ui, t, "Llenado", &format!("{} %", num(f.llenado * 100.0, 0)));
        dato(ui, t, "Velocidad", &format!("{} m/s", num(f.velocidad, 2)));
        dato(ui, t, "Capacidad", &format!("{} l/s", num(f.capacidad, 1)));
    } else if q.caudal <= 0.0 {
        let nota = "Para ver llenado y velocidad, cargá en las cámaras el caudal que entra.";
        parrafo(ui, nota, t.texto_3);
    }
}

fn tubo(ui: &mut Ui, t: &Tema, r: &mut Red, i: usize) -> bool {
    let mut cambio = false;
    let largo = r.largo(i);
    let [desde, hasta] = [r.tubos[i].desde, r.tubos[i].hasta].map(|c| r.camaras[c].nombre.clone());
    let mut pendiente = r.pendiente(i) * 100.0;
    let (clase, mut medida) = (r.clase, r.tubos[i].medida);
    if elegir_medida(ui, t, "tubo elegido", clase, &mut medida) {
        r.poner_medida(i, medida);
        cambio = true;
    }
    let u = &mut r.tubos[i];
    dato(ui, t, "Largo", &format!("{} m", num(largo, 2)));
    if clase.a_presion() {
        for (n, z) in [(&desde, u.cotas[0]), (&hasta, u.cotas[1])] {
            dato(ui, t, &format!("Fondo en {n}"), &format!("{} m", num(z, 2)));
        }
        parrafo(
            ui,
            "La altura se cambia en cada nudo: ahí se juntan los tubos por su eje.",
            t.texto_3,
        );
        return cambio;
    }
    let cota = f64::MIN..=f64::MAX;
    cambio |= campo(
        ui,
        t,
        &format!("Sale de {desde}"),
        &mut u.cotas[0],
        " m",
        cota.clone(),
        0.01,
    );
    if campo(ui, t, "Pendiente", &mut pendiente, " %", f64::MIN..=f64::MAX, 0.05) {
        poner_pendiente(r, i, pendiente);
        cambio = true;
    }
    let u = &mut r.tubos[i];
    cambio |= campo(ui, t, &format!("Llega a {hasta}"), &mut u.cotas[1], " m", cota, 0.01);
    parrafo(ui, "Son las cotas del fondo del tubo, por adentro.", t.texto_3);
    cambio
}

/// Lo que tiene un nudo y no tiene una cámara.
fn nudo(ui: &mut Ui, t: &Tema, r: &mut Red, c: usize) -> bool {
    let mut cambio = false;
    if let Some(mut z) = r.eje(c)
        && campo(ui, t, "Eje", &mut z, " m", f64::MIN..=f64::MAX, 0.01)
    {
        r.poner_eje(c, z);
        cambio = true;
    }
    ui.horizontal(|ui| {
        etiqueta(ui, t, "Accesorio");
        let a = &mut r.camaras[c].accesorio;
        let todos = [
            (None, "Ninguno"),
            (Some(Accesorio::Valvula), "Válvula"),
            (Some(Accesorio::Hidrante), "Hidrante"),
            (Some(Accesorio::Conexion), "Conexión"),
        ];
        let elegido = todos.iter().find(|(q, _)| q == a).map_or("", |(_, n)| n);
        egui::ComboBox::from_id_salt("accesorio")
            .width(130.0)
            .selected_text(elegido)
            .show_ui(ui, |ui| {
                for (q, n) in todos {
                    cambio |= ui.selectable_value(a, q, n).changed();
                }
            });
    });
    match r.piezas(c) {
        Err(falta) => parrafo(ui, mayuscula(&escribir(&falta)), t.corte),
        Ok(piezas) if piezas.is_empty() => {}
        Ok(piezas) => parrafo(ui, format!("Lleva: {}", piezas.join(" + ")), t.texto_2),
    }
    cambio
}

fn camara(ui: &mut Ui, t: &Tema, p: &Proyecto, r: &mut Red, c: usize, profundidad: Option<f64>) -> bool {
    let (fondo, presion) = (r.fondo(c), r.clase.a_presion());
    let q = &mut r.camaras[c];
    let mut cambio = nombre(ui, t, &mut q.nombre);
    dato(ui, t, "Norte", &num(p.origen[1] + q.lugar[1], 3));
    dato(ui, t, "Este", &num(p.origen[0] + q.lugar[0], 3));
    let tapa = fondo.zip(profundidad).map(|(a, b)| a + b);
    let mut al_ras = q.tapa.is_none();
    if presion {
        if let Some(z) = tapa {
            dato(ui, t, "Terreno", &format!("{} m", num(z, 2)));
        }
        return cambio;
    }
    if (ui.checkbox(&mut al_ras, "Tapa al ras del terreno"))
        .on_hover_text("Sigue al terreno terminado cuando cambia una plataforma o un camino")
        .changed()
    {
        q.tapa = if al_ras { None } else { tapa.or(fondo).or(Some(0.0)) };
        cambio = true;
    }
    match &mut q.tapa {
        Some(z) => cambio |= campo(ui, t, "Tapa", z, " m", f64::MIN..=f64::MAX, 0.01),
        None => dato(
            ui,
            t,
            "Tapa",
            &tapa.map_or_else(|| "No hay terreno".to_owned(), |z| format!("{} m", num(z, 2))),
        ),
    }
    if let Some(z) = fondo {
        dato(ui, t, "Fondo", &format!("{} m", num(z, 2)));
    }
    if let Some(h) = profundidad {
        dato(ui, t, "Profundidad", &format!("{} m", num(h, 2)));
    }
    cambio |= campo(ui, t, "Entra acá", &mut q.caudal, " l/s", 0.0..=1.0e6, 0.05);
    cambio
}

fn limites(ui: &mut Ui, t: &Tema, clase: Clase, c: &mut Criterios) -> bool {
    let mut cambio = false;
    let nota = "Son valores de uso corriente para empezar. No salen de una norma paraguaya: poné los que pida el prestador o el municipio.";
    parrafo(ui, nota, t.texto_3);
    let [lenta, rapida] = &mut c.velocidades;
    let presion = clase.a_presion();
    // Lo que vale para esa clase: en las dos, en las de gravedad o en las de presión.
    for (nombre, v, unidad, escala, paso, tope) in [
        ("Pendiente mín.", &mut c.pendiente_minima, " %", 100.0, 0.05, 100.0),
        ("Pendiente máx.", &mut c.pendiente_maxima, " %", 100.0, 0.05, 100.0),
        ("Tapada mín.", &mut c.tapada_minima, " m", 1.0, 0.05, 50.0),
        ("Tapada máx.", &mut c.tapada_maxima, " m", 1.0, 0.05, 50.0),
        ("Caída máx.", &mut c.caida_maxima, " m", 1.0, 0.05, 50.0),
        ("Entre cámaras", &mut c.entre_camaras, " m", 1.0, 1.0, 1000.0),
        ("Llenado máx.", &mut c.llenado, " %", 100.0, 1.0, 100.0),
        ("Velocidad mín.", lenta, " m/s", 1.0, 0.05, 20.0),
        ("Velocidad máx.", rapida, " m/s", 1.0, 0.05, 20.0),
        ("Luz entre tubos", &mut c.separacion, " m", 1.0, 0.05, 10.0),
        ("A cada lado", &mut c.sobreancho, " m", 1.0, 0.05, 10.0),
        ("Juego de unión", &mut c.juego, "°", 1.0, 0.1, 5.0),
    ] {
        let comun = nombre.starts_with("Tapada") || nombre == "Luz entre tubos" || nombre == "A cada lado";
        if !comun && (nombre == "Juego de unión") != presion {
            continue;
        }
        let mut visto = *v * escala;
        if campo(ui, t, nombre, &mut visto, unidad, 0.0..=tope, paso) {
            *v = visto / escala;
            cambio = true;
        }
    }
    if presion {
        parrafo(ui, "«A cada lado» es lo que la zanja se pasa del tubo.", t.texto_3);
        return cambio;
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size = vec2(110.0, 26.0);
        etiqueta(ui, t, "Rugosidad n");
        let n = numero(&mut c.rugosidad, 0.001).range(0.005..=0.1);
        cambio |= ui.add(n.custom_formatter(|n, _| num(n, 4))).changed();
    });
    parrafo(
        ui,
        "«A cada lado» es lo que la zanja se pasa del tubo. La rugosidad es la de Manning.",
        t.texto_3,
    );
    cambio
}

/// Cómo se ve una red en la planta.
pub struct Vista<'a> {
    pub g: &'a Painter,
    pub r: Rect,
    pub t: &'a Tema,
    /// Píxeles por metro.
    pub escala: f64,
    pub elegida: Option<(usize, Elegido)>,
    /// Cámara de la red elegida que se está arrastrando, y adónde.
    pub movida: Option<(usize, [f64; 2])>,
}

/// Tubos con el sentido del agua, cámaras y choques.
pub fn dibujar(v: &Vista, p: &Proyecto, xy: &impl Fn([f64; 2]) -> Pos2, ocupado: &mut Vec<Rect>) {
    let (g, t) = (v.g, v.t);
    for (k, red) in p.redes.iter().enumerate() {
        let elegido = v.elegida.filter(|(e, _)| *e == k).map(|(_, e)| e);
        let lugar = |c: usize| {
            let movida = v.movida.filter(|(m, _)| elegido.is_some() && *m == c);
            xy(movida.map_or(red.camaras[c].lugar, |(_, q)| q))
        };
        let color = color(t, red.clase);
        for (i, u) in red.tubos.iter().enumerate() {
            let [a, b] = [lugar(u.desde), lugar(u.hasta)];
            if !Rect::from_two_pos(a, b).expand(12.0).intersects(v.r) {
                continue;
            }
            let ancho =
                ((u.medida.exterior() * v.escala) as f32).clamp(if elegido.is_some() { 2.6 } else { 1.9 }, 16.0);
            if con_problema(p, k, i) {
                g.line_segment([a, b], Stroke::new(ancho + 8.0, t.corte.gamma_multiply(0.35)));
            }
            let de_este = elegido == Some(Elegido::Tubo(i));
            let color = if de_este { t.acento } else { color };
            g.line_segment([a, b], Stroke::new(if de_este { ancho + 1.6 } else { ancho }, color));
            let largo = a.distance(b);
            if largo > 34.0 && !red.clase.a_presion() {
                let d = (b - a) / largo;
                let (m, n) = (a.lerp(b, 0.5), d.rot90());
                let punta = 5.0 + ancho * 0.5;
                let v = vec![m + d * punta, m - d * punta + n * punta, m - d * punta - n * punta];
                g.add(Shape::convex_polygon(v, color, Stroke::NONE));
            }
            let mut texto = u.medida.nombre();
            if !red.clase.a_presion() {
                texto += &format!(" · {} %", num(red.pendiente(i) * 100.0, 2));
            }
            rotulo(v, [a, b], texto, color, ocupado);
        }
        for (c, q) in red.camaras.iter().enumerate() {
            let m = lugar(c);
            if !v.r.contains(m) {
                continue;
            }
            let presion = red.clase.a_presion();
            // Un nudo no es una cámara: va chico, y lleno si tiene algo que se opera.
            let mayor = if presion { 5.0 } else { 11.0 };
            let radio = ((0.6 * v.escala) as f32).clamp(3.5, mayor);
            let de_esta = elegido == Some(Elegido::Camara(c));
            let color = if de_esta { t.acento } else { color };
            let borde = Stroke::new(if de_esta { 3.0 } else { 1.8 }, color);
            let tubo = red.tubos.iter().find(|u| u.desde == c || u.hasta == c);
            let rumbo = tubo.map_or(vec2(1.0, 0.0), |u| {
                (xy(red.camaras[u.hasta].lugar) - xy(red.camaras[u.desde].lugar)).normalized()
            });
            accesorio(g, m, radio, rumbo, q.accesorio.filter(|_| presion), borde, t.panel);
            let gal = g.layout_no_wrap(q.nombre.clone(), semi(11.0), color);
            let caja = |d: Vec2| {
                let lejos = vec2(gal.size().x / 2.0 + radio + 1.0, gal.size().y / 2.0 + radio);
                Rect::from_center_size(m + d * lejos, gal.size())
            };
            let esquinas = [vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, -1.0), vec2(-1.0, 1.0)].map(caja);
            let libre = (esquinas.iter()).find(|c| !ocupado.iter().any(|o| o.intersects(**c)));
            // Trabajando con la red, los nombres van aunque pisen algo.
            if let Some(caja) = libre.or(esquinas.first().filter(|_| elegido.is_some())).copied() {
                g.rect_filled(caja, 2.0, t.panel.gamma_multiply(0.8));
                g.galley(caja.min, gal, color);
                ocupado.push(caja);
            }
        }
    }
    for c in &p.control_de_redes.choques {
        let m = xy(c.lugar);
        g.circle_stroke(m, 9.0, Stroke::new(2.0, t.corte));
        for d in [vec2(4.0, 4.0), vec2(4.0, -4.0)] {
            g.line_segment([m - d, m + d], Stroke::new(2.0, t.corte));
        }
    }
}

/// Un nudo: redondo, relleno si es una conexión, con un punto si es un hidrante, y dos triángulos si es una válvula.
fn accesorio(g: &Painter, m: Pos2, radio: f32, rumbo: Vec2, a: Option<Accesorio>, borde: Stroke, fondo: Color32) {
    match a {
        Some(Accesorio::Valvula) => {
            let (d, n) = (rumbo * (radio + 3.5), rumbo.rot90() * (radio + 0.5));
            for d in [d, -d] {
                g.add(Shape::convex_polygon(vec![m, m + d + n, m + d - n], borde.color, borde));
            }
        }
        Some(Accesorio::Hidrante) => {
            g.circle(m, radio + 2.0, fondo, borde);
            g.circle_filled(m, radio - 1.0, borde.color);
        }
        Some(Accesorio::Conexion) => {
            g.circle(m, radio, borde.color, borde);
        }
        None => {
            g.circle(m, radio, fondo, borde);
        }
    }
}

/// Lo que se lee a lo largo del tubo, si entra.
fn rotulo(v: &Vista, [a, b]: [Pos2; 2], texto: String, color: Color32, ocupado: &mut Vec<Rect>) {
    let g = v.g;
    let gal = g.layout_no_wrap(texto, letra(11.0), color);
    if gal.size().x + 40.0 > a.distance(b) {
        return;
    }
    // Se lee de izquierda a derecha o, si va derecho para arriba, de abajo hacia arriba.
    let al_reves = b.x < a.x - 0.5 || (b.x < a.x + 0.5 && b.y > a.y);
    let (a, b) = if al_reves { (b, a) } else { (a, b) };
    let d = (b - a).normalized();
    // A la izquierda van las coordenadas.
    let libre = Rect::from_min_max(v.r.min + vec2(56.0, 0.0), v.r.max);
    let (medio, alto) = (gal.size().x / 2.0, gal.size().y);
    // Arriba del tubo, o abajo si arriba hay algo.
    for lado in [-1.0, 1.0] {
        let c = a.lerp(b, 0.5) + d.rot90() * lado * (alto / 2.0 + 11.0);
        let mitad = vec2(
            medio * d.x.abs() + alto / 2.0 * d.y.abs(),
            medio * d.y.abs() + alto / 2.0 * d.x.abs(),
        );
        let caja = Rect::from_center_size(c, mitad * 2.0);
        if !libre.contains_rect(caja) || ocupado.iter().any(|o| o.intersects(caja)) {
            continue;
        }
        ocupado.push(caja);
        g.line_segment(
            [c - d * medio, c + d * medio],
            Stroke::new(alto, v.t.panel.gamma_multiply(0.8)),
        );
        let origen = c - d * medio - d.rot90() * (alto / 2.0);
        g.add(epaint::TextShape::new(origen, gal, color).with_angle(d.angle()));
        return;
    }
}

/// Un tubo cortado por un plano, en un gráfico de perfil o de sección.
pub fn corte(g: &Painter, t: &Tema, p: &Proyecto, c: &anahi_proyecto::redes::Cruce, centro: Pos2, radios: [f32; 2]) {
    let [k, i] = c.tubo;
    let (red, choca) = (&p.redes[k], con_problema(p, k, i));
    let color = color(t, red.clase);
    let radio = vec2(radios[0], radios[1]).max(vec2(3.0, 3.0));
    let borde = Stroke::new(1.8, if choca { t.corte } else { color });
    g.add(epaint::EllipseShape {
        center: centro,
        radius: radio,
        fill: t.panel,
        stroke: borde,
        angle: 0.0,
    });
    let texto = red.tubos[i].medida.nombre();
    let lugar = centro + vec2(radio.x + 4.0, 0.0);
    g.text(lugar, Align2::LEFT_CENTER, texto, letra(11.0), color);
}
