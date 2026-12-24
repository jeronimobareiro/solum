// SPDX-License-Identifier: GPL-3.0-or-later
//! Vista 3D sobre wgpu, dentro del mismo cuadro que dibuja egui.
//!
//! La malla se sube una vez en f32 relativa al centro del levantamiento; girar solo cambia
//! la matriz.

use std::sync::Arc;

use eframe::egui::{Color32, PointerButton, Sense, Ui};
use eframe::egui_wgpu::{self, wgpu};

use anahi_eje::Cara;
use anahi_geom::Suelo;

use crate::estilo::Tema;
use crate::planta::mezcla;
use anahi_proyecto::Proyecto;

pub const PROFUNDIDAD: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
pub const MUESTRAS: u32 = 4;

pub struct Orbita {
    pub giro: f32,
    pub altura: f32,
    pub distancia: f32,
    pub blanco: [f32; 3],
    /// Exageración vertical; siempre se declara en pantalla.
    pub vertical: f32,
}

impl Orbita {
    /// Vista inicial para un terreno de ese tamaño.
    pub fn para(extension: [f64; 2]) -> Self {
        let k = (extension[0].max(1.6 * extension[1]) / 150.0) as f32;
        Self {
            giro: -0.55,
            altura: 0.62,
            distancia: 205.0 * k,
            blanco: [0.0, -5.0 * k, -2.0 * k],
            vertical: 1.0,
        }
    }
}

type Vertice = [f32; 6];

#[derive(Default)]
pub struct Malla {
    caras: Vec<Vertice>,
    lineas: Vec<Vertice>,
    pub triangulos: usize,
}

fn rgb(c: Color32) -> [f32; 3] {
    [c.r(), c.g(), c.b()].map(|v| f32::from(v) / 255.0)
}

impl Malla {
    /// Los triángulos del terreno o, con `diseno`, los de la superficie final, cortados justo en
    /// las aristas, el pie de talud y la línea de paso entre corte y relleno.
    pub fn nueva(p: &Proyecto, t: &Tema, diseno: bool, con_ejes: bool) -> Self {
        let c = p.centro();
        let medio = f64::midpoint(p.cota_min, p.cota_max);
        // Las curvas van apenas por encima de la superficie, para que no se corten con ella.
        let alza = 4e-4 * p.extension[0].hypot(p.extension[1]);
        let vertice = |x: f64, y: f64, z: f64, [r, g, b]: [f32; 3]| {
            [(x - c[0]) as f32, (y - c[1]) as f32, (z - medio) as f32, r, g, b]
        };
        let corte = rgb(mezcla(t.terreno_alto, t.corte, 0.55));
        let relleno = rgb(mezcla(t.terreno_alto, t.relleno, 0.60));
        let desnivel = (p.cota_max - p.cota_min).max(0.01);
        let natural = |z: f64| {
            rgb(mezcla(
                t.terreno_bajo,
                t.terreno_alto,
                ((z - p.cota_min) / desnivel) as f32,
            ))
        };
        let mut m = Self::default();
        let mut pieza = |suelo: Suelo, v: &[[f64; 4]]| {
            let en = |q: &[f64; 4]| {
                let color = match suelo {
                    Suelo::Corte => corte,
                    Suelo::Relleno => relleno,
                    Suelo::Natural => natural(q[3]),
                };
                vertice(q[0], q[1], q[3], color)
            };
            for w in v[1..].windows(2) {
                m.caras.extend([en(&v[0]), en(&w[0]), en(&w[1])]);
                m.triangulos += 1;
            }
            // Donde la explanación cambió el terreno, la curva natural ya no vale.
            if suelo != Suelo::Natural {
                return;
            }
            let (z0, z1) = v
                .iter()
                .fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q[3]), b.max(q[3])));
            let desde = p.curvas.partition_point(|c| c.cota <= z0);
            for curva in p.curvas[desde..].iter().take_while(|c| c.cota <= z1) {
                let color = rgb(if curva.maestra { t.curva_maestra } else { t.curva });
                for (i, a) in v.iter().enumerate() {
                    let b = &v[(i + 1) % v.len()];
                    if (a[3] >= curva.cota) != (b[3] >= curva.cota) {
                        let k = (curva.cota - a[3]) / (b[3] - a[3]);
                        let (x, y) = (a[0] + k * (b[0] - a[0]), a[1] + k * (b[1] - a[1]));
                        m.lineas.push(vertice(x, y, curva.cota + alza, color));
                    }
                }
            }
        };
        let terreno = |i: &usize| p.tin.caras[*i].map(|v| p.tin.vertices[v]).map(|q| [q.x, q.y, q.z, q.z]);
        let mut piezas: Vec<(Suelo, Vec<[f64; 4]>)> = if diseno {
            (p.explanacion.intactas.iter())
                .map(|i| (Suelo::Natural, terreno(i).to_vec()))
                .chain((p.explanacion.piezas.iter()).map(|q| (q.suelo, q.vertices.clone())))
                .collect()
        } else {
            (0..p.tin.caras.len())
                .map(|i| (Suelo::Natural, terreno(&i).to_vec()))
                .collect()
        };
        if let Some(caminos) = p.conjunto.as_ref().filter(|_| con_ejes) {
            // El terreno se abre donde pasa el camino; si no, taparía los cortes.
            let suelos: Vec<Suelo> = piezas.iter().map(|(s, _)| *s).collect();
            piezas = anahi_geom::restar(piezas.iter().map(|(_, v)| v.as_slice()), &caminos.huella)
                .into_iter()
                .map(|(i, v)| (suelos[i], v))
                .collect();
        }
        for (suelo, v) in &piezas {
            pieza(*suelo, v);
        }
        let calzada = rgb(mezcla(t.terreno_alto, t.texto_3, 0.75));
        let muro = rgb(mezcla(t.terreno_alto, t.texto_3, 0.95));
        let banquina = rgb(mezcla(t.terreno_alto, t.texto_3, 0.35));
        for c in p.conjunto.iter().filter(|_| con_ejes).flat_map(|c| &c.caras) {
            let color = match c.cara {
                Cara::Corte | Cara::CorteAlto(_) => corte,
                Cara::Relleno | Cara::RellenoAlto(_) => relleno,
                Cara::Banqueta(_) => banquina,
                Cara::Muro => muro,
                Cara::Parte(_) if c.paquete => calzada,
                Cara::Parte(_) => banquina,
            };
            let v = &c.vertices;
            for w in v.windows(2).skip(1) {
                m.caras
                    .extend([v[0], w[0], w[1]].map(|q| vertice(q[0], q[1], q[2], color)));
                m.triangulos += 1;
            }
        }
        m
    }
}

fn bytes(v: &[Vertice]) -> Vec<u8> {
    v.iter().flatten().flat_map(|f| f.to_le_bytes()).collect()
}

struct Recursos {
    caras: wgpu::RenderPipeline,
    lineas: wgpu::RenderPipeline,
    uniforme: wgpu::Buffer,
    grupo: wgpu::BindGroup,
    /// Versión subida y sus dos búferes con la cantidad de vértices.
    malla: Option<(u64, [(wgpu::Buffer, u32); 2])>,
}

const SOMBREADOR: &str = "
struct U { m: mat4x4<f32> }
@group(0) @binding(0) var<uniform> u: U;
struct S { @builtin(position) p: vec4<f32>, @location(0) c: vec3<f32>, @location(1) w: vec3<f32> }
@vertex fn vs(@location(0) p: vec3<f32>, @location(1) c: vec3<f32>) -> S {
  return S(u.m * vec4<f32>(p, 1.0), c, p);
}
@fragment fn fs(s: S) -> @location(0) vec4<f32> {
  var n = normalize(cross(dpdx(s.w), dpdy(s.w)));
  if (n.z < 0.0) { n = -n; }
  let l = 0.42 + 0.62 * max(dot(n, normalize(vec3<f32>(-0.55, 0.45, 0.75))), 0.0);
  return vec4<f32>(min(s.c * l, vec3<f32>(1.0)), 1.0);
}
@fragment fn fs_linea(s: S) -> @location(0) vec4<f32> { return vec4<f32>(s.c, 1.0); }
";

pub fn instalar(estado: &egui_wgpu::RenderState) {
    let d = &estado.device;
    let modulo = d.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("terreno"),
        source: wgpu::ShaderSource::Wgsl(SOMBREADOR.into()),
    });
    let uniforme = d.create_buffer(&wgpu::BufferDescriptor {
        label: Some("camara"),
        size: 64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let tuberia = |topologia, entrada| {
        d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terreno"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &modulo,
                entry_point: Some("vs"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 24,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
                })],
                compilation_options: Default::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: topologia,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: PROFUNDIDAD,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: MUESTRAS,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &modulo,
                entry_point: Some(entrada),
                targets: &[Some(estado.target_format.into())],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let caras = tuberia(wgpu::PrimitiveTopology::TriangleList, "fs");
    let lineas = tuberia(wgpu::PrimitiveTopology::LineList, "fs_linea");
    let grupo = |t: &wgpu::RenderPipeline| {
        d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("camara"),
            layout: &t.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforme.as_entire_binding(),
            }],
        })
    };
    let (g1, g2) = (grupo(&caras), grupo(&lineas));
    estado.renderer.write().callback_resources.insert(Recursos {
        caras,
        lineas,
        uniforme,
        grupo: g1,
        malla: None,
    });
    estado.renderer.write().callback_resources.insert(GrupoLineas(g2));
}

/// Cada tubería deduce su propia disposición, así que lleva su propio grupo.
struct GrupoLineas(wgpu::BindGroup);

struct Dibujo {
    matriz: [f32; 16],
    malla: Arc<Malla>,
    version: u64,
    curvas: bool,
}

impl egui_wgpu::CallbackTrait for Dibujo {
    fn prepare(
        &self,
        d: &wgpu::Device,
        q: &wgpu::Queue,
        _: &egui_wgpu::ScreenDescriptor,
        _: &mut wgpu::CommandEncoder,
        r: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(r) = r.get_mut::<Recursos>() else {
            return Vec::new();
        };
        q.write_buffer(
            &r.uniforme,
            0,
            &self.matriz.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<_>>(),
        );
        if r.malla.as_ref().is_none_or(|(v, _)| *v != self.version) {
            let subir = |v: &[Vertice]| {
                let datos = bytes(v);
                let b = d.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("malla"),
                    size: datos.len().max(24) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                q.write_buffer(&b, 0, &datos);
                (b, u32::try_from(v.len()).unwrap_or(0))
            };
            r.malla = Some((self.version, [subir(&self.malla.caras), subir(&self.malla.lineas)]));
        }
        Vec::new()
    }

    fn paint(
        &self,
        _: eframe::egui::PaintCallbackInfo,
        pase: &mut wgpu::RenderPass<'static>,
        r: &egui_wgpu::CallbackResources,
    ) {
        let (Some(r), Some(gl)) = (r.get::<Recursos>(), r.get::<GrupoLineas>()) else {
            return;
        };
        let Some((_, [caras, lineas])) = &r.malla else { return };
        for (t, g, (b, n)) in [(&r.caras, &r.grupo, caras), (&r.lineas, &gl.0, lineas)] {
            pase.set_pipeline(t);
            pase.set_bind_group(0, g, &[]);
            pase.set_vertex_buffer(0, b.slice(..));
            pase.draw(0..*n, 0..1);
            if !self.curvas {
                break;
            }
        }
    }
}

pub fn mostrar(ui: &mut Ui, t: &Tema, o: &mut Orbita, malla: &Arc<Malla>, version: u64, curvas: bool) {
    let (r, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let d = resp.drag_delta();
    if resp.dragged_by(PointerButton::Middle) {
        let k = o.distancia / r.height();
        let (s, c) = o.giro.sin_cos();
        o.blanco[0] -= (d.x * c + d.y * s) * k;
        o.blanco[1] -= (d.x * s - d.y * c) * k;
    } else if resp.dragged() {
        o.giro -= d.x * 0.008;
        o.altura = (o.altura + d.y * 0.008).clamp(0.05, 1.55);
    }
    if resp.hovered() {
        let rueda = ui.input(|i| i.smooth_scroll_delta().y);
        o.distancia = (o.distancia * (-rueda / 300.0).exp()).clamp(5.0, 50_000.0);
    }
    ui.painter().rect_filled(r, 0.0, t.fondo);
    let matriz = camara(o, r.width() / r.height().max(1.0));
    ui.painter().add(egui_wgpu::Callback::new_paint_callback(
        r,
        Dibujo {
            matriz,
            malla: malla.clone(),
            version,
            curvas,
        },
    ));
}

/// Proyección en perspectiva por vista, en columnas, con Z siempre arriba.
fn camara(o: &Orbita, aspecto: f32) -> [f32; 16] {
    let ((sg, cg), (sa, ca)) = (o.giro.sin_cos(), o.altura.sin_cos());
    let derecha = [cg, sg, 0.0];
    let atras = [sg * ca, -cg * ca, sa];
    let arriba = [-sg * sa, cg * sa, ca];
    let ojo: [f32; 3] = std::array::from_fn(|i| o.blanco[i] + atras[i] * o.distancia);
    let punto = |a: [f32; 3]| -(a[0] * ojo[0] + a[1] * ojo[1] + a[2] * ojo[2]);
    let f = 1.0 / (0.61_f32 / 2.0).tan();
    let (cerca, lejos) = (o.distancia * 0.05, o.distancia * 6.0 + 400.0);
    let (a, b) = (lejos / (cerca - lejos), lejos * cerca / (cerca - lejos));
    let mut m = [0.0; 16];
    for i in 0..3 {
        m[i * 4] = f / aspecto * derecha[i];
        m[i * 4 + 1] = f * arriba[i];
        m[i * 4 + 2] = a * atras[i];
        m[i * 4 + 3] = -atras[i];
    }
    m[12] = f / aspecto * punto(derecha);
    m[13] = f * punto(arriba);
    m[14] = a * punto(atras) + b;
    m[15] = -punto(atras);
    for v in &mut m[8..12] {
        *v *= o.vertical;
    }
    m
}
