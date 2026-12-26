// SPDX-License-Identifier: GPL-3.0-or-later
//! Lo que Solum calcula, repartido en capas con nombres fijos.

use crate::Coordenada;
use crate::escribir::Dibujo;

pub const CURVAS: &str = "SOLUM-CURVAS";
pub const CURVAS_MAESTRAS: &str = "SOLUM-CURVAS-MAESTRAS";
pub const CURVAS_COTA: &str = "SOLUM-CURVAS-COTA";
pub const TRIANGULOS: &str = "SOLUM-TRIANGULOS";
pub const PLATAFORMAS: &str = "SOLUM-PLATAFORMAS";
pub const PIE_CORTE: &str = "SOLUM-PIE-CORTE";
pub const PIE_RELLENO: &str = "SOLUM-PIE-RELLENO";
pub const BREAKLINES: &str = "SOLUM-BREAKLINES";
pub const CONTORNOS: &str = "SOLUM-CONTORNOS";
pub const HUECOS: &str = "SOLUM-HUECOS";
pub const PUNTOS: &str = "SOLUM-PUNTOS";
pub const PUNTOS_NOMBRE: &str = "SOLUM-PUNTOS-NOMBRE";
pub const PUNTOS_COTA: &str = "SOLUM-PUNTOS-COTA";
pub const BANQUETAS: &str = "SOLUM-BANQUETAS";
pub const PUNTOS_CODIGO: &str = "SOLUM-PUNTOS-CODIGO";
pub const EJES: &str = "SOLUM-EJES";
pub const EJES_BORDES: &str = "SOLUM-EJES-BORDES";
pub const PROGRESIVAS: &str = "SOLUM-PROGRESIVAS";
pub const LOTES: &str = "SOLUM-LOTES";
pub const LOTES_NOMBRE: &str = "SOLUM-LOTES-NOMBRE";
pub const TABLAS: &str = "SOLUM-TABLAS";
pub const TABLAS_TEXTO: &str = "SOLUM-TABLAS-TEXTO";

// Los de la ventana de Solum en tema claro, que se distinguen también sobre fondo negro.
const MAESTRA: [u8; 3] = [0xB4, 0x53, 0x2F];
const GRIS: [u8; 3] = [0x8C; 3];
const LOTE: [u8; 3] = [0x8E, 0x6B, 0xBF];

/// Curva de nivel: todos los tramos que tiene una misma cota.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curva {
    pub maestra: bool,
    pub tramos: Vec<Vec<Coordenada>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Punto {
    pub lugar: Coordenada,
    pub nombre: String,
    pub codigo: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lote {
    pub borde: Vec<Coordenada>,
    /// Dónde van el nombre y la superficie.
    pub centro: Coordenada,
    pub nombre: String,
    pub superficie: String,
}

/// Lo que lleva una red. Cada una va en sus capas, para poder verla sola.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Servicio {
    #[default]
    Cloacal,
    Pluvial,
    Agua,
    Incendio,
}

impl Servicio {
    /// Las capas de los tubos, de sus uniones y de los textos.
    pub fn capas(self) -> [&'static str; 3] {
        match self {
            Self::Cloacal => ["SOLUM-CLOACAL", "SOLUM-CLOACAL-CAMARAS", "SOLUM-CLOACAL-TEXTO"],
            Self::Pluvial => ["SOLUM-PLUVIAL", "SOLUM-PLUVIAL-CAMARAS", "SOLUM-PLUVIAL-TEXTO"],
            Self::Agua => ["SOLUM-AGUA", "SOLUM-AGUA-NUDOS", "SOLUM-AGUA-TEXTO"],
            Self::Incendio => ["SOLUM-INCENDIO", "SOLUM-INCENDIO-NUDOS", "SOLUM-INCENDIO-TEXTO"],
        }
    }

    fn color(self) -> [u8; 3] {
        match self {
            Self::Cloacal => [0x95, 0x74, 0xC4],
            Self::Pluvial => [0x3B, 0x8F, 0xB8],
            Self::Agua => [0x3F, 0x9E, 0x66],
            Self::Incendio => [0xD0, 0x55, 0x9B],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Red {
    pub servicio: Servicio,
    pub tubos: Vec<Tubo>,
    /// Fondo de cada cámara o nudo y sus renglones.
    pub uniones: Vec<(Coordenada, Vec<String>)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tubo {
    /// Fondo del tubo, en el sentido del agua.
    pub puntas: [Coordenada; 2],
    pub texto: String,
}

/// Tablas ya repartidas en líneas y textos, al costado del dibujo.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tablas {
    pub lineas: Vec<[Coordenada; 2]>,
    pub textos: Vec<Celda>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Celda {
    pub lugar: Coordenada,
    pub altura: f64,
    pub texto: String,
    /// El texto termina en su lugar, en vez de empezar ahí.
    pub termina: bool,
}

/// Todo lo que se puede exportar. Lo que queda vacío no crea su capa.
#[derive(Clone, Debug, Default)]
pub struct Obra {
    pub curvas: Vec<Curva>,
    pub triangulos: Vec<[Coordenada; 3]>,
    /// Borde de cada plataforma; se cierra solo.
    pub plataformas: Vec<Vec<Coordenada>>,
    /// Tramos del pie de talud, separados en corte y relleno. Van abiertos: si un tramo
    /// no llega a cerrar contra el terreno, el dibujo no tiene que taparlo.
    pub pie_corte: Vec<Vec<Coordenada>>,
    pub pie_relleno: Vec<Vec<Coordenada>>,
    /// Bordes de banquetas y franjas, en tramos.
    pub banquetas: Vec<Vec<Coordenada>>,
    pub ejes: Vec<Vec<Coordenada>>,
    pub bordes: Vec<Vec<Coordenada>>,
    pub progresivas: Vec<(Coordenada, String)>,
    pub breaklines: Vec<Vec<Coordenada>>,
    /// Polígonos que se cierran solos.
    pub contornos: Vec<Vec<Coordenada>>,
    pub huecos: Vec<Vec<Coordenada>>,
    pub puntos: Vec<Punto>,
    /// Cada uno entero: el lindero entre dos vecinos sale dos veces.
    pub lotes: Vec<Lote>,
    pub redes: Vec<Red>,
    pub tablas: Tablas,
    /// Altura de los textos, en metros. Cero o menos exporta sin textos.
    pub altura_texto: f64,
}

/// Con coma y sin ceros de más: 102,5. Tres decimales, que es el milímetro.
fn cota_escrita(z: f64) -> String {
    let s = format!("{z:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0" } else { s }.replace('.', ",")
}

/// Sin el último punto, si solo repite al primero para cerrar.
fn sin_repetir(l: &[Coordenada]) -> &[Coordenada] {
    match l {
        [a, resto @ .., b] if resto.len() >= 2 && a == b => &l[..l.len() - 1],
        _ => l,
    }
}

impl Obra {
    pub fn dibujo(&self) -> Result<Dibujo, String> {
        let mut d = Dibujo::default();
        let con_textos = self.altura_texto > 0.0;
        for c in &self.curvas {
            let (nombre, color) = if c.maestra {
                (CURVAS_MAESTRAS, MAESTRA)
            } else {
                (CURVAS, [0xD9, 0x9A, 0x80])
            };
            for tramo in &c.tramos {
                // Una curva que vuelve a su comienzo es cerrada.
                let puntos = sin_repetir(tramo);
                let cerrada = puntos.len() < tramo.len();
                let medio = puntos.get(puntos.len() / 2).copied();
                let capa = d.capa(nombre, color)?;
                d.polilinea(capa, puntos.to_vec(), cerrada);
                if let Some(p) = medio.filter(|_| c.maestra && con_textos) {
                    let capa = d.capa(CURVAS_COTA, MAESTRA)?;
                    d.texto(capa, p, self.altura_texto, &cota_escrita(p.cota));
                }
            }
        }
        for t in &self.triangulos {
            let capa = d.capa(TRIANGULOS, GRIS)?;
            d.cara(capa, *t);
        }
        for (lineas, nombre, color, cerrada) in [
            (&self.plataformas, PLATAFORMAS, [0xC2, 0x59, 0x34], true),
            (&self.pie_corte, PIE_CORTE, [0xC0, 0x39, 0x2B], false),
            (&self.pie_relleno, PIE_RELLENO, [0x26, 0x79, 0x9E], false),
            (&self.banquetas, BANQUETAS, [0xC2, 0x59, 0x34], false),
            (&self.ejes, EJES, MAESTRA, false),
            (&self.bordes, EJES_BORDES, GRIS, false),
            (&self.breaklines, BREAKLINES, [0x4C, 0xA0, 0x5C], false),
            (&self.contornos, CONTORNOS, [0xA0, 0x60, 0xC0], true),
            (&self.huecos, HUECOS, [0xC0, 0x50, 0x90], true),
        ] {
            for l in lineas {
                let capa = d.capa(nombre, color)?;
                let puntos = if cerrada { sin_repetir(l) } else { l };
                d.polilinea(capa, puntos.to_vec(), cerrada);
            }
        }
        for (lugar, texto) in self.progresivas.iter().filter(|_| con_textos) {
            let capa = d.capa(PROGRESIVAS, MAESTRA)?;
            d.texto(capa, *lugar, self.altura_texto, texto);
        }
        for l in &self.lotes {
            let capa = d.capa(LOTES, LOTE)?;
            d.polilinea(capa, sin_repetir(&l.borde).to_vec(), true);
            for (renglon, texto) in [(0.5, &l.nombre), (-0.8, &l.superficie)] {
                if con_textos && !texto.trim().is_empty() {
                    let h = self.altura_texto;
                    // El texto empieza en su lugar: se corre para que quede más o menos centrado.
                    let ancho = 0.4 * h * texto.chars().count() as f64;
                    let c = l.centro;
                    let lugar = Coordenada::nueva(c.norte + renglon * h, c.este - ancho, c.cota);
                    let capa = d.capa(LOTES_NOMBRE, LOTE)?;
                    d.texto(capa, lugar, h, texto);
                }
            }
        }
        for r in &self.redes {
            self.red(&mut d, r)?;
        }
        for l in &self.tablas.lineas {
            let capa = d.capa(TABLAS, GRIS)?;
            d.polilinea(capa, l.to_vec(), false);
        }
        for c in &self.tablas.textos {
            let capa = d.capa(TABLAS_TEXTO, GRIS)?;
            if c.termina {
                d.texto_hasta(capa, c.lugar, c.altura, &c.texto);
            } else {
                d.texto(capa, c.lugar, c.altura, &c.texto);
            }
        }
        for p in &self.puntos {
            let capa = d.capa(PUNTOS, GRIS)?;
            d.punto(capa, p.lugar);
            if !con_textos {
                continue;
            }
            // Nombre, cota y código en tres renglones a la derecha del punto.
            let cota = cota_escrita(p.lugar.cota);
            for (renglon, nombre, texto) in [
                (0.5, PUNTOS_NOMBRE, &p.nombre),
                (-0.8, PUNTOS_COTA, &cota),
                (-2.1, PUNTOS_CODIGO, &p.codigo),
            ] {
                if texto.trim().is_empty() {
                    continue;
                }
                let h = self.altura_texto;
                let lugar = Coordenada::nueva(p.lugar.norte + renglon * h, p.lugar.este + 0.7 * h, p.lugar.cota);
                let capa = d.capa(nombre, GRIS)?;
                d.texto(capa, lugar, h, texto);
            }
        }
        d.cruz(self.altura_texto);
        // Miles de triángulos y puntos tapan lo demás. Solo se apagan si queda algo para ver.
        if !self.curvas.is_empty() {
            for capa in [TRIANGULOS, PUNTOS, PUNTOS_NOMBRE, PUNTOS_COTA, PUNTOS_CODIGO] {
                d.apagar(capa);
            }
        }
        Ok(d)
    }

    fn red(&self, d: &mut Dibujo, r: &Red) -> Result<(), String> {
        let ([tubos, uniones, textos], color) = (r.servicio.capas(), r.servicio.color());
        let h = self.altura_texto;
        for t in &r.tubos {
            let capa = d.capa(tubos, color)?;
            d.polilinea(capa, t.puntas.to_vec(), false);
            if h > 0.0 {
                let [a, b] = t.puntas;
                let medio = |a: f64, b: f64| f64::midpoint(a, b);
                let lugar = Coordenada::nueva(medio(a.norte, b.norte), medio(a.este, b.este), medio(a.cota, b.cota));
                let capa = d.capa(textos, color)?;
                d.texto(capa, lugar, h, &t.texto);
            }
        }
        for (lugar, renglones) in &r.uniones {
            let capa = d.capa(uniones, color)?;
            d.punto(capa, *lugar);
            for (i, texto) in renglones.iter().enumerate().filter(|_| h > 0.0) {
                let capa = d.capa(textos, color)?;
                let lugar = Coordenada::nueva(lugar.norte + (0.5 - 1.3 * i as f64) * h, lugar.este + h, lugar.cota);
                d.texto(capa, lugar, h, texto);
            }
        }
        Ok(())
    }
}
