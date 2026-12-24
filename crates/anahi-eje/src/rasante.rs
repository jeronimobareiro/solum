// SPDX-License-Identifier: GPL-3.0-or-later
//! La rasante: pendientes rectas y curvas verticales parabólicas.

/// Vértice de la rasante.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Quiebre {
    /// Distancia sobre el eje.
    pub distancia: f64,
    pub cota: f64,
    /// Largo de la curva vertical, en horizontal. Cero deja el quiebre.
    pub largo: f64,
}

/// Curva vertical ya resuelta.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Curva {
    pub quiebre: usize,
    pub desde: f64,
    pub largo: f64,
    /// Cota donde empieza.
    pub cota: f64,
    /// Pendiente de entrada y de salida, como tangente.
    pub pendientes: [f64; 2],
}

impl Curva {
    /// Metros de curva por cada 1 % de cambio de pendiente.
    pub fn k(&self) -> f64 {
        self.largo / ((self.pendientes[1] - self.pendientes[0]).abs() * 100.0)
    }

    /// Convexa: la rasante sube y después baja, o pierde pendiente.
    pub fn convexa(&self) -> bool {
        self.pendientes[1] < self.pendientes[0]
    }

    fn en(&self, s: f64) -> [f64; 2] {
        let x = s - self.desde;
        let r = (self.pendientes[1] - self.pendientes[0]) / self.largo;
        [
            self.cota + x * (self.pendientes[0] + r * x / 2.0),
            self.pendientes[0] + r * x,
        ]
    }

    /// Distancia y cota del punto más alto o más bajo, si cae dentro de la curva.
    pub fn extremo(&self) -> Option<[f64; 2]> {
        let [a, b] = self.pendientes;
        (a * b < 0.0).then(|| {
            let s = self.desde - a * self.largo / (b - a);
            [s, self.en(s)[0]]
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rasante {
    quiebres: Vec<Quiebre>,
    curvas: Vec<Curva>,
}

impl Rasante {
    /// Achica las curvas que no entran entre sus vecinas, lo justo.
    pub fn ajustar(q: &mut [Quiebre]) {
        let n = q.len();
        if n > 0 {
            (q[0].largo, q[n - 1].largo) = (0.0, 0.0);
        }
        for i in 1..n {
            let lugar = q[i].distancia - q[i - 1].distancia;
            let pide = (q[i].largo + q[i - 1].largo) / 2.0;
            if pide > lugar {
                // Se reparte según lo que ocupa cada una, al centímetro y para abajo.
                let k = (lugar / pide).max(0.0);
                for j in [i - 1, i] {
                    q[j].largo = (q[j].largo * k * 100.0).floor() / 100.0;
                }
            }
        }
    }

    /// Los quiebres se ordenan por distancia.
    pub fn nueva(quiebres: &[Quiebre]) -> Result<Self, String> {
        let mut q = quiebres.to_vec();
        if q.iter()
            .any(|q| !(q.distancia.is_finite() && q.cota.is_finite() && q.largo.is_finite() && q.largo >= 0.0))
        {
            return Err("La rasante tiene un dato que no sirve.".to_owned());
        }
        q.sort_by(|a, b| a.distancia.total_cmp(&b.distancia));
        if q.len() < 2 {
            return Err("La rasante necesita al menos dos vértices.".to_owned());
        }
        if let Some(i) = q.windows(2).position(|w| w[1].distancia - w[0].distancia < 1e-3) {
            let (a, b) = (i + 1, i + 2);
            return Err(format!(
                "Los vértices {a} y {b} de la rasante están en la misma progresiva."
            ));
        }
        let mut curvas = Vec::new();
        // Hasta dónde llega lo que ya ocupó la curva anterior.
        let mut ocupado = q[0].distancia;
        for (i, w) in q.windows(3).enumerate() {
            let pendiente = |a: &Quiebre, b: &Quiebre| (b.cota - a.cota) / (b.distancia - a.distancia);
            let pendientes = [pendiente(&w[0], &w[1]), pendiente(&w[1], &w[2])];
            let v = w[1];
            if v.largo <= 0.0 || pendientes[0] == pendientes[1] {
                ocupado = v.distancia;
                continue;
            }
            let desde = v.distancia - v.largo / 2.0;
            let falta = (ocupado - desde).max(v.distancia + v.largo / 2.0 - w[2].distancia);
            if falta > 1e-6 {
                return Err(format!(
                    "La curva vertical del vértice {} no entra: le faltan {} m.",
                    i + 2,
                    crate::planta::metros(falta)
                ));
            }
            ocupado = desde + v.largo;
            curvas.push(Curva {
                quiebre: i + 1,
                desde,
                largo: v.largo,
                cota: v.cota - pendientes[0] * v.largo / 2.0,
                pendientes,
            });
        }
        Ok(Self { quiebres: q, curvas })
    }

    pub fn quiebres(&self) -> &[Quiebre] {
        &self.quiebres
    }

    pub fn curvas(&self) -> &[Curva] {
        &self.curvas
    }

    /// Cota y pendiente a `s` metros del comienzo del eje. Nada, fuera de la rasante.
    pub fn en(&self, s: f64) -> Option<[f64; 2]> {
        let (a, b) = (self.quiebres.first()?, self.quiebres.last()?);
        if s < a.distancia - 1e-6 || s > b.distancia + 1e-6 {
            return None;
        }
        if let Some(c) = self.curvas.iter().find(|c| s >= c.desde && s <= c.desde + c.largo) {
            return Some(c.en(s));
        }
        let i = (self.quiebres.partition_point(|q| q.distancia <= s)).clamp(1, self.quiebres.len() - 1);
        let (p, q) = (self.quiebres[i - 1], self.quiebres[i]);
        let g = (q.cota - p.cota) / (q.distancia - p.distancia);
        Some([p.cota + g * (s - p.distancia), g])
    }
}
