// SPDX-License-Identifier: GPL-3.0-or-later
//! Temas de Solum. Ningún otro módulo escribe colores sueltos.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Shadow, Stroke, TextStyle, vec2};

const fn c(rgb: u32) -> Color32 {
    let [_, r, g, b] = rgb.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

pub struct Tema {
    pub oscuro: bool,
    pub fondo: Color32,
    pub panel: Color32,
    pub campo: Color32,
    pub borde: Color32,
    pub borde_fuerte: Color32,
    pub hover: Color32,
    pub texto: Color32,
    pub texto_2: Color32,
    pub texto_3: Color32,
    pub deshabilitado: Color32,
    /// Íconos y líneas.
    pub acento: Color32,
    /// Texto chico en color de acento: cumple 4,5:1 sobre `panel`.
    pub acento_texto: Color32,
    pub acento_suave: Color32,
    pub rejilla: Color32,
    pub curva: Color32,
    pub curva_maestra: Color32,
    pub corte: Color32,
    pub relleno: Color32,
    pub terreno_bajo: Color32,
    pub terreno_alto: Color32,
}

pub const CLARO: Tema = Tema {
    oscuro: false,
    fondo: c(0xF6F3F0),
    panel: c(0xFFFFFF),
    campo: c(0xFFFFFF),
    borde: c(0xE6E0DB),
    borde_fuerte: c(0xCDC4BC),
    hover: c(0xF6F1ED),
    texto: c(0x1F1713),
    texto_2: c(0x574A42),
    texto_3: c(0x776A61),
    deshabilitado: c(0xB9AEA6),
    acento: c(0xC25934),
    acento_texto: c(0xA8471F),
    acento_suave: c(0xF9E9E2),
    rejilla: c(0xF0ECE8),
    curva: c(0xD99A80),
    curva_maestra: c(0xB4532F),
    corte: c(0xC0392B),
    relleno: c(0x26799E),
    terreno_bajo: c(0xCDB79A),
    terreno_alto: c(0xEFE3D0),
};

pub const OSCURO: Tema = Tema {
    oscuro: true,
    fondo: c(0x19110D),
    panel: c(0x231812),
    campo: c(0x2D2019),
    borde: c(0x3B2820),
    borde_fuerte: c(0x5C4335),
    hover: c(0x2F211A),
    texto: c(0xF3EAE4),
    texto_2: c(0xD0C0B5),
    texto_3: c(0xA89589),
    deshabilitado: c(0x6E594C),
    acento: c(0xE08A66),
    acento_texto: c(0xE89A79),
    acento_suave: c(0x47291C),
    rejilla: c(0x2B1E17),
    curva: c(0x8A5540),
    curva_maestra: c(0xD98360),
    corte: c(0xF0705F),
    relleno: c(0x5DB4DA),
    terreno_bajo: c(0x6B5442),
    terreno_alto: c(0xB59C80),
};

pub fn tema(oscuro: bool) -> &'static Tema {
    if oscuro { &OSCURO } else { &CLARO }
}

pub fn letra(t: f32) -> FontId {
    FontId::new(t, FontFamily::Proportional)
}
pub fn media(t: f32) -> FontId {
    FontId::new(t, FontFamily::Name("media".into()))
}
pub fn semi(t: f32) -> FontId {
    FontId::new(t, FontFamily::Name("semi".into()))
}

pub fn instalar_letras(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    let respaldo = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for (familia, nombre, datos) in [
        (
            FontFamily::Proportional,
            "inter",
            include_bytes!("../recursos/Inter-Regular.otf").as_slice(),
        ),
        (
            FontFamily::Name("media".into()),
            "inter-media",
            include_bytes!("../recursos/Inter-Medium.otf"),
        ),
        (
            FontFamily::Name("semi".into()),
            "inter-semi",
            include_bytes!("../recursos/Inter-SemiBold.otf"),
        ),
    ] {
        f.font_data.insert(
            nombre.to_owned(),
            std::sync::Arc::new(egui::FontData::from_static(datos)),
        );
        let mut lista = vec![nombre.to_owned()];
        lista.extend(respaldo.iter().cloned());
        f.families.insert(familia, lista);
    }
    ctx.set_fonts(f);
}

pub fn aplicar(ctx: &egui::Context, t: &Tema) {
    let radio = CornerRadius::same(6);
    let mut v = if t.oscuro {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.override_text_color = Some(t.texto);
    v.weak_text_color = Some(t.texto_3);
    v.panel_fill = t.panel;
    v.window_fill = t.panel;
    v.window_stroke = Stroke::new(1.0, t.borde_fuerte);
    v.window_corner_radius = radio;
    v.menu_corner_radius = radio;
    v.window_shadow = Shadow::NONE;
    v.popup_shadow = Shadow {
        offset: [0, 3],
        blur: 10,
        spread: 0,
        color: Color32::from_black_alpha(35),
    };
    v.extreme_bg_color = t.campo;
    v.text_edit_bg_color = Some(t.campo);
    v.faint_bg_color = t.hover;
    v.selection.bg_fill = t.acento_suave;
    v.selection.stroke = Stroke::new(1.0, t.acento);
    v.hyperlink_color = t.acento_texto;
    let w = &mut v.widgets;
    for (e, fondo, borde) in [
        (&mut w.noninteractive, t.panel, t.borde),
        (&mut w.inactive, t.campo, t.borde_fuerte),
        (&mut w.hovered, t.hover, t.borde_fuerte),
        (&mut w.active, t.acento_suave, t.acento),
        (&mut w.open, t.hover, t.acento),
    ] {
        e.bg_fill = fondo;
        e.weak_bg_fill = fondo;
        e.bg_stroke = Stroke::new(1.0, borde);
        e.fg_stroke = Stroke::new(1.0, t.texto);
        e.corner_radius = radio;
        e.expansion = 0.0;
    }
    ctx.set_theme(if t.oscuro {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });
    ctx.all_styles_mut(|s| {
        s.visuals = v.clone();
        s.text_styles = [
            (TextStyle::Body, letra(13.0)),
            (TextStyle::Button, letra(13.0)),
            (TextStyle::Small, letra(11.0)),
            (TextStyle::Heading, semi(14.0)),
            (TextStyle::Monospace, FontId::monospace(12.0)),
        ]
        .into();
        s.spacing.item_spacing = vec2(6.0, 4.0);
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.spacing.interact_size.y = 28.0;
        s.spacing.scroll = egui::style::ScrollStyle::solid();
        s.spacing.scroll.bar_width = 8.0;
        s.interaction.tooltip_delay = 0.3;
    });
}

/// Número con coma decimal y punto de miles, como en Nervi.
pub fn num(v: f64, dec: usize) -> String {
    let s = format!("{:.*}", dec, v.abs());
    let (ent, frac) = s.split_once('.').unwrap_or((&s, ""));
    let mut r = String::new();
    if v < 0.0 && s.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
        r.push('−');
    }
    for (i, ch) in ent.chars().enumerate() {
        if i > 0 && (ent.len() - i).is_multiple_of(3) {
            r.push('.');
        }
        r.push(ch);
    }
    if dec > 0 {
        r.push(',');
        r.push_str(frac);
    }
    r
}

/// Número sin ceros de más: `107,5`, `110`.
pub fn corto(v: f64) -> String {
    let n = num(v, 2);
    n.trim_end_matches('0').trim_end_matches(',').to_owned()
}

/// Diferencia con signo: `+0,85`, `−1,20`.
pub fn con_signo(v: f64, dec: usize) -> String {
    let n = num(v, dec);
    if v > 0.0 && n.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
        format!("+{n}")
    } else {
        n
    }
}
