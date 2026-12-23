// SPDX-License-Identifier: GPL-3.0-or-later
//! Coordenadas UTM en WGS 84 y SIRGAS 2000: ida y vuelta a geográficas, paso de un sistema a
//! otro y factor de cuadrícula a terreno.
//!
//! Los ángulos van en grados decimales, con el sur y el oeste negativos. Las distancias, en metros.
//!
//! WGS 84 y SIRGAS 2000 se toman como el mismo datum, igual que la transformación publicada
//! EPSG:15894 (parámetros nulos): entre los dos solo cambia el elipsoide, menos de 0,1 mm. El
//! movimiento de la placa desde la época 2000,4, de centímetros por año, no se corrige.

mod factor;
mod tm;

pub use factor::{Factor, a_terreno, factor};

use tm::Elipsoide;

/// Escala en el meridiano central.
const K0: f64 = 0.9996;
const FALSO_ESTE: f64 = 500_000.0;
const FALSO_NORTE_SUR: f64 = 10_000_000.0;
/// Límites de latitud de UTM. Además detectan norte y este cambiados de lugar.
const LATITUD: std::ops::RangeInclusive<f64> = -80.0..=84.0;
/// Hasta acá la serie está comprobada contra PROJ; una zona tiene 3° a cada lado.
const LEJOS_DEL_MERIDIANO: f64 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geografica {
    pub latitud: f64,
    pub longitud: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plana {
    pub norte: f64,
    pub este: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Datum {
    Wgs84,
    Sirgas2000,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hemisferio {
    Norte,
    Sur,
}

/// Un sistema UTM que existe en el registro EPSG.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Utm {
    datum: Datum,
    zona: u8,
    hemisferio: Hemisferio,
}

impl Utm {
    /// Falla si la zona no existe. SIRGAS 2000 solo cubre América: zonas 11N a 24N y 17S a 26S.
    pub fn nuevo(datum: Datum, zona: u8, hemisferio: Hemisferio) -> Result<Self, String> {
        let zonas = match (datum, hemisferio) {
            (Datum::Wgs84, _) => 1..=60,
            (Datum::Sirgas2000, Hemisferio::Norte) => 11..=24,
            (Datum::Sirgas2000, Hemisferio::Sur) => 17..=26,
        };
        let u = Self {
            datum,
            zona,
            hemisferio,
        };
        if zonas.contains(&zona) {
            Ok(u)
        } else {
            Err(format!(
                "No existe {}: las zonas van de {} a {}",
                u.nombre(),
                zonas.start(),
                zonas.end()
            ))
        }
    }

    pub fn desde_epsg(codigo: u32) -> Result<Self, String> {
        for datum in [Datum::Wgs84, Datum::Sirgas2000] {
            for hemisferio in [Hemisferio::Norte, Hemisferio::Sur] {
                for zona in 1..=60 {
                    if let Ok(u) = Self::nuevo(datum, zona, hemisferio)
                        && u.epsg() == codigo
                    {
                        return Ok(u);
                    }
                }
            }
        }
        Err(format!("EPSG:{codigo} no es UTM en WGS 84 ni en SIRGAS 2000"))
    }

    pub fn epsg(self) -> u32 {
        let zona = u32::from(self.zona);
        match (self.datum, self.hemisferio) {
            (Datum::Wgs84, Hemisferio::Norte) => 32_600 + zona,
            (Datum::Wgs84, Hemisferio::Sur) => 32_700 + zona,
            // Las zonas 23N, 24N y 26S se registraron después y quedaron fuera de la serie.
            (Datum::Sirgas2000, Hemisferio::Norte) if zona >= 23 => 6_187 + zona,
            (Datum::Sirgas2000, Hemisferio::Norte) => 31_954 + zona,
            (Datum::Sirgas2000, Hemisferio::Sur) if zona == 26 => 5_396,
            (Datum::Sirgas2000, Hemisferio::Sur) => 31_960 + zona,
        }
    }

    /// Como «SIRGAS 2000 / UTM 21S».
    pub fn nombre(self) -> String {
        let datum = match self.datum {
            Datum::Wgs84 => "WGS 84",
            Datum::Sirgas2000 => "SIRGAS 2000",
        };
        let letra = match self.hemisferio {
            Hemisferio::Norte => 'N',
            Hemisferio::Sur => 'S',
        };
        format!("{datum} / UTM {}{letra}", self.zona)
    }

    pub fn datum(self) -> Datum {
        self.datum
    }

    pub fn zona(self) -> u8 {
        self.zona
    }

    pub fn hemisferio(self) -> Hemisferio {
        self.hemisferio
    }

    pub fn meridiano_central(self) -> f64 {
        f64::from(self.zona) * 6.0 - 183.0
    }

    pub fn a_plana(self, g: Geografica) -> Result<Plana, String> {
        let dl = self.desde_meridiano(g)?;
        let (x, y) = self.elipsoide().directa(g.latitud.to_radians(), dl.to_radians());
        Ok(Plana {
            norte: K0 * y + self.falso_norte(),
            este: K0 * x + FALSO_ESTE,
        })
    }

    pub fn a_geografica(self, p: Plana) -> Result<Geografica, String> {
        let fuera = || {
            format!(
                "Norte {:.3}, este {:.3} queda fuera de {}: revisar el sistema y el orden de las columnas",
                p.norte,
                p.este,
                self.nombre()
            )
        };
        let y = (p.norte - self.falso_norte()) / K0;
        let x = (p.este - FALSO_ESTE) / K0;
        let (latitud, dl) = self.elipsoide().inversa(x, y).ok_or_else(fuera)?;
        let g = Geografica {
            latitud: latitud.to_degrees(),
            longitud: vuelta(self.meridiano_central() + dl.to_degrees()),
        };
        self.desde_meridiano(g).map_err(|_| fuera())?;
        Ok(g)
    }

    /// Pasa un punto de este sistema a otro. La cota no cambia.
    pub fn convertir(self, destino: Self, p: Plana) -> Result<Plana, String> {
        // Sin este atajo un punto que no cambia de sistema se movería por redondeo.
        if self == destino {
            return self.a_geografica(p).map(|_| p);
        }
        destino.a_plana(self.a_geografica(p)?)
    }

    fn elipsoide(self) -> Elipsoide {
        match self.datum {
            Datum::Wgs84 => Elipsoide::nuevo(6_378_137.0, 298.257_223_563),
            // GRS 80.
            Datum::Sirgas2000 => Elipsoide::nuevo(6_378_137.0, 298.257_222_101),
        }
    }

    fn falso_norte(self) -> f64 {
        match self.hemisferio {
            Hemisferio::Norte => 0.0,
            Hemisferio::Sur => FALSO_NORTE_SUR,
        }
    }

    /// Grados desde el meridiano central, si el punto se puede proyectar en esta zona.
    fn desde_meridiano(self, g: Geografica) -> Result<f64, String> {
        if !LATITUD.contains(&g.latitud) {
            return Err(format!(
                "Latitud {:.6}: UTM va de {}° a {}°",
                g.latitud,
                LATITUD.start(),
                LATITUD.end()
            ));
        }
        if !(-180.0..=180.0).contains(&g.longitud) {
            return Err(format!(
                "Longitud {:.6}: tiene que estar entre -180° y 180°",
                g.longitud
            ));
        }
        let dl = vuelta(g.longitud - self.meridiano_central());
        if dl.abs() > LEJOS_DEL_MERIDIANO {
            return Err(format!(
                "Longitud {:.6}: queda demasiado lejos de {}",
                g.longitud,
                self.nombre()
            ));
        }
        Ok(dl)
    }
}

/// Lleva un ángulo a -180..180: las zonas 1 y 60 se tocan en el antimeridiano.
fn vuelta(grados: f64) -> f64 {
    if grados > 180.0 {
        grados - 360.0
    } else if grados < -180.0 {
        grados + 360.0
    } else {
        grados
    }
}
