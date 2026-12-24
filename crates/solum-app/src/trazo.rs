// SPDX-License-Identifier: GPL-3.0-or-later
//! Herramienta de dibujo de la planta: vértices que se van marcando con clics.

use anahi_formato::slm::Clase;

#[derive(Clone, Copy, PartialEq)]
pub enum Que {
    Linea(Clase),
    Plataforma,
    /// Eje de un camino.
    Eje,
    /// Borde de un terreno para dividir en lotes.
    Lote,
    /// Línea de dos puntos que divide un lote.
    Division,
    /// Primer vértice de un terreno que se carga por rumbos y distancias, con un clic.
    Comienzo,
    /// Tubos de una red, de cámara en cámara.
    Red,
    /// Zona para filtrar puntos: no queda en el proyecto.
    Zona,
    /// Zona del terreno que se suaviza.
    Suavizar,
    /// Punto nuevo sobre el terreno, con un clic.
    Punto,
    /// Lado de triángulo que se voltea, con un clic.
    Lado,
    /// Seguir el agua desde un lugar.
    Gota,
    /// Terreno que desagua por un lugar.
    Cuenca,
}

/// Un lugar en coordenadas locales y, si se pegó a uno, el punto del levantamiento.
pub type Marca = ([f64; 2], Option<usize>);

pub struct Trazo {
    pub que: Que,
    pub marcas: Vec<Marca>,
    /// Lo trazado es de una red a presión: solo dobla donde hay codo. Con la red a la que se suma, si ya está.
    pub presion: Option<Option<usize>>,
}

impl Trazo {
    pub fn nuevo(que: Que) -> Self {
        Self {
            que,
            marcas: Vec::new(),
            presion: None,
        }
    }

    pub fn cerrado(&self) -> bool {
        !matches!(
            self.que,
            Que::Linea(Clase::Breakline) | Que::Eje | Que::Division | Que::Red
        )
    }

    pub fn completo(&self) -> bool {
        let hacen_falta = match self.que {
            Que::Punto | Que::Lado | Que::Gota | Que::Cuenca | Que::Comienzo => 1,
            _ if self.cerrado() => 3,
            _ => 2,
        };
        self.marcas.len() >= hacen_falta
    }

    /// Se hace con un solo clic y la herramienta sigue lista para el próximo.
    pub fn de_un_clic(&self) -> bool {
        matches!(
            self.que,
            Que::Punto | Que::Lado | Que::Gota | Que::Cuenca | Que::Comienzo
        )
    }

    pub fn ayuda(&self) -> &'static str {
        match self.que {
            Que::Linea(Clase::Breakline) => "Tocá los puntos que une la breakline",
            Que::Linea(Clase::Contorno) => "Marcá hasta dónde llega el terreno",
            Que::Linea(Clase::Hueco) => "Marcá la zona sin terreno, como un edificio",
            Que::Plataforma => "Marcá los vértices de la plataforma",
            Que::Eje => "Marcá el comienzo, cada cambio de dirección y el final",
            Que::Lote => "Marcá los vértices del terreno",
            Que::Comienzo => "Tocá dónde empieza el primer lado",
            Que::Division => "Marcá dos lugares: el lote se corta por esa recta",
            Que::Red if self.presion.is_some() => "Marcá cada giro y cada extremo: el trazo se acomoda a los codos",
            Que::Red => "Marcá las cámaras en el sentido del agua",
            Que::Zona => "Marcá la zona de los puntos que buscás",
            Que::Suavizar => "Marcá la zona que querés suavizar",
            Que::Punto => "Tocá dónde va el punto nuevo",
            Que::Lado => "Tocá el lado de triángulo que querés voltear",
            Que::Gota => "Tocá dónde cae el agua",
            Que::Cuenca => "Tocá el lugar por donde sale el agua",
        }
    }
}
