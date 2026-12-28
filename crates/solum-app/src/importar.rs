// SPDX-License-Identifier: GPL-3.0-or-later
//! Importación de puntos: propone cómo leer el archivo y lo muestra antes de aceptarlo.

use std::collections::HashMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anahi_formato::slm::{Fuente, Linea, Origen};
use anahi_formato::texto::{self, Ajuste, Longitud, Rol, Separador};
use anahi_formato::{Lectura, decodificar, landxml, landxml_ejes};
use anahi_geom::{Atipico, Punto, Repetidos, atipicos, repetidos};
use eframe::egui::{
    self, Align, Align2, Color32, ComboBox, Context, DragValue, Layout, Rect, RichText, ScrollArea, Sense, Stroke, Ui,
    pos2, vec2,
};
use egui_extras::{Column, TableBuilder};

use crate::config;
use crate::estilo::{Tema, letra, media, num, semi};
use crate::importar_dxf::Plano;
use crate::importar_grilla::Malla;
use crate::importar_medicion::Libreta;
use crate::importar_nube::Abierta;
use crate::planta::mezcla;
use anahi_proyecto::{Comparado, Proyecto, TOLERANCIA, local, origen_de};
use anahi_proyecto::{gis, sistema};

const PERFILES: &str = "perfiles.txt";
const REGLAS: [(Repetidos, &str); 5] = [
    (Repetidos::Promedio, "Promediar las cotas"),
    (Repetidos::Primero, "Usar el primero"),
    (Repetidos::Ultimo, "Usar el último"),
    (Repetidos::Minima, "Usar la cota más baja"),
    (Repetidos::Maxima, "Usar la cota más alta"),
];

pub enum Salida {
    Sigue,
    Cancelar,
    /// Con lo que haya que decir de los ejes que trae el archivo.
    Listo(Box<Proyecto>, Vec<String>),
    /// Se pidió para comparar con el terreno abierto.
    Comparado(Comparado),
}

/// De qué clase es el archivo, con lo que se puede ajustar de cada una.
enum De {
    Texto,
    LandXml,
    Medicion(Box<Libreta>),
    Dxf(Box<Plano>),
    Nube(Box<Abierta>),
    Grilla(Box<Malla>),
}

pub struct Importar {
    /// En vez de un proyecto nuevo, da el levantamiento para comparar.
    comparar: bool,
    de: De,
    archivo: String,
    original: Vec<u8>,
    contenido: String,
    /// Celdas crudas de cada línea, según el separador elegido. Vacío si no es un texto.
    filas: Vec<Vec<String>>,
    ajuste: Ajuste,
    automatico: Ajuste,
    orden_seguro: bool,
    lectura: Lectura,
    /// Breaklines, contornos y huecos de un DXF.
    lineas: Vec<Linea>,
    /// Cuántos ejes trae un LandXML.
    ejes: usize,
    /// Línea del archivo, o 0, y qué conviene revisar.
    avisos: Vec<(usize, String)>,
    /// Qué falta para poder leer, o por qué no se pudo armar el terreno.
    problema: Option<String>,
    puntos: Vec<Punto>,
    atipicos: Vec<(usize, Atipico)>,
    usar: Vec<bool>,
    errores: HashMap<usize, String>,
    lugares_repetidos: usize,
    diferencia_repetidos: f64,
    regla: Repetidos,
    /// Sistema del archivo, y a cuál se pasa.
    sistema: String,
    destino: Option<String>,
    perfiles: Vec<(String, Ajuste)>,
    perfil: Option<usize>,
    nombre_perfil: String,
}

pub fn elegir_archivo() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Importar puntos")
        .add_filter(
            "Levantamientos y dibujos",
            &[
                "csv", "txt", "xml", "asc", "pts", "xyz", "dat", "dxf", "las", "laz", "e57", "gsi", "sdr", "jxl",
                "raw", "tif", "tiff", "shp", "zip", "geojson", "json", "kml", "kmz",
            ],
        )
        .add_filter("Todos los archivos", &["*"])
        .pick_file()
}

impl Importar {
    pub fn abrir(ruta: &Path) -> Result<Self, String> {
        let no_se_lee = |e: std::io::Error| format!("No pude leer {}: {e}", ruta.display());
        // Una nube no se carga entera: puede pesar más que la memoria.
        let mut firma = [0; 8];
        let hay = std::fs::File::open(ruta)
            .and_then(|mut a| a.read(&mut firma))
            .map_err(no_se_lee)?;
        let firma = &firma[..hay];
        let es_nube = firma.starts_with(b"LASF") || firma == b"ASTM-E57";
        if firma.starts_with(b"AC10") {
            return Err(
                "El archivo es un DWG, que es un formato cerrado. Guardalo como DXF y volvé a probar.".to_owned(),
            );
        }
        if let Some(abierto) = gis::abrir(ruta)? {
            let plano = Plano::de_gis(gis::Terreno::nuevo(abierto)?)?;
            return Self::armada(ruta, De::Dxf(Box::new(plano)), gis::original(ruta)?, String::new());
        }
        let mut es_grilla = anahi_grilla::es_tiff(firma);
        let mut datos = if es_nube || es_grilla {
            Vec::new()
        } else {
            std::fs::read(ruta).map_err(no_se_lee)?
        };
        let es_dxf = firma.starts_with(b"AutoCAD ") || ruta.extension().is_some_and(|e| e.eq_ignore_ascii_case("dxf"));
        let mut contenido = if es_dxf { String::new() } else { decodificar(&datos) };
        if anahi_grilla::es_asc(&contenido) {
            // También puede pesar gigabytes: no se guarda ni se muestra como texto.
            (es_grilla, datos, contenido) = (true, Vec::new(), String::new());
        }
        let de = if es_grilla {
            De::Grilla(Box::new(Malla::abrir(ruta)?))
        } else if es_nube {
            De::Nube(Box::new(Abierta::abrir(ruta)?))
        } else if es_dxf {
            De::Dxf(Box::new(Plano::abrir(&datos)?))
        } else if anahi_crudos::reconocer(&contenido).is_some() {
            De::Medicion(Box::new(Libreta::abrir(&contenido)?))
        } else if landxml::es_landxml(&contenido) {
            De::LandXml
        } else {
            De::Texto
        };
        Self::armada(ruta, de, datos, contenido)
    }

    fn armada(ruta: &Path, de: De, datos: Vec<u8>, contenido: String) -> Result<Self, String> {
        let es_texto = matches!(de, De::Texto);
        let d = texto::detectar(if es_texto { &contenido } else { "" });
        let sistema = match &de {
            De::Nube(n) => (n.ficha().epsg).and_then(|e| anahi_coord::Utm::desde_epsg(e.into()).ok()),
            De::Grilla(m) => m.sistema,
            De::Dxf(p) => p.sistema(),
            De::LandXml => {
                let (nombre, codigo) = landxml::sistema(&contenido);
                (codigo.and_then(|c| anahi_coord::Utm::desde_epsg(c).ok()))
                    .or_else(|| nombre.and_then(|n| sistema::utm(&n)))
            }
            _ => None,
        };
        let mut i = Self {
            comparar: false,
            de,
            archivo: ruta
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
            filas: Vec::new(),
            automatico: d.ajuste.clone(),
            ajuste: d.ajuste,
            orden_seguro: d.orden_seguro || !es_texto,
            lectura: Lectura::default(),
            lineas: Vec::new(),
            ejes: 0,
            avisos: Vec::new(),
            problema: None,
            puntos: Vec::new(),
            atipicos: Vec::new(),
            usar: Vec::new(),
            errores: HashMap::new(),
            lugares_repetidos: 0,
            diferencia_repetidos: 0.0,
            regla: Repetidos::Promedio,
            sistema: sistema.map_or_else(|| sistema::SIN_DEFINIR.to_owned(), anahi_coord::Utm::nombre),
            destino: None,
            perfiles: leer_perfiles(),
            perfil: None,
            nombre_perfil: String::new(),
            contenido,
            original: datos,
        };
        if es_texto {
            i.partir();
        }
        i.leer();
        match i.problema.take() {
            // En un texto se puede corregir cómo se lee; en los demás no hay nada que hacer.
            Some(e) if !es_texto => return Err(e),
            p => i.problema = p,
        }
        Ok(i)
    }

    /// Va a comparar con un terreno que está en ese sistema.
    pub fn para_comparar(&mut self, sistema: &str) {
        self.comparar = true;
        if sistema::utm(sistema).is_some() {
            self.destino = Some(sistema.to_owned());
        }
        if self.sistema == sistema::SIN_DEFINIR {
            sistema.clone_into(&mut self.sistema);
        }
    }

    fn partir(&mut self) {
        let s = self.ajuste.separador;
        self.filas = self.contenido.lines().map(|l| texto::partir(l, s)).collect();
        let ancho = self.filas.iter().take(500).map(Vec::len).max().unwrap_or(0);
        self.ajuste.columnas.resize(ancho, Rol::Ignorar);
    }

    fn leer(&mut self) {
        self.problema = None;
        self.avisos.clear();
        self.lineas.clear();
        let leida = match &self.de {
            De::Texto => texto::leer(&self.contenido, &self.ajuste),
            De::LandXml => landxml::leer(&self.contenido).inspect(|l| {
                if let Some(u) = l.pasado_de {
                    let texto = format!("El archivo está en {}: se pasa a metros.", u.nombre().to_lowercase());
                    self.avisos.push((0, texto));
                }
                self.ejes = landxml_ejes::leer(&self.contenido).map_or(0, |v| v.len());
                if self.ejes > 0 && !self.comparar {
                    let n = self.ejes;
                    let texto = if n == 1 {
                        "El archivo trae un eje, que también se importa.".to_owned()
                    } else {
                        format!("El archivo trae {n} ejes, que también se importan.")
                    };
                    self.avisos.push((0, texto));
                }
            }),
            De::Medicion(l) => {
                let c = l.calcular();
                let texto = "Leer mediciones de la estación está en prueba: compará algunas coordenadas con las de tu \
                             programa.";
                self.avisos.push((0, texto.to_owned()));
                self.avisos.extend(c.avisos);
                Ok(c.lectura)
            }
            De::Dxf(p) => {
                let t = p.traer();
                (self.lineas, self.avisos) = (t.lineas, t.avisos);
                Ok(t.lectura)
            }
            De::Grilla(m) => {
                self.avisos = m.avisos();
                m.leer()
            }
            // Llegan cuando termina la lectura.
            De::Nube(_) => return,
        };
        self.lectura = leida.unwrap_or_else(|e| {
            self.problema = Some(e);
            Lectura::default()
        });
        self.revisar();
    }

    /// Pasa a coordenadas locales y busca lo que conviene mirar antes de aceptar.
    fn revisar(&mut self) {
        let l = &self.lectura;
        let origen = origen_de(&l.puntos);
        self.puntos = l.puntos.iter().map(|p| local(p, origen)).collect();
        self.errores = l.errores.iter().cloned().collect();
        self.usar = match &l.superficie {
            // Los puntos que la superficie no usa estaban descartados en el programa de origen.
            Some(s) => {
                let mut v = vec![false; self.puntos.len()];
                s.caras.iter().flatten().for_each(|i| v[*i] = true);
                v
            }
            None => vec![true; self.puntos.len()],
        };
        self.atipicos = atipicos(&self.puntos);
        let grupos = repetidos(&self.puntos, TOLERANCIA);
        self.lugares_repetidos = grupos.len();
        self.diferencia_repetidos = grupos
            .iter()
            .map(|g| {
                let (a, b) = g.iter().fold((f64::MAX, f64::MIN), |(a, b), i| {
                    (a.min(self.puntos[*i].z), b.max(self.puntos[*i].z))
                });
                b - a
            })
            .fold(0.0, f64::max);
    }

    fn armar(&self) -> Result<Salida, String> {
        let (mut puntos, mut lineas) = (self.lectura.puntos.clone(), self.lineas.clone());
        let destino = self.destino.as_ref().filter(|d| **d != self.sistema);
        let conversion = destino.and_then(|d| sistema::utm(&self.sistema).zip(sistema::utm(d)));
        if let Some((de, a)) = conversion {
            sistema::convertir(&mut puntos, &self.usar, &mut lineas, de, a)?;
        }
        let fuente = Fuente {
            archivo: self.archivo.clone(),
            original: match &self.de {
                De::Nube(n) => n.descripcion(&self.archivo),
                De::Grilla(m) => m.descripcion(&self.archivo),
                _ => self.original.clone(),
            },
            origen: match &self.de {
                De::Texto => Origen::Texto(self.ajuste.clone()),
                De::LandXml => Origen::LandXml,
                De::Medicion(l) => Origen::Medicion {
                    correcciones: l.correcciones(),
                },
                De::Dxf(p) if p.es_gis() => Origen::Gis,
                De::Dxf(_) => Origen::Dxf,
                De::Nube(_) => Origen::Nube,
                De::Grilla(_) => Origen::Grilla,
            },
            sistema_original: conversion.is_some().then(|| self.sistema.clone()),
            puntos: puntos.into(),
            caras: self
                .lectura
                .superficie
                .as_ref()
                .map_or_else(Vec::new, |s| s.caras.clone()),
        };
        let excluidos = (0..self.puntos.len()).filter(|i| !self.usar[*i]).collect();
        if self.comparar {
            return Ok(Salida::Comparado(Comparado {
                fuente: Arc::new(fuente),
                excluidos,
                repetidos: self.regla,
            }));
        }
        let mut p = Proyecto::importado(
            fuente,
            excluidos,
            lineas,
            self.regla,
            destino.filter(|_| conversion.is_some()).unwrap_or(&self.sistema),
        )?;
        let mut ejes = Vec::new();
        if self.ejes > 0 {
            // Al cambiar de sistema las curvas dejan de ser círculos exactos: no se los pasa sin decirlo.
            if conversion.is_some() {
                ejes.push("No se trajeron, porque el archivo se pasó a otro sistema de coordenadas.".to_owned());
            } else {
                ejes = p.traer_ejes(&self.contenido).map_or_else(|e| vec![e], |r| r.avisos);
            }
        }
        Ok(Salida::Listo(Box::new(p), ejes))
    }

    pub fn mostrar(&mut self, ctx: &Context, t: &Tema) -> Salida {
        if let De::Nube(n) = &mut self.de
            && let Some(r) = n.recibir()
        {
            match r {
                Ok(puntos) => {
                    self.problema = None;
                    self.avisos = n.avisos();
                    self.lectura.puntos = puntos;
                }
                Err(e) => {
                    self.problema = Some(e);
                    self.lectura.puntos.clear();
                }
            }
            self.revisar();
        }
        let pantalla = ctx.content_rect().size();
        let tamano = vec2((pantalla.x - 90.0).min(1160.0), (pantalla.y - 100.0).min(700.0));
        let m = egui::Modal::new(egui::Id::unique("importar"))
            .frame(egui::Frame::popup(&ctx.global_style()).inner_margin(18))
            .show(ctx, |ui| {
                ui.set_min_size(tamano);
                ui.set_max_size(tamano);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if self.comparar {
                            "Comparar con otro levantamiento"
                        } else {
                            "Importar puntos"
                        })
                        .font(semi(15.0)),
                    );
                    ui.label(RichText::new(&self.archivo).color(t.texto_2));
                });
                ui.add_space(4.0);
                self.opciones(ui, t);
                ui.add_space(6.0);
                let alto = ui.available_height() - 46.0;
                let ancho_mapa = 350.0;
                ui.allocate_ui_with_layout(vec2(tamano.x, alto), Layout::left_to_right(Align::Min), |ui| {
                    let tabla = vec2(tamano.x - ancho_mapa - 16.0, alto);
                    ui.allocate_ui_with_layout(tabla, Layout::top_down(Align::Min), |ui| {
                        ui.set_min_size(tabla);
                        self.vista_previa(ui, t);
                    });
                    ui.add_space(8.0);
                    ui.allocate_ui_with_layout(vec2(ancho_mapa, alto), Layout::top_down(Align::Min), |ui| {
                        // La grilla ya se ve en grande.
                        if !matches!(self.de, De::Grilla(_)) {
                            self.mapa(ui, t);
                            ui.add_space(6.0);
                        }
                        self.revision(ui, t);
                    });
                });
                ui.add_space(8.0);
                self.pie(ui, t)
            });
        if m.should_close() && matches!(m.inner, Salida::Sigue) {
            return Salida::Cancelar;
        }
        m.inner
    }

    fn opciones(&mut self, ui: &mut Ui, t: &Tema) {
        let antes = self.ajuste.clone();
        let rotulo = |ui: &mut Ui, s: &str| {
            ui.label(RichText::new(s).color(t.texto_2));
        };
        ui.horizontal(|ui| {
            if matches!(self.de, De::Texto) {
                rotulo(ui, "Perfil");
                let actual = self
                    .perfil
                    .map_or("Automático", |i| self.perfiles[i].0.as_str())
                    .to_owned();
                ComboBox::from_id_salt("perfil")
                    .width(130.0)
                    .selected_text(actual)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(self.perfil.is_none(), "Automático").clicked() {
                            self.perfil = None;
                            self.ajuste = self.automatico.clone();
                        }
                        for (i, (nombre, a)) in self.perfiles.iter().enumerate() {
                            if ui.selectable_label(self.perfil == Some(i), nombre).clicked() {
                                self.perfil = Some(i);
                                self.ajuste = a.clone();
                            }
                        }
                    });
                ui.add_space(8.0);
                rotulo(ui, "Separador");
                ComboBox::from_id_salt("separador")
                    .width(110.0)
                    .selected_text(self.ajuste.separador.nombre())
                    .show_ui(ui, |ui| {
                        for s in Separador::TODOS {
                            ui.selectable_value(&mut self.ajuste.separador, s, s.nombre());
                        }
                    });
                ui.add_space(8.0);
                rotulo(ui, "Decimal");
                ComboBox::from_id_salt("decimal")
                    .width(76.0)
                    .selected_text(if self.ajuste.decimal_coma { "Coma" } else { "Punto" })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.ajuste.decimal_coma, false, "Punto");
                        ui.selectable_value(&mut self.ajuste.decimal_coma, true, "Coma");
                    });
                ui.add_space(8.0);
                rotulo(ui, "Unidad");
                ComboBox::from_id_salt("longitud")
                    .width(100.0)
                    .selected_text(self.ajuste.unidad.nombre())
                    .show_ui(ui, |ui| {
                        for u in Longitud::TODAS {
                            ui.selectable_value(&mut self.ajuste.unidad, u, u.nombre());
                        }
                    });
                ui.add_space(8.0);
                rotulo(ui, "Líneas de encabezado");
                ui.add(
                    DragValue::new(&mut self.ajuste.encabezado)
                        .range(0..=self.filas.len())
                        .speed(0.05),
                );
                ui.add_space(8.0);
            }
        });
        ui.horizontal(|ui| {
            rotulo(ui, "Coordenadas del archivo");
            ComboBox::from_id_salt("sistema")
                .width(190.0)
                .selected_text(&self.sistema)
                .show_ui(ui, |ui| {
                    for s in sistema::lista() {
                        ui.selectable_value(&mut self.sistema, s.clone(), s);
                    }
                });
            if sistema::utm(&self.sistema).is_none() {
                return;
            }
            ui.add_space(8.0);
            if self.comparar {
                if let Some(d) = self.destino.as_ref().filter(|d| **d != self.sistema) {
                    rotulo(ui, &format!("Se pasan a {d}, que es el del proyecto."));
                }
                return;
            }
            rotulo(ui, "Convertir a");
            ComboBox::from_id_salt("destino")
                .width(190.0)
                .selected_text(self.destino.as_deref().unwrap_or("No convertir"))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.destino, None, "No convertir");
                    for s in sistema::lista().into_iter().filter(|s| sistema::utm(s).is_some()) {
                        ui.selectable_value(&mut self.destino, Some(s.clone()), s);
                    }
                });
        });
        if self.ajuste != antes {
            if self.ajuste.separador != antes.separador {
                self.partir();
            }
            self.ajuste
                .columnas
                .resize(antes.columnas.len().max(self.ajuste.columnas.len()), Rol::Ignorar);
            self.leer();
        }
    }

    /// El archivo tal como está, con lo que Solum entiende de cada columna.
    fn vista_previa(&mut self, ui: &mut Ui, t: &Tema) {
        match &mut self.de {
            De::Dxf(p) => {
                if p.mostrar(ui, t) {
                    self.leer();
                }
                return;
            }
            De::Nube(n) => return n.mostrar(ui, t),
            De::Grilla(m) => {
                if m.mostrar(ui, t) {
                    self.leer();
                }
                return;
            }
            De::Medicion(l) => {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut l.ver_mediciones, false, "Coordenadas");
                    ui.selectable_value(&mut l.ver_mediciones, true, "Mediciones y alturas");
                });
                ui.add_space(4.0);
                if l.ver_mediciones {
                    if l.mostrar(ui, t) {
                        self.leer();
                    }
                    return;
                }
            }
            _ => {}
        }
        if !matches!(self.de, De::Texto) {
            let puntos = &self.lectura.puntos;
            let titulos = ["Punto", "Norte", "Este", "Cota", "Código"];
            rejilla(ui, titulos.len(), |i, ui| {
                ui.label(RichText::new(titulos[i]).font(media(12.0)).color(t.texto_3));
            })
            .body(|b| {
                b.rows(22.0, puntos.len(), |mut f| {
                    let p = &puntos[f.index()];
                    for c in [&p.nombre, &num(p.norte, 3), &num(p.este, 3), &num(p.cota, 3), &p.codigo] {
                        f.col(|ui| {
                            ui.label(c);
                        });
                    }
                });
            });
            return;
        }
        let mut cambio = None;
        let columnas = self.ajuste.columnas.clone();
        let (filas, errores, encabezado) = (&self.filas, &self.errores, self.ajuste.encabezado);
        ScrollArea::horizontal().auto_shrink(false).show(ui, |ui| {
            rejilla(ui, columnas.len() + 1, |i, ui| {
                if i == 0 {
                    ui.label(RichText::new("Línea").font(media(12.0)).color(t.texto_3));
                    return;
                }
                let mut rol = columnas[i - 1];
                ComboBox::from_id_salt(("columna", i))
                    .width(ui.available_width() - 6.0)
                    .selected_text(RichText::new(rol.nombre()).color(if rol == Rol::Ignorar {
                        t.texto_3
                    } else {
                        t.acento_texto
                    }))
                    .show_ui(ui, |ui| {
                        for r in Rol::TODOS {
                            if ui.selectable_value(&mut rol, r, r.nombre()).changed() {
                                cambio = Some((i - 1, r));
                            }
                        }
                    });
            })
            .body(|b| {
                b.rows(22.0, filas.len(), |mut f| {
                    let i = f.index();
                    let error = errores.get(&(i + 1));
                    let color = if error.is_some() {
                        t.corte
                    } else if i < encabezado {
                        t.texto_3
                    } else {
                        t.texto
                    };
                    f.col(|ui| {
                        ui.label(RichText::new((i + 1).to_string()).color(t.texto_3));
                    });
                    for k in 0..columnas.len() {
                        f.col(|ui| {
                            let r = ui.label(RichText::new(filas[i].get(k).map_or("", |c| c)).color(color));
                            if let Some(e) = error {
                                r.on_hover_text(e);
                            }
                        });
                    }
                });
            });
        });
        if let Some((k, r)) = cambio {
            // Cada dato sale de una sola columna: la que lo tenía queda libre.
            for c in &mut self.ajuste.columnas {
                if *c == r {
                    *c = Rol::Ignorar;
                }
            }
            self.ajuste.columnas[k] = r;
            self.orden_seguro = true;
            self.leer();
        }
    }

    /// Los puntos en planta: un Norte y un Este cambiados se notan enseguida.
    fn mapa(&self, ui: &mut Ui, t: &Tema) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 230.0), Sense::hover());
        let g = ui.painter_at(r);
        g.rect(r, 6.0, t.fondo, Stroke::new(1.0, t.borde), egui::StrokeKind::Inside);
        let lejos = |i: usize| self.atipicos.iter().any(|(j, a)| *j == i && *a == Atipico::Lejos);
        let cerca: Vec<usize> = if self.atipicos.iter().any(|(_, a)| *a == Atipico::Lejos) {
            (0..self.puntos.len()).filter(|i| !lejos(*i)).collect()
        } else {
            (0..self.puntos.len()).collect()
        };
        if cerca.is_empty() {
            let texto = "Sin puntos para mostrar";
            g.text(r.center(), Align2::CENTER_CENTER, texto, letra(12.0), t.texto_3);
            return;
        }
        let caja = |eje: fn(&Punto) -> f64| {
            cerca
                .iter()
                .map(|i| eje(&self.puntos[*i]))
                .fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)))
        };
        let ((x0, x1), (y0, y1)) = (caja(|p| p.x), caja(|p| p.y));
        let util = Rect::from_min_max(r.min + vec2(14.0, 14.0), r.max - vec2(14.0, 30.0));
        let k = (f64::from(util.width()) / (x1 - x0).max(0.1)).min(f64::from(util.height()) / (y1 - y0).max(0.1));
        let (cx, cy) = (f64::midpoint(x0, x1), f64::midpoint(y0, y1));
        let en = |p: &Punto| {
            pos2(
                util.center().x + ((p.x - cx) * k) as f32,
                util.center().y - ((p.y - cy) * k) as f32,
            )
        };
        // Con cientos de miles de puntos alcanza una muestra.
        let salto = cerca.len().div_ceil(6000);
        for k in 0..cerca.len() / salto {
            // Salteado y no parejo: una grilla muestreada parejo dibuja franjas que no existen.
            let i = cerca[k * salto + k * 7919 % salto];
            g.circle_filled(en(&self.puntos[i]), 1.3, t.texto_2);
        }
        for (i, a) in &self.atipicos {
            if *a != Atipico::Lejos {
                let color = if self.usar[*i] { t.corte } else { t.texto_3 };
                g.circle_stroke(en(&self.puntos[*i]), 5.0, Stroke::new(1.6, color));
            }
        }
        let abajo = r.left_bottom() + vec2(12.0, -14.0);
        let texto = format!("Este-oeste {} m · Norte-sur {} m", num(x1 - x0, 0), num(y1 - y0, 0));
        g.text(abajo, Align2::LEFT_CENTER, texto, letra(11.0), t.texto_2);
        g.text(
            r.right_top() + vec2(-14.0, 14.0),
            Align2::CENTER_CENTER,
            "N ↑",
            semi(11.0),
            t.texto_2,
        );
    }

    fn revision(&mut self, ui: &mut Ui, t: &Tema) {
        const LISTA: usize = 200;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !self.orden_seguro && !self.puntos.is_empty() {
                aviso(
                    ui,
                    t,
                    "El archivo no dice cuál columna es Norte y cuál es Este. Compará el mapa con tu terreno.",
                );
                if ui.button("Intercambiar Norte y Este").clicked() {
                    for c in &mut self.ajuste.columnas {
                        *c = match *c {
                            Rol::Norte => Rol::Este,
                            Rol::Este => Rol::Norte,
                            c => c,
                        };
                    }
                    self.leer();
                }
                ui.add_space(8.0);
            }
            if !self.avisos.is_empty() {
                for (linea, a) in self.avisos.iter().take(LISTA) {
                    if *linea == 0 {
                        aviso(ui, t, a);
                    } else {
                        ui.label(RichText::new(format!("Línea {linea}: {a}")).color(t.texto_2));
                    }
                }
                if self.avisos.len() > LISTA {
                    let mas = self.avisos.len() - LISTA;
                    ui.label(RichText::new(format!("Y {mas} más.")).color(t.texto_3));
                }
                ui.add_space(8.0);
            }
            if let Some(s) = self
                .lectura
                .superficie
                .as_ref()
                .filter(|_| !matches!(self.de, De::Grilla(_)))
            {
                let n = |v: usize| num(v as f64, 0);
                let mut texto = format!(
                    "Trae la superficie «{}» con {} triángulos: se usa tal cual.",
                    s.nombre,
                    n(s.caras.len())
                );
                if s.otras > 0 {
                    texto += &format!(" Hay {} más en el archivo, que no se leen.", n(s.otras));
                }
                aviso(ui, t, &texto);
                ui.add_space(8.0);
            }
            if !self.atipicos.is_empty() {
                let n = self.atipicos.len();
                let titulo = if n == 1 {
                    "1 punto llama la atención".to_owned()
                } else {
                    format!("{n} puntos llaman la atención")
                };
                aviso(ui, t, &format!("{titulo}. Destildá los que no quieras usar."));
                for (i, a) in self.atipicos.iter().take(LISTA) {
                    let p = &self.lectura.puntos[*i];
                    let que = match a {
                        Atipico::Lejos => "muy lejos del resto".to_owned(),
                        Atipico::Cota(d) if *d > 0.0 => format!("{} m sobre sus vecinos", num(*d, 2)),
                        Atipico::Cota(d) => format!("{} m bajo sus vecinos", num(-d, 2)),
                    };
                    let texto = format!("Punto {} · cota {} · {que}", p.nombre, num(p.cota, 2));
                    ui.checkbox(&mut self.usar[*i], texto);
                }
                ui.add_space(8.0);
            }
            if self.lugares_repetidos > 0 {
                let texto = format!(
                    "Puntos repetidos en {} {}, con hasta {} m de diferencia de cota.",
                    self.lugares_repetidos,
                    if self.lugares_repetidos == 1 {
                        "lugar"
                    } else {
                        "lugares"
                    },
                    num(self.diferencia_repetidos, 3)
                );
                aviso(ui, t, &texto);
                let nombre = REGLAS.iter().find(|(r, _)| *r == self.regla).map_or("", |(_, n)| n);
                ComboBox::from_id_salt("regla")
                    .width(200.0)
                    .selected_text(nombre)
                    .show_ui(ui, |ui| {
                        for (r, n) in REGLAS {
                            ui.selectable_value(&mut self.regla, r, n);
                        }
                    });
                ui.add_space(8.0);
            }
            let malas = &self.lectura.errores;
            if !malas.is_empty() {
                let n = malas.len();
                let titulo = if n == 1 {
                    "1 fila no se pudo leer".to_owned()
                } else {
                    format!("{n} filas no se pudieron leer")
                };
                aviso(ui, t, &format!("{titulo}:"));
                for (linea, e) in malas.iter().take(LISTA) {
                    ui.label(RichText::new(format!("Línea {linea}: {e}")).color(t.texto_2));
                }
                if n > LISTA {
                    ui.label(RichText::new(format!("Y {} más.", n - LISTA)).color(t.texto_3));
                }
            }
        });
    }

    fn pie(&mut self, ui: &mut Ui, t: &Tema) -> Salida {
        let mut salida = Salida::Sigue;
        ui.horizontal(|ui| {
            let n = self.usar.iter().filter(|u| **u).count();
            let leyendo = matches!(&self.de, De::Nube(n) if n.leyendo());
            match &self.problema {
                Some(p) => ui.label(RichText::new(p).color(t.corte)),
                None => ui.label(RichText::new(format!("{} puntos para importar", num(n as f64, 0))).font(media(13.0))),
            };
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let boton = egui::Button::new(RichText::new("Importar").font(media(13.0)).color(Color32::WHITE))
                    .fill(mezcla(t.acento, Color32::BLACK, if t.oscuro { 0.35 } else { 0.12 }));
                if ui.add_enabled(n >= 3 && !leyendo, boton).clicked() {
                    match self.armar() {
                        Ok(s) => salida = s,
                        Err(e) => self.problema = Some(e),
                    }
                }
                if ui.button("Cancelar").clicked() {
                    salida = Salida::Cancelar;
                }
                if matches!(self.de, De::Texto) {
                    ui.add_space(16.0);
                    let nombre = self.nombre_perfil.trim().to_owned();
                    if ui
                        .add_enabled(!nombre.is_empty(), egui::Button::new("Guardar perfil"))
                        .clicked()
                    {
                        self.guardar_perfil(nombre);
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut self.nombre_perfil)
                            .hint_text("Nombre del equipo")
                            .desired_width(150.0),
                    );
                }
            });
        });
        salida
    }

    fn guardar_perfil(&mut self, nombre: String) {
        let i = self
            .perfiles
            .iter()
            .position(|(n, _)| *n == nombre)
            .unwrap_or(self.perfiles.len());
        if i == self.perfiles.len() {
            self.perfiles.push((nombre, self.ajuste.clone()));
        } else {
            self.perfiles[i].1 = self.ajuste.clone();
        }
        self.perfil = Some(i);
        self.nombre_perfil.clear();
        if let Err(e) = escribir_perfiles(&self.perfiles) {
            self.problema = Some(format!("No pude guardar el perfil: {e}"));
        }
    }
}

fn aviso(ui: &mut Ui, t: &Tema, texto: &str) {
    ui.label(RichText::new(texto).font(media(12.5)).color(t.texto));
}

fn rejilla<'a>(ui: &'a mut Ui, columnas: usize, mut titulo: impl FnMut(usize, &mut Ui)) -> egui_extras::Table<'a> {
    let ancho = ((ui.available_width() - 80.0) / (columnas.max(2) - 1) as f32 - 8.0).max(112.0);
    let mut tb = TableBuilder::new(ui)
        .striped(true)
        .cell_layout(Layout::left_to_right(Align::Center))
        .min_scrolled_height(0.0)
        .auto_shrink(false);
    for i in 0..columnas {
        tb = tb.column(Column::exact(if i == 0 { 62.0 } else { ancho }).clip(true));
    }
    tb.header(32.0, |mut h| {
        for i in 0..columnas {
            h.col(|ui| titulo(i, ui));
        }
    })
}

fn leer_perfiles() -> Vec<(String, Ajuste)> {
    config::leer(PERFILES).map_or_else(Vec::new, |s| s.lines().filter_map(texto::perfil_de_linea).collect())
}

fn escribir_perfiles(p: &[(String, Ajuste)]) -> std::io::Result<()> {
    let s: String = p.iter().map(|(n, a)| texto::perfil_a_linea(n, a) + "\n").collect();
    config::escribir(PERFILES, &s)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use super::*;

    fn abrir(nombre: &str, texto: &str) -> Result<Importar, String> {
        let ruta = std::env::temp_dir().join(format!("solum-{}-{nombre}", std::process::id()));
        std::fs::write(&ruta, texto).unwrap();
        let i = Importar::abrir(&ruta);
        std::fs::remove_file(&ruta).unwrap();
        i
    }

    /// Plano inclinado de 10 × 10 puntos cada 10 m, en UTM, con lo que se agregue al final.
    fn plano(extra: &str) -> String {
        let fila = |k: u32| {
            let (x, y) = (k % 10 * 10, k / 10 * 10);
            format!(
                "{},{},{},{:.2},TN\n",
                k + 1,
                7_201_350 + y,
                561_800 + x,
                100.0 + f64::from(x) * 0.05
            )
        };
        (0..100).map(fila).collect::<String>() + extra
    }

    #[test]
    fn del_archivo_al_terreno() {
        // Un punto con la cota mal tipeada, otro en 0,0 y uno repetido a 10 cm más de cota.
        let extra = "101,7201355,561805,1002.5,X\n102,0,0,0,X\n103,7201350,561800,100.10,BASE\n";
        let mut i = abrir("plano.csv", &plano(extra)).unwrap();
        assert_eq!(i.atipicos.iter().map(|(k, _)| *k).collect::<Vec<_>>(), [100, 101]);
        assert_eq!(i.lugares_repetidos, 1);
        assert!((i.diferencia_repetidos - 0.1).abs() < 1e-9);
        for k in [100, 101] {
            i.usar[k] = false;
        }
        i.para_comparar("");
        assert!(matches!(i.armar(), Ok(Salida::Comparado(c)) if c.excluidos == [100, 101]));
        i.comparar = false;
        let Ok(Salida::Listo(p, _)) = i.armar() else { panic!() };
        assert_eq!((p.en_uso(), p.tin.vertices.len()), (101, 100));
        assert_eq!(p.origen, [561_000.0, 7_201_000.0]);
        assert!((p.tin.estadisticas().area - 8100.0).abs() < 1e-6);
        assert!((p.tin.cota(845.0, 395.0).unwrap() - 102.25).abs() < 1e-9);
        assert!((p.tin.cota(800.0, 350.0).unwrap() - 100.05).abs() < 1e-9);
        assert_eq!(p.fichas[102].codigo, "BASE");
    }

    #[test]
    fn convierte_al_sistema_elegido() {
        let mut i = abrir("zona.csv", &plano("")).unwrap();
        let [de, a] = ["WGS 84 / UTM 21S", "SIRGAS 2000 / UTM 20S"].map(str::to_owned);
        (i.sistema, i.destino) = (de.clone(), Some(a.clone()));
        let Ok(Salida::Listo(p, _)) = i.armar() else { panic!() };
        assert_eq!(
            (p.sistema.as_str(), p.fuente.sistema_original.as_ref()),
            (a.as_str(), Some(&de))
        );
        assert!(p.fichas[0].este > 1.1e6, "{:?}", p.fichas[0]);
        // Sin elegir destino queda como vino.
        i.destino = None;
        let Ok(Salida::Listo(p, _)) = i.armar() else { panic!() };
        assert_eq!((p.sistema, p.fichas[0].este), (de, 561_800.0));
        // Para comparar se pasa al del proyecto.
        i.para_comparar(&a);
        assert!(matches!(i.armar(), Ok(Salida::Comparado(c)) if c.fuente.puntos[0].este > 1.1e6));
    }

    #[test]
    fn un_landxml_trae_tambien_los_ejes() {
        let mut p = Proyecto::ejemplo().unwrap();
        let [x, y] = p.centro();
        p.agregar_eje(&[[x - 60.0, y - 20.0], [x, y + 10.0], [x + 60.0, y - 5.0]])
            .unwrap();
        let mut i = abrir("camino.xml", &p.landxml(["2026-12-24", "10:00:00"])).unwrap();
        assert!(i.avisos.iter().any(|(_, a)| a.contains("trae un eje")));
        let Ok(Salida::Listo(q, dicho)) = i.armar() else {
            panic!()
        };
        assert!(dicho.is_empty() && q.ejes.len() == 1);
        assert!((q.trazados[0].eje.largo() - p.trazados[0].eje.largo()).abs() < 1e-6);
        assert_eq!(q.sistema, "WGS 84 / UTM 21S");
        // Si se cambia de sistema no se traen, y se dice.
        i.destino = Some("SIRGAS 2000 / UTM 20S".to_owned());
        let Ok(Salida::Listo(q, dicho)) = i.armar() else {
            panic!()
        };
        assert!(dicho.len() == 1 && q.ejes.is_empty());
    }

    #[test]
    fn una_grilla_ascii() {
        let texto = "ncols 3\nnrows 3\nxllcorner 435000\nyllcorner 7240000\ncellsize 5\n1 2 3\n4 5 6\n7 8 9\n";
        let i = abrir("grilla.asc", texto).unwrap();
        let Ok(Salida::Listo(p, _)) = i.armar() else { panic!() };
        assert_eq!((p.fuente.origen.clone(), p.tin.caras.len()), (Origen::Grilla, 8));
        assert_eq!(p.fichas[0].norte, 7_240_012.5);
        assert!(String::from_utf8_lossy(&p.fuente.original).contains("nodo_noroeste"));
    }

    #[test]
    fn un_dwg_se_explica() {
        assert!(abrir("plano.dwg", "AC1032....").err().unwrap().contains("DXF"));
    }

    #[test]
    fn un_archivo_sin_puntos_no_se_puede_importar() {
        for t in ["", "hola\n", "1,2\n3,4\n"] {
            let i = abrir("vacio.txt", t).unwrap();
            assert!(i.puntos.is_empty() && i.problema.is_some());
        }
    }
}
