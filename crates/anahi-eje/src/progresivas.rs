// SPDX-License-Identifier: GPL-3.0-or-later
//! Numeración del eje y ecuaciones de progresiva.

/// En el punto que hasta ahí se leía `atras`, la cuenta sigue desde `adelante`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ecuacion {
    pub atras: f64,
    pub adelante: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Progresivas {
    /// Cada zona: distancia sobre el eje donde empieza y progresiva que se lee ahí.
    zonas: Vec<[f64; 2]>,
    largo: f64,
}

impl Progresivas {
    /// `inicio` es la progresiva del comienzo del eje. Las ecuaciones van en el orden del recorrido.
    ///
    /// Da el número de la ecuación que no cae sobre el eje, si alguna no cae.
    pub fn nuevas(inicio: f64, ecuaciones: &[Ecuacion], largo: f64) -> Result<Self, usize> {
        let mut zonas = vec![[0.0, inicio]];
        let mut ultima = [0.0, inicio];
        for (i, e) in ecuaciones.iter().enumerate() {
            let s = ultima[0] + e.atras - ultima[1];
            if !(s > ultima[0] && s < largo && e.adelante.is_finite()) {
                return Err(i);
            }
            ultima = [s, e.adelante];
            zonas.push(ultima);
        }
        Ok(Self { zonas, largo })
    }

    /// Progresiva a `s` metros del comienzo. En una ecuación, la de adelante.
    pub fn en(&self, s: f64) -> f64 {
        let i = self.zonas.partition_point(|z| z[0] <= s).max(1) - 1;
        self.zonas[i][1] + s - self.zonas[i][0]
    }

    /// Lugares del eje donde se lee esa progresiva: ninguno si se la salteó, más de uno si se repite.
    pub fn distancias(&self, progresiva: f64) -> Vec<f64> {
        let mut v = Vec::new();
        for (i, z) in self.zonas.iter().enumerate() {
            let ultima = i + 1 == self.zonas.len();
            let fin = if ultima { self.largo } else { self.zonas[i + 1][0] };
            let s = z[0] + progresiva - z[1];
            if s >= z[0] - 1e-9 && (s < fin - 1e-9 || (ultima && s <= fin + 1e-9)) {
                v.push(s.clamp(0.0, self.largo));
            }
        }
        v
    }

    /// Distancias donde la progresiva es múltiplo de `cada`.
    pub fn redondas(&self, cada: f64) -> Vec<f64> {
        let mut v = Vec::new();
        if cada <= 0.0 || self.largo / cada > 1e6 {
            return v;
        }
        for (i, z) in self.zonas.iter().enumerate() {
            let fin = self.zonas.get(i + 1).map_or(self.largo + 1e-9, |q| q[0] - 1e-9);
            let mut k = (z[1] / cada - 1e-9).ceil();
            while z[0] + k * cada - z[1] < fin {
                v.push((z[0] + k * cada - z[1]).clamp(0.0, self.largo));
                k += 1.0;
            }
        }
        v
    }
}

/// Lee `1+234,56`, `1234,56` o `1234.56`.
pub fn leer(s: &str) -> Option<f64> {
    let numero = |s: &str| {
        let bien = !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || c == '.');
        bien.then(|| s.parse::<f64>().ok()).flatten()
    };
    let s = s.trim().replace(',', ".");
    let (signo, s) = s.strip_prefix('-').map_or((1.0, s.as_str()), |s| (-1.0, s));
    let v = match s.split_once('+') {
        Some((km, m)) => numero(km.trim())? * 1000.0 + numero(m.trim())?,
        None => numero(s)?,
    };
    Some(signo * v)
}

/// `1+234,56`: kilómetros y metros.
pub fn texto(progresiva: f64, decimales: usize) -> String {
    // Se redondea antes de separar: si no, 999,999 saldría como 0+1000,00.
    let escala = 10f64.powi(i32::try_from(decimales).unwrap_or(0));
    let v = (progresiva.abs() * escala).round() / escala;
    let km = (v / 1000.0).floor();
    let ancho = if decimales == 0 { 3 } else { 4 + decimales };
    let metros = format!("{:0ancho$.decimales$}", v - km * 1000.0).replace('.', ",");
    let signo = if progresiva < 0.0 && v > 0.0 { "-" } else { "" };
    format!("{signo}{km}+{metros}")
}
