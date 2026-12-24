// SPDX-License-Identifier: GPL-3.0-or-later
//! Diseño lineal: el eje en planta, sus progresivas, la rasante y el volumen por secciones.
//!
//! `x = este`, `y = norte`. Los acimutes van en radianes desde el norte, en sentido horario.
//! A la derecha del eje, el desvío y la curvatura son positivos.
#![forbid(unsafe_code)]

mod controles;
mod corredor;
mod masas;
mod peralte;
mod planta;
mod progresivas;
mod rasante;
mod secciones;
mod sobreancho;
mod visibilidad;

pub use controles::{Control, Limites, Regla, controlar};
pub use corredor::{Armada, Cara, Muro, Nudo, Parte, Regla as ReglaDeTalud, Tipo, armar};
pub use masas::{Acarreo, Masas, Resto};
pub use peralte::{CurvaPeraltada, Giro, Peralte, Transicion, curvas};
pub use planta::{Clase, Eje, Error, Lugar, Tramo, Vertice};
pub use progresivas::{Ecuacion, Progresivas, leer, texto};
pub use rasante::{Curva, Quiebre, Rasante};
pub use secciones::{Areas, Volumen, areas, volumen};
pub use sobreancho::{Ensanche, Sobreancho};
pub use visibilidad::despeje;
