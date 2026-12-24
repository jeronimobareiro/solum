// SPDX-License-Identifier: GPL-3.0-or-later
//! Lo que un proyecto entrega a otros: resultados en JSON, puntos en CSV y superficies en LandXML.

use std::collections::HashMap;
use std::fmt::Write as _;

use anahi_dxf::{Coordenada, obra};
use anahi_formato::landxml;
use anahi_formato::slm::{self, Clase, Origen, Tipo};
use anahi_geom::{Punto, Volumen};
use anahi_redes::Clase as De;
use serde::Serialize;

use crate::Proyecto;
use crate::lotes::Lindero;
use crate::numeros::num;
use crate::sistema::Cuadricula;
use crate::tablas::{self, Pieza};

/// Todos los números de un proyecto, con sus cifras completas. Es lo que imprime la consola y de
/// donde sale la memoria.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Resultados {
    pub proyecto: String,
    pub sistema: String,
    /// De la cuadrícula al terreno. `None` si el sistema no es UTM.
    pub cuadricula: Option<Cuadricula>,
    pub version_solum: &'static str,
    pub fuente: Fuente,
    pub parametros: Parametros,
    pub terreno: Terreno,
    pub plataformas: Vec<Plataforma>,
    pub total: Movimiento,
    /// El total por una grilla independiente. `None` si no se mueve tierra.
    pub control: Option<Control>,
    pub comparacion: Option<Comparacion>,
    pub caminos: Vec<Camino>,
    pub obra: Option<Obra>,
    pub lotes: Vec<Lote>,
    pub redes: Vec<crate::redes::Resumen>,
    pub avisos: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Lote {
    pub nombre: String,
    pub area: f64,
    pub perimetro: f64,
    pub linderos: Vec<Lindero>,
}

/// Plataformas y caminos juntos.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Obra {
    /// Lo que las plataformas moverían donde va un camino: no entra en el total.
    pub comun: Movimiento,
    pub caminos: Vec<(String, Movimiento)>,
    pub total: Movimiento,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Camino {
    pub nombre: String,
    pub largo: f64,
    pub alineacion: Vec<Tramo>,
    pub rasante: Vec<VerticeDeRasante>,
    /// `true` si las secciones son contra la sección tipo; si no, contra las plataformas.
    pub con_seccion_tipo: bool,
    pub controles: Vec<ControlDeDiseno>,
    pub peraltes: Vec<PeralteDeCurva>,
    /// Progresiva, y pendiente hacia afuera de la calzada izquierda y derecha: entre dos, varía parejo.
    pub giro: Vec<(String, [f64; 2])>,
    pub sobreanchos: Vec<SobreanchoDeCurva>,
    pub secciones: Vec<Seccion>,
    /// Si hay tierra para mover.
    pub masas: Option<Masas>,
    pub corte: f64,
    pub relleno: f64,
    pub capas: Vec<Capa>,
    pub muros: Vec<Muro>,
    pub avisos: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PeralteDeCurva {
    /// Contado desde 1.
    pub vertice: usize,
    pub radio: f64,
    pub derecha: bool,
    pub peralte: f64,
    /// Donde está completo.
    pub desde: String,
    pub hasta: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SobreanchoDeCurva {
    /// Contado desde 1.
    pub vertice: usize,
    pub radio: f64,
    /// El lado de adentro, que es el que se ensancha.
    pub derecha: bool,
    pub ancho: f64,
    /// Dónde empieza, dónde está completo, hasta dónde, y dónde termina.
    pub lugares: [String; 4],
}

/// Una medida del eje contra su límite, ya escritas con su unidad.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ControlDeDiseno {
    pub regla: &'static str,
    pub desde: String,
    pub hasta: String,
    pub vale: String,
    pub limite: String,
    pub cumple: bool,
}

/// Recta, arco o clotoide del eje.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tramo {
    pub clase: &'static str,
    pub progresiva: String,
    pub largo: f64,
    /// Donde empieza y donde termina. `None` en una recta; positivo si dobla a la derecha.
    pub radios: [Option<f64>; 2],
    /// Donde empieza.
    pub norte: f64,
    pub este: f64,
    /// Grados desde el norte hacia el este.
    pub acimut: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct VerticeDeRasante {
    pub progresiva: String,
    pub cota: f64,
    pub largo_de_curva: f64,
    /// Tangente hacia el vértice que sigue.
    pub pendiente: Option<f64>,
}

/// Áreas de una sección y volumen desde la anterior, por la fórmula prismoidal.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Seccion {
    pub progresiva: String,
    pub area_corte: f64,
    pub area_relleno: f64,
    pub corte: f64,
    pub relleno: f64,
}

/// Diagrama de masas. Todo en m³ medidos en el terreno: el relleno ya es el corte que pide.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Masas {
    pub linea: f64,
    /// La línea es la que pide menos transporte.
    pub automatica: bool,
    /// Distancia que no se paga aparte.
    pub libre: f64,
    /// Progresiva y acumulado.
    pub curva: Vec<(String, f64)>,
    /// Corte que rellena en el mismo tramo entre secciones.
    pub cruzado: f64,
    pub acarreos: Vec<Acarreo>,
    /// Dónde sobra, o falta si es negativo.
    pub restos: Vec<([String; 2], f64)>,
    pub sobra: f64,
    pub falta: f64,
    pub neto: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Acarreo {
    pub tramo: [String; 2],
    pub adelante: bool,
    pub volumen: f64,
    /// Media.
    pub distancia: f64,
    /// m³ por metro.
    pub momento: f64,
    /// Lo que viaja más que la distancia libre, y su momento por encima de ella.
    pub volumen_largo: f64,
    pub momento_largo: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Muro {
    pub lado: &'static str,
    /// «Corte» o «Relleno».
    pub sostiene: &'static str,
    pub desde: String,
    pub hasta: String,
    pub largo: f64,
    pub alto_maximo: f64,
    /// De la cara, vista de frente.
    pub superficie: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Capa {
    pub nombre: String,
    pub espesor: f64,
    pub volumen: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Fuente {
    pub archivo: String,
    /// Sistema en que venía, si se convirtió.
    pub sistema_original: Option<String>,
    pub puntos: usize,
    /// Nombre de cada punto que no se usa.
    pub excluidos: Vec<String>,
    /// Alturas que se corrigieron en una medición de estación.
    pub correcciones: Vec<String>,
    pub puntos_repetidos: &'static str,
    pub cambios: Cambios,
}

/// Modelo con que se pasaron las cotas del GPS a cotas sobre el nivel del mar.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Geoide {
    pub modelo: String,
    pub sha256: String,
    /// Lo que se restó, en promedio.
    pub altura_media: f64,
}

/// Lo que se cambió a mano sobre los puntos importados.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Cambios {
    /// Nombre de cada punto agregado.
    pub agregados: Vec<String>,
    /// Nombre de cada punto con la cota corregida.
    pub cotas_corregidas: Vec<String>,
    pub desplazamiento_vertical: f64,
    pub geoide: Option<Geoide>,
    pub lados_volteados: usize,
    pub simplificados: usize,
    pub error_al_simplificar: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Parametros {
    pub equidistancia: f64,
    pub lado_maximo: Option<f64>,
    pub esponjamiento: f64,
    pub compactacion: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Terreno {
    pub triangulos: usize,
    pub area: f64,
    pub area_real: f64,
    pub cota_minima: f64,
    pub cota_maxima: f64,
    /// Tangentes: 0,05 es 5 %.
    pub pendiente_media: f64,
    pub pendiente_maxima: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Plataforma {
    pub nombre: String,
    pub cota: f64,
    pub area: f64,
    pub talud_corte: f64,
    pub talud_relleno: f64,
    /// Distancia al borde y cota donde termina cada franja.
    pub franjas: Vec<[f64; 2]>,
    pub banqueta_corte: Option<Banqueta>,
    pub banqueta_relleno: Option<Banqueta>,
    /// Tangente, y grados desde el norte hacia donde baja.
    pub caida: Option<[f64; 2]>,
    /// La cota más baja y la más alta, si cada vértice tiene la suya. Entonces `cota` es solo la de referencia.
    pub cotas: Option<[f64; 2]>,
    /// Norte, este y cota.
    pub vertices: Vec<[f64; 3]>,
    pub volumen: Movimiento,
}

/// Escalón de `ancho` metros por cada `cada` metros de altura.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Banqueta {
    pub cada: f64,
    pub ancho: f64,
}

impl From<anahi_geom::Banqueta> for Banqueta {
    fn from(b: anahi_geom::Banqueta) -> Self {
        Self {
            cada: b.cada,
            ancho: b.ancho,
        }
    }
}

/// Volúmenes en m³.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Movimiento {
    pub corte: f64,
    pub relleno: f64,
    pub corte_suelto: f64,
    pub corte_para_relleno: f64,
    /// Corte menos lo que pide el relleno: positivo si sobra tierra.
    pub neto: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Control {
    pub celda: f64,
    pub corte: f64,
    pub relleno: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Comparacion {
    pub archivo: String,
    pub area_comun: f64,
    pub corte: f64,
    pub relleno: f64,
}

impl Proyecto {
    pub fn movimiento(&self, v: Volumen) -> Movimiento {
        let f = self.factores;
        let pide = v.relleno * f.compactacion;
        Movimiento {
            corte: v.corte,
            relleno: v.relleno,
            corte_suelto: v.corte * f.esponjamiento,
            corte_para_relleno: pide,
            neto: v.corte - pide,
        }
    }

    fn cambios(&self) -> Cambios {
        let e = &self.edicion;
        Cambios {
            agregados: e.agregados.iter().map(|p| p.nombre.clone()).collect(),
            cotas_corregidas: e.cotas.iter().map(|(i, _)| self.fichas[*i].nombre.clone()).collect(),
            desplazamiento_vertical: e.desplazamiento,
            geoide: e.geoide.as_ref().map(|g| Geoide {
                modelo: g.modelo.clone(),
                sha256: g.sha256.clone(),
                altura_media: g.media(),
            }),
            lados_volteados: e.lados.len(),
            simplificados: e.simplificados.len(),
            error_al_simplificar: e.error_simplificado,
        }
    }

    pub fn resultados(&mut self) -> Resultados {
        let control = self.control().map(|c| Control {
            celda: c.paso,
            corte: c.volumen.corte,
            relleno: c.volumen.relleno,
        });
        Resultados {
            control,
            ..self.resultados_sin_control()
        }
    }

    /// Sin la cuenta por grilla, que es lo único que tarda.
    pub(crate) fn resultados_sin_control(&self) -> Resultados {
        let e = self.resumen;
        Resultados {
            proyecto: self.nombre.clone(),
            sistema: self.sistema.clone(),
            cuadricula: self.cuadricula(),
            version_solum: env!("CARGO_PKG_VERSION"),
            fuente: Fuente {
                archivo: self.fuente.archivo.clone(),
                sistema_original: self.fuente.sistema_original.clone(),
                puntos: self.puntos.len(),
                excluidos: self.excluidos.iter().map(|i| self.fichas[*i].nombre.clone()).collect(),
                correcciones: match &self.fuente.origen {
                    Origen::Medicion { correcciones } => correcciones.clone(),
                    _ => Vec::new(),
                },
                puntos_repetidos: self.repetidos.clave(),
                cambios: self.cambios(),
            },
            parametros: Parametros {
                equidistancia: self.equidistancia,
                lado_maximo: self.lado_maximo,
                esponjamiento: self.factores.esponjamiento,
                compactacion: self.factores.compactacion,
            },
            terreno: Terreno {
                triangulos: self.tin.caras.len(),
                area: e.area,
                area_real: e.area_real,
                cota_minima: e.cota_min,
                cota_maxima: e.cota_max,
                pendiente_media: e.pendiente_media,
                pendiente_maxima: e.pendiente_maxima,
            },
            plataformas: self
                .plataformas
                .iter()
                .enumerate()
                .map(|(k, o)| Plataforma {
                    nombre: o.nombre.clone(),
                    cota: o.forma.cota,
                    area: o.forma.area(),
                    talud_corte: o.forma.talud_corte,
                    talud_relleno: o.forma.talud_relleno,
                    franjas: o.forma.perfil()[1..].to_vec(),
                    banqueta_corte: o.forma.banqueta_corte.map(Banqueta::from),
                    banqueta_relleno: o.forma.banqueta_relleno.map(Banqueta::from),
                    vertices: o
                        .forma
                        .vertices
                        .iter()
                        .map(|[x, y]| [self.origen[1] + y, self.origen[0] + x, o.forma.cota_en([*x, *y])])
                        .collect(),
                    caida: o.forma.caida.map(|c| [c.pendiente, c.acimut]),
                    cotas: o.forma.por_vertice().then(|| o.forma.cotas_de_vertices()),
                    volumen: self.movimiento(self.explanacion.volumenes.get(k).copied().unwrap_or_default()),
                })
                .collect(),
            total: self.movimiento(self.volumen()),
            control: None,
            comparacion: self
                .comparado
                .as_ref()
                .zip(self.comparacion.as_ref())
                .map(|(o, c)| Comparacion {
                    archivo: o.fuente.archivo.clone(),
                    area_comun: c.area,
                    corte: c.volumen.corte,
                    relleno: c.volumen.relleno,
                }),
            obra: self.conjunto.as_ref().map(|c| Obra {
                comun: self.movimiento(c.comun),
                caminos: (self.ejes.iter().zip(&c.caminos))
                    .filter_map(|(e, v)| Some((e.nombre.clone(), self.movimiento((*v)?))))
                    .collect(),
                total: self.movimiento(c.total),
            }),
            caminos: (self.ejes.iter().zip(&self.trazados))
                .map(|(e, t)| t.resultados(e, self.origen, self.factores.compactacion))
                .collect(),
            lotes: (self.lotes.nombres.iter().enumerate())
                .map(|(k, nombre)| Lote {
                    nombre: nombre.clone(),
                    area: self.lotes.red.area(k),
                    perimetro: self.lotes.red.perimetro(k),
                    linderos: self.lotes.linderos(k, self.origen),
                })
                .collect(),
            redes: (0..self.redes.len()).map(|k| self.resumen_de_red(k)).collect(),
            avisos: self.avisos(None),
        }
    }

    /// Lo que hay que saber antes de usar los volúmenes, de una plataforma o de toda la obra.
    pub fn avisos(&self, de: Option<usize>) -> Vec<String> {
        let e = &self.explanacion;
        let suyo = |k: usize| de.is_none_or(|d| d == k);
        let mut v = Vec::new();
        let abierto: f64 = e
            .abiertos
            .iter()
            .filter(|a| suyo(a.plataforma))
            .map(|a| (a.tramo[1][0] - a.tramo[0][0]).hypot(a.tramo[1][1] - a.tramo[0][1]))
            .sum();
        if abierto > 0.0 {
            v.push(format!(
                "Volumen parcial: el talud no cierra en {} m del borde. Hace falta más terreno o un talud más empinado.",
                num(abierto, 1)
            ));
        }
        for (a, b) in e.apretadas.iter().filter(|(a, b)| suyo(*a) || suyo(*b)) {
            let [a, b] = [a, b].map(|k| &self.plataformas[*k].nombre);
            v.push(format!("Entre {a} y {b} no entra el talud: queda un escalón."));
        }
        for (k, o) in self.plataformas.iter().enumerate().filter(|(k, _)| suyo(*k)) {
            let punta = o.forma.punta();
            // 4 es una esquina de 29°.
            if punta > 4.0 && self.taludes.iter().any(|s| s.plataforma == k) {
                v.push(format!(
                    "{} tiene una esquina muy aguda: ahí el talud se alarga {} veces.",
                    o.nombre,
                    num(punta, 1)
                ));
            }
        }
        v
    }

    /// Curvas, triángulos, plataformas, taludes, líneas y puntos, por capas y en coordenadas del sistema.
    pub fn dxf(&self) -> Result<Vec<u8>, String> {
        let en = |x: f64, y: f64, z: f64| Coordenada::nueva(self.origen[1] + y, self.origen[0] + x, z);
        let punto = |p: &Punto| en(p.x, p.y, p.z);
        let de = |clase: Clase| {
            (self.lineas.iter().zip(&self.trazos))
                .filter(move |(l, _)| l.clase == clase && l.tipo != Tipo::SoloVista)
                .map(|(_, t)| t.iter().map(|(_, p)| punto(p)).collect::<Vec<_>>())
                .filter(|l| l.len() > 1)
                .collect::<Vec<_>>()
        };
        let apoyadas = (self.lineas.iter().zip(&self.trazos))
            .filter(|(l, _)| l.tipo == Tipo::SobreTerreno)
            .map(|(_, t)| t.iter().map(|(_, p)| punto(p)).collect::<Vec<_>>());
        let pie = |corte: bool| {
            (self.pies.iter())
                .filter(|(_, c)| *c == corte)
                .filter_map(|(s, _)| {
                    let v: Vec<_> = s
                        .iter()
                        .filter_map(|[x, y]| Some(en(*x, *y, self.tin.cota(*x, *y)?)))
                        .collect();
                    (v.len() == 2).then_some(v)
                })
                .collect()
        };
        let en_altura = |t: &crate::ejes::Trazado, v: &[[f64; 2]]| {
            (v.iter())
                .map(|[x, y]| en(*x, *y, t.eje.proyectar([*x, *y]).map_or(0.0, |(s, _)| t.altura(s))))
                .collect()
        };
        obra::Obra {
            curvas: (self.curvas.iter())
                .map(|c| obra::Curva {
                    maestra: c.maestra,
                    tramos: (c.lineas.iter())
                        .map(|l| l.iter().map(|[x, y]| en(*x, *y, c.cota)).collect())
                        .collect(),
                })
                .collect(),
            triangulos: (self.tin.caras.iter())
                .map(|c| c.map(|i| punto(&self.tin.vertices[i])))
                .collect(),
            plataformas: (self.plataformas.iter())
                .map(|o| {
                    o.forma
                        .vertices
                        .iter()
                        .map(|[x, y]| en(*x, *y, o.forma.cota_en([*x, *y])))
                        .collect()
                })
                .collect(),
            pie_corte: pie(true),
            pie_relleno: pie(false),
            banquetas: (self.explanacion.bordes.iter())
                .filter_map(|l| {
                    let [a, b] = l.map(|[x, y]| Some(en(x, y, self.cotas(x, y)?.1)));
                    Some(vec![a?, b?])
                })
                .collect(),
            ejes: (self.trazados.iter()).map(|t| en_altura(t, &t.linea)).collect(),
            bordes: (self.trazados.iter())
                .flat_map(|t| t.bordes.iter().map(|b| en_altura(t, b)))
                .collect(),
            progresivas: (self.trazados.iter())
                .flat_map(|t| {
                    let redondas = t.progresivas.redondas(20.0).into_iter();
                    redondas.filter_map(|s| {
                        let [x, y] = t.eje.en(s)?.punto;
                        Some((en(x, y, t.altura(s)), t.escrita(s, 0)))
                    })
                })
                .collect(),
            breaklines: (crate::quiebres(&self.lineas, &self.trazos).iter())
                .map(|l| l.iter().map(punto).collect::<Vec<_>>())
                .filter(|l| l.len() > 1)
                .chain(apoyadas)
                .collect(),
            contornos: de(Clase::Contorno),
            huecos: de(Clase::Hueco),
            puntos: (self.fichas.iter().zip(&self.usado))
                .filter(|(_, u)| **u)
                .map(|(p, _)| obra::Punto {
                    lugar: Coordenada::nueva(p.norte, p.este, p.cota),
                    nombre: p.nombre.clone(),
                    codigo: p.codigo.clone(),
                })
                .collect(),
            lotes: (self.lotes.nombres.iter().enumerate())
                .map(|(k, nombre)| {
                    let v = self.lotes.red.poligono(k);
                    // Un plano de lotes es plano: a la cota cero, donde el terreno no lo tapa.
                    let plano = |[x, y]: [f64; 2]| en(x, y, 0.0);
                    obra::Lote {
                        centro: plano(anahi_parcelas::centro(&v)),
                        borde: v.into_iter().map(plano).collect(),
                        nombre: nombre.clone(),
                        superficie: format!("{} m2", num(self.lotes.red.area(k), 2)),
                    }
                })
                .collect(),
            redes: (0..self.redes.len()).map(|k| self.red_en_plano(k)).collect(),
            tablas: self.tablas_en_plano(),
            altura_texto: self.altura_de_texto(),
        }
        .dibujo()?
        .a_dxf()
    }

    /// Las tablas, a la derecha del terreno y tan altas como él.
    fn tablas_en_plano(&self) -> obra::Tablas {
        // Que se lean en un plano donde entra toda la obra.
        let [ancho, alto] = self.extension.map(|v| v.max(1.0));
        let tam = ancho.max(alto) / 150.0;
        let hojas = tablas::acomodar(&self.tablas(), tam, 0.95, [f64::MAX, alto.max(60.0 * tam)]);
        // Un camino, un lote o una red pueden pasar del terreno.
        let afuera = (self
            .trazados
            .iter()
            .flat_map(|t| &t.linea)
            .chain(&self.lotes.red.vertices))
        .chain(self.redes.iter().flat_map(|r| r.camaras.iter().map(|c| &c.lugar)));
        let borde = afuera.fold(self.esquina[0] + ancho, |m, q| m.max(q[0]));
        let (x0, y0) = (borde + ancho * 0.1, self.esquina[1] + self.extension[1]);
        let en = |[x, y]: [f64; 2]| Coordenada::nueva(self.origen[1] + y0 - y, self.origen[0] + x0 + x, 0.0);
        let mut salida = obra::Tablas::default();
        for p in hojas.into_iter().flatten() {
            match p {
                Pieza::Linea { puntas, .. } => salida.lineas.push(puntas.map(en)),
                Pieza::Texto {
                    en: [x, y],
                    termina,
                    texto,
                    tam,
                    ..
                } => {
                    // Las letras de un CAD no siempre traen el signo menos ni los exponentes.
                    let texto = texto.replace('−', "-").replace('²', "2").replace('³', "3");
                    salida.textos.push(obra::Celda {
                        lugar: en([x, y + tam / 2.0]),
                        altura: tam,
                        texto,
                        termina,
                    });
                }
            }
        }
        salida
    }

    fn red_en_plano(&self, k: usize) -> obra::Red {
        let r = &self.redes[k];
        let presion = r.clase.a_presion();

        obra::Red {
            servicio: match r.clase {
                De::Cloacal => obra::Servicio::Cloacal,
                De::Pluvial => obra::Servicio::Pluvial,
                De::Agua => obra::Servicio::Agua,
                De::Incendio => obra::Servicio::Incendio,
            },
            tubos: (r.tubos.iter().enumerate())
                .map(|(i, t)| {
                    let mut texto = format!("{} L={}", t.medida.nombre(), num(r.largo(i), 2));
                    if !presion {
                        texto += &format!(" i={} %", num(r.pendiente(i) * 100.0, 2));
                    }
                    let puntas = [(t.desde, t.cotas[0]), (t.hasta, t.cotas[1])].map(|(c, z)| {
                        let [x, y] = r.camaras[c].lugar;
                        Coordenada::nueva(self.origen[1] + y, self.origen[0] + x, z)
                    });
                    obra::Tubo { puntas, texto }
                })
                .collect(),
            uniones: (self.resumen_de_red(k).camaras.into_iter())
                .map(|c| {
                    let fondo = c.fondo.unwrap_or(0.0);
                    let tapa = if presion { "Terreno" } else { "Tapa" };
                    let mut v = vec![c.nombre];
                    v.extend(c.tapa.map(|z| format!("{tapa} {}", num(z, 2))));
                    v.push(format!("Fondo {}", num(fondo, 2)));
                    v.extend(c.piezas);
                    (Coordenada::nueva(c.norte, c.este, fondo), v)
                })
                .collect(),
        }
    }

    /// Un tercio de la separación típica entre puntos: así los nombres no se pisan.
    fn altura_de_texto(&self) -> f64 {
        let n = self.usado.iter().filter(|u| **u).count().max(1);
        let h = (self.resumen.area / n as f64).sqrt() / 3.0;
        // En valores que alguien elegiría a mano.
        [0.1, 0.2, 0.5, 1.0, 2.0, 5.0]
            .into_iter()
            .rev()
            .find(|v| *v <= h)
            .unwrap_or(0.1)
    }

    /// Puntos en uso, separados por comas y con punto decimal, sin redondear.
    pub fn csv_puntos(&self) -> String {
        let celda = |s: &str| {
            if s.contains([',', '"', '\n', '\r']) {
                format!("\"{}\"", s.replace('"', "\"\""))
            } else {
                s.to_owned()
            }
        };
        let mut s = "Punto,Norte,Este,Cota,Código\n".to_owned();
        for (p, _) in self.fichas.iter().zip(&self.usado).filter(|(_, u)| **u) {
            // Escribir en un String no falla.
            let _ = writeln!(
                s,
                "{},{},{},{},{}",
                celda(&p.nombre),
                p.norte,
                p.este,
                p.cota,
                celda(&p.codigo)
            );
        }
        s
    }

    /// Volúmenes por plataforma, por camino y total, con las columnas de la tabla de la ventana.
    pub fn csv_volumenes(&self) -> String {
        let mut s = "Parte,Cota,Área,Corte,Relleno,Corte suelto,Corte para relleno,Sobra o falta\n".to_owned();
        let mut fila = |nombre: &str, cota: String, area: f64, v: Volumen| {
            let m = self.movimiento(v);
            let _ = writeln!(
                s,
                "\"{}\",{cota},{area},{},{},{},{},{}",
                nombre.replace('"', "\"\""),
                m.corte,
                m.relleno,
                m.corte_suelto,
                m.corte_para_relleno,
                m.neto
            );
        };
        for (o, v) in self.plataformas.iter().zip(&self.explanacion.volumenes) {
            // Con una cota por vértice no hay una sola que poner.
            let cota = if o.forma.por_vertice() {
                String::new()
            } else {
                o.forma.cota.to_string()
            };
            fila(&o.nombre, cota, o.forma.area(), *v);
        }
        if let Some(c) = &self.conjunto {
            if c.comun != Volumen::default() {
                let quita = Volumen {
                    corte: -c.comun.corte,
                    relleno: -c.comun.relleno,
                };
                fila("En común", String::new(), 0.0, quita);
            }
            for (e, v) in self.ejes.iter().zip(&c.caminos) {
                if let Some(v) = v {
                    fila(&e.nombre, String::new(), 0.0, *v);
                }
            }
        }
        let area = self.plataformas.iter().map(|o| o.forma.area()).sum();
        let total = self.conjunto.as_ref().map_or_else(|| self.volumen(), |c| c.total);
        fila("Total", String::new(), area, total);
        s
    }

    /// Un renglón por lindero, con la superficie de su lote.
    pub fn csv_lotes(&self) -> String {
        let celda = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        let mut s = "Lote,Superficie,Perímetro,Lado,Norte,Este,Rumbo,Acimut,Distancia,Linda con\n".to_owned();
        for (k, nombre) in self.lotes.nombres.iter().enumerate() {
            let (area, perimetro) = (self.lotes.red.area(k), self.lotes.red.perimetro(k));
            for (i, l) in self.lotes.linderos(k, self.origen).iter().enumerate() {
                let _ = writeln!(
                    s,
                    "{},{area},{perimetro},{},{},{},{},{},{},{}",
                    celda(nombre),
                    i + 1,
                    l.desde[0],
                    l.desde[1],
                    celda(&l.rumbo),
                    l.acimut,
                    l.distancia,
                    celda(l.linda_con.as_deref().unwrap_or_default())
                );
            }
        }
        s
    }

    /// Un renglón por tubo.
    pub fn csv_redes(&self) -> String {
        let celda = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        let dato = |v: Option<f64>| v.map_or_else(String::new, |v| v.to_string());
        let mut s = "Red,Desde,Hasta,Tubo,Diámetro interior,Largo,Pendiente,Fondo al salir,Fondo al llegar,\
                     Tapa desde,Tapa hasta,Tapada mínima,Tapada máxima,Zanja,Caudal (l/s),Llenado,Velocidad,Para corregir\n"
            .to_owned();
        for (k, red) in self.redes.iter().enumerate() {
            let r = self.resumen_de_red(k);
            for (t, q) in r.tubos.iter().zip(&red.tubos) {
                let _ = writeln!(
                    s,
                    "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                    celda(&r.nombre),
                    celda(&t.desde),
                    celda(&t.hasta),
                    celda(&t.medida),
                    t.diametro_interior,
                    t.largo,
                    t.pendiente,
                    t.cotas[0],
                    t.cotas[1],
                    dato(r.camaras[q.desde].tapa),
                    dato(r.camaras[q.hasta].tapa),
                    dato(t.tapadas.map(|v| v[0])),
                    dato(t.tapadas.map(|v| v[1])),
                    t.zanja,
                    t.caudal,
                    dato(t.llenado),
                    dato(t.velocidad),
                    celda(&t.faltas.join("; "))
                );
            }
        }
        s
    }

    /// Triángulos de la superficie final, en coordenadas locales.
    pub fn malla_final(&self) -> (Vec<Punto>, Vec<[usize; 3]>) {
        let mut vertices: Vec<Punto> = Vec::new();
        let mut indices: HashMap<[i64; 3], usize> = HashMap::new();
        let mut caras = Vec::new();
        let mut nudo = |x: f64, y: f64, z: f64| {
            // Las piezas vecinas dan el mismo vértice salvo redondeo; la cota distingue un escalón.
            #[allow(clippy::cast_possible_truncation)] // coordenadas locales, a la centésima de milímetro
            let clave = [x, y, z].map(|v| (v * 1e5).round() as i64);
            *indices.entry(clave).or_insert_with(|| {
                vertices.push(Punto { x, y, z });
                vertices.len() - 1
            })
        };
        let mut poner = |c: [usize; 3]| {
            if c[0] != c[1] && c[1] != c[2] && c[2] != c[0] {
                caras.push(c);
            }
        };
        for i in &self.explanacion.intactas {
            poner(
                self.tin.caras[*i]
                    .map(|v| self.tin.vertices[v])
                    .map(|p| nudo(p.x, p.y, p.z)),
            );
        }
        for q in &self.explanacion.piezas {
            let v: Vec<usize> = q.vertices.iter().map(|v| nudo(v[0], v[1], v[3])).collect();
            for w in v[1..].windows(2) {
                poner([v[0], w[0], w[1]]);
            }
        }
        (vertices, caras)
    }

    /// Proyecto nuevo que tiene como terreno la superficie final de este: el diseño unido al terreno natural.
    pub fn desde_superficie_final(&self, fecha: [&str; 2]) -> Result<Self, String> {
        let (vertices, caras) = self.malla_final();
        let vertices = (vertices.iter())
            .map(|p| [self.origen[1] + p.y, self.origen[0] + p.x, p.z])
            .collect();
        let nombre = format!("{} terminado", self.nombre);
        let superficie = landxml::Superficie {
            nombre: "Superficie final",
            vertices,
            caras,
        };
        // Pasa por un archivo, como si viniera de otro programa: así el proyecto guarda de dónde salió.
        let texto = landxml::escribir(
            &nombre,
            &self.sistema,
            std::iter::empty(),
            &[superficie],
            &[],
            &[],
            (&[], &[]),
            fecha,
        );
        let l = landxml::leer(&texto)?;
        let fuente = slm::Fuente {
            archivo: format!("{nombre}.xml"),
            original: texto.into_bytes(),
            origen: Origen::LandXml,
            sistema_original: None,
            puntos: l.puntos.into(),
            caras: l.superficie.map_or_else(Vec::new, |s| s.caras),
        };
        let mut p = Self::importado(fuente, Vec::new(), Vec::new(), self.repetidos, &self.sistema)?;
        p.nombre = nombre;
        p.caratula = self.caratula.clone();
        Ok(p)
    }

    /// El terreno, la superficie final y las de los caminos, en coordenadas locales.
    pub(crate) fn superficies(&self) -> Vec<Superficie> {
        // Sin los vértices que ningún triángulo usa: no son parte de la superficie.
        let mut nuevo = vec![usize::MAX; self.tin.vertices.len()];
        let mut vertices = Vec::new();
        let caras = (self.tin.caras.iter())
            .map(|c| {
                c.map(|i| {
                    if nuevo[i] == usize::MAX {
                        nuevo[i] = vertices.len();
                        vertices.push(self.tin.vertices[i]);
                    }
                    nuevo[i]
                })
            })
            .collect();
        let mut v = vec![Superficie {
            nombre: "Terreno natural".to_owned(),
            que: Que::Terreno,
            vertices,
            caras,
        }];
        if !self.plataformas.is_empty() {
            let (vertices, caras) = self.malla_final();
            v.push(Superficie {
                nombre: "Superficie final".to_owned(),
                que: Que::Final,
                vertices,
                caras,
            });
        }
        for (k, (e, t)) in self.ejes.iter().zip(&self.trazados).enumerate() {
            let camino = (format!("Camino {}", e.nombre), Que::Camino(k), t.malla().0);
            let capas = t.capas(e).into_iter().map(|(nombre, caras)| (nombre, Que::Capa, caras));
            v.extend(std::iter::once(camino).chain(capas).filter_map(|(nombre, que, caras)| {
                let (vertices, caras) = unir(&caras);
                (!caras.is_empty()).then_some(Superficie {
                    nombre,
                    que,
                    vertices,
                    caras,
                })
            }));
        }
        v
    }

    /// Puntos en uso, el terreno natural y, si hay plataformas, la superficie final.
    ///
    /// `fecha` es `AAAA-MM-DD` y `HH:MM:SS`.
    pub fn landxml(&self, fecha: [&str; 2]) -> String {
        let absolutos = |v: &[Punto]| -> Vec<[f64; 3]> {
            v.iter()
                .map(|p| [self.origen[1] + p.y, self.origen[0] + p.x, p.z])
                .collect()
        };
        let superficies = self.superficies();
        let superficies: Vec<landxml::Superficie> = (superficies.iter())
            .map(|s| landxml::Superficie {
                nombre: &s.nombre,
                vertices: absolutos(&s.vertices),
                caras: s.caras.clone(),
            })
            .collect();
        let puntos = self.fichas.iter().zip(&self.usado).filter(|(_, u)| **u);
        let ejes: Vec<landxml::Eje> = (self.ejes.iter().zip(&self.trazados))
            .map(|(e, t)| t.landxml(e, self.origen))
            .collect();
        let parcelas: Vec<landxml::Parcela> = (self.lotes.nombres.iter().enumerate())
            .map(|(k, nombre)| {
                let v = self.lotes.red.poligono(k);
                let absoluto = |[x, y]: [f64; 2]| [self.origen[1] + y, self.origen[0] + x];
                landxml::Parcela {
                    nombre,
                    area: self.lotes.red.area(k),
                    centro: absoluto(anahi_parcelas::centro(&v)),
                    vertices: v.into_iter().map(absoluto).collect(),
                }
            })
            .collect();
        let tapas: Vec<Vec<Option<f64>>> = (0..self.redes.len())
            .map(|k| self.resumen_de_red(k).camaras.iter().map(|c| c.tapa).collect())
            .collect();
        landxml::escribir(
            &self.nombre,
            &self.sistema,
            puntos.map(|(p, _)| p),
            &superficies,
            &ejes,
            &parcelas,
            (&crate::redes::a_archivo(&self.redes, self.origen).redes, &tapas),
            fecha,
        )
    }
}

/// Una superficie para otro programa.
pub(crate) struct Superficie {
    pub nombre: String,
    pub que: Que,
    pub vertices: Vec<Punto>,
    pub caras: Vec<[usize; 3]>,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Que {
    Terreno,
    Final,
    /// El lugar de su eje.
    Camino(usize),
    Capa,
}

/// Los triángulos de un camino con sus vértices compartidos.
fn unir(caras: &[crate::ejes::CaraDeCamino]) -> (Vec<Punto>, Vec<[usize; 3]>) {
    let (mut vertices, mut indices) = (Vec::new(), HashMap::new());
    let mut nudo = |q: [f64; 3]| {
        #[allow(clippy::cast_possible_truncation)] // coordenadas locales, a la centésima de milímetro
        let clave = q.map(|v| (v * 1e5).round() as i64);
        *indices.entry(clave).or_insert_with(|| {
            let [x, y, z] = q;
            vertices.push(Punto { x, y, z });
            vertices.len() - 1
        })
    };
    let caras: Vec<[usize; 3]> = (caras.iter())
        .map(|(_, _, v)| v.map(&mut nudo))
        .filter(|c| c[0] != c[1] && c[1] != c[2] && c[2] != c[0])
        .collect();
    (vertices, caras)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod pruebas {
    use std::sync::Arc;

    use anahi_formato::texto;
    use anahi_geom::{Repetidos, Tin};

    use super::*;
    use crate::{Comparado, Estado};

    fn proyecto() -> Proyecto {
        let mut p = Proyecto::ejemplo().unwrap();
        p.aplicar(Estado {
            excluidos: vec![3, 700],
            lado_maximo: Some(12.5),
            ..p.estado()
        })
        .unwrap();
        p
    }

    #[test]
    fn la_superficie_final_sirve_de_terreno() {
        let p = proyecto();
        let q = p.desde_superficie_final(["2026-12-23", "19:00:00"]).unwrap();
        assert!((q.resumen.area - p.resumen.area).abs() < 1e-3);
        let (mut afuera, mut adentro) = (0, 0);
        for i in 0..150 {
            for j in 0..75 {
                let (x, y) = (p.esquina[0] + f64::from(i) + 0.37, p.esquina[1] + f64::from(j) + 0.41);
                let Some((z, fin)) = p.cotas(x, y) else { continue };
                let [e, n] = [x + p.origen[0] - q.origen[0], y + p.origen[1] - q.origen[1]];
                let nueva = q.tin.cota(e, n).unwrap();
                assert!((nueva - fin).abs() < 1e-6, "{x} {y}: {nueva} {fin}");
                // Fuera del diseño, el terreno queda idéntico.
                if fin == z { afuera += 1 } else { adentro += 1 }
            }
        }
        assert!(afuera > 5000 && adentro > 900, "{afuera} {adentro}");
        // Comparar el terreno con esa superficie da el mismo movimiento.
        let c = anahi_geom::comparar(&p.tin, &q.tin);
        if p.origen == q.origen {
            assert!((c.volumen.corte - p.volumen().corte).abs() < 1e-3);
        }
    }

    #[test]
    fn landxml_conserva_puntos_caras_y_volumen() {
        let p = proyecto();
        let t = p.landxml(["2026-12-23", "19:00:00"]);
        let l = landxml::leer(&t).unwrap();
        let s = l.superficie.clone().unwrap();
        assert_eq!(
            (s.nombre.as_str(), s.otras, s.caras.len()),
            ("Terreno natural", 1, p.tin.caras.len())
        );
        // Los puntos vuelven con su nombre, su código y las mismas coordenadas.
        for (q, _) in p.fuente.puntos.iter().zip(&p.usado).filter(|(_, u)| **u) {
            let v = l
                .puntos
                .iter()
                .find(|v| v.norte == q.norte && v.este == q.este)
                .unwrap();
            assert_eq!((&v.nombre, &v.codigo, v.cota), (&q.nombre, &q.codigo, q.cota));
        }
        let fuente = slm::Fuente {
            archivo: "vuelta.xml".to_owned(),
            original: t.into_bytes(),
            origen: slm::Origen::LandXml,
            sistema_original: None,
            puntos: Arc::new(l.puntos),
            caras: s.caras,
        };
        let mut q = Proyecto::importado(fuente, Vec::new(), Vec::new(), Repetidos::Promedio, "UTM 21S").unwrap();
        assert_eq!(q.tin.caras.len(), p.tin.caras.len());
        assert!((q.resumen.area - p.resumen.area).abs() < 1e-6);
        assert!((q.resumen.area_real - p.resumen.area_real).abs() < 1e-6);
        q.poner_plataformas(p.plataformas.clone()).unwrap();
        assert!((q.volumen().corte - p.volumen().corte).abs() < 1e-6);
        assert!((q.volumen().relleno - p.volumen().relleno).abs() < 1e-6);
        // Y guardado y abierto sigue siendo la misma superficie.
        let r = Proyecto::desde(slm::leer(&slm::escribir(&q.documento()).unwrap()).unwrap(), "x").unwrap();
        assert_eq!((r.tin.caras.clone(), r.volumen()), (q.tin.caras.clone(), q.volumen()));
    }

    /// El volumen también sale de comparar el terreno con la superficie final exportada.
    #[test]
    fn la_superficie_final_encierra_el_mismo_volumen() {
        let p = proyecto();
        let (v, c) = p.malla_final();
        let mut fin = Tin::nuevo(&v, &[]).unwrap().0;
        let caras: Vec<_> = c.iter().map(|c| c.map(|i| [v[i].x, v[i].y])).collect();
        fin.respetar(&caras).unwrap();
        let d = anahi_geom::comparar(&p.tin, &fin);
        assert!((d.area - p.resumen.area).abs() < 0.01, "{} {}", d.area, p.resumen.area);
        assert!((d.volumen.corte - p.volumen().corte).abs() < 0.01, "{:?}", d.volumen);
        assert!((d.volumen.relleno - p.volumen().relleno).abs() < 0.01);
    }

    #[test]
    fn csv_y_json() {
        let mut p = proyecto();
        p.aplicar(Estado {
            comparado: Some(Comparado {
                fuente: Arc::clone(&p.fuente),
                excluidos: Vec::new(),
                repetidos: Repetidos::Promedio,
            }),
            ..p.estado()
        })
        .unwrap();
        let csv = p.csv_puntos();
        let l = texto::leer(&csv, &texto::detectar(&csv).ajuste).unwrap();
        assert_eq!(l.puntos.len(), 1418);
        for (a, (b, _)) in l
            .puntos
            .iter()
            .zip(p.fuente.puntos.iter().zip(&p.usado).filter(|(_, u)| **u))
        {
            assert_eq!(
                (&a.nombre, a.norte, a.este, a.cota),
                (&b.nombre, b.norte, b.este, b.cota)
            );
        }
        let r = p.resultados();
        let j: serde_json::Value = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(j["total"]["corte"].as_f64(), Some(p.volumen().corte));
        assert_eq!(j["fuente"]["excluidos"], serde_json::json!(["4", "701"]));
        assert_eq!(j["comparacion"]["corte"].as_f64(), Some(r.comparacion.unwrap().corte));
        let total = p.csv_volumenes().lines().last().unwrap().to_owned();
        assert!(
            total.starts_with(&format!(
                "\"Total\",,1040,{},{}",
                p.volumen().corte,
                p.volumen().relleno
            )),
            "{total}"
        );
    }
}
