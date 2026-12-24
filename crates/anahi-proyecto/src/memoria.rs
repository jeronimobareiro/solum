// SPDX-License-Identifier: GPL-3.0-or-later
//! La memoria del proyecto. Todos los números salen de [`Resultados`](crate::salidas::Resultados).

use anahi_eje::Cara;
use anahi_formato::slm::{self, Clase as Linea, Tipo};
use anahi_geom::Tin;
use anahi_memoria::{
    Bloque, Capitulo, Celda, Clase, Dato, Excluida, Factor, Fecha, Mapa, Memoria, Planta, Rotulo, Tabla, Trazo,
};

use crate::ejes::Trazado;
use crate::numeros::{corto, num};
use crate::salidas::{Acarreo, Camino, Lote, Masas, Movimiento, Resultados};
use crate::sistema::utm;
use crate::{Curva, Proyecto};

/// Celdas del lado más largo del mapa de corte y relleno: alcanza para media hoja impresa.
const CELDAS: f64 = 260.0;
/// Puntos excluidos que se nombran uno por uno.
const NOMBRADOS: usize = 200;

fn dato(nombre: &str, valor: impl Into<Celda>, unidad: &str) -> Dato {
    Dato {
        nombre: nombre.to_owned(),
        valor: valor.into(),
        unidad: unidad.to_owned(),
    }
}

fn numero(nombre: &str, v: f64, decimales: usize, unidad: &str) -> Dato {
    dato(nombre, Celda::Numero(v, decimales), unidad)
}

fn columnas<const N: usize>(c: [&str; N]) -> Vec<String> {
    c.map(str::to_owned).into()
}

fn nota_de_red(r: &anahi_redes::Red) -> String {
    let c = &r.criterios;
    let comun = format!(
        "Las cotas son las del fondo del tubo por adentro. La zanja va con paredes verticales, a {} m de cada lado del \
         tubo y hasta el terreno terminado; no está sumada al movimiento de tierras. Límites elegidos para esta red: \
         tapada de {} a {} m",
        num(c.sobreancho, 2),
        num(c.tapada_minima, 2),
        num(c.tapada_maxima, 2),
    );
    if r.clase.a_presion() {
        return format!("{comun} y hasta {}° de juego en cada unión.", num(c.juego, 1));
    }
    format!(
        "{comun}, pendiente de {} a {} %, hasta {} m entre cámaras y caída de hasta {} m.",
        num(c.pendiente_minima * 100.0, 2),
        num(c.pendiente_maxima * 100.0, 2),
        num(c.entre_camaras, 0),
        num(c.caida_maxima, 2),
    )
}

/// Los nudos de una red a presión y la lista de accesorios.
fn de_presion(q: &crate::redes::Resumen) -> [Bloque; 2] {
    let numero = |v: Option<f64>| v.map_or_else(|| "".into(), |v| Celda::Numero(v, 2));
    let nudos = Tabla {
        titulo: format!("{}: nudos", q.nombre),
        columnas: columnas(["Nudo", "Lleva", "Norte (m)", "Este (m)", "Terreno (m)", "Fondo (m)"]),
        filas: (q.camaras.iter())
            .map(|c| {
                vec![
                    c.nombre.as_str().into(),
                    c.piezas.join(" + ").as_str().into(),
                    Celda::Numero(c.norte, 3),
                    Celda::Numero(c.este, 3),
                    numero(c.tapa),
                    numero(c.fondo),
                ]
            })
            .collect(),
        total: None,
        nota: "Los tubos se juntan por su eje. No se calculan caudales ni presiones.".to_owned(),
    };
    let accesorios = Tabla {
        titulo: format!("{}: accesorios", q.nombre),
        columnas: columnas(["Accesorio", "Cantidad"]),
        filas: (q.accesorios.iter())
            .map(|(n, k)| vec![n.as_str().into(), Celda::Numero(*k as f64, 0)])
            .collect(),
        ..Tabla::default()
    };
    [Bloque::Tabla(nudos), Bloque::Tabla(accesorios)]
}

impl Proyecto {
    /// Arma la memoria completa. Para el PDF, [`anahi_memoria::escribir`].
    pub fn memoria(&mut self, fecha: Fecha) -> Memoria {
        let r = self.resultados();
        let c = self.caratula.clone();
        let tierra =
            !r.plataformas.is_empty() || r.comparacion.is_some() || r.caminos.iter().any(|c| c.con_seccion_tipo);
        let mut capitulos = vec![self.del_terreno(&r)];
        if !r.plataformas.is_empty() {
            capitulos.push(plataformas(&r));
            capitulos.push(self.de_volumenes(&r));
        }
        capitulos.extend(self.de_caminos(&r));
        capitulos.extend(self.de_lotes(&r));
        capitulos.extend(self.de_redes(&r));
        if let Some(c) = self.de_comparacion(&r) {
            capitulos.push(c);
        }
        if !r.fuente.correcciones.is_empty() {
            capitulos.push(Capitulo {
                titulo: "Correcciones a la medición".to_owned(),
                bloques: vec![Bloque::Tabla(Tabla {
                    titulo: "Cambios sobre el archivo de la estación".to_owned(),
                    columnas: columnas(["Cambio"]),
                    filas: r.fuente.correcciones.iter().map(|c| vec![c.as_str().into()]).collect(),
                    ..Tabla::default()
                })],
            });
        }
        if c.con_puntos {
            capitulos.push(self.lista_de_puntos());
        }
        let mut avisos = r.avisos.clone();
        avisos.extend(r.redes.iter().flat_map(|q| {
            (q.tubos.iter().filter(|t| !t.faltas.is_empty())).map(|t| {
                format!(
                    "{}, tramo {} a {}: {}.",
                    q.nombre,
                    t.desde,
                    t.hasta,
                    t.faltas.join("; ")
                )
            })
        }));
        avisos.extend((r.caminos.iter()).flat_map(|c| c.avisos.iter().map(|a| format!("{}: {a}", c.nombre))));
        if self.ejemplo {
            avisos.insert(
                0,
                "El terreno es generado y no real: sirve solo para probar el programa.".to_owned(),
            );
        }
        avisos.extend(self.cruces.iter().map(|x| {
            format!(
                "Dos breaklines se cruzan en N {}, E {} con {} m de diferencia de cota. Se usó el promedio.",
                num(self.origen[1] + x.lugar[1], 2),
                num(self.origen[0] + x.lugar[0], 2),
                num(x.diferencia, 2)
            )
        }));
        if utm(&r.sistema).is_none() {
            avisos.push(
                "El sistema de coordenadas no está definido como UTM: las coordenadas no ubican la obra en el mundo."
                    .to_owned(),
            );
        }
        Memoria {
            titulo: if tierra {
                "Memoria de movimiento de tierras"
            } else if !r.lotes.is_empty() {
                "Memoria del loteo"
            } else if !r.redes.is_empty() {
                "Memoria de las redes"
            } else {
                "Memoria del terreno"
            }
            .to_owned(),
            proyecto: self.obra(),
            datos: self.datos_de_la_obra(),
            fecha,
            sistema: self.sistema_escrito(),
            generador: format!("Solum {}", r.version_solum),
            responsabilidad: "Hecha con Solum, software libre en desarrollo. Los resultados tienen que ser revisados \
                              por un profesional habilitado, que es quien firma y responde por el cálculo."
                .to_owned(),
            parametros: parametros(&r),
            factores: (!r.plataformas.is_empty())
                .then(|| Factor {
                    material: "Suelo".to_owned(),
                    esponjamiento: Some(r.parametros.esponjamiento),
                    compactacion: Some(r.parametros.compactacion),
                })
                .into_iter()
                .collect(),
            excluidas: excluidos(&r),
            avisos,
            capitulos,
        }
    }

    /// El nombre de la obra o, si no se escribió, el del proyecto.
    pub(crate) fn obra(&self) -> String {
        let obra = &self.caratula.obra;
        if obra.trim().is_empty() { &self.nombre } else { obra }.clone()
    }

    pub(crate) fn datos_de_la_obra(&self) -> Vec<(String, String)> {
        let c = &self.caratula;
        let datos = [
            ("Ubicación", &c.ubicacion),
            ("Comitente", &c.comitente),
            ("Profesional", &c.profesional),
        ];
        (datos.iter())
            .filter(|(_, v)| !v.trim().is_empty())
            .map(|(n, v)| ((*n).to_owned(), v.trim().to_owned()))
            .collect()
    }

    pub(crate) fn sistema_escrito(&self) -> String {
        match utm(&self.sistema) {
            // Un proyecto viejo dice la zona y no el datum.
            Some(_) if self.sistema.starts_with("UTM ") => format!("{} (datum sin indicar)", self.sistema),
            Some(u) => format!("{} (EPSG:{})", u.nombre(), u.epsg()),
            None => self.sistema.clone(),
        }
    }

    fn del_terreno(&self, r: &Resultados) -> Capitulo {
        let t = r.terreno;
        let mut trazos = self.curvas_en_planta(&self.curvas);
        let rotulos = rotulos(&self.curvas, self.origen);
        let recortan = (self.lineas.iter().zip(&self.trazos)).filter(|(l, _)| l.tipo != Tipo::SoloVista);
        for (l, v) in recortan {
            let clase = match l.clase {
                Linea::Breakline => Clase::Breakline,
                Linea::Contorno => Clase::Contorno,
                Linea::Hueco => Clase::Hueco,
            };
            trazos.push(self.trazo(clase, v.iter().map(|(_, p)| [p.x, p.y]), l.clase != Linea::Breakline));
        }
        trazos.extend(self.plataformas_en_planta());
        if !self.excluidos.is_empty() {
            let lugares = self.excluidos.iter().map(|i| [self.puntos[*i].x, self.puntos[*i].y]);
            // Un punto en 0,0 achicaría el dibujo hasta perderlo.
            let [x, y] = self.esquina;
            let cerca = lugares
                .filter(|p| (x..=x + self.extension[0]).contains(&p[0]) && (y..=y + self.extension[1]).contains(&p[1]));
            trazos.push(self.trazo(Clase::PuntoExcluido, cerca, false));
        }
        trazos.retain(|t| !t.puntos.is_empty());
        Capitulo {
            titulo: "Terreno".to_owned(),
            bloques: vec![
                Bloque::Datos(vec![
                    numero("Puntos en uso", self.en_uso() as f64, 0, ""),
                    numero("Triángulos", t.triangulos as f64, 0, ""),
                    numero("Área en planta", t.area, 1, "m²"),
                    numero("Área real", t.area_real, 1, "m²"),
                    numero("Cota mínima", t.cota_minima, 3, "m"),
                    numero("Cota máxima", t.cota_maxima, 3, "m"),
                    numero("Pendiente media", t.pendiente_media * 100.0, 1, "%"),
                    numero("Pendiente máxima", t.pendiente_maxima * 100.0, 1, "%"),
                ]),
                Bloque::Planta(Planta {
                    titulo: format!("Terreno natural, curvas cada {} m", corto(r.parametros.equidistancia)),
                    mapa: None,
                    trazos,
                    rotulos,
                }),
            ],
        }
    }

    fn de_volumenes(&self, r: &Resultados) -> Capitulo {
        let mut bloques = vec![
            Bloque::Parrafo(
                "Volúmenes en banco entre el terreno natural y la superficie final, taludes incluidos. Se calculan \
                 triángulo contra triángulo, sin grilla. Sobra o falta es el corte menos el corte que pide el \
                 relleno: positivo si sobra tierra."
                    .to_owned(),
            ),
            Bloque::Tabla(tabla_de_plataformas(r)),
        ];
        if let Some(c) = r.control {
            bloques.push(Bloque::Subtitulo("Control independiente".to_owned()));
            bloques.push(Bloque::Tabla(Tabla {
                titulo: format!("Total por una grilla de {} m de lado", corto(c.celda)),
                columnas: columnas(["Cálculo", "Corte (m³)", "Relleno (m³)"]),
                filas: vec![
                    vec![
                        "Por triángulos".into(),
                        Celda::Numero(r.total.corte, 1),
                        Celda::Numero(r.total.relleno, 1),
                    ],
                    vec![
                        "Por grilla".into(),
                        Celda::Numero(c.corte, 1),
                        Celda::Numero(c.relleno, 1),
                    ],
                ],
                total: None,
                nota: "La grilla no comparte el método con el cálculo: sirve para descubrir un error grueso."
                    .to_owned(),
            }));
        }
        let mut trazos = self.plataformas_en_planta();
        for ([a, b], corte) in &self.pies {
            let clase = if *corte { Clase::PieCorte } else { Clase::PieRelleno };
            trazos.push(self.trazo(clase, [*a, *b], false));
        }
        for l in &self.explanacion.bordes {
            trazos.push(self.trazo(Clase::Banqueta, *l, false));
        }
        let mapa = self.mapa(self.movido, self.alturas, |p, x, y| {
            p.cotas_de(x, y, false).map(|(z, fin)| fin - z)
        });
        bloques.push(Bloque::Planta(Planta {
            titulo: "Corte y relleno".to_owned(),
            mapa,
            trazos,
            rotulos: (self.plataformas.iter())
                .map(|o| {
                    let c = self.dentro_de(&o.forma.vertices);
                    Rotulo {
                        clase: Clase::Plataforma,
                        en: [self.origen[0] + c[0], self.origen[1] + c[1]],
                        texto: format!("{} · {}", o.nombre, o.cota_escrita(2)).into(),
                        giro: 0.0,
                    }
                })
                .collect(),
        }));
        Capitulo {
            titulo: "Volúmenes".to_owned(),
            bloques,
        }
    }

    fn de_caminos(&self, r: &Resultados) -> Option<Capitulo> {
        if r.caminos.is_empty() {
            return None;
        }
        let mut trazos = self.curvas_en_planta(&self.curvas);
        let mut rotulos = Vec::new();
        for (e, t) in self.ejes.iter().zip(&self.trazados) {
            for (clase, a, b) in t.lineas() {
                let clase = match clase {
                    Cara::Muro => Clase::Muro,
                    Cara::Corte => Clase::PieCorte,
                    Cara::Relleno => Clase::PieRelleno,
                    Cara::Parte(_) => Clase::BordeDeCamino,
                    Cara::CorteAlto(_) | Cara::RellenoAlto(_) | Cara::Banqueta(_) => Clase::Banqueta,
                };
                trazos.push(self.trazo(clase, [a, b], false));
            }
            for b in &t.bordes {
                trazos.push(self.trazo(Clase::BordeDeCamino, b.iter().copied(), false));
            }
            trazos.push(self.trazo(Clase::Eje, t.linea.iter().copied(), false));
            if let Some(l) = t.eje.en(0.0) {
                rotulos.push(Rotulo {
                    clase: Clase::Eje,
                    en: [self.origen[0] + l.punto[0], self.origen[1] + l.punto[1]],
                    texto: e.nombre.as_str().into(),
                    giro: 0.0,
                });
            }
        }
        let mut bloques: Vec<Bloque> = r
            .caminos
            .iter()
            .zip(self.ejes.iter().zip(&self.trazados))
            .flat_map(|(c, (e, t))| camino(c, e, t))
            .collect();
        if let Some(o) = &r.obra {
            bloques.push(Bloque::Subtitulo("Toda la obra".to_owned()));
            bloques.push(Bloque::Tabla(tabla_de_la_obra(r, o)));
        }
        bloques.push(Bloque::Planta(Planta {
            titulo: "Ejes en planta".to_owned(),
            mapa: None,
            trazos,
            rotulos,
        }));
        Some(Capitulo {
            titulo: "Caminos".to_owned(),
            bloques,
        })
    }

    pub(crate) fn de_lotes(&self, r: &Resultados) -> Option<Capitulo> {
        if r.lotes.is_empty() {
            return None;
        }
        let trazos = (0..r.lotes.len())
            .map(|k| self.trazo(Clase::Lote, self.lotes.red.poligono(k), true))
            .collect();
        let rotulos = (r.lotes.iter().enumerate())
            .map(|(k, l)| {
                let c = anahi_parcelas::centro(&self.lotes.red.poligono(k));
                Rotulo {
                    clase: Clase::Lote,
                    en: [self.origen[0] + c[0], self.origen[1] + c[1]],
                    texto: l.nombre.as_str().into(),
                    giro: 0.0,
                }
            })
            .collect();
        let suma = |f: fn(&Lote) -> f64| r.lotes.iter().map(f).sum::<f64>();
        let medidas = if r.cuadricula.is_some() {
            "Las distancias y superficies son las del plano de la cuadrícula, no las medidas sobre el terreno."
        } else {
            ""
        };
        Some(Capitulo {
            titulo: "Lotes".to_owned(),
            bloques: vec![
                Bloque::Planta(Planta {
                    titulo: "Lotes en planta".to_owned(),
                    mapa: None,
                    trazos,
                    rotulos,
                }),
                Bloque::Tabla(Tabla {
                    titulo: "Superficies".to_owned(),
                    columnas: columnas(["Lote", "Superficie (m²)", "Perímetro (m)"]),
                    filas: (r.lotes.iter())
                        .map(|l| {
                            vec![
                                l.nombre.as_str().into(),
                                Celda::Numero(l.area, 2),
                                Celda::Numero(l.perimetro, 2),
                            ]
                        })
                        .collect(),
                    total: Some(vec!["Total".into(), Celda::Numero(suma(|l| l.area), 2), "".into()]),
                    nota: medidas.to_owned(),
                }),
                Bloque::Tabla(Tabla {
                    titulo: "Linderos".to_owned(),
                    columnas: columnas([
                        "Lote",
                        "Lado",
                        "Norte (m)",
                        "Este (m)",
                        "Rumbo",
                        "Distancia (m)",
                        "Linda con",
                    ]),
                    filas: (r.lotes.iter())
                        .flat_map(|l| {
                            l.linderos.iter().enumerate().map(|(i, s)| {
                                vec![
                                    l.nombre.as_str().into(),
                                    Celda::Numero(i as f64 + 1.0, 0),
                                    Celda::Numero(s.desde[0], 3),
                                    Celda::Numero(s.desde[1], 3),
                                    s.rumbo.as_str().into(),
                                    Celda::Numero(s.distancia, 3),
                                    s.linda_con.as_deref().unwrap_or("Afuera").into(),
                                ]
                            })
                        })
                        .collect(),
                    total: None,
                    nota: "Las coordenadas son las del vértice donde empieza cada lado. Los lados van en sentido \
                           contrario al reloj."
                        .to_owned(),
                }),
            ],
        })
    }

    fn de_redes(&self, r: &Resultados) -> Option<Capitulo> {
        if r.redes.is_empty() {
            return None;
        }
        let trazos = (self.redes.iter())
            .flat_map(|q| q.tubos.iter().map(move |t| (q, t)))
            .map(|(q, t)| {
                let puntas = [t.desde, t.hasta].map(|c| q.camaras[c].lugar);
                self.trazo(crate::laminas::de_red(q.clase), puntas, false)
            })
            .collect();
        let rotulos = (r.redes.iter().zip(self.redes.iter()))
            .flat_map(|(q, red)| q.camaras.iter().map(move |c| (red.clase, c)))
            .map(|(clase, c)| Rotulo {
                clase: crate::laminas::de_red(clase),
                en: [c.este, c.norte],
                texto: c.nombre.as_str().into(),
                giro: 0.0,
            })
            .collect();
        let mut bloques = vec![Bloque::Planta(Planta {
            titulo: "Redes en planta".to_owned(),
            mapa: None,
            trazos,
            rotulos,
        })];
        let numero = |v: Option<f64>, d: usize| v.map_or_else(|| "".into(), |v| Celda::Numero(v, d));
        for (q, red) in r.redes.iter().zip(self.redes.iter()) {
            bloques.push(Bloque::Tabla(Tabla {
                titulo: format!("{}: tubos", q.nombre),
                columnas: columnas([
                    "Tramo",
                    "Tubo",
                    "Largo (m)",
                    "Pend. (%)",
                    "Sale (m)",
                    "Llega (m)",
                    "Tapada mín. (m)",
                    "Zanja (m³)",
                ]),
                filas: (q.tubos.iter())
                    .map(|t| {
                        vec![
                            format!("{} a {}", t.desde, t.hasta).as_str().into(),
                            t.medida.as_str().into(),
                            Celda::Numero(t.largo, 2),
                            Celda::Numero(t.pendiente * 100.0, 2),
                            Celda::Numero(t.cotas[0], 2),
                            Celda::Numero(t.cotas[1], 2),
                            numero(t.tapadas.map(|v| v[0]), 2),
                            Celda::Numero(t.zanja, 1),
                        ]
                    })
                    .collect(),
                total: Some(vec![
                    "Total".into(),
                    "".into(),
                    Celda::Numero(q.largo, 2),
                    "".into(),
                    "".into(),
                    "".into(),
                    "".into(),
                    Celda::Numero(q.zanja, 1),
                ]),
                nota: nota_de_red(red),
            }));
            if q.tubos.iter().any(|t| t.llenado.is_some()) {
                bloques.push(Bloque::Tabla(Tabla {
                    titulo: format!("{}: escurrimiento", q.nombre),
                    columnas: columnas(["Tramo", "Caudal (l/s)", "Llenado (%)", "Velocidad (m/s)"]),
                    filas: (q.tubos.iter())
                        .map(|t| {
                            vec![
                                format!("{} a {}", t.desde, t.hasta).as_str().into(),
                                Celda::Numero(t.caudal, 2),
                                numero(t.llenado.map(|v| v * 100.0), 0),
                                numero(t.velocidad, 2),
                            ]
                        })
                        .collect(),
                    total: None,
                    nota: format!(
                        "Escurrimiento uniforme por la fórmula de Manning, con n = {}. Los caudales los cargó quien proyecta.",
                        num(red.criterios.rugosidad, 3)
                    ),
                }));
            }
            if red.clase.a_presion() {
                bloques.extend(de_presion(q));
                continue;
            }
            bloques.push(Bloque::Tabla(Tabla {
                titulo: format!("{}: cámaras", q.nombre),
                columnas: columnas([
                    "Cámara",
                    "Norte (m)",
                    "Este (m)",
                    "Tapa (m)",
                    "Fondo (m)",
                    "Profundidad (m)",
                ]),
                filas: (q.camaras.iter())
                    .map(|c| {
                        vec![
                            c.nombre.as_str().into(),
                            Celda::Numero(c.norte, 3),
                            Celda::Numero(c.este, 3),
                            numero(c.tapa, 2),
                            numero(c.fondo, 2),
                            numero(c.profundidad, 2),
                        ]
                    })
                    .collect(),
                total: None,
                nota: String::new(),
            }));
        }
        Some(Capitulo {
            titulo: "Redes".to_owned(),
            bloques,
        })
    }

    fn de_comparacion(&self, r: &Resultados) -> Option<Capitulo> {
        let (c, d) = (r.comparacion.as_ref()?, self.comparacion.as_ref()?);
        let caja = [
            self.esquina[0],
            self.esquina[1],
            self.esquina[0] + self.extension[0],
            self.esquina[1] + self.extension[1],
        ];
        Some(Capitulo {
            titulo: "Movido entre levantamientos".to_owned(),
            bloques: vec![
                Bloque::Parrafo(format!(
                    "Diferencia entre {} y {}, en la zona que cubren los dos.",
                    r.fuente.archivo, c.archivo
                )),
                Bloque::Datos(vec![
                    numero("Área común", c.area_comun, 1, "m²"),
                    numero("Corte", c.corte, 1, "m³"),
                    numero("Relleno", c.relleno, 1, "m³"),
                ]),
                Bloque::Planta(Planta {
                    titulo: "Diferencia de cota entre levantamientos".to_owned(),
                    mapa: self.mapa(caja, d.alturas, |p, x, y| {
                        p.cotas_de(x, y, true).map(|(z, fin)| fin - z)
                    }),
                    trazos: self.curvas_en_planta(&self.curvas),
                    rotulos: Vec::new(),
                }),
            ],
        })
    }

    pub(crate) fn lista_de_puntos(&self) -> Capitulo {
        Capitulo {
            titulo: "Puntos en uso".to_owned(),
            bloques: vec![Bloque::Tabla(Tabla {
                titulo: "Coordenadas".to_owned(),
                columnas: columnas(["Punto", "Norte (m)", "Este (m)", "Cota (m)", "Código"]),
                filas: (self.fichas.iter().zip(&self.usado))
                    .filter(|(_, u)| **u)
                    .map(|(p, _)| {
                        let mut v = vec![Celda::from(p.nombre.as_str())];
                        v.extend([p.norte, p.este, p.cota].map(|n| Celda::Numero(n, 3)));
                        v.push(p.codigo.as_str().into());
                        v
                    })
                    .collect(),
                ..Tabla::default()
            })],
        }
    }

    fn trazo(&self, clase: Clase, puntos: impl IntoIterator<Item = [f64; 2]>, cerrado: bool) -> Trazo {
        Trazo {
            clase,
            puntos: puntos
                .into_iter()
                .map(|[x, y]| [self.origen[0] + x, self.origen[1] + y])
                .collect(),
            cerrado,
        }
    }

    fn curvas_en_planta(&self, curvas: &[Curva]) -> Vec<Trazo> {
        (curvas.iter())
            .flat_map(|c| {
                let clase = if c.maestra { Clase::CurvaMaestra } else { Clase::Curva };
                c.lineas
                    .iter()
                    .map(move |l| self.trazo(clase, l.iter().copied(), false))
            })
            .collect()
    }

    fn plataformas_en_planta(&self) -> Vec<Trazo> {
        (self.plataformas.iter())
            .map(|o| self.trazo(Clase::Plataforma, o.forma.vertices.iter().copied(), true))
            .collect()
    }

    /// Un lugar adentro del polígono para su nombre: el centro, o el del triángulo más grande si es una L.
    pub(crate) fn dentro_de(&self, v: &[[f64; 2]]) -> [f64; 2] {
        let n = v.len() as f64;
        let c = [
            v.iter().map(|p| p[0]).sum::<f64>() / n,
            v.iter().map(|p| p[1]).sum::<f64>() / n,
        ];
        if self
            .plataformas
            .iter()
            .any(|o| o.forma.vertices == v && o.forma.contiene(c))
        {
            return c;
        }
        let puntos: Vec<_> = v
            .iter()
            .map(|[x, y]| anahi_geom::Punto { x: *x, y: *y, z: 0.0 })
            .collect();
        let Ok((mut t, _)) = Tin::nuevo(&puntos, &[]) else {
            return c;
        };
        if t.recortar(vec![v.to_vec()], Vec::new()).is_err() {
            return c;
        }
        let area = |f: &[usize; 3]| {
            let [a, b, c] = f.map(|i| t.vertices[i]);
            ((b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y)).abs()
        };
        (t.caras.iter().max_by(|a, b| area(a).total_cmp(&area(b)))).map_or(c, |f| {
            let p = f.map(|i| t.vertices[i]);
            [
                p.iter().map(|p| p.x).sum::<f64>() / 3.0,
                p.iter().map(|p| p.y).sum::<f64>() / 3.0,
            ]
        })
    }

    fn mapa(
        &self,
        [x0, y0, x1, y1]: [f64; 4],
        alturas: [f64; 2],
        diferencia: impl Fn(&Self, f64, f64) -> Option<f64>,
    ) -> Option<Mapa> {
        let paso = (x1 - x0).max(y1 - y0) / CELDAS;
        if paso.is_nan() || paso <= 0.0 {
            return None;
        }
        let celdas = |a: f64, b: f64| ((b - a) / paso).ceil().max(1.0) as usize;
        let (columnas, filas) = (celdas(x0, x1), celdas(y0, y1));
        let centro = |i: usize, desde: f64| desde + (i as f64 + 0.5) * paso;
        Some(Mapa {
            esquina: [self.origen[0] + centro(0, x0), self.origen[1] + centro(0, y0)],
            paso,
            columnas,
            dz: (0..filas * columnas)
                .map(|i| diferencia(self, centro(i % columnas, x0), centro(i / columnas, y0)))
                .map(|d| d.filter(|d| d.abs() > 1e-3))
                .collect(),
            tope: alturas[0].max(alturas[1]).max(0.01),
        })
    }
}

/// La cota de una plataforma, o entre cuáles va.
fn cota_de(f: &crate::salidas::Plataforma) -> Celda {
    match f.cotas {
        Some([a, b]) if b - a > 5e-4 => format!("{} a {}", num(a, 3), num(b, 3)).into(),
        Some([a, _]) => Celda::Numero(a, 3),
        None => Celda::Numero(f.cota, 3),
    }
}

pub(crate) fn tabla_de_plataformas(r: &Resultados) -> Tabla {
    let fila = |nombre: &str, cota: Celda, area: f64, m: Movimiento| {
        let mut v = vec![Celda::from(nombre), cota, Celda::Numero(area, 1)];
        v.extend([m.corte, m.relleno, m.corte_suelto, m.corte_para_relleno, m.neto].map(|n| Celda::Numero(n, 1)));
        v
    };
    Tabla {
        titulo: "Corte y relleno, en m³".to_owned(),
        columnas: columnas([
            "Plataforma",
            "Cota (m)",
            "Área (m²)",
            "Corte",
            "Relleno",
            "Corte suelto",
            "Corte para relleno",
            "Sobra o falta",
        ]),
        filas: (r.plataformas.iter())
            .map(|f| fila(&f.nombre, cota_de(f), f.area, f.volumen))
            .collect(),
        total: Some(fila(
            "Total",
            "".into(),
            r.plataformas.iter().map(|f| f.area).sum(),
            r.total,
        )),
        nota: String::new(),
    }
}

pub(crate) fn tabla_de_la_obra(r: &Resultados, o: &crate::salidas::Obra) -> Tabla {
    let fila = |nombre: &str, m: Movimiento, signo: f64| {
        let mut v = vec![Celda::from(nombre)];
        let numeros = [m.corte, m.relleno, m.corte_suelto, m.corte_para_relleno, m.neto];
        v.extend(numeros.map(|n| Celda::Numero(signo * n, 1)));
        v
    };
    let mut filas = Vec::new();
    if !r.plataformas.is_empty() {
        filas.push(fila("Plataformas", r.total, 1.0));
    }
    if o.comun.corte + o.comun.relleno > 0.0 {
        filas.push(fila("En común", o.comun, -1.0));
    }
    filas.extend(o.caminos.iter().map(|(nombre, m)| fila(nombre, *m, 1.0)));
    Tabla {
        titulo: "Corte y relleno, en m³".to_owned(),
        columnas: columnas([
            "Parte",
            "Corte",
            "Relleno",
            "Corte suelto",
            "Corte para relleno",
            "Sobra o falta",
        ]),
        filas,
        total: Some(fila("Total", o.total, 1.0)),
        nota: "Donde un camino cruza una plataforma manda el camino. Donde se cruzan dos caminos manda la calzada y, \
                       entre dos calzadas, la del primero de la lista. Lo que quedaría contado dos veces se descuenta."
            .to_owned(),
    }
}

fn parametros(r: &Resultados) -> Vec<Dato> {
    let mut v = vec![dato("Archivo de puntos", r.fuente.archivo.as_str(), "")];
    if let Some(s) = &r.fuente.sistema_original {
        v.push(dato("Convertido desde", s.as_str(), ""));
    }
    let repetidos = match r.fuente.puntos_repetidos {
        "promedio" => "Se promedia la cota",
        "primero" => "Vale el primero",
        "ultimo" => "Vale el último",
        "minima" => "Vale la cota más baja",
        "maxima" => "Vale la cota más alta",
        otro => otro,
    };
    v.push(dato("Puntos en el mismo lugar", repetidos, ""));
    let c = &r.fuente.cambios;
    if !c.agregados.is_empty() {
        v.push(dato("Puntos agregados a mano", nombrar(&c.agregados), ""));
    }
    if !c.cotas_corregidas.is_empty() {
        v.push(dato("Puntos con la cota corregida", nombrar(&c.cotas_corregidas), ""));
    }
    if let Some(g) = &c.geoide {
        v.push(dato("Modelo de geoide", g.modelo.clone(), ""));
        v.push(numero(
            "Altura del geoide que se restó, en promedio",
            g.altura_media,
            3,
            "m",
        ));
    }
    if c.desplazamiento_vertical != 0.0 {
        v.push(numero(
            "Desplazamiento vertical del terreno",
            c.desplazamiento_vertical,
            3,
            "m",
        ));
    }
    if c.lados_volteados > 0 {
        v.push(numero("Lados volteados a mano", c.lados_volteados as f64, 0, ""));
    }
    if c.simplificados > 0 {
        v.push(numero("Puntos quitados al simplificar", c.simplificados as f64, 0, ""));
        v.extend(
            c.error_al_simplificar
                .map(|e| numero("Error máximo al simplificar", e, 3, "m")),
        );
    }
    v.push(match r.parametros.lado_maximo {
        Some(l) => numero("Lado máximo en el borde", l, 2, "m"),
        None => dato("Lado máximo en el borde", "Sin límite", ""),
    });
    v.push(numero("Equidistancia de curvas", r.parametros.equidistancia, 2, "m"));
    if let Some(c) = r.cuadricula {
        v.push(numero("Factor combinado de cuadrícula", c.factor_combinado, 8, ""));
        let area = 100.0 * (1.0 / (c.factor_combinado * c.factor_combinado) - 1.0);
        v.push(numero("Área real menos área de cuadrícula", area, 3, "%"));
    }
    v
}

/// Los primeros nombres y cuántos más hay.
fn nombrar(nombres: &[String]) -> String {
    let mut s = nombres[..nombres.len().min(NOMBRADOS)].join(", ");
    if nombres.len() > NOMBRADOS {
        s += &format!(" y {} más", num((nombres.len() - NOMBRADOS) as f64, 0));
    }
    s
}

fn excluidos(r: &Resultados) -> Vec<Excluida> {
    let nombres = &r.fuente.excluidos;
    if nombres.is_empty() {
        return Vec::new();
    }
    vec![Excluida {
        entrada: "Puntos".to_owned(),
        cantidad: nombres.len(),
        motivo: "Quien hizo el proyecto eligió no usarlos".to_owned(),
        detalle: nombrar(nombres),
    }]
}

pub(crate) fn camino(c: &Camino, e: &slm::Eje, trazado: &Trazado) -> Vec<Bloque> {
    let signo = |v: f64| if v < 0.0 { "izq." } else { "der." };
    let mut bloques = vec![
        Bloque::Subtitulo(c.nombre.clone()),
        Bloque::Tabla(Tabla {
            titulo: "Alineación horizontal".to_owned(),
            columnas: columnas([
                "Tramo",
                "Progresiva",
                "Largo (m)",
                "Radio (m)",
                "Norte (m)",
                "Este (m)",
                "Acimut (°)",
            ]),
            filas: (c.alineacion.iter())
                .map(|t| {
                    let radio = match t.radios {
                        [Some(a), Some(b)] if (a - b).abs() > 1e-6 => {
                            format!("{} a {} {}", num(a.abs(), 2), num(b.abs(), 2), signo(a))
                        }
                        [Some(a), _] | [_, Some(a)] => format!("{} {}", num(a.abs(), 2), signo(a)),
                        _ => String::new(),
                    };
                    vec![
                        t.clase.into(),
                        t.progresiva.as_str().into(),
                        Celda::Numero(t.largo, 3),
                        radio.into(),
                        Celda::Numero(t.norte, 3),
                        Celda::Numero(t.este, 3),
                        Celda::Numero(t.acimut, 4),
                    ]
                })
                .collect(),
            total: None,
            nota: format!(
                "Largo total: {} m. La progresiva, las coordenadas y el acimut son los del comienzo de cada tramo.",
                num(c.largo, 3)
            ),
        }),
    ];
    if !c.rasante.is_empty() {
        bloques.push(Bloque::Tabla(Tabla {
            titulo: "Rasante".to_owned(),
            columnas: columnas([
                "Vértice",
                "Progresiva",
                "Cota (m)",
                "Largo de curva (m)",
                "Pendiente que sigue (%)",
            ]),
            filas: (c.rasante.iter().zip(1..))
                .map(|(q, i)| {
                    vec![
                        Celda::Numero(f64::from(i), 0),
                        q.progresiva.as_str().into(),
                        Celda::Numero(q.cota, 3),
                        Celda::Numero(q.largo_de_curva, 2),
                        q.pendiente.map_or_else(|| "".into(), |p| Celda::Numero(p * 100.0, 2)),
                    ]
                })
                .collect(),
            ..Tabla::default()
        }));
    }
    if let Some(d) = e.diseno.as_ref().filter(|_| !c.controles.is_empty()) {
        let norma = if d.norma.is_empty() {
            "Límites escritos a mano, sin norma indicada.".to_owned()
        } else {
            format!("Límites: {}.", d.norma)
        };
        bloques.push(Bloque::Tabla(Tabla {
            titulo: format!("Controles de diseño, a {} km/h", corto(d.velocidad)),
            columnas: columnas(["Control", "Desde", "Hasta", "Vale", "Límite", "Resultado"]),
            filas: (c.controles.iter())
                .map(|q| {
                    let resultado = if q.cumple { "Cumple" } else { "No cumple" };
                    let textos = [q.regla, &q.desde, &q.hasta, &q.vale, &q.limite, resultado];
                    textos.map(Celda::from).into()
                })
                .collect(),
            total: None,
            nota: norma,
        }));
    }
    if !c.peraltes.is_empty() {
        bloques.push(Bloque::Tabla(Tabla {
            titulo: "Peralte".to_owned(),
            columnas: columnas([
                "Vértice",
                "Radio (m)",
                "Gira a la",
                "Peralte (%)",
                "Completo desde",
                "Hasta",
            ]),
            filas: (c.peraltes.iter())
                .map(|p| {
                    vec![
                        Celda::Numero(p.vertice as f64, 0),
                        Celda::Numero(p.radio, 2),
                        if p.derecha { "Derecha" } else { "Izquierda" }.into(),
                        Celda::Numero(p.peralte * 100.0, 1),
                        p.desde.as_str().into(),
                        p.hasta.as_str().into(),
                    ]
                })
                .collect(),
            total: None,
            nota: "La calzada gira alrededor del eje, con las banquinas en el mismo plano.".to_owned(),
        }));
        bloques.push(Bloque::Tabla(Tabla {
            titulo: "Transición del peralte".to_owned(),
            columnas: columnas(["Progresiva", "Calzada izquierda (%)", "Calzada derecha (%)"]),
            filas: (c.giro.iter())
                .map(|(p, [i, d])| {
                    vec![
                        p.as_str().into(),
                        Celda::Numero(i * 100.0, 2),
                        Celda::Numero(d * 100.0, 2),
                    ]
                })
                .collect(),
            total: None,
            nota: "Pendiente hacia afuera del eje: negativa baja. Entre dos progresivas varía parejo.".to_owned(),
        }));
    }
    if !c.sobreanchos.is_empty() {
        bloques.push(Bloque::Tabla(Tabla {
            titulo: "Sobreancho".to_owned(),
            columnas: columnas([
                "Vértice",
                "Radio (m)",
                "Lado",
                "Sobreancho (m)",
                "Empieza",
                "Completo desde",
                "Hasta",
                "Termina",
            ]),
            filas: (c.sobreanchos.iter())
                .map(|s| {
                    let mut v = vec![
                        Celda::Numero(s.vertice as f64, 0),
                        Celda::Numero(s.radio, 2),
                        if s.derecha { "Derecha" } else { "Izquierda" }.into(),
                        Celda::Numero(s.ancho, 2),
                    ];
                    v.extend(s.lugares.iter().map(|p| Celda::from(p.as_str())));
                    v
                })
                .collect(),
            total: None,
            nota:
                "Se suma a la calzada del lado de adentro de la curva, y varía parejo entre progresivas. El eje no se \
                   corre."
                    .to_owned(),
        }));
    }
    if let Some(t) = &e.tipo {
        let lados = [("Izquierda", &t.izquierda), ("Derecha", &t.derecha)];
        bloques.push(Bloque::Tabla(Tabla {
            titulo: "Sección tipo, del eje hacia afuera".to_owned(),
            columnas: columnas(["Lado", "Parte", "Ancho (m)", "Pendiente (%)", "Con capas", "Dónde"]),
            filas: (lados.iter())
                .flat_map(|(lado, v)| {
                    v.iter().map(|p| {
                        vec![
                            (*lado).into(),
                            p.nombre.as_str().into(),
                            Celda::Numero(p.ancho, 2),
                            Celda::Numero(p.pendiente * 100.0, 1),
                            if p.paquete { "Sí" } else { "No" }.into(),
                            if p.solo_corte { "Solo en corte" } else { "Siempre" }.into(),
                        ]
                    })
                })
                .collect(),
            total: None,
            nota: format!(
                "Taludes {}:1 en corte y {}:1 en relleno, horizontal:vertical.",
                corto(t.talud_corte),
                corto(t.talud_relleno)
            ) + &reglas(t)
                + &de_guias(trazado),
        }));
    }
    let fila = |p: &str, a: [Celda; 2], v: [f64; 2]| {
        let [corte, relleno] = a;
        vec![p.into(), corte, relleno, Celda::Numero(v[0], 1), Celda::Numero(v[1], 1)]
    };
    if c.con_seccion_tipo || c.corte + c.relleno > 0.0 {
        bloques.push(Bloque::Tabla(Tabla {
            titulo: "Secciones y volumen".to_owned(),
            columnas: columnas(["Progresiva", "Corte (m²)", "Relleno (m²)", "Corte (m³)", "Relleno (m³)"]),
            filas: (c.secciones.iter())
                .map(|s| {
                    let areas = [Celda::Numero(s.area_corte, 2), Celda::Numero(s.area_relleno, 2)];
                    fila(&s.progresiva, areas, [s.corte, s.relleno])
                })
                .collect(),
            total: Some(fila("Total", ["".into(), "".into()], [c.corte, c.relleno])),
            nota: if c.con_seccion_tipo {
                "Entre el terreno natural y el camino, también donde cruza una plataforma. Donde van capas, el corte llega \
                 hasta debajo de ellas. Volumen prismoidal desde la sección anterior, corregido por la curva del eje."
            } else {
                "Entre el terreno natural y las plataformas, solo en el ancho de las secciones. Volumen prismoidal \
                 desde la sección anterior, corregido por la curva del eje."
            }
            .to_owned(),
        }));
    }
    bloques.extend(c.masas.iter().map(|m| Bloque::Tabla(masas(m))));
    if !c.capas.is_empty() {
        bloques.push(Bloque::Tabla(Tabla {
            titulo: "Capas del paquete".to_owned(),
            columnas: columnas(["Capa", "Espesor (m)", "Volumen (m³)"]),
            filas: (c.capas.iter())
                .map(|c| {
                    vec![
                        c.nombre.as_str().into(),
                        Celda::Numero(c.espesor, 3),
                        Celda::Numero(c.volumen, 1),
                    ]
                })
                .collect(),
            total: None,
            nota: "Volumen colocado y compactado.".to_owned(),
        }));
    }
    if !c.muros.is_empty() {
        let largo = c.muros.iter().map(|m| m.largo).sum();
        let superficie = c.muros.iter().map(|m| m.superficie).sum();
        bloques.push(Bloque::Tabla(Tabla {
            titulo: "Muros".to_owned(),
            columnas: columnas([
                "Lado",
                "Sostiene",
                "Desde",
                "Hasta",
                "Largo (m)",
                "Alto máx. (m)",
                "Cara (m²)",
            ]),
            filas: (c.muros.iter())
                .map(|m| {
                    vec![
                        m.lado.into(),
                        m.sostiene.into(),
                        m.desde.as_str().into(),
                        m.hasta.as_str().into(),
                        Celda::Numero(m.largo, 2),
                        Celda::Numero(m.alto_maximo, 2),
                        Celda::Numero(m.superficie, 1),
                    ]
                })
                .collect(),
            total: Some(vec![
                "Total".into(),
                "".into(),
                "".into(),
                "".into(),
                Celda::Numero(largo, 2),
                "".into(),
                Celda::Numero(superficie, 1),
            ]),
            nota: "Solo la forma: alto desde el terreno o desde el borde del camino, sin el cimiento. La estabilidad, \
                   el drenaje y el espesor de cada muro se calculan aparte, y su volumen no está descontado."
                .to_owned(),
        }));
    }
    bloques
}

/// Dónde la calzada sigue una línea dibujada.
fn de_guias(t: &Trazado) -> String {
    (["izquierda", "derecha"].into_iter().zip(t.anchos_de_guia()))
        .filter_map(|(lado, a)| {
            let [a, b] = a?;
            Some(format!(
                " A la {lado}, el borde de la calzada sigue una línea dibujada, de {} a {} m del eje.",
                num(a, 2),
                num(b, 2)
            ))
        })
        .collect()
}

/// Los taludes que cambian con la altura, y sus banquetas.
fn reglas(t: &slm::SeccionTipo) -> String {
    let mut s = String::new();
    for (que, b) in [("corte", t.corte_bajo), ("relleno", t.relleno_bajo)] {
        if let Some(b) = b {
            s += &format!(
                " Hasta {} m de alto, el talud de {que} es {}:1.",
                corto(b.hasta),
                corto(b.talud)
            );
        }
    }
    for (que, b) in [("corte", t.banqueta_corte), ("relleno", t.banqueta_relleno)] {
        if let Some(b) = b {
            s += &format!(
                " En {que}, una banqueta de {} m cada {} m de alto.",
                corto(b.ancho),
                corto(b.cada)
            );
        }
    }
    for (que, m) in [("corte", t.muro_corte), ("relleno", t.muro_relleno)] {
        if let Some(m) = m {
            s += &format!(
                " Donde el talud de {que} pasaría de {} m del eje va un muro, con su cara a {}:1.",
                corto(m.limite),
                corto(m.cara)
            );
        }
    }
    if t.al_natural {
        s += " Los taludes llegan al terreno natural, también donde hay una plataforma.";
    }
    s
}

/// Dónde va la tierra: lo que se lleva por el eje, lo que se queda en su tramo, lo que sobra y lo que falta.
fn masas(m: &Masas) -> Tabla {
    let fila = |que: &str, [a, b]: &[String; 2], v: f64, d: Option<(f64, f64)>| {
        let (d, momento) = d.map_or(("".into(), "".into()), |(d, m)| {
            (Celda::Numero(d, 1), Celda::Numero(m, 0))
        });
        vec![
            que.into(),
            a.as_str().into(),
            b.as_str().into(),
            Celda::Numero(v, 1),
            d,
            momento,
        ]
    };
    let nada = [String::new(), String::new()];
    let mut filas: Vec<_> = (m.acarreos.iter())
        .map(|a| {
            let que = if a.adelante {
                "Llevar hacia adelante"
            } else {
                "Llevar hacia atrás"
            };
            fila(que, &a.tramo, a.volumen, Some((a.distancia, a.momento)))
        })
        .collect();
    if m.cruzado > 0.0 {
        filas.push(fila("Del corte al relleno en el mismo lugar", &nada, m.cruzado, None));
    }
    filas.extend(m.restos.iter().map(|(tramo, v)| {
        let que = if *v > 0.0 { "Sobra" } else { "Falta" };
        fila(que, tramo, v.abs(), None)
    }));
    let suma = |f: fn(&Acarreo) -> f64| m.acarreos.iter().map(f).sum::<f64>();
    let (volumen, momento) = (suma(|a| a.volumen), suma(|a| a.momento));
    let mut nota = format!(
        "Medido en el terreno: el relleno ya es el corte que pide. Supone que todo lo cortado sirve para rellenar. {} \
         en {} m³.",
        if m.automatica {
            "La línea de compensación es la que pide menos transporte y está"
        } else {
            "La línea de compensación está"
        },
        num(m.linea, 1)
    );
    if m.libre > 0.0 {
        nota += &format!(
            " Con {} m libres, {} m³ viajan más que eso, y suman {} m³·m por encima.",
            corto(m.libre),
            num(suma(|a| a.volumen_largo), 1),
            num(suma(|a| a.momento_largo), 0)
        );
    }
    let medio = if volumen > 0.0 { momento / volumen } else { 0.0 };
    Tabla {
        titulo: "Movimiento de la tierra".to_owned(),
        columnas: columnas([
            "Qué",
            "Desde",
            "Hasta",
            "Volumen (m³)",
            "Distancia media (m)",
            "Transporte (m³·m)",
        ]),
        filas,
        total: (volumen > 0.0).then(|| fila("Total que se lleva por el eje", &nada, volumen, Some((medio, momento)))),
        nota,
    }
}

fn plataformas(r: &Resultados) -> Capitulo {
    let talud = |t: f64| Celda::from(format!("{}:1", corto(t)));
    let mut bloques = vec![Bloque::Tabla(Tabla {
        titulo: "Plataformas".to_owned(),
        columnas: columnas([
            "Plataforma",
            "Cota (m)",
            "Área (m²)",
            "Talud de corte",
            "Talud de relleno",
        ]),
        filas: (r.plataformas.iter())
            .map(|f| {
                vec![
                    f.nombre.as_str().into(),
                    cota_de(f),
                    Celda::Numero(f.area, 1),
                    talud(f.talud_corte),
                    talud(f.talud_relleno),
                ]
            })
            .collect(),
        total: None,
        nota: "Los taludes son horizontal:vertical.".to_owned(),
    })];
    let mut filas: Vec<Vec<Celda>> = Vec::new();
    for f in &r.plataformas {
        let mut desde = [0.0, f.cota];
        if let Some([pendiente, acimut]) = f.caida {
            let que = format!("Caída de {} % hacia los {}°", corto(pendiente * 100.0), corto(acimut));
            filas.push(vec![f.nombre.as_str().into(), que.into(), "".into(), "".into()]);
        }
        if f.cotas.is_some() {
            let que = "Una cota por vértice: están en la tabla de abajo";
            filas.push(vec![f.nombre.as_str().into(), que.into(), "".into(), "".into()]);
        }
        for (i, hasta) in f.franjas.iter().enumerate() {
            let que = format!("Franja {}", i + 1);
            let ancho = Celda::Numero(hasta[0] - desde[0], 2);
            filas.push(vec![
                f.nombre.as_str().into(),
                que.into(),
                ancho,
                Celda::Numero(hasta[1], 3),
            ]);
            desde = *hasta;
        }
        for (b, donde) in [(f.banqueta_corte, "corte"), (f.banqueta_relleno, "relleno")] {
            if let Some(b) = b {
                let que = format!("Banqueta en {donde}, cada {} m de altura", corto(b.cada));
                filas.push(vec![
                    f.nombre.as_str().into(),
                    que.into(),
                    Celda::Numero(b.ancho, 2),
                    "".into(),
                ]);
            }
        }
    }
    if !filas.is_empty() {
        bloques.push(Bloque::Tabla(Tabla {
            titulo: "Caída, franjas y banquetas".to_owned(),
            columnas: columnas(["Plataforma", "Parte", "Ancho (m)", "Cota final (m)"]),
            filas,
            ..Tabla::default()
        }));
    }
    bloques.push(Bloque::Tabla(Tabla {
        titulo: "Vértices, para replantear".to_owned(),
        columnas: columnas(["Plataforma", "Vértice", "Norte (m)", "Este (m)", "Cota (m)"]),
        filas: (r.plataformas.iter())
            .flat_map(|f| {
                (f.vertices.iter().zip(1..)).map(|([n, e, z], i)| {
                    vec![
                        f.nombre.as_str().into(),
                        Celda::Numero(f64::from(i), 0),
                        Celda::Numero(*n, 3),
                        Celda::Numero(*e, 3),
                        Celda::Numero(*z, 3),
                    ]
                })
            })
            .collect(),
        ..Tabla::default()
    }));
    Capitulo {
        titulo: "Explanación".to_owned(),
        bloques,
    }
}

/// La cota de cada curva maestra, en el medio de su tramo más largo y derecha para leer.
fn rotulos(curvas: &[Curva], origen: [f64; 2]) -> Vec<Rotulo> {
    let largo = |l: &[[f64; 2]]| -> f64 { l.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum() };
    (curvas.iter().filter(|c| c.maestra))
        .filter_map(|c| {
            let l = c.lineas.iter().max_by(|a, b| largo(a).total_cmp(&largo(b)))?;
            let mitad = largo(l) / 2.0;
            let mut va = 0.0;
            let w = l.windows(2).find(|w| {
                va += largo(w);
                va >= mitad
            })?;
            let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
            let giro = if dx == 0.0 { 90.0 } else { (dy / dx).atan().to_degrees() };
            Some(Rotulo {
                clase: Clase::CurvaMaestra,
                en: [
                    origen[0] + f64::midpoint(w[0][0], w[1][0]),
                    origen[1] + f64::midpoint(w[0][1], w[1][1]),
                ],
                texto: corto(c.cota).into(),
                giro,
            })
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use anahi_memoria::{Letras, escribir};

    use super::*;
    use crate::Estado;

    fn letras() -> Letras {
        let de = |n: &str| std::fs::read(format!("{}/../solum-app/recursos/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        Letras::nuevas(de("Inter-Regular.otf"), de("Inter-SemiBold.otf")).unwrap()
    }

    #[test]
    fn los_numeros_son_los_del_proyecto() {
        let mut p = Proyecto::ejemplo().unwrap();
        p.aplicar(Estado {
            excluidos: vec![3, 700],
            ..p.estado()
        })
        .unwrap();
        p.agregar_plataforma(p.rectangulo_nuevo([130.0, 130.0])).unwrap();
        p.caratula.con_puntos = true;
        p.caratula.comitente = " Cooperativa Ñandutí ".to_owned();
        let r = p.resultados();
        let m = p.memoria(crate::fecha::local());
        let titulos: Vec<_> = m.capitulos.iter().map(|c| c.titulo.as_str()).collect();
        assert_eq!(titulos, ["Terreno", "Explanación", "Volúmenes", "Puntos en uso"]);
        assert_eq!(m.datos, [("Comitente".to_owned(), "Cooperativa Ñandutí".to_owned())]);
        assert_eq!(
            (m.excluidas[0].cantidad, m.excluidas[0].detalle.as_str()),
            (2, "4, 701")
        );
        let tablas: Vec<&Tabla> = (m.capitulos.iter().flat_map(|c| &c.bloques))
            .filter_map(|b| if let Bloque::Tabla(t) = b { Some(t) } else { None })
            .collect();
        let n = |c: &Celda| if let Celda::Numero(v, _) = c { *v } else { f64::NAN };
        let volumenes = tablas[2];
        for (f, q) in volumenes.filas.iter().zip(&r.plataformas) {
            let v = q.volumen;
            let numeros: Vec<f64> = f[1..].iter().map(n).collect();
            assert_eq!(
                numeros,
                [
                    q.cota,
                    q.area,
                    v.corte,
                    v.relleno,
                    v.corte_suelto,
                    v.corte_para_relleno,
                    v.neto
                ]
            );
        }
        let total = volumenes.total.as_ref().unwrap();
        assert_eq!(
            [n(&total[3]), n(&total[4]), n(&total[7])],
            [r.total.corte, r.total.relleno, r.total.neto]
        );
        assert_eq!(tablas[4].filas.len(), 1418);
        assert!(escribir(&m, &letras()).unwrap().starts_with(b"%PDF"));
    }

    /// El mapa impreso encierra el mismo volumen que las tablas, salvo por el tamaño de la celda.
    #[test]
    fn el_mapa_es_el_de_los_volumenes() {
        let mut p = Proyecto::ejemplo().unwrap();
        let m = p.memoria(crate::fecha::local());
        let Some(Bloque::Planta(Planta { mapa: Some(mapa), .. })) = m.capitulos[2].bloques.last() else {
            panic!()
        };
        let suma = |signo: f64| -> f64 {
            mapa.dz.iter().flatten().map(|d| (d * signo).max(0.0)).sum::<f64>() * mapa.paso * mapa.paso
        };
        let v = p.volumen();
        assert!((suma(-1.0) / v.corte - 1.0).abs() < 0.01, "{} {}", suma(-1.0), v.corte);
        assert!(
            (suma(1.0) / v.relleno - 1.0).abs() < 0.01,
            "{} {}",
            suma(1.0),
            v.relleno
        );
    }

    #[test]
    fn los_caminos_van_en_la_memoria() {
        let mut p = Proyecto::ejemplo().unwrap();
        p.agregar_eje(&[[110.0, 130.0], [150.0, 150.0], [200.0, 135.0]])
            .unwrap();
        let mut e = p.ejes.clone();
        e[0].rasante = p.rasante_propuesta(0).unwrap();
        let parte = |ancho, paquete| slm::Parte {
            nombre: "Calzada".to_owned(),
            ancho,
            pendiente: -0.02,
            paquete,
            solo_corte: false,
            gira: true,
        };
        e[0].tipo = Some(slm::SeccionTipo {
            izquierda: vec![parte(3.0, true)],
            derecha: vec![parte(3.0, true), parte(1.0, false)],
            talud_corte: 1.0,
            talud_relleno: 1.5,
            capas: vec![slm::Capa {
                nombre: "Base".to_owned(),
                espesor: 0.15,
            }],
            ..slm::SeccionTipo::default()
        });
        p.poner_ejes(e).unwrap();
        let c = &p.resultados().caminos[0];
        assert!(c.con_seccion_tipo && c.avisos.is_empty(), "{:?}", c.avisos);
        assert!((c.secciones.iter().map(|s| s.corte).sum::<f64>() - c.corte).abs() < 1e-6);
        assert!((c.alineacion.iter().map(|t| t.largo).sum::<f64>() - c.largo).abs() < 1e-9);
        let m = p.memoria(crate::fecha::local());
        let i = m.capitulos.iter().position(|c| c.titulo == "Caminos").unwrap();
        assert_eq!(m.capitulos[i].bloques.len(), 10);
        // Todo el corte tiene su fila: lo que se lleva, lo que queda al costado y lo que sobra.
        let tierra = (m.capitulos[i].bloques.iter()).find_map(|b| match b {
            Bloque::Tabla(t) if t.titulo == "Movimiento de la tierra" => Some(t),
            _ => None,
        });
        let filas = tierra.unwrap().filas.iter().filter(|f| f[0] != "Falta".into());
        let corte: f64 = filas
            .map(|f| if let Celda::Numero(v, _) = f[3] { v } else { 0.0 })
            .sum();
        assert!((corte - c.corte).abs() < 1e-6, "{corte} {}", c.corte);
        let pdf = escribir(&m, &letras()).unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        if let Ok(donde) = std::env::var("SOLUM_MEMORIA") {
            std::fs::write(donde, pdf).unwrap();
        }
    }

    #[test]
    fn un_terreno_solo_tambien_tiene_memoria() {
        let mut p = Proyecto::ejemplo().unwrap();
        p.poner_plataformas(Vec::new()).unwrap();
        p.sistema.clear();
        let m = p.memoria(crate::fecha::local());
        assert_eq!((m.titulo.as_str(), m.capitulos.len()), ("Memoria del terreno", 1));
        // Sin nombre de sistema no se inventa uno: se dice.
        assert!(escribir(&m, &letras()).is_err() || !m.sistema.is_empty());
    }
}
