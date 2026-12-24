// SPDX-License-Identifier: GPL-3.0-or-later
//! Redes de tuberías: cloacales y pluviales por gravedad, de agua potable y de incendio a presión.
//!
//! Las cotas de un tubo son las de su fondo por adentro. Por gravedad, el agua va siempre de `desde` a `hasta`. A
//! presión, los tubos de un nudo se juntan por su eje y pueden formar mallas.

mod choques;
mod hidraulica;
mod piezas;
mod proponer;
mod revisar;

pub use choques::{Choque, Conducto, choques};
pub use hidraulica::{Flujo, flujo};
pub use piezas::{Accesorio, CODOS};
pub use revisar::{Falta, Revision, Tramo};

use serde::{Deserialize, Serialize};

pub type Lugar = [f64; 2];

/// Cota del terreno terminado en un lugar. Nada, donde no hay terreno.
pub type Terreno<'a> = &'a dyn Fn(Lugar) -> Option<f64>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Clase {
    #[default]
    Cloacal,
    Pluvial,
    /// Agua potable.
    Agua,
    Incendio,
}

impl Clase {
    pub const TODAS: [Self; 4] = [Self::Cloacal, Self::Pluvial, Self::Agua, Self::Incendio];

    pub fn a_presion(self) -> bool {
        matches!(self, Self::Agua | Self::Incendio)
    }
}

/// Una cámara, o un nudo si la red es a presión.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camara {
    pub nombre: String,
    pub lugar: Lugar,
    /// Cota de la tapa. Nada, si va al ras del terreno terminado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tapa: Option<f64>,
    /// Lo que entra a la red en esta cámara, en litros por segundo.
    pub caudal: f64,
    /// Solo a presión.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accesorio: Option<Accesorio>,
}

/// Un tubo del catálogo. Medidas en metros.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Medida {
    pub material: Material,
    /// Con el que se lo nombra, en milímetros.
    pub nominal: u32,
    pub interior: f64,
    pub espesor: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Material {
    Pvc,
    Hormigon,
    PvcPresion,
    Pead,
    Fundicion,
}

impl Material {
    /// Los que se usan en esa clase de red.
    pub fn de(clase: Clase) -> &'static [Self] {
        if clase.a_presion() {
            &[Self::PvcPresion, Self::Pead, Self::Fundicion]
        } else {
            &[Self::Pvc, Self::Hormigon]
        }
    }

    pub fn nombre(self) -> &'static str {
        match self {
            Self::Pvc => "PVC",
            Self::Hormigon => "Hormigón",
            Self::PvcPresion => "PVC PN 10",
            Self::Pead => "PEAD PN 10",
            Self::Fundicion => "Hierro dúctil",
        }
    }

    /// Medidas corrientes. El fabricante puede tener otras.
    pub fn medidas(self) -> Vec<Medida> {
        let medida = |nominal: u32, interior: f64, espesor: f64| Medida {
            material: self,
            nominal,
            interior: interior / 1000.0,
            espesor: espesor / 1000.0,
        };
        match self {
            // Se nombran por el diámetro de afuera. Pared de la serie SN 4.
            Self::Pvc => [
                (110, 3.2),
                (160, 4.0),
                (200, 4.9),
                (250, 6.2),
                (315, 7.7),
                (400, 9.8),
                (500, 12.3),
                (630, 15.4),
            ]
            .map(|(d, e)| medida(d, f64::from(d) - 2.0 * e, e))
            .to_vec(),
            // Se nombran por el de adentro. Pared de un doceavo más una pulgada.
            Self::Hormigon => [300, 400, 500, 600, 800, 1000, 1200, 1500]
                .map(|d| medida(d, f64::from(d), (f64::from(d) / 12.0 + 25.4).round()))
                .to_vec(),
            // Los dos se nombran por el de afuera: SDR 21 el PVC, SDR 17 y PE 100 el PEAD.
            Self::PvcPresion => [
                (50, 2.4),
                (63, 3.0),
                (75, 3.6),
                (90, 4.3),
                (110, 5.3),
                (160, 7.7),
                (200, 9.6),
                (250, 11.9),
                (315, 15.0),
            ]
            .map(|(d, e)| medida(d, f64::from(d) - 2.0 * e, e))
            .to_vec(),
            Self::Pead => [
                (63, 3.8),
                (75, 4.5),
                (90, 5.4),
                (110, 6.6),
                (160, 9.5),
                (200, 11.9),
                (250, 14.8),
                (315, 18.7),
            ]
            .map(|(d, e)| medida(d, f64::from(d) - 2.0 * e, e))
            .to_vec(),
            // Diámetro de afuera y pared de la clase K9.
            Self::Fundicion => [
                (80, 98.0, 6.0),
                (100, 118.0, 6.0),
                (150, 170.0, 6.0),
                (200, 222.0, 6.3),
                (250, 274.0, 6.8),
                (300, 326.0, 7.2),
            ]
            .map(|(d, afuera, e)| medida(d, afuera - 2.0 * e, e))
            .to_vec(),
        }
    }
}

impl Medida {
    pub fn exterior(&self) -> f64 {
        self.interior + 2.0 * self.espesor
    }

    pub fn nombre(&self) -> String {
        format!("{} {}", self.material.nombre(), self.nominal)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tubo {
    pub desde: usize,
    pub hasta: usize,
    pub medida: Medida,
    /// Cota del fondo donde sale de la primera cámara y donde llega a la segunda.
    pub cotas: [f64; 2],
}

/// Límites del proyecto. Los fija quien proyecta, según la norma o el prestador que corresponda.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Criterios {
    /// En tanto por uno.
    pub pendiente_minima: f64,
    pub pendiente_maxima: f64,
    /// Del terreno terminado al lomo del tubo, en metros.
    pub tapada_minima: f64,
    pub tapada_maxima: f64,
    /// Desde esta altura entre el fondo que llega y el que sale hace falta un dispositivo de caída.
    pub caida_maxima: f64,
    pub entre_camaras: f64,
    /// Altura del agua sobre el diámetro.
    pub llenado: f64,
    /// En metros por segundo.
    pub velocidades: [f64; 2],
    /// Coeficiente de Manning.
    pub rugosidad: f64,
    /// Entre el tubo y cada pared de la zanja, en metros.
    pub sobreancho: f64,
    /// Entre un tubo y otro de cualquier red.
    pub separacion: f64,
    /// Lo que puede desviarse una unión o un accesorio a presión, en grados.
    #[serde(default = "juego")]
    pub juego: f64,
}

fn juego() -> f64 {
    2.0
}

impl Criterios {
    /// Valores de uso corriente para empezar. No salen de una norma paraguaya.
    pub fn de(clase: Clase) -> Self {
        let cloacal = Self {
            pendiente_minima: 0.005,
            pendiente_maxima: 0.10,
            tapada_minima: 1.0,
            tapada_maxima: 4.5,
            caida_maxima: 0.6,
            entre_camaras: 100.0,
            llenado: 0.75,
            velocidades: [0.6, 5.0],
            rugosidad: 0.013,
            sobreancho: 0.25,
            separacion: 0.2,
            juego: juego(),
        };
        match clase {
            Clase::Cloacal => cloacal,
            Clase::Agua | Clase::Incendio => Self {
                tapada_minima: 0.8,
                tapada_maxima: 2.0,
                ..cloacal
            },
            Clase::Pluvial => Self {
                pendiente_minima: 0.003,
                tapada_minima: 0.8,
                caida_maxima: 1.0,
                llenado: 0.9,
                ..cloacal
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Red {
    pub nombre: String,
    pub clase: Clase,
    pub criterios: Criterios,
    pub camaras: Vec<Camara>,
    pub tubos: Vec<Tubo>,
}

pub(crate) fn distancia(a: Lugar, b: Lugar) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

pub(crate) fn entre(a: Lugar, b: Lugar, k: f64) -> Lugar {
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]
}

impl Red {
    pub fn nueva(nombre: String, clase: Clase) -> Self {
        Self {
            nombre,
            clase,
            criterios: Criterios::de(clase),
            camaras: Vec::new(),
            tubos: Vec::new(),
        }
    }

    pub fn largo(&self, tubo: usize) -> f64 {
        let t = &self.tubos[tubo];
        distancia(self.camaras[t.desde].lugar, self.camaras[t.hasta].lugar)
    }

    /// Baja a favor del agua. Negativa si va en contra.
    pub fn pendiente(&self, tubo: usize) -> f64 {
        let [a, b] = self.tubos[tubo].cotas;
        (a - b) / self.largo(tubo)
    }

    pub fn llegan(&self, camara: usize) -> impl Iterator<Item = usize> {
        (0..self.tubos.len()).filter(move |i| self.tubos[*i].hasta == camara)
    }

    pub fn salen(&self, camara: usize) -> impl Iterator<Item = usize> {
        (0..self.tubos.len()).filter(move |i| self.tubos[*i].desde == camara)
    }

    /// El fondo de una cámara es el del tubo más bajo.
    pub fn fondo(&self, camara: usize) -> Option<f64> {
        let cotas = self.llegan(camara).map(|i| self.tubos[i].cotas[1]);
        cotas
            .chain(self.salen(camara).map(|i| self.tubos[i].cotas[0]))
            .min_by(f64::total_cmp)
    }

    /// Cota de la tapa de una cámara.
    pub fn tapa(&self, camara: usize, terreno: Terreno) -> Option<f64> {
        let c = &self.camaras[camara];
        c.tapa.or_else(|| terreno(c.lugar))
    }

    /// Los tubos en el orden del agua. Falla si dan una vuelta.
    pub fn orden(&self) -> Result<Vec<usize>, String> {
        let mut faltan: Vec<usize> = (0..self.camaras.len()).map(|c| self.llegan(c).count()).collect();
        let mut listas: Vec<usize> = (0..self.camaras.len()).filter(|c| faltan[*c] == 0).collect();
        let mut v = Vec::with_capacity(self.tubos.len());
        while let Some(c) = listas.pop() {
            for i in self.salen(c) {
                v.push(i);
                let sigue = self.tubos[i].hasta;
                faltan[sigue] -= 1;
                if faltan[sigue] == 0 {
                    listas.push(sigue);
                }
            }
        }
        if v.len() == self.tubos.len() {
            Ok(v)
        } else {
            Err("Los tubos dan una vuelta: el agua no sabría por dónde salir. Invertí uno.".to_owned())
        }
    }

    /// Lo que lleva cada tubo, en litros por segundo. Si de una cámara salen varios, se reparte en partes iguales.
    pub fn caudales(&self) -> Result<Vec<f64>, String> {
        let mut q = vec![0.0; self.tubos.len()];
        for i in self.orden()? {
            let c = self.tubos[i].desde;
            let entra: f64 = self.camaras[c].caudal + self.llegan(c).map(|k| q[k]).sum::<f64>();
            q[i] = entra / self.salen(c).count() as f64;
        }
        Ok(q)
    }

    pub fn sana(&self) -> Result<(), String> {
        let finito = |v: &[f64]| v.iter().all(|v| v.is_finite());
        for c in &self.camaras {
            if !finito(&c.lugar) || !finito(&[c.tapa.unwrap_or(0.0), c.caudal]) || c.caudal < 0.0 {
                return Err(format!("La cámara {} tiene un dato que no sirve.", c.nombre));
            }
        }
        for (i, t) in self.tubos.iter().enumerate() {
            if t.desde.max(t.hasta) >= self.camaras.len() || t.desde == t.hasta {
                return Err("Un tubo no va de una cámara a otra.".to_owned());
            }
            if !finito(&t.cotas)
                || !(0.01..=10.0).contains(&t.medida.interior)
                || !(0.0..=1.0).contains(&t.medida.espesor)
            {
                return Err("Un tubo tiene una medida que no sirve.".to_owned());
            }
            if self.largo(i) < 0.1 {
                return Err("Dos cámaras están en el mismo lugar.".to_owned());
            }
            let mismas =
                |u: &Tubo| [u.desde, u.hasta] == [t.desde, t.hasta] || [u.hasta, u.desde] == [t.desde, t.hasta];
            if self.tubos[..i].iter().any(mismas) {
                return Err("Ya hay un tubo entre esas dos cámaras.".to_owned());
            }
        }
        let c = &self.criterios;
        let limites = [
            c.pendiente_minima,
            c.pendiente_maxima,
            c.tapada_minima,
            c.tapada_maxima,
            c.caida_maxima,
            c.entre_camaras,
            c.llenado,
            c.velocidades[0],
            c.velocidades[1],
            c.rugosidad,
            c.sobreancho,
            c.separacion,
            c.juego,
        ];
        if !finito(&limites) || limites.iter().any(|v| *v < 0.0) || c.rugosidad < 1e-3 {
            return Err("Un límite de la red no sirve.".to_owned());
        }
        if self.clase.a_presion() {
            // Las mallas valen.
            return Ok(());
        }
        self.orden().map(|_| ())
    }

    /// El número que sigue: «C12», o «N12» si es un nudo.
    fn siguiente(&self) -> String {
        let letra = if self.clase.a_presion() { 'N' } else { 'C' };
        let mayor = (self.camaras.iter())
            .filter_map(|c| c.nombre.strip_prefix(letra)?.parse::<usize>().ok())
            .max();
        format!("{letra}{}", mayor.unwrap_or(0).saturating_add(1))
    }

    /// Una cámara en ese lugar: la que ya está ahí, o una nueva. Si cae sobre un tubo, lo parte.
    pub fn camara_en(&mut self, p: Lugar, cerca: f64) -> usize {
        if let Some(i) = self.camaras.iter().position(|c| distancia(c.lugar, p) <= cerca) {
            return i;
        }
        let sobre = (0..self.tubos.len()).find_map(|i| {
            let [a, b] = self.puntas(i);
            let (k, d) = cerca_de(a, b, p);
            (d <= cerca && k > 0.0 && k < 1.0).then_some((i, k))
        });
        let nueva = self.camaras.len();
        let lugar = sobre.map_or(p, |(i, k)| {
            let [a, b] = self.puntas(i);
            entre(a, b, k)
        });
        self.camaras.push(Camara {
            nombre: self.siguiente(),
            lugar,
            tapa: None,
            caudal: 0.0,
            accesorio: None,
        });
        if let Some((i, k)) = sobre {
            let mut segundo = self.tubos[i].clone();
            let [z0, z1] = segundo.cotas;
            let medio = z0 + (z1 - z0) * k;
            (segundo.desde, segundo.cotas) = (nueva, [medio, z1]);
            (self.tubos[i].hasta, self.tubos[i].cotas) = (nueva, [z0, medio]);
            self.tubos.insert(i + 1, segundo);
        }
        nueva
    }

    fn puntas(&self, tubo: usize) -> [Lugar; 2] {
        let t = &self.tubos[tubo];
        [self.camaras[t.desde].lugar, self.camaras[t.hasta].lugar]
    }

    /// Tubos nuevos por esos lugares, en el sentido del agua. Los que tocan una cámara se unen a ella.
    ///
    /// Las cotas salen de los límites: lo que ya estaba no se mueve. Devuelve los tubos nuevos.
    pub fn trazar(&mut self, v: &[Lugar], medida: Medida, cerca: f64, terreno: Terreno) -> Result<Vec<usize>, String> {
        let mut r = self.clone();
        let paso: Vec<usize> = v.iter().map(|p| r.camara_en(*p, cerca)).collect();
        let antes = r.tubos.len();
        for par in paso.windows(2).filter(|p| p[0] != p[1]) {
            r.tubos.push(Tubo {
                desde: par[0],
                hasta: par[1],
                medida,
                cotas: [0.0; 2],
            });
        }
        if r.tubos.len() == antes {
            return Err("Hacen falta dos lugares distintos.".to_owned());
        }
        r.sana()?;
        if self.clase.a_presion() {
            for n in 0..r.camaras.len() {
                // Lo que ya estaba mal no impide seguir; lo nuevo tiene que poder armarse.
                let tocado = paso.contains(&n);
                if let Some(f) = r.piezas(n).err().filter(|_| tocado) {
                    return Err(format!("En {} {}", r.camaras[n].nombre, f.motivo()));
                }
            }
        }
        let nuevos: Vec<usize> = (antes..r.tubos.len()).collect();
        r.proponer(&nuevos, terreno)?;
        *self = r;
        Ok(nuevos)
    }

    pub fn borrar_tubo(&mut self, tubo: usize) {
        let t = self.tubos.remove(tubo);
        // Una cámara sin tubos no es nada.
        for c in [t.desde.max(t.hasta), t.desde.min(t.hasta)] {
            if self.llegan(c).chain(self.salen(c)).next().is_none() {
                self.quitar_camara(c);
            }
        }
    }

    /// Saca una cámara. Si era de paso, los dos tubos quedan en uno.
    pub fn borrar_camara(&mut self, camara: usize) {
        let (llegan, salen): (Vec<_>, Vec<_>) = (self.llegan(camara).collect(), self.salen(camara).collect());
        if let ([a], [b]) = (&llegan[..], &salen[..]) {
            let otra = self.tubos[*b].hasta;
            let repetido = (self.tubos.iter()).any(|t| {
                let par = [t.desde, t.hasta];
                par.contains(&self.tubos[*a].desde) && par.contains(&otra)
            });
            if !repetido {
                (self.tubos[*a].hasta, self.tubos[*a].cotas[1]) = (otra, self.tubos[*b].cotas[1]);
                self.tubos.remove(*b);
                self.quitar_camara(camara);
                return;
            }
        }
        let mut suyos: Vec<usize> = llegan.into_iter().chain(salen).collect();
        suyos.sort_unstable();
        for i in suyos.into_iter().rev() {
            self.tubos.remove(i);
        }
        self.quitar_camara(camara);
        let sueltas: Vec<usize> = (0..self.camaras.len())
            .filter(|c| self.llegan(*c).chain(self.salen(*c)).next().is_none())
            .collect();
        for c in sueltas.into_iter().rev() {
            self.quitar_camara(c);
        }
    }

    fn quitar_camara(&mut self, camara: usize) {
        self.camaras.remove(camara);
        for t in &mut self.tubos {
            t.desde -= usize::from(t.desde > camara);
            t.hasta -= usize::from(t.hasta > camara);
        }
    }

    pub fn invertir(&mut self, tubo: usize) {
        let t = &mut self.tubos[tubo];
        std::mem::swap(&mut t.desde, &mut t.hasta);
        t.cotas.reverse();
    }

    /// Un tubo del recorrido más largo de la red: el último.
    pub fn principal(&self) -> usize {
        let hasta = |i: usize| self.recorrido(i).into_iter().map(|k| self.largo(k)).sum::<f64>();
        (0..self.tubos.len())
            .filter(|i| self.salen(self.tubos[*i].hasta).next().is_none())
            .max_by(|a, b| hasta(*a).total_cmp(&hasta(*b)))
            .unwrap_or(0)
    }

    /// El recorrido más largo que pasa por un tubo, en el orden del agua.
    pub fn recorrido(&self, tubo: usize) -> Vec<usize> {
        let mut v = vec![tubo];
        let mut hasta = self.tubos[tubo].hasta;
        while v.len() <= self.tubos.len() {
            // En una malla, hasta que vuelve.
            let Some(i) = self.salen(hasta).find(|i| !v.contains(i)) else {
                break;
            };
            v.push(i);
            hasta = self.tubos[i].hasta;
        }
        let Ok(orden) = self.orden() else { return v };
        // Aguas arriba, la rama más larga.
        let mut largo = vec![0.0; self.tubos.len()];
        for i in orden {
            let antes = self.llegan(self.tubos[i].desde).map(|k| largo[k]).fold(0.0, f64::max);
            largo[i] = antes + self.largo(i);
        }
        let mut desde = self.tubos[tubo].desde;
        while let Some(i) = self.llegan(desde).max_by(|a, b| largo[*a].total_cmp(&largo[*b])) {
            v.insert(0, i);
            desde = self.tubos[i].desde;
        }
        v
    }

    /// El lugar más cercano que está sobre un tubo, y a qué distancia.
    pub fn sobre_tubo(&self, p: Lugar) -> Option<(Lugar, f64)> {
        let (i, d) = self.tubo_cerca(p)?;
        let [a, b] = self.puntas(i);
        Some((entre(a, b, cerca_de(a, b, p).0), d))
    }

    /// El tubo que pasa por un lugar, y a qué distancia.
    pub fn tubo_cerca(&self, p: Lugar) -> Option<(usize, f64)> {
        (0..self.tubos.len())
            .map(|i| {
                let [a, b] = self.puntas(i);
                (i, cerca_de(a, b, p).1)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

/// En qué parte del segmento está lo más cercano a `p`, de 0 a 1, y a qué distancia.
fn cerca_de(a: Lugar, b: Lugar, p: Lugar) -> (f64, f64) {
    let l = distancia(a, b).max(1e-9);
    let k = ((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / (l * l);
    let k = k.clamp(0.0, 1.0);
    (k, distancia(entre(a, b, k), p))
}
