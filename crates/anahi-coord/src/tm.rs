// SPDX-License-Identifier: GPL-3.0-or-later
//! Transversa de Mercator sobre el elipsoide, sin escala central ni falsos orígenes.
//!
//! Series de Krüger como las publica C. F. F. Karney, «Transverse Mercator with an accuracy of a
//! few nanometers», Journal of Geodesy 85 (2011), <https://arxiv.org/abs/1002.1417>. Los números
//! de ecuación son de ese artículo. Se cortan en n⁴: lo que sigue suma menos de 0,01 mm hasta 30°
//! del meridiano central.

pub(crate) struct Elipsoide {
    a: f64,
    /// Excentricidad y su cuadrado.
    e: f64,
    e2: f64,
    /// Radio de la esfera con el mismo largo de meridiano, ec. 14.
    rectificado: f64,
    /// Coeficientes de ida, ec. 35, y de vuelta, ec. 36.
    alfa: [f64; 4],
    beta: [f64; 4],
}

impl Elipsoide {
    pub fn nuevo(a: f64, aplanamiento_inverso: f64) -> Self {
        let f = 1.0 / aplanamiento_inverso;
        let e2 = f * (2.0 - f);
        let n = f / (2.0 - f);
        let (n2, n3, n4) = (n * n, n.powi(3), n.powi(4));
        Self {
            a,
            e: e2.sqrt(),
            e2,
            rectificado: a / (1.0 + n) * (1.0 + n2 / 4.0 + n4 / 64.0),
            alfa: [
                n / 2.0 - 2.0 / 3.0 * n2 + 5.0 / 16.0 * n3 + 41.0 / 180.0 * n4,
                13.0 / 48.0 * n2 - 3.0 / 5.0 * n3 + 557.0 / 1440.0 * n4,
                61.0 / 240.0 * n3 - 103.0 / 140.0 * n4,
                49_561.0 / 161_280.0 * n4,
            ],
            beta: [
                n / 2.0 - 2.0 / 3.0 * n2 + 37.0 / 96.0 * n3 - 1.0 / 360.0 * n4,
                1.0 / 48.0 * n2 + 1.0 / 15.0 * n3 - 437.0 / 1440.0 * n4,
                17.0 / 480.0 * n3 - 37.0 / 840.0 * n4,
                4_397.0 / 161_280.0 * n4,
            ],
        }
    }

    /// `(x, y)` en metros, de latitud y diferencia de longitud en radianes.
    pub fn directa(&self, latitud: f64, dl: f64) -> (f64, f64) {
        let (xi, eta) = esfera(self.conforme(latitud.tan()), dl);
        let (mut x, mut y) = (eta, xi);
        for (j, a) in (1_u8..).zip(self.alfa) {
            let m = 2.0 * f64::from(j);
            y += a * (m * xi).sin() * (m * eta).cosh();
            x += a * (m * xi).cos() * (m * eta).sinh();
        }
        (self.rectificado * x, self.rectificado * y)
    }

    /// Latitud y diferencia de longitud en radianes. `None` si el punto no está en la Tierra.
    pub fn inversa(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let (xi, eta) = (y / self.rectificado, x / self.rectificado);
        // Más allá de un cuarto de meridiano el punto pasa el polo. También descarta NaN.
        if !(xi.abs() < std::f64::consts::FRAC_PI_2 && eta.abs() < 1.0) {
            return None;
        }
        let (mut xi1, mut eta1) = (xi, eta);
        for (j, b) in (1_u8..).zip(self.beta) {
            let m = 2.0 * f64::from(j);
            xi1 -= b * (m * xi).sin() * (m * eta).cosh();
            eta1 -= b * (m * xi).cos() * (m * eta).sinh();
        }
        let tau1 = xi1.sin() / eta1.sinh().hypot(xi1.cos());
        Some((self.geodesica(tau1).atan(), eta1.sinh().atan2(xi1.cos())))
    }

    /// Escala local de la proyección, ec. 23 a 25.
    pub fn escala(&self, latitud: f64, dl: f64) -> f64 {
        let tau = latitud.tan();
        let tau1 = self.conforme(tau);
        let (xi, eta) = esfera(tau1, dl);
        let (mut p, mut q) = (1.0, 0.0);
        for (j, a) in (1_u8..).zip(self.alfa) {
            let m = 2.0 * f64::from(j);
            p += m * a * (m * xi).cos() * (m * eta).cosh();
            q += m * a * (m * xi).sin() * (m * eta).sinh();
        }
        let esferica = (1.0 - self.e2 * latitud.sin().powi(2)).sqrt() * 1.0_f64.hypot(tau) / tau1.hypot(dl.cos());
        self.rectificado / self.a * p.hypot(q) * esferica
    }

    /// Radio medio de curvatura: la raíz del producto de los radios del meridiano y del primer vertical.
    pub fn radio_medio(&self, latitud: f64) -> f64 {
        self.a * (1.0 - self.e2).sqrt() / (1.0 - self.e2 * latitud.sin().powi(2))
    }

    /// Tangente de la latitud conforme a partir de la geodésica, ec. 7 a 9.
    fn conforme(&self, tau: f64) -> f64 {
        let sigma = (self.e * (self.e * tau / 1.0_f64.hypot(tau)).atanh()).sinh();
        tau * 1.0_f64.hypot(sigma) - sigma * 1.0_f64.hypot(tau)
    }

    /// Inversa de [`Self::conforme`] por Newton, ec. 19 a 21.
    fn geodesica(&self, tau1: f64) -> f64 {
        let mut tau = tau1;
        // Converge en dos o tres pasos en toda latitud de UTM.
        for _ in 0..6 {
            let t = self.conforme(tau);
            let paso = (tau1 - t) / 1.0_f64.hypot(t) * (1.0 + (1.0 - self.e2) * tau * tau)
                / ((1.0 - self.e2) * 1.0_f64.hypot(tau));
            tau += paso;
            if paso.abs() <= 1e-15 * tau.abs().max(1.0) {
                break;
            }
        }
        tau
    }
}

/// Transversa de Mercator de la esfera, ec. 10.
fn esfera(tau1: f64, dl: f64) -> (f64, f64) {
    (tau1.atan2(dl.cos()), (dl.sin() / tau1.hypot(dl.cos())).asinh())
}
