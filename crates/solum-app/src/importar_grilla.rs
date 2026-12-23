// SPDX-License-Identifier: GPL-3.0-or-later
//! Grilla de alturas: qué zona entra y un nodo de cada cuántos.

use std::path::Path;

use anahi_formato::Lectura;
use anahi_grilla::{Grilla, Zona, abrir};
use anahi_proyecto::importacion::{de_grilla, sistema_de_grilla};
use eframe::egui::{
    Color32, ColorImage, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui,
    pos2, vec2,
};

use crate::estilo::{Tema, media, num};
use crate::ventana::numero;

/// Con más que esto el terreno se arma, pero la ventana deja de responder con soltura.
const TOPE: usize = 500_000;
/// Nodos con que se propone empezar.
const COMODO: usize = 100_000;
/// Lado mayor de la vista, en píxeles de imagen.
const VISTA: usize = 700;

pub struct Malla {
    g: Grilla,
    zona: Zona,
    salto: usize,
    error: f64,
    /// Metros por unidad en planta, por fila y por columna, y en cota.
    metros: [f64; 2],
    cota: f64,
    pub sistema: Option<anahi_coord::Utm>,
    imagen: Option<TextureHandle>,
    desde: Option<Pos2>,
}

impl Malla {
    pub fn abrir(ruta: &Path) -> Result<Self, String> {
        let g = abrir(ruta)?;
        let sistema = sistema_de_grilla(&g)?;
        let metros = if g.geografica {
            // Solo para mostrar medidas: los nodos se convierten uno por uno.
            let latitud = g.lugar(g.filas / 2, 0)[0].to_radians();
            [111_132.0, 111_320.0 * latitud.cos()]
        } else {
            [g.metros.unwrap_or(1.0); 2]
        };
        let cota = (g.metros_cota).unwrap_or(if g.geografica { 1.0 } else { metros[0] });
        let mut m = Self {
            zona: g.toda(),
            salto: 1,
            error: 0.0,
            metros,
            cota,
            sistema,
            imagen: None,
            desde: None,
            g,
        };
        m.salto = m.salto_para(COMODO);
        m.medir();
        Ok(m)
    }

    fn salto_para(&self, cuantos: usize) -> usize {
        (1..).find(|s| Grilla::cuantos(self.zona, *s) <= cuantos).unwrap_or(1)
    }

    fn medir(&mut self) {
        self.salto = self.salto.max(self.salto_para(TOPE));
        self.error = self.g.error(self.zona, self.salto) * self.cota;
    }

    pub fn leer(&self) -> Result<Lectura, String> {
        de_grilla(&self.g, self.zona, self.salto, self.metros[0], self.cota)
    }

    pub fn avisos(&self) -> Vec<(usize, String)> {
        let mut v = Vec::new();
        if self.g.geografica {
            let u = self.sistema.map_or_else(String::new, anahi_coord::Utm::nombre);
            v.push(format!("La grilla está en latitud y longitud: se pasa a {u}."));
        } else if self.g.metros.is_none() && self.sistema.is_none() {
            v.push("La grilla no dice en qué unidad está: se lee en metros.".to_owned());
        } else if self.metros[0] != 1.0 {
            v.push("La grilla está en pies: se pasa a metros.".to_owned());
        }
        v.into_iter().map(|s| (0, s)).collect()
    }

    /// Lo que se guarda en el proyecto en lugar del archivo.
    pub fn descripcion(&self, archivo: &str) -> Vec<u8> {
        let g = &self.g;
        let j = serde_json::json!({
            "archivo": archivo,
            "columnas": g.columnas,
            "filas": g.filas,
            "nodo_noroeste": g.origen,
            "paso": g.paso,
            "geografica": g.geografica,
            "epsg": g.epsg,
            "metros_por_unidad": [if g.geografica { None } else { Some(self.metros[0]) }, Some(self.cota)],
            "filas_usadas": self.zona.filas,
            "columnas_usadas": self.zona.columnas,
            "un_nodo_de_cada": self.salto,
            "diferencia_de_cota_maxima": self.error,
        });
        serde_json::to_vec_pretty(&j).unwrap_or_default()
    }

    fn medida(&self, z: Zona) -> [f64; 2] {
        [
            (z.columnas[1] - z.columnas[0]) as f64 * self.g.paso[1] * self.metros[1],
            (z.filas[1] - z.filas[0]) as f64 * self.g.paso[0] * self.metros[0],
        ]
    }

    /// Devuelve si cambió lo que hay que leer.
    pub fn mostrar(&mut self, ui: &mut Ui, t: &Tema) -> bool {
        let antes = (self.zona, self.salto);
        let n = |v: usize| num(v as f64, 0);
        let texto = format!(
            "{} × {} nodos, cada {} m",
            n(self.g.columnas),
            n(self.g.filas),
            num(self.g.paso[1] * self.metros[1], 2)
        );
        ui.label(RichText::new(texto).font(media(13.0)));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Un nodo de cada");
            let mut salto = self.salto as f64;
            let minimo = self.salto_para(TOPE) as f64;
            let campo = numero(&mut salto, 0.05)
                .range(minimo..=1000.0)
                .custom_formatter(|n, _| num(n, 0));
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // entre 1 y 1000
            if ui.add(campo).changed() {
                self.salto = salto.round() as usize;
            }
            let lado = self.salto as f64 * self.g.paso[1] * self.metros[1];
            let texto = format!(
                "queda un punto cada {} m y la cota difiere hasta {} m de la grilla.",
                num(lado, 2),
                num(self.error, 2)
            );
            ui.label(RichText::new(texto).color(t.texto_2));
        });
        ui.add_space(8.0);
        let [ancho, alto] = self.medida(self.zona);
        ui.horizontal(|ui| {
            ui.set_min_height(24.0);
            let texto = format!("Zona que entra: {} × {} m", num(ancho, 0), num(alto, 0));
            ui.label(RichText::new(texto).font(media(12.5)));
            if self.zona == self.g.toda() {
                ui.label(RichText::new("Arrastrá sobre la imagen para elegir una parte.").color(t.texto_3));
            } else if ui.button("Usar toda").clicked() {
                self.zona = self.g.toda();
            }
        });
        ui.add_space(4.0);
        self.vista(ui, t);
        let cambio = antes != (self.zona, self.salto);
        if cambio {
            if antes.0 != self.zona {
                self.salto = self.salto_para(COMODO);
            }
            self.medir();
        }
        cambio
    }

    fn vista(&mut self, ui: &mut Ui, t: &Tema) {
        let imagen = match &self.imagen {
            Some(i) => i.id(),
            None => {
                let i = ui.ctx().load_texture("grilla", self.dibujar(), TextureOptions::LINEAR);
                self.imagen.insert(i).id()
            }
        };
        let [ancho, alto] = self.medida(self.g.toda());
        let lugar = ui.available_size() - vec2(0.0, 4.0);
        let k = (f64::from(lugar.x) / ancho).min(f64::from(lugar.y) / alto);
        let (r, toque) = ui.allocate_exact_size(vec2((ancho * k) as f32, (alto * k) as f32), Sense::drag());
        let g = ui.painter_at(r);
        let entera = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        g.rect_filled(r, 0.0, t.fondo);
        g.image(imagen, r, entera, Color32::WHITE);
        let ultimo = [(self.g.columnas - 1) as f32, (self.g.filas - 1) as f32];
        let en = |c: usize, f: usize| r.min + vec2(c as f32 / ultimo[0] * r.width(), f as f32 / ultimo[1] * r.height());
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // recortado a la imagen
        let nodo = |p: Pos2| {
            let q = (p.clamp(r.min, r.max) - r.min) / r.size();
            [(q.x * ultimo[0]).round() as usize, (q.y * ultimo[1]).round() as usize]
        };
        if toque.drag_started() {
            self.desde = ui.input(|i| i.pointer.press_origin());
        }
        let mut marco = Rect::from_two_pos(
            en(self.zona.columnas[0], self.zona.filas[0]),
            en(self.zona.columnas[1], self.zona.filas[1]),
        );
        if let Some((a, b)) = self.desde.zip(toque.interact_pointer_pos()) {
            marco = Rect::from_two_pos(a.clamp(r.min, r.max), b.clamp(r.min, r.max));
            if toque.drag_stopped() {
                self.desde = None;
                let ([c0, f0], [c1, f1]) = (nodo(marco.min), nodo(marco.max));
                // Un clic sin querer no deja una zona de nada.
                if c1 > c0 && f1 > f0 && marco.width().min(marco.height()) > 4.0 {
                    self.zona = Zona {
                        filas: [f0, f1],
                        columnas: [c0, c1],
                    };
                }
            }
        }
        let velo = Color32::from_black_alpha(130);
        for q in [
            Rect::from_min_max(r.min, pos2(r.max.x, marco.min.y)),
            Rect::from_min_max(pos2(r.min.x, marco.max.y), r.max),
            Rect::from_min_max(pos2(r.min.x, marco.min.y), pos2(marco.min.x, marco.max.y)),
            Rect::from_min_max(pos2(marco.max.x, marco.min.y), pos2(r.max.x, marco.max.y)),
        ] {
            g.add(Shape::rect_filled(q, 0.0, velo));
        }
        g.rect_stroke(marco, 0.0, Stroke::new(2.0, t.acento), StrokeKind::Inside);
    }

    /// Relieve sombreado con luz del noroeste, más claro cuanto más alto.
    fn dibujar(&self) -> ColorImage {
        let g = &self.g;
        let (ancho, alto) = (g.columnas.min(VISTA), g.filas.min(VISTA));
        // Al menos tantos nodos como píxeles, y sin deformar más de lo que pide cada eje.
        let en = |k: usize, de: usize, total: usize| k * (total - 1) / (de - 1);
        let (mut a, mut b) = (f64::MAX, f64::MIN);
        for z in g.cotas.iter().filter(|z| z.is_finite()) {
            (a, b) = (a.min(f64::from(*z)), b.max(f64::from(*z)));
        }
        let paso = (g.columnas.div_ceil(ancho)).max(g.filas.div_ceil(alto));
        let lado = [0, 1].map(|i| paso as f64 * g.paso[i] * self.metros[i]);
        let mut pixeles = Vec::with_capacity(ancho * alto);
        // La sombra se exagera hasta que el relieve de este terreno se note.
        let [largo, _] = self.medida(g.toda());
        let exagera = (0.12 * largo / ((b - a) * self.cota).max(0.01)).clamp(1.0, 30.0) * self.cota;
        for i in 0..alto {
            let f = en(i, alto, g.filas);
            for j in 0..ancho {
                let c = en(j, ancho, g.columnas);
                let Some(z) = g.cota(f, c) else {
                    pixeles.push(Color32::TRANSPARENT);
                    continue;
                };
                let vecino = |f: usize, c: usize| g.cota(f.min(g.filas - 1), c.min(g.columnas - 1)).unwrap_or(z);
                let dx = (vecino(f, c + paso) - z) * exagera / lado[1];
                let dy = (z - vecino(f + paso, c)) * exagera / lado[0];
                // Normal (−dx, −dy, 1) contra una luz a 45° desde el noroeste.
                let luz = (0.5 * dx - 0.5 * dy + 0.707) / (dx * dx + dy * dy + 1.0).sqrt();
                let altura = (z - a) / (b - a).max(1e-6);
                let v = (0.25 + 0.75 * luz.clamp(0.0, 1.0)) * (0.7 + 0.3 * altura);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // de 0 a 1
                let c = |k: f64| (v * k * 255.0).min(255.0) as u8;
                pixeles.push(Color32::from_rgb(c(0.98), c(0.96), c(0.90)));
            }
        }
        ColorImage::new([ancho, alto], pixeles)
    }
}
