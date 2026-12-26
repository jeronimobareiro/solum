// SPDX-License-Identifier: GPL-3.0-or-later
//! Vista en planta, dibujada con el pintor de egui.

use std::collections::{HashMap, HashSet};

use eframe::egui::{
    Align2, Color32, CornerRadius, Mesh, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, epaint, pos2,
    vec2,
};

use anahi_formato::slm::{Clase, Tipo};
use anahi_geom::redondear;

use anahi_geom::Suelo;

use crate::agua::Marcado;
use crate::camino;
use crate::estilo::{Tema, con_signo, corto, letra, media, num, semi};
use crate::lotes;
use crate::redes::{self, Elegido};
use crate::tematico::{self, Color};
use crate::trazo::{Marca, Que, Trazo};
use anahi_proyecto::{Proyecto, extremos};

pub struct Camara {
    pub centro: [f64; 2],
    /// Píxeles lógicos por metro.
    pub escala: f64,
    /// Todo el levantamiento a la vista, aunque cambie el tamaño del dibujo. Se apaga al mover.
    pub encuadrada: bool,
    /// Se está arrastrando la plataforma y no la vista.
    pub moviendo: bool,
    /// Vértice que se está arrastrando.
    pub agarre: Option<Agarre>,
}

/// Un vértice de una línea, o uno nuevo que se inserta en ese lugar.
#[derive(Clone, Copy)]
pub struct Agarre {
    pub vertice: usize,
    pub nuevo: bool,
}

impl Camara {
    pub fn a_pantalla(&self, r: Rect, p: [f64; 2]) -> Pos2 {
        let dx = (p[0] - self.centro[0]) * self.escala;
        let dy = (p[1] - self.centro[1]) * self.escala;
        pos2(r.center().x + dx as f32, r.center().y - dy as f32)
    }
    fn a_mundo(&self, r: Rect, p: Pos2) -> [f64; 2] {
        [
            self.centro[0] + f64::from(p.x - r.center().x) / self.escala,
            self.centro[1] - f64::from(p.y - r.center().y) / self.escala,
        ]
    }
    pub fn acercar(&mut self, factor: f64) {
        self.encuadrada = false;
        self.escala = (self.escala * factor).clamp(0.002, 400.0);
    }
}

/// Capas visibles.
#[derive(Clone, Copy)]
pub struct Mostrar {
    pub puntos: bool,
    pub triangulos: bool,
    /// Color de los triángulos.
    pub color: Color,
    /// Curvas con las esquinas redondeadas: solo cambia el dibujo.
    pub redondas: bool,
    pub curvas: bool,
    pub breaklines: bool,
    pub contornos: bool,
    pub plataforma: bool,
    /// Ejes de camino.
    pub ejes: bool,
    pub lotes: bool,
    /// Redes de tuberías.
    pub redes: bool,
    /// Dónde se corta cada sección.
    pub secciones: bool,
    pub mapa: bool,
    /// Lo que cambió hasta el otro levantamiento. No va junto con `mapa`.
    pub comparacion: bool,
}

pub enum Clic {
    Punto(usize),
    Linea(usize),
    Plataforma(usize),
    Eje(usize),
    Lote(usize),
    /// Lado del lote elegido.
    Lado(usize),
    /// Red, y qué se tocó de ella.
    Red(usize, Elegido),
    Vacio,
}

#[derive(Default)]
pub struct Eventos {
    pub clic: Option<Clic>,
    pub raton: Option<[f64; 2]>,
    /// Terminó de marcarse una sección nueva.
    pub seccion_lista: bool,
    /// Metros que lleva arrastrada la plataforma elegida desde que se la agarró.
    pub mover: Option<[f64; 2]>,
    /// Se soltó un vértice de la línea o la plataforma elegida.
    pub vertice: Option<(Agarre, Marca)>,
    /// Clic derecho sobre un vértice de lo elegido.
    pub borrar: Option<usize>,
    /// Terminó de dibujarse la línea.
    pub trazo_listo: bool,
}

/// Lo que la planta resalta o dibuja encima de las capas.
pub struct Encima<'a> {
    pub plataforma: Option<usize>,
    pub punto: Option<usize>,
    /// Línea elegida: muestra sus vértices y se puede editar.
    pub linea: Option<usize>,
    pub eje: Option<usize>,
    /// Lote elegido y, si hay, su lado elegido.
    pub lote: Option<(usize, Option<usize>)>,
    pub red: Option<(usize, Elegido)>,
    /// Distancia que se señala en el perfil o la sección que se mira, en el eje de la vista.
    pub en_eje: (usize, Option<f64>, Option<usize>),
    pub trazo: Option<&'a mut Trazo>,
    /// Líneas que se proponen y todavía no están en el proyecto.
    pub propuestas: &'a [Vec<[f64; 2]>],
    /// Puntos que pasan el filtro.
    pub filtrados: Option<&'a [usize]>,
    pub seccion: Option<&'a mut [[f64; 2]; 2]>,
    /// Con la herramienta activa, arrastrar marca la sección en vez de desplazar.
    pub trazando: bool,
    /// Distancia señalada en el gráfico de la sección.
    pub marca: Option<f64>,
    pub agua: &'a Marcado,
    pub leyenda: &'a [(Color32, String, Option<f64>)],
}

pub fn mostrar(ui: &mut Ui, t: &Tema, p: &Proyecto, cam: &mut Camara, ver: &Mostrar, encima: Encima) -> Eventos {
    let (r, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let mut ev = Eventos::default();
    if cam.encuadrada {
        let e = p.extension;
        cam.centro = p.centro();
        // Entra todo el levantamiento, con lugar para las coordenadas del borde.
        cam.escala = (f64::from(r.width() - 90.0) / e[0].max(1.0)).min(f64::from(r.height() - 50.0) / e[1].max(1.0));
    }
    let mut seccion = encima.seccion;
    // Lo que muestra vértices para agarrar: la línea o la plataforma elegida.
    let editable: Option<(Lugares, Option<usize>)> = match (encima.linea, encima.plataforma) {
        _ if let Some((k, _)) = encima.lote => {
            let v = p.lotes.red.poligono(k);
            let n = v.len();
            Some((v.into_iter().enumerate().collect(), Some(n)))
        }
        _ if let Some((k, _)) = encima.red => {
            let v = p.redes[k].camaras.iter().map(|c| c.lugar);
            Some((v.enumerate().collect(), None))
        }
        _ if let Some(k) = encima.eje => Some((vertices_de_eje(p, k), None)),
        (Some(i), _) => Some((trazo_de(p, i), cierre(p, i))),
        (_, Some(k)) if ver.plataforma => {
            let v = &p.plataformas[k].forma.vertices;
            Some((v.iter().copied().enumerate().collect(), Some(v.len())))
        }
        _ => None,
    };
    let sobre_plataforma = |q: [f64; 2]| p.plataformas.iter().position(|o| o.forma.contiene(q));
    if !resp.dragged() && !resp.drag_stopped() {
        cam.agarre = None;
    }
    if resp.drag_started() {
        let inicio = ui.input(|i| i.pointer.press_origin());
        cam.agarre = inicio.and_then(|m| {
            let cerca = |q: Pos2| q.distance(m) < 9.0;
            let (l, cierre) = editable.as_ref()?;
            let v = l.iter().find(|(_, q)| cerca(cam.a_pantalla(r, *q)));
            if let Some((i, _)) = v {
                return Some(Agarre {
                    vertice: *i,
                    nuevo: false,
                });
            }
            // Una red no se quiebra: se parte trazando otro tubo desde el lugar.
            let mut medios = medios(r, cam, l, *cierre).into_iter().filter(|_| encima.red.is_none());
            medios.find(|(_, q)| cerca(*q)).map(|(i, _)| Agarre {
                vertice: i,
                nuevo: true,
            })
        });
        cam.moviendo = ver.plataforma
            && encima.plataforma.is_some()
            && inicio.is_some_and(|m| sobre_plataforma(cam.a_mundo(r, m)) == encima.plataforma);
    }
    if encima.trazando {
        ui.ctx().set_cursor_icon(eframe::egui::CursorIcon::Crosshair);
        if let (Some(s), Some(m)) = (seccion.as_deref_mut(), resp.interact_pointer_pos()) {
            if resp.drag_started() {
                let inicio = ui.input(|i| i.pointer.press_origin()).unwrap_or(m);
                s[0] = cam.a_mundo(r, inicio);
            }
            if resp.dragged() {
                s[1] = cam.a_mundo(r, m);
            }
        }
        ev.seccion_lista = resp.drag_stopped();
    } else if resp.dragged() {
        let d = resp.drag_delta();
        let m = [f64::from(d.x) / cam.escala, -f64::from(d.y) / cam.escala];
        if cam.agarre.is_some() {
        } else if cam.moviendo {
            let inicio = ui.input(|i| i.pointer.press_origin());
            ev.mover = inicio.zip(resp.interact_pointer_pos()).map(|(a, b)| {
                let (a, b) = (cam.a_mundo(r, a), cam.a_mundo(r, b));
                [b[0] - a[0], b[1] - a[1]]
            });
        } else {
            cam.encuadrada = false;
            cam.centro[0] -= m[0];
            cam.centro[1] -= m[1];
        }
    }
    if let Some(m) = resp.hover_pos() {
        let rueda = ui.input(|i| i.smooth_scroll_delta().y);
        if rueda != 0.0 {
            let antes = cam.a_mundo(r, m);
            cam.acercar(f64::from(rueda / 240.0).exp());
            let despues = cam.a_mundo(r, m);
            cam.centro[0] += antes[0] - despues[0];
            cam.centro[1] += antes[1] - despues[1];
        }
    }
    let g = ui.painter_at(r);
    g.rect_filled(r, 0.0, t.panel);
    rejilla(&g, r, t, cam, p.origen);
    let cam = &*cam;
    let xy = |q: [f64; 2]| cam.a_pantalla(r, q);

    if ver.color != Color::Ninguno {
        tematico::pintar(&g, r, t, p, ver.color, &xy);
    }
    // Rectángulos ya escritos: un rótulo nuevo que los toque no se dibuja.
    let mut ocupado = vec![
        Rect::from_min_max(pos2(r.left(), r.bottom() - 20.0), r.max),
        Rect::from_min_size(r.min, vec2(320.0, 56.0)),
        Rect::from_min_size(r.right_top() - vec2(125.0, 0.0), vec2(125.0, 56.0)),
        Rect::from_min_size(r.right_bottom() - vec2(200.0, 70.0), vec2(200.0, 70.0)),
    ];
    // El punto elegido lleva su propia placa.
    if let Some(i) = encima.punto {
        let c = xy([p.puntos[i].x, p.puntos[i].y]);
        ocupado.push(Rect::from_min_max(c - vec2(34.0, 26.0), c + vec2(34.0, 6.0)));
    }
    if let Some(s) = seccion.as_deref() {
        ocupado.extend(s.map(|q| Rect::from_center_size(xy(q), vec2(48.0, 48.0))));
    }
    if ver.plataforma || ver.mapa {
        for (k, o) in p.plataformas.iter().enumerate() {
            let pies = p.taludes.iter().filter(|s| s.plataforma == k).map(|s| s.pie);
            let todo = o.forma.vertices.iter().copied().chain(pies);
            ocupado.push(
                todo.fold(Rect::NOTHING, |c, q| c.union(Rect::from_pos(xy(q))))
                    .expand(4.0),
            );
        }
    }
    let rotulos_de_lotes = if ver.lotes {
        lotes::rotulos(&g, r, t, p, &xy, encima.lote)
    } else {
        Vec::new()
    };
    ocupado.extend(rotulos_de_lotes.iter().map(|(r, ..)| *r));
    if ver.triangulos {
        let tin = p.a_dibujar();
        for c in &tin.caras {
            let v = c.map(|i| xy([tin.vertices[i].x, tin.vertices[i].y]));
            if !Rect::from_points(&v).intersects(r) {
                continue;
            }
            g.add(Shape::closed_line(v.to_vec(), Stroke::new(0.6, t.borde_fuerte)));
        }
    }
    if ver.curvas {
        for c in &p.curvas {
            let s = if c.maestra {
                Stroke::new(
                    1.5,
                    if ver.color == Color::Ninguno {
                        t.curva_maestra
                    } else {
                        t.sobre_color
                    },
                )
            } else {
                Stroke::new(
                    0.8,
                    if ver.color == Color::Ninguno {
                        t.curva
                    } else {
                        t.sobre_color
                    },
                )
            };
            for l in &c.lineas {
                let v: Vec<Pos2> = if ver.redondas {
                    redondear(l).into_iter().map(xy).collect()
                } else {
                    l.iter().map(|q| xy(*q)).collect()
                };
                g.add(Shape::line(v.clone(), s));
                if c.maestra {
                    rotulo(&g, r, t, &v, &mut ocupado, &corto(c.cota));
                }
            }
        }
    }
    // El vértice que se arrastra se pega a un punto y arrastra sus dos lados.
    let raton = resp.interact_pointer_pos().or(resp.hover_pos());
    let suelta = cam.agarre.zip(raton).map(|(a, m)| (a, iman(p, cam, r, ver, m)));
    for (i, l) in p.lineas.iter().enumerate() {
        let clase = l.clase;
        let elegida = encima.linea == Some(i);
        if !(elegida
            || if clase == Clase::Breakline {
                ver.breaklines
            } else {
                ver.contornos
            })
        {
            continue;
        }
        let mut lugares = trazo_de(p, i);
        if elegida {
            estirar(&mut lugares, suelta);
        }
        let mut v: Vec<Pos2> = lugares.iter().map(|(_, q)| xy(*q)).collect();
        if clase != Clase::Breakline {
            v.extend(v.first().copied());
        }
        let color = if elegida { t.acento } else { t.texto_2 };
        let ancho = if elegida { 2.4 } else { 1.6 };
        if let Tipo::Muro { izquierda, .. } = l.tipo {
            // Rayitas hacia el lado alto, como un talud a pique.
            g.extend(rayas(&v, izquierda, Stroke::new(ancho * 0.7, color)));
            g.add(Shape::line(v, Stroke::new(ancho, color)));
        } else if l.tipo == Tipo::SobreTerreno || l.tipo == Tipo::SoloVista {
            g.extend(Shape::dashed_line(&v, Stroke::new(ancho * 0.7, color), 2.0, 4.0));
        } else if clase == Clase::Breakline {
            g.extend(Shape::dashed_line(&v, Stroke::new(ancho, color), 9.0, 4.0));
        } else {
            g.add(Shape::line(v, Stroke::new(ancho, color)));
        }
        if elegida {
            manijas(&g, r, t, cam, &lugares, cierre(p, i), suelta.is_none());
        }
    }
    for l in encima.propuestas {
        let v: Vec<Pos2> = l.iter().map(|q| xy(*q)).collect();
        g.add(Shape::line(v, Stroke::new(2.2, t.acento)));
    }
    if ver.breaklines {
        for c in &p.cruces {
            g.circle_stroke(xy(c.lugar), 8.0, Stroke::new(2.0, t.corte));
        }
    }
    encima.agua.dibujar(&g, t, &xy);
    if ver.puntos {
        puntos(&g, r, t, p, cam, encima.filtrados.unwrap_or(&[]), &mut ocupado);
    }
    let movida = if ver.comparacion { p.comparacion.as_ref() } else { None };
    if let Some(c) = movida {
        mapa(&g, t, c.piezas.iter().map(|(v, s)| (&v[..], *s)), tope(c.alturas), &xy);
    } else if ver.mapa {
        let piezas = p.explanacion.piezas.iter().map(|q| (&q.vertices[..], q.suelo));
        mapa(&g, t, piezas, tope(p.alturas), &xy);
    }
    if ver.plataforma {
        taludes(&g, t, p, &xy, !ver.mapa && movida.is_none());
        for k in 0..p.plataformas.len() {
            plataforma(
                &g,
                t,
                p,
                k,
                &xy,
                encima.plataforma == Some(k),
                !ver.mapa && movida.is_none(),
            );
        }
        if let (Some(_), Some((lugares, cierre))) = (encima.plataforma, &editable) {
            let mut lugares = lugares.clone();
            if suelta.is_some() {
                estirar(&mut lugares, suelta);
                let v: Vec<Pos2> = lugares.iter().map(|(_, q)| xy(*q)).collect();
                g.add(Shape::closed_line(v, Stroke::new(2.0, t.acento)));
            }
            manijas(&g, r, t, cam, &lugares, *cierre, suelta.is_none());
        }
    }
    if ver.lotes {
        lotes::dibujar(&g, t, p, &xy, encima.lote, &rotulos_de_lotes);
        if let (Some(_), Some((lugares, cierre))) = (encima.lote, &editable) {
            let mut lugares = lugares.clone();
            if suelta.is_some() {
                estirar(&mut lugares, suelta);
                let v: Vec<Pos2> = lugares.iter().map(|(_, q)| xy(*q)).collect();
                g.add(Shape::closed_line(v, Stroke::new(2.0, t.acento)));
            }
            manijas(&g, r, t, cam, &lugares, *cierre, suelta.is_none());
        }
    }
    if ver.ejes {
        // Donde dos se cruzan manda el primero: va último, encima.
        for (k, trazado) in p.trazados.iter().enumerate().rev() {
            let (elegido, vista) = (encima.eje == Some(k), encima.en_eje.0 == k);
            let secciones = (ver.secciones && vista).then(|| (p.ejes[k].secciones, encima.en_eje.2));
            let marca = encima.en_eje.1.filter(|_| vista);
            let nombre = &p.ejes[k].nombre;
            camino::dibujar(&g, r, t, trazado, nombre, &xy, cam.escala, elegido, marca, secciones);
        }
        if let (Some(_), Some((lugares, _))) = (encima.eje, &editable) {
            let mut lugares = lugares.clone();
            estirar(&mut lugares, suelta);
            let v: Vec<Pos2> = lugares.iter().map(|(_, q)| xy(*q)).collect();
            g.extend(Shape::dashed_line(&v, Stroke::new(0.9, t.acento), 3.0, 4.0));
            manijas(&g, r, t, cam, &lugares, None, suelta.is_none());
        }
    }
    if ver.redes {
        let vista = redes::Vista {
            g: &g,
            r,
            t,
            escala: cam.escala,
            elegida: encima.red,
            movida: suelta
                .filter(|_| encima.red.is_some())
                .map(|(a, (q, _))| (a.vertice, q)),
        };
        redes::dibujar(&vista, p, &xy, &mut ocupado);
    }
    if let Some(c) = movida {
        let e = p.extension;
        let zona = [p.esquina[0], p.esquina[1], p.esquina[0] + e[0], p.esquina[1] + e[1]];
        diferencias(&g, r, t, cam, zona, |x, y| p.cotas_de(x, y, true));
        leyenda(&g, r, t, tope(c.alturas));
    } else if ver.mapa {
        diferencias(&g, r, t, cam, p.movido, |x, y| p.cotas(x, y));
        leyenda(&g, r, t, tope(p.alturas));
    }
    if let Some(i) = encima.punto {
        let q = p.puntos[i];
        let c = xy([q.x, q.y]);
        g.circle_stroke(c, 6.0, Stroke::new(2.0, t.acento));
        let texto = format!("{} · {}", p.fichas[i].nombre, num(q.z, 3));
        placa(&g, t, c + vec2(0.0, -17.0), &texto, t.acento_texto);
    }
    if let Some(s) = seccion {
        linea_seccion(&g, t, s.map(xy), encima.marca.map(|d| xy(sobre(s, d))));
    }
    if !encima.leyenda.is_empty() && !ver.mapa && movida.is_none() {
        tematico::leyenda(&g, r, t, encima.leyenda);
    }
    escala_y_norte(&g, r, t, cam);
    if resp.drag_stopped() {
        ev.vertice = suelta;
    }
    if let Some(z) = encima.trazo {
        ev.trazo_listo = dibujar(ui, &g, t, p, cam, ver, &resp, z);
        ev.raton = resp.hover_pos().map(|m| cam.a_mundo(r, m));
        return ev;
    }
    if resp.secondary_clicked()
        && let (Some((v, _)), Some(m)) = (&editable, resp.interact_pointer_pos())
    {
        ev.borrar = v.iter().find(|(_, q)| xy(*q).distance(m) < 9.0).map(|(k, _)| *k);
    }

    ev.raton = resp.hover_pos().map(|m| cam.a_mundo(r, m));
    if resp.clicked()
        && !encima.trazando
        && let Some(m) = resp.interact_pointer_pos()
    {
        let cerca = p
            .puntos
            .iter()
            .enumerate()
            .filter(|(i, _)| ver.puntos && p.a_la_vista(*i))
            .map(|(i, q)| (i, xy([q.x, q.y]).distance(m)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .filter(|(_, d)| *d < 9.0);
        let linea = || {
            (0..p.lineas.len())
                .filter(|i| match p.lineas[*i].clase {
                    Clase::Breakline => ver.breaklines,
                    _ => ver.contornos,
                })
                .find(|i| {
                    let mut v: Vec<Pos2> = trazo_de(p, *i).iter().map(|(_, q)| xy(*q)).collect();
                    if p.lineas[*i].clase != Clase::Breakline {
                        v.extend(v.first().copied());
                    }
                    v.windows(2).any(|w| a_segmento(m, w[0], w[1]) < 6.0)
                })
        };
        let eje = || {
            let linea = |t: &anahi_proyecto::ejes::Trazado| t.linea.iter().map(|q| xy(*q)).collect::<Vec<_>>();
            (p.trazados.iter()).position(|t| linea(t).windows(2).any(|w| a_segmento(m, w[0], w[1]) < 6.0))
        };
        let red = || {
            let camara = p.redes.iter().enumerate().find_map(|(k, q)| {
                let c = q.camaras.iter().position(|c| xy(c.lugar).distance(m) < 9.0)?;
                Some(Clic::Red(k, Elegido::Camara(c)))
            });
            let tubo = || {
                p.redes.iter().enumerate().find_map(|(k, q)| {
                    let (i, d) = q.tubo_cerca(cam.a_mundo(r, m))?;
                    (d * cam.escala < 7.0).then_some(Clic::Red(k, Elegido::Tubo(i)))
                })
            };
            camara.or_else(tubo).filter(|_| ver.redes)
        };
        let lote = || p.lotes.red.en(cam.a_mundo(r, m)).filter(|_| ver.lotes);
        // Con un lote elegido se está trabajando con los lotes: van antes que los puntos de sus esquinas.
        let del_lote = encima.lote.and_then(|(k, _)| {
            let lados = p.lotes.red.lados(k);
            let lado = lados.iter().position(|l| a_segmento(m, xy(l.desde), xy(l.hasta)) < 6.0);
            lado.map(Clic::Lado).or_else(|| lote().map(Clic::Lote))
        });
        // Lo mismo con una red elegida.
        let de_la_red = encima.red.and_then(|_| red());
        ev.clic = de_la_red.or(del_lote).or_else(|| {
            Some(match cerca {
                Some((i, _)) => Clic::Punto(i),
                None if ver.ejes
                    && let Some(k) = eje() =>
                {
                    Clic::Eje(k)
                }
                None if let Some(c) = red() => c,
                None if let Some(i) = linea() => Clic::Linea(i),
                None if let Some(k) = sobre_plataforma(cam.a_mundo(r, m)).filter(|_| ver.plataforma) => {
                    Clic::Plataforma(k)
                }
                None => lote().map_or(Clic::Vacio, Clic::Lote),
            })
        });
    }
    ev
}

/// Vértices con su lugar en la línea o la plataforma.
type Lugares = Vec<(usize, [f64; 2])>;

/// Corre o agrega el vértice que se está arrastrando.
fn estirar(lugares: &mut Lugares, suelta: Option<(Agarre, Marca)>) {
    let Some((a, (q, _))) = suelta else { return };
    let k = lugares
        .iter()
        .position(|(i, _)| *i >= a.vertice)
        .unwrap_or(lugares.len());
    if a.nuevo {
        lugares.insert(k, (a.vertice, q));
    } else if k < lugares.len() {
        lugares[k].1 = q;
    }
}

/// Cuadrados en los vértices y, si `con_medios`, círculos donde se puede agregar uno.
fn manijas(g: &Painter, r: Rect, t: &Tema, cam: &Camara, v: &Lugares, cierre: Option<usize>, con_medios: bool) {
    for (_, q) in medios(r, cam, v, cierre).iter().filter(|_| con_medios) {
        g.circle(*q, 2.5, t.panel, Stroke::new(1.0, t.acento));
    }
    for (_, q) in v {
        g.rect(
            Rect::from_center_size(cam.a_pantalla(r, *q), vec2(7.0, 7.0)),
            1.0,
            t.panel,
            Stroke::new(1.5, t.acento),
            StrokeKind::Middle,
        );
    }
}

fn vertices_de_eje(p: &Proyecto, k: usize) -> Lugares {
    let local = |v: &anahi_formato::slm::VerticeDeEje| [v.este - p.origen[0], v.norte - p.origen[1]];
    p.ejes[k].vertices.iter().map(local).enumerate().collect()
}

/// Vértices en uso de una línea, en planta.
fn trazo_de(p: &Proyecto, i: usize) -> Lugares {
    p.trazos[i].iter().map(|(k, q)| (*k, [q.x, q.y])).collect()
}

/// Dónde se inserta un vértice en el lado que cierra la línea; `None` si es abierta.
fn cierre(p: &Proyecto, i: usize) -> Option<usize> {
    let l = &p.lineas[i];
    (l.clase != Clase::Breakline).then_some(l.vertices.len())
}

/// Medio de cada lado con lugar para agarrarlo, y dónde se insertaría el vértice.
fn medios(r: Rect, cam: &Camara, v: &[(usize, [f64; 2])], cierre: Option<usize>) -> Vec<(usize, Pos2)> {
    let ultimo = cierre.and_then(|i| Some((i, v.last()?.1, v.first()?.1)));
    v.windows(2)
        .map(|w| (w[1].0, w[0].1, w[1].1))
        .chain(ultimo)
        .map(|(i, a, b)| (i, cam.a_pantalla(r, a), cam.a_pantalla(r, b)))
        .filter(|(_, a, b)| a.distance(*b) > 40.0)
        .map(|(i, a, b)| (i, a.lerp(b, 0.5)))
        .collect()
}

fn a_segmento(m: Pos2, a: Pos2, b: Pos2) -> f32 {
    let d = b - a;
    let k = if d.length_sq() > 0.0 {
        ((m - a).dot(d) / d.length_sq()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a + d * k).distance(m)
}

/// El lugar señalado, pegado al punto en uso o al vértice de otra línea que esté cerca.
fn iman(p: &Proyecto, cam: &Camara, r: Rect, ver: &Mostrar, m: Pos2) -> Marca {
    let d = |q: [f64; 2]| cam.a_pantalla(r, q).distance(m);
    let puntos = p.puntos.iter().enumerate().filter(|(i, _)| ver.puntos && p.usado[*i]);
    let vertices = p.trazos.iter().flatten().filter(|_| ver.breaklines);
    puntos
        .map(|(i, q)| ([q.x, q.y], Some(i)))
        .chain(vertices.map(|(_, q)| ([q.x, q.y], None)))
        .chain(p.lotes.red.vertices.iter().filter(|_| ver.lotes).map(|q| (*q, None)))
        .chain(
            (p.redes.iter().flat_map(|q| &q.camaras))
                .filter(|_| ver.redes)
                .map(|c| (c.lugar, None)),
        )
        .map(|c| (d(c.0), c))
        .filter(|(d, _)| *d < 10.0)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or_else(|| (cam.a_mundo(r, m), None), |(_, c)| c)
}

/// Atiende la herramienta de dibujo y muestra lo marcado. Dice si la línea quedó lista.
#[allow(clippy::too_many_arguments)]
fn dibujar(
    ui: &Ui,
    g: &Painter,
    t: &Tema,
    p: &Proyecto,
    cam: &Camara,
    ver: &Mostrar,
    resp: &eframe::egui::Response,
    z: &mut Trazo,
) -> bool {
    use eframe::egui::{CursorIcon, Key};
    let r = resp.rect;
    let xy = |q: [f64; 2]| cam.a_pantalla(r, q);
    let teclas = !ui.ctx().egui_wants_keyboard_input();
    let mut listo = teclas && ui.input(|i| i.key_pressed(Key::Enter));
    if teclas && ui.input(|i| i.key_pressed(Key::Backspace)) {
        z.marcas.pop();
    }
    if z.de_un_clic() {
        return un_clic(ui, g, t, p, cam, ver, resp, z);
    }
    // Un ramal se une al tubo que toca, no solo a sus cámaras.
    let tubo = |m: Pos2| {
        let q = cam.a_mundo(r, m);
        let cerca = |k: &anahi_redes::Red| k.sobre_tubo(q).filter(|(_, d)| d * cam.escala < 8.0);
        (p.redes.iter().filter_map(cerca)).min_by(|a, b| a.1.total_cmp(&b.1))
    };
    let puntero = resp.hover_pos().map(|m| {
        let (q, punto) = iman(p, cam, r, ver, m);
        let suelto = z.que == Que::Red && punto.is_none() && q == cam.a_mundo(r, m);
        if suelto && let Some(red) = z.presion {
            return (m, (acomodar(p, red, &z.marcas, q, 8.0 / cam.escala), None));
        }
        let sobre = tubo(m).filter(|_| suelto && ver.redes);
        (m, sobre.map_or((q, punto), |(q, _)| (q, None)))
    });
    // Una breakline lleva cota en cada vértice: afuera del terreno solo puede ir en un punto.
    let vale = |(q, punto): Marca| z.que != Que::Linea(Clase::Breakline) || p.vertice(q, punto).is_some();
    if let Some((m, marca)) = puntero {
        ui.ctx().set_cursor_icon(if vale(marca) {
            CursorIcon::Crosshair
        } else {
            CursorIcon::NotAllowed
        });
        let sobre = |q: Option<&Marca>| q.is_some_and(|(q, _)| xy(*q).distance(m) < 8.0);
        if resp.clicked() {
            if z.cerrado() && z.marcas.len() > 2 && sobre(z.marcas.first()) {
                listo = true;
            } else if sobre(z.marcas.last()) {
                listo |= resp.double_clicked();
            } else if vale(marca) {
                z.marcas.push(marca);
                // Una división es una recta: con el segundo lugar ya está.
                listo |= z.que == Que::Division && z.completo();
            }
        }
    }
    let mut v: Vec<Pos2> = z.marcas.iter().map(|(q, _)| xy(*q)).collect();
    let firmes = v.len();
    if let Some((_, marca)) = puntero.filter(|(_, m)| vale(*m)) {
        v.push(xy(marca.0));
        if marca.1.is_some() {
            g.circle_stroke(xy(marca.0), 7.0, Stroke::new(1.5, t.acento));
        }
    }
    if z.cerrado() && v.len() > 2 {
        g.extend(Shape::dashed_line(
            &[v[v.len() - 1], v[0]],
            Stroke::new(1.2, t.acento),
            4.0,
            4.0,
        ));
    }
    g.add(Shape::line(v.clone(), Stroke::new(2.2, t.acento)));
    // Los tubos se compran por metro y las cámaras tienen un máximo entre sí.
    if z.que == Que::Red
        && let (Some((_, (q, _))), Some((a, _))) = (puntero, z.marcas.last())
    {
        let largo = (q[0] - a[0]).hypot(q[1] - a[1]);
        placa(
            g,
            t,
            xy(q) + vec2(0.0, -18.0),
            &format!("{} m", num(largo, 2)),
            t.acento_texto,
        );
    }
    for q in &v[..firmes] {
        g.circle(*q, 3.5, t.panel, Stroke::new(1.5, t.acento));
    }
    listo && z.completo()
}

/// Lleva el lugar señalado a un rumbo para el que hay codo o te, y justo a un tubo de la red si pasa cerca.
fn acomodar(p: &Proyecto, red: Option<usize>, marcas: &[Marca], q: [f64; 2], cerca: f64) -> [f64; 2] {
    let nueva = anahi_redes::Red::nueva(String::new(), anahi_redes::Clase::Agua);
    let red = red.and_then(|k| p.redes.get(k)).unwrap_or(&nueva);
    let Some((desde, _)) = marcas.last() else {
        return red.sobre_tubo(q).filter(|(_, d)| *d < cerca).map_or(q, |(q, _)| q);
    };
    let antes = marcas.iter().rev().nth(1).map(|(q, _)| *q);
    let q = red.enderezar(antes, *desde, q);
    red.hasta_un_tubo(*desde, q, cerca).unwrap_or(q)
}

/// Rayas cortas a un lado de una línea, en pantalla.
fn rayas(v: &[Pos2], izquierda: bool, s: Stroke) -> Vec<Shape> {
    let mut salida = Vec::new();
    for w in v.windows(2) {
        let d = w[1] - w[0];
        let largo = d.length();
        // En pantalla la vertical crece hacia abajo.
        let n = d.normalized().rot90() * if izquierda { 5.0 } else { -5.0 };
        let cuantas = ((largo / 7.0) as usize).min(2000);
        salida.extend((0..cuantas).map(|k| {
            let p = w[0] + d * ((k as f32 + 0.5) / cuantas as f32);
            Shape::line_segment([p, p + n], s)
        }));
    }
    salida
}

/// Punto nuevo o lado que se voltea: muestra qué va a pasar y lo hace al primer clic.
#[allow(clippy::too_many_arguments)]
fn un_clic(
    ui: &Ui,
    g: &Painter,
    t: &Tema,
    p: &Proyecto,
    cam: &Camara,
    ver: &Mostrar,
    resp: &eframe::egui::Response,
    z: &mut Trazo,
) -> bool {
    use eframe::egui::CursorIcon;
    let Some(m) = resp.hover_pos() else { return false };
    let xy = |q: [f64; 2]| cam.a_pantalla(resp.rect, q);
    let q = if z.que == Que::Comienzo {
        // Un mojón suele estar levantado: se pega a los puntos, y puede quedar fuera del terreno.
        let (q, _) = iman(p, cam, resp.rect, ver, m);
        g.circle_stroke(xy(q), 7.0, Stroke::new(1.5, t.acento));
        q
    } else {
        cam.a_mundo(resp.rect, m)
    };
    let vale = if z.que == Que::Lado {
        let v = p.volteo(q).filter(|v| v.distancia * cam.escala < 14.0);
        if let Some(v) = v {
            g.line_segment(v.actual.map(xy), Stroke::new(2.4, t.acento));
            g.extend(Shape::dashed_line(
                &v.nuevo.map(xy),
                Stroke::new(1.6, t.acento),
                5.0,
                4.0,
            ));
        }
        v.is_some()
    } else {
        z.que == Que::Comienzo || p.tin.cota(q[0], q[1]).is_some()
    };
    ui.ctx().set_cursor_icon(if vale {
        CursorIcon::Crosshair
    } else {
        CursorIcon::NotAllowed
    });
    if vale && resp.clicked() {
        z.marcas = vec![(q, None)];
        return true;
    }
    false
}

/// Punto de la sección a la distancia `d` de su inicio.
fn sobre([a, b]: &[[f64; 2]; 2], d: f64) -> [f64; 2] {
    let k = d / (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
    [a[0] + k * (b[0] - a[0]), a[1] + k * (b[1] - a[1])]
}

/// Cruz en cada punto y su cota donde entra sin pisar otro rótulo. De cerca, también el número.
fn puntos(g: &Painter, r: Rect, t: &Tema, p: &Proyecto, cam: &Camara, filtrados: &[usize], ocupado: &mut Vec<Rect>) {
    let s = Stroke::new(1.0, t.texto_2);
    let (con_cruz, con_numero) = (cam.escala >= 14.0, cam.escala >= 24.0);
    let en_vista: Vec<(usize, Pos2)> = p
        .puntos
        .iter()
        .enumerate()
        .map(|(i, q)| (i, cam.a_pantalla(r, [q.x, q.y])))
        .filter(|(i, c)| r.contains(*c) && p.a_la_vista(*i))
        .collect();
    let filtrado = |i: usize| filtrados.binary_search(&i).is_ok();
    // Con la vista llena de puntos las cotas no entran: alcanza un punto por lugar de la pantalla.
    if en_vista.len() > 20_000 {
        let mut malla = Mesh::default();
        for (resaltados, color, lado) in [(false, t.deshabilitado, 1.0), (true, t.acento, 2.0)] {
            let lugares: HashSet<(i32, i32)> = en_vista
                .iter()
                .filter(|(i, _)| filtrado(*i) == resaltados)
                .map(|(_, c)| ((c.x / 3.0) as i32, (c.y / 3.0) as i32))
                .collect();
            for (x, y) in lugares {
                let c = pos2(x as f32 * 3.0 + 1.5, y as f32 * 3.0 + 1.5);
                malla.add_colored_rect(Rect::from_center_size(c, vec2(lado, lado)), color);
            }
        }
        g.add(Shape::mesh(malla));
        return;
    }
    const CELDA: f32 = 40.0;
    let celda = |c: Pos2| ((c.x / CELDA) as i32, (c.y / CELDA) as i32);
    let mut vecinos: HashMap<(i32, i32), Vec<(usize, Pos2)>> = HashMap::new();
    for (i, c) in &en_vista {
        vecinos.entry(celda(*c)).or_default().push((*i, *c));
    }
    // ¿Hay otro punto debajo de ese rótulo?
    let pisa = |zona: Rect, i: usize| {
        let (a, b) = (celda(zona.min), celda(zona.max));
        (a.0..=b.0)
            .flat_map(|x| (a.1..=b.1).map(move |y| (x, y)))
            .filter_map(|k| vecinos.get(&k))
            .flatten()
            .any(|(j, o)| *j != i && zona.contains(*o))
    };
    for (i, c) in &en_vista {
        if filtrado(*i) {
            g.circle_filled(*c, 3.0, t.acento);
        }
        // Los que no se usan quedan a la vista, tachados y sin cota.
        if !p.usado[*i] {
            let s = Stroke::new(1.2, t.corte);
            g.line_segment([*c - vec2(3.0, 3.0), *c + vec2(3.0, 3.0)], s);
            g.line_segment([*c - vec2(3.0, -3.0), *c + vec2(3.0, -3.0)], s);
            continue;
        }
        if con_cruz {
            g.line_segment([*c - vec2(2.5, 0.0), *c + vec2(2.5, 0.0)], s);
            g.line_segment([*c - vec2(0.0, 2.5), *c + vec2(0.0, 2.5)], s);
        } else {
            g.circle_filled(*c, 1.2, t.texto_3);
        }
        let q = &p.puntos[*i];
        let zona = Rect::from_min_size(
            *c + vec2(4.0, if con_numero { -13.0 } else { -6.0 }),
            vec2(36.0, if con_numero { 26.0 } else { 12.0 }),
        );
        let aire = if con_cruz { vec2(3.0, 3.0) } else { vec2(16.0, 12.0) };
        if ocupado.iter().any(|o| o.intersects(zona.expand2(aire))) || pisa(zona, *i) {
            continue;
        }
        ocupado.push(zona);
        let abajo = zona.left_bottom() - vec2(0.0, 6.0);
        g.text(abajo, Align2::LEFT_CENTER, num(q.z, 2), letra(10.0), t.texto_2);
        if con_numero {
            let arriba = zona.left_top() + vec2(0.0, 6.0);
            g.text(
                arriba,
                Align2::LEFT_CENTER,
                &p.fichas[*i].nombre,
                letra(10.0),
                t.texto_3,
            );
        }
    }
}

/// Color de una diferencia: rojo de corte o azul de relleno, más intenso cuanto mayor.
fn color_dz(t: &Tema, dz: f64, tope: f64) -> Color32 {
    let k = (dz.abs() / tope).min(1.0) as f32;
    let c = if dz < 0.0 { t.corte } else { t.relleno };
    if dz.abs() < 1e-3 {
        t.panel
    } else {
        // El salto que separa «algo» de «nada» no se aplica a las diferencias de milímetros.
        let base = 0.12 * (dz.abs() / 0.05).min(1.0) as f32;
        mezcla(t.panel, c, base + 0.68 * k)
    }
}

/// Altura del color más intenso: la mayor de la obra, hasta el medio metro siguiente.
fn tope(alturas: [f64; 2]) -> f64 {
    ((alturas[0].max(alturas[1]) * 2.0).ceil() / 2.0).max(0.5)
}

fn mapa<'a>(
    g: &Painter,
    t: &Tema,
    piezas: impl Iterator<Item = (&'a [[f64; 4]], Suelo)>,
    tope: f64,
    xy: &impl Fn([f64; 2]) -> Pos2,
) {
    let mut malla = Mesh::default();
    for (v, _) in piezas.filter(|(_, s)| *s != Suelo::Natural) {
        abanico(&mut malla, v, xy, |v| color_dz(t, v[3] - v[2], tope));
    }
    g.add(Shape::mesh(malla));
}

/// Agrega un polígono convexo a la malla.
fn abanico(m: &mut Mesh, v: &[[f64; 4]], xy: &impl Fn([f64; 2]) -> Pos2, color: impl Fn(&[f64; 4]) -> Color32) {
    let k = m.vertices.len() as u32;
    for q in v {
        m.colored_vertex(xy([q[0], q[1]]), color(q));
    }
    for i in 2..v.len() as u32 {
        m.add_triangle(k, k + i - 1, k + i);
    }
}

/// Diferencia en metros, escrita en su lugar sobre una grilla.
fn diferencias(
    g: &Painter,
    r: Rect,
    t: &Tema,
    cam: &Camara,
    zona: [f64; 4],
    cotas: impl Fn(f64, f64) -> Option<(f64, f64)>,
) {
    let paso = paso_redondo(56.0 / cam.escala);
    let (a, b) = (cam.a_mundo(r, r.left_bottom()), cam.a_mundo(r, r.right_top()));
    // Medio paso corrida, para que los números no caigan sobre la cuadrícula.
    let en_eje = |k: usize| {
        let (desde, hasta) = (zona[k].max(a[k]), zona[k + 2].min(b[k]));
        let primero = (desde / paso - 0.5).ceil();
        (0..)
            .map(move |i| (primero + f64::from(i) + 0.5) * paso)
            .take_while(move |v| *v < hasta)
    };
    for y in en_eje(1) {
        for x in en_eje(0) {
            if let Some((z, fin)) = cotas(x, y)
                && (fin - z).abs() >= 0.005
            {
                let c = cam.a_pantalla(r, [x, y]);
                g.text(c, Align2::CENTER_CENTER, con_signo(fin - z, 2), media(11.0), t.texto);
            }
        }
    }
}

fn leyenda(g: &Painter, r: Rect, t: &Tema, tope: f64) {
    let caja = Rect::from_min_size(r.left_bottom() + vec2(64.0, -84.0), vec2(230.0, 56.0));
    marco(g, t, caja);
    let barra = Rect::from_min_max(caja.min + vec2(12.0, 23.0), caja.max - vec2(12.0, 23.0));
    let mut m = Mesh::default();
    const N: u32 = 24;
    for i in 0..=N {
        let k = f64::from(i) / f64::from(N);
        let x = barra.left() + barra.width() * k as f32;
        let c = color_dz(t, (2.0 * k - 1.0) * tope, tope);
        m.colored_vertex(pos2(x, barra.top()), c);
        m.colored_vertex(pos2(x, barra.bottom()), c);
        if i > 0 {
            let b = 2 * i;
            m.add_triangle(b - 2, b - 1, b);
            m.add_triangle(b - 1, b, b + 1);
        }
    }
    g.add(Shape::mesh(m));
    let arriba = caja.top() + 12.0;
    let abajo = caja.bottom() - 12.0;
    let (i, c, d) = (barra.left(), barra.center().x, barra.right());
    g.text(pos2(i, arriba), Align2::LEFT_CENTER, "Corte", media(11.0), t.corte);
    g.text(pos2(d, arriba), Align2::RIGHT_CENTER, "Relleno", media(11.0), t.relleno);
    let n = |v: f64| format!("{} m", con_signo(v, 1));
    g.text(pos2(i, abajo), Align2::LEFT_CENTER, n(-tope), letra(11.0), t.texto_2);
    g.text(pos2(c, abajo), Align2::CENTER_CENTER, "0", letra(11.0), t.texto_2);
    g.text(pos2(d, abajo), Align2::RIGHT_CENTER, n(tope), letra(11.0), t.texto_2);
}

fn linea_seccion(g: &Painter, t: &Tema, [a, b]: [Pos2; 2], marca: Option<Pos2>) {
    let dir = (b - a).normalized();
    if dir == Vec2::ZERO {
        return;
    }
    g.extend(Shape::dashed_line(&[a, b], Stroke::new(1.6, t.texto), 12.0, 4.0));
    for (c, texto, hacia) in [(a, "A", -dir), (b, "A′", dir)] {
        g.circle(c + hacia * 11.0, 10.0, t.panel, Stroke::new(1.4, t.texto));
        g.text(c + hacia * 11.0, Align2::CENTER_CENTER, texto, semi(11.0), t.texto);
    }
    if let Some(m) = marca {
        g.circle(m, 5.0, t.acento, Stroke::new(1.5, t.panel));
    }
}

pub fn marco(g: &Painter, t: &Tema, r: Rect) {
    g.rect(
        r,
        CornerRadius::same(6),
        t.panel,
        Stroke::new(1.0, t.borde),
        StrokeKind::Inside,
    );
}

fn escala_y_norte(g: &Painter, r: Rect, t: &Tema, cam: &Camara) {
    let largo = paso_redondo(70.0 / cam.escala);
    let ancho = (largo * cam.escala) as f32;
    let caja = Rect::from_min_max(
        r.right_bottom() - vec2(ancho + 62.0, 66.0),
        r.right_bottom() - vec2(12.0, 28.0),
    );
    marco(g, t, caja);
    let s = Stroke::new(1.4, t.texto);
    let y = caja.bottom() - 11.0;
    let (x0, x1) = (caja.left() + 12.0, caja.left() + 12.0 + ancho);
    g.line_segment([pos2(x0, y), pos2(x1, y)], s);
    for x in [x0, x1] {
        g.vline(x, y - 4.0..=y + 4.0, s);
    }
    let texto = format!("{} m", num(largo, 0));
    let medio = pos2(f32::midpoint(x0, x1), y - 11.0);
    g.text(medio, Align2::CENTER_CENTER, texto, letra(11.0), t.texto);
    // La planta siempre tiene el norte arriba.
    let n = pos2(caja.right() - 17.0, caja.top() + 6.0);
    g.add(Shape::convex_polygon(
        vec![n, n + vec2(5.0, 12.0), n + vec2(-5.0, 12.0)],
        t.texto,
        Stroke::NONE,
    ));
    g.text(n + vec2(0.0, 20.0), Align2::CENTER_CENTER, "N", semi(11.0), t.texto);
}

/// Menor de 1, 2 o 5 por una potencia de diez que no baja de `minimo`; nunca menos de un metro.
fn paso_redondo(minimo: f64) -> f64 {
    let base = 10_f64.powf(minimo.max(1.0).log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|k| k * base)
        .find(|p| *p >= minimo)
        .unwrap_or(base * 10.0)
}

/// Cuadrícula UTM con sus coordenadas en el borde: Este abajo y Norte a la izquierda.
fn rejilla(g: &Painter, r: Rect, t: &Tema, cam: &Camara, origen: [f64; 2]) {
    let paso = paso_redondo(95.0 / cam.escala);
    let (a, b) = (cam.a_mundo(r, r.left_bottom()), cam.a_mundo(r, r.right_top()));
    let s = Stroke::new(1.0, t.rejilla);
    let texto = |c: Pos2, ancla, v: f64| {
        g.text(c, ancla, num(v, 0), letra(10.0), t.texto_3);
    };
    let mut x = (a[0] / paso).ceil() * paso;
    while x <= b[0] {
        let px = cam.a_pantalla(r, [x, 0.0]).x;
        g.vline(px, r.y_range(), s);
        if px > r.left() + 90.0 {
            texto(pos2(px + 3.0, r.bottom() - 9.0), Align2::LEFT_CENTER, origen[0] + x);
        }
        x += paso;
    }
    let mut y = (a[1] / paso).ceil() * paso;
    while y <= b[1] {
        let py = cam.a_pantalla(r, [0.0, y]).y;
        g.hline(r.x_range(), py, s);
        // El borde superior izquierdo es de los botones y el inferior, de los estes.
        if py > r.top() + 62.0 && py < r.bottom() - 20.0 {
            texto(pos2(r.left() + 5.0, py - 7.0), Align2::LEFT_CENTER, origen[1] + y);
        }
        y += paso;
    }
}

/// Rótulo de cota sobre la curva, girado con ella y con el fondo tapado.
fn rotulo(g: &Painter, r: Rect, t: &Tema, v: &[Pos2], ocupado: &mut Vec<Rect>, texto: &str) {
    let largo: f32 = v.windows(2).map(|w| w[0].distance(w[1])).sum();
    if largo < 160.0 {
        return;
    }
    let galera = g.layout_no_wrap(texto.to_owned(), media(11.0), t.acento_texto);
    let medio = galera.size().x / 2.0 + 4.0;
    let en = |d: f32| {
        let mut resto = d;
        for w in v.windows(2) {
            let l = w[0].distance(w[1]);
            if resto <= l && l > 0.0 {
                return w[0].lerp(w[1], resto / l);
            }
            resto -= l;
        }
        v[v.len() - 1]
    };
    let c = [0.5, 0.35, 0.65, 0.2, 0.8]
        .map(|f| largo * f)
        .into_iter()
        .find(|d| r.shrink(50.0).contains(en(*d)) && !ocupado.iter().any(|o| o.expand(medio).contains(en(*d))));
    let Some(c) = c else { return };
    let (a, b) = (en(c - medio), en(c + medio));
    let (a, b) = if b.x < a.x { (b, a) } else { (a, b) };
    let dir = (b - a).normalized();
    let m = a.lerp(b, 0.5);
    g.line_segment([m - dir * medio, m + dir * medio], Stroke::new(13.0, t.panel));
    ocupado.push(Rect::from_center_size(
        m,
        vec2(2.0 * medio, 14.0).max(vec2(14.0, 2.0 * medio * dir.y.abs())),
    ));
    let origen = m - dir * (galera.size().x / 2.0) + dir.rot90() * (galera.size().y / 2.0);
    g.add(epaint::TextShape::new(origen, galera, t.acento_texto).with_angle(dir.angle()));
}

/// Fondo, rayado y pie de todos los taludes, y los tramos donde no cierran.
fn taludes(g: &Painter, t: &Tema, p: &Proyecto, xy: &impl Fn([f64; 2]) -> Pos2, con_fondo: bool) {
    let color = |corte: bool| if corte { t.corte } else { t.relleno };
    if con_fondo {
        let mut tapa = Mesh::default();
        let mesas: Vec<Color32> = [Suelo::Corte, Suelo::Relleno]
            .map(|s| mezcla(t.panel, color(s == Suelo::Corte), 0.10))
            .to_vec();
        for q in p.explanacion.piezas.iter().filter(|q| q.suelo != Suelo::Natural) {
            let c = if q.obra {
                mezcla(t.panel, t.acento, 0.07)
            } else {
                mesas[usize::from(q.suelo == Suelo::Relleno)]
            };
            abanico(&mut tapa, &q.vertices, xy, |_| c);
        }
        g.add(Shape::mesh(tapa));
        // Rayado: arranca siempre del borde alto del talud y alterna largo y corto.
        for (i, s) in p.taludes.iter().enumerate() {
            let (alto, bajo) = if s.corte {
                (xy(s.pie), xy(s.borde))
            } else {
                (xy(s.borde), xy(s.pie))
            };
            let fin = if i % 2 == 0 { bajo } else { alto.lerp(bajo, 0.45) };
            g.line_segment([alto, fin], Stroke::new(0.9, color(s.corte)));
        }
    }
    if con_fondo {
        // Las rayas marcan lo que tiene talud: banquetas y franjas quedan lisas.
        let mut lisas = Mesh::default();
        for q in p.explanacion.piezas.iter().filter(|q| q.suelo != Suelo::Natural) {
            if q.banqueta || (q.obra && q.lado.is_some()) {
                let c = mezcla(
                    t.panel,
                    if q.obra {
                        t.acento
                    } else {
                        color(q.suelo == Suelo::Corte)
                    },
                    0.07,
                );
                abanico(&mut lisas, &q.vertices, xy, |_| c);
            }
        }
        g.add(Shape::mesh(lisas));
    }
    for l in &p.explanacion.bordes {
        g.line_segment(l.map(xy), Stroke::new(1.0, t.acento));
    }
    for (l, corte) in &p.pies {
        g.line_segment(l.map(xy), Stroke::new(1.6, color(*corte)));
    }
    let aviso = Stroke::new(4.0, t.corte);
    for a in &p.explanacion.abiertos {
        g.line_segment(a.tramo.map(xy), aviso);
    }
    // Un solo cartel, en el medio del tramo más largo.
    let largo = |a: &&anahi_geom::Abierto| xy(a.tramo[0]).distance(xy(a.tramo[1]));
    let mayor = p
        .explanacion
        .abiertos
        .iter()
        .max_by(|a, b| largo(a).total_cmp(&largo(b)));
    if let Some(a) = mayor {
        let [u, v] = a.tramo.map(xy);
        placa(g, t, u.lerp(v, 0.5), "El talud no cierra", t.corte);
    }
}

fn plataforma(
    g: &Painter,
    t: &Tema,
    p: &Proyecto,
    k: usize,
    xy: &impl Fn([f64; 2]) -> Pos2,
    elegida: bool,
    con_fondo: bool,
) {
    let o = &p.plataformas[k];
    let f = &o.forma;
    let v: Vec<Pos2> = f.vertices.iter().map(|q| xy(*q)).collect();
    let caja = Rect::from_points(&v);
    g.add(Shape::closed_line(
        v,
        Stroke::new(if elegida { 2.6 } else { 1.6 }, t.acento),
    ));
    if !con_fondo {
        return; // sobre el mapa van las diferencias, no los nombres
    }
    // En una rampa larga y angosta, todo en un renglón o nada.
    if caja.height() <= 40.0 && caja.width() > 180.0 {
        let texto = format!("{} · {}", o.nombre, o.cota_escrita(2));
        g.text(caja.center(), Align2::CENTER_CENTER, texto, semi(12.0), t.texto);
    } else if caja.width() > 70.0 && caja.height() > 40.0 {
        let c = xy(rotulo_en(&f.vertices));
        g.text(
            c - vec2(0.0, 9.0),
            Align2::CENTER_CENTER,
            &o.nombre,
            semi(13.0),
            t.texto,
        );
        g.text(
            c + vec2(0.0, 9.0),
            Align2::CENTER_CENTER,
            o.cota_escrita(2),
            letra(13.0),
            t.texto,
        );
        if let Some(k) = f.caida {
            // Flecha hacia donde baja, como en un plano de desagües.
            let (s, n) = (k.acimut.to_radians() as f32).sin_cos();
            let d = vec2(s, -n);
            let de = c + vec2(0.0, 34.0) - d * 14.0;
            g.arrow(de, d * 28.0, Stroke::new(1.6, t.acento));
            let texto = format!("{} %", num(k.pendiente * 100.0, 1));
            g.text(c + vec2(24.0, 34.0), Align2::LEFT_CENTER, texto, letra(12.0), t.texto_2);
        }
    }
    // Los números de los vértices, para saber cuál es cada uno en el panel.
    if elegida && f.vertices.len() <= 40 {
        let centro = caja.center();
        for (i, q) in f.vertices.iter().enumerate() {
            let p = xy(*q);
            // Hacia afuera, para no tapar una plataforma angosta.
            let hacia = (p - centro).normalized();
            let texto = if f.por_vertice() {
                format!("{} · {}", i + 1, num(f.cota_en(*q), 2))
            } else {
                (i + 1).to_string()
            };
            placa(g, t, p + vec2(hacia.x * 34.0, hacia.y * 18.0), &texto, t.texto_2);
        }
    }
    for (texto, color, corte) in [
        (rotulo_talud("Corte", f.talud_corte), t.corte, true),
        (rotulo_talud("Relleno", f.talud_relleno), t.relleno, false),
    ] {
        // En el talud más ancho de ese tipo.
        let mejor = p
            .taludes
            .iter()
            .filter(|s| s.plataforma == k && s.corte == corte)
            .map(|s| (xy(s.borde), xy(s.pie)))
            .max_by(|a, b| a.0.distance(a.1).total_cmp(&b.0.distance(b.1)));
        if let Some((u, v)) = mejor.filter(|(u, v)| u.distance(*v) > 26.0) {
            placa(g, t, u.lerp(v, 0.5), &texto, color);
        }
    }
}

/// Lugar para el nombre: el más alto entre los que tienen aire de sobra. Por el centro suele
/// pasar la sección.
fn rotulo_en(v: &[[f64; 2]]) -> [f64; 2] {
    const N: u32 = 24;
    let (a, b) = extremos(v);
    let local = |q: [f64; 2]| pos2((q[0] - a[0]) as f32, (q[1] - a[1]) as f32);
    let k = |i: u32| f64::from(i) / f64::from(N);
    let lugares: Vec<(f32, [f64; 2])> = (1..N)
        .flat_map(|j| (1..N).map(move |i| (i, j)))
        .map(|(i, j)| [a[0] + k(i) * (b[0] - a[0]), a[1] + k(j) * (b[1] - a[1])])
        .filter(|q| anahi_geom::dentro(v, *q))
        .map(|q| {
            let lados = (0..v.len()).map(|k| (local(v[k]), local(v[(k + 1) % v.len()])));
            (
                lados.map(|(p, s)| a_segmento(local(q), p, s)).fold(f32::MAX, f32::min),
                q,
            )
        })
        .collect();
    let mayor = lugares.iter().map(|l| l.0).fold(0.0, f32::max);
    lugares
        .iter()
        .filter(|l| l.0 >= 0.6 * mayor)
        // A igual altura, el de más aire.
        .max_by(|p, q| p.1[1].total_cmp(&q.1[1]).then(p.0.total_cmp(&q.0)))
        .map_or(a, |l| l.1)
}

/// `Corte 1,5:1`, sin decimales de más.
fn rotulo_talud(nombre: &str, m: f64) -> String {
    format!("{nombre} {}:1", corto(m))
}

pub fn placa(g: &Painter, t: &Tema, c: Pos2, texto: &str, color: Color32) {
    let gal = g.layout_no_wrap(texto.to_owned(), media(11.0), color);
    let r = Rect::from_center_size(c, gal.size() + vec2(8.0, 3.0));
    g.rect_filled(r, 3.0, t.panel);
    g.galley(r.min + vec2(4.0, 1.5), gal, color);
}

pub fn mezcla(a: Color32, b: Color32, k: f32) -> Color32 {
    a.lerp_to_gamma(b, k)
}
