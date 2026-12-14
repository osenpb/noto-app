//! Tipografía, temas claro y oscuro, y las preferencias que se recuerdan entre sesiones.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Theme};
use std::{fs, path::PathBuf, sync::Arc};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum View {
    /// Solo el editor de texto.
    #[default]
    Text,
    /// Editor y Markdown renderizado, lado a lado.
    Split,
    /// Solo Markdown renderizado.
    Preview,
}

impl View {
    pub fn next(self) -> Self {
        match self {
            View::Text => View::Split,
            View::Split => View::Preview,
            View::Preview => View::Text,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Light,
    /// Fondo crema y tinta casi negra.
    Warm,
    Dark,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Light, Mode::Warm, Mode::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Mode::Light => "Claro",
            Mode::Warm => "Cálido",
            Mode::Dark => "Oscuro",
        }
    }

    fn egui_theme(self) -> Theme {
        match self {
            Mode::Light | Mode::Warm => Theme::Light,
            Mode::Dark => Theme::Dark,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    pub theme: Mode,
    pub view: View,
    /// La lista de notas de la izquierda está desplegada.
    pub show_list: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Mode::Dark,
            view: View::Text,
            show_list: false,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        settings_path()
            .and_then(|p| fs::read_to_string(p).ok())
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    /// Si no se puede escribir, la preferencia solo dura esta sesión.
    pub fn store(&self) {
        if let Some(path) = settings_path() {
            if let Some(dir) = path.parent() {
                let _ = fs::create_dir_all(dir);
            }
            let _ = fs::write(path, self.serialize());
        }
    }

    fn parse(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines() {
            match line.trim() {
                "tema=claro" => s.theme = Mode::Light,
                "tema=calido" => s.theme = Mode::Warm,
                "lista=visible" => s.show_list = true,
                "vista=dividida" => s.view = View::Split,
                "vista=markdown" => s.view = View::Preview,
                _ => {}
            }
        }
        s
    }

    fn serialize(&self) -> String {
        let theme = match self.theme {
            Mode::Light => "claro",
            Mode::Warm => "calido",
            Mode::Dark => "oscuro",
        };
        let view = match self.view {
            View::Text => "texto",
            View::Split => "dividida",
            View::Preview => "markdown",
        };
        let list = if self.show_list { "visible" } else { "oculta" };
        format!("tema={theme}\nvista={view}\nlista={list}\n")
    }
}

fn settings_path() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("Noto").join("ajustes.txt"))
}

/// Familia con peso 600 para títulos.
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

/// Outfit, la misma del auth boilerplate. Es una fuente variable: el peso se elige con `wght`.
fn outfit(weight: f32) -> Arc<egui::FontData> {
    let tweak = egui::FontTweak {
        coords: egui::epaint::text::VariationCoords::new([(b"wght", weight)]),
        ..Default::default()
    };
    Arc::new(egui::FontData::from_static(include_bytes!("../assets/fonts/Outfit.ttf")).tweak(tweak))
}

pub fn setup(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("outfit".to_owned(), outfit(400.0));
    fonts
        .font_data
        .insert("outfit-semibold".to_owned(), outfit(600.0));
    // Outfit primero; las fuentes por defecto quedan de respaldo para símbolos y emojis.
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "outfit".to_owned());
    let mut semibold = vec!["outfit-semibold".to_owned()];
    semibold.extend(fallback);
    let semibold_family = FontFamily::Name("semibold".into());
    fonts.families.insert(semibold_family.clone(), semibold);
    // Consolas para los bloques de código, si existe.
    if let Ok(data) = fs::read(r"C:\Windows\Fonts\consola.ttf") {
        fonts.font_data.insert(
            "consolas".to_owned(),
            Arc::new(egui::FontData::from_owned(data)),
        );
        if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
            family.insert(0, "consolas".to_owned());
        }
    }
    // Respaldo de Windows para símbolos que las demás no traen (p. ej. el botón de copiar código).
    if let Ok(data) = fs::read(r"C:\Windows\Fonts\seguisym.ttf") {
        fonts.font_data.insert(
            "simbolos".to_owned(),
            Arc::new(egui::FontData::from_owned(data)),
        );
        for family in fonts.families.values_mut() {
            family.push("simbolos".to_owned());
        }
    }
    ctx.set_fonts(fonts);

    ctx.all_styles_mut(|style| {
        let sizes = [
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Body, FontId::proportional(16.0)),
            (TextStyle::Button, FontId::proportional(15.0)),
            (TextStyle::Monospace, FontId::monospace(15.0)),
            (
                TextStyle::Heading,
                FontId::new(22.0, semibold_family.clone()),
            ),
        ];
        style.text_styles.extend(sizes);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.menu_margin = egui::Margin::same(6);
    });
}

pub fn apply(ctx: &egui::Context, mode: Mode) {
    ctx.set_visuals_of(mode.egui_theme(), visuals(mode));
    ctx.set_theme(mode.egui_theme());
}

/// Colores de la marca y grises del auth boilerplate.
pub struct Palette {
    pub bg: Color32,
    pub sidebar: Color32,
    pub border: Color32,
    pub hover: Color32,
    pub raised: Color32,
    pub text: Color32,
    pub muted: Color32,
    /// Relleno de botones principales.
    pub accent: Color32,
    /// Texto encima de `accent`.
    pub on_accent: Color32,
    /// Acento para texto e indicadores sobre el fondo.
    pub accent_text: Color32,
    pub accent_soft: Color32,
    pub danger: Color32,
    pub selection: Color32,
    /// Redondez de los botones principales.
    pub pill: u8,
    /// Tamaño y peso del título de la nota.
    pub title: FontId,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub fn palette(mode: Mode) -> Palette {
    match mode {
        Mode::Warm => Palette {
            bg: rgb(0xf4edd2),
            sidebar: rgb(0xede4c3),
            border: rgb(0xddd2aa),
            hover: rgb(0xe9dfba),
            raised: rgb(0xfbf7e6),
            text: rgb(0x17150f),
            muted: rgb(0x6b6651),
            accent: rgb(0x17150f),
            on_accent: rgb(0xffffff),
            accent_text: rgb(0x17150f),
            accent_soft: rgb(0xe0d4a5),
            danger: rgb(0xb42318),
            selection: rgb(0xdfcb7e),
            pill: 18,
            title: FontId::proportional(34.0),
        },
        Mode::Light => Palette {
            bg: rgb(0xffffff),
            sidebar: rgb(0xf9fafb),
            border: rgb(0xe4e7ec),
            hover: rgb(0xf2f4f7),
            raised: rgb(0xffffff),
            text: rgb(0x1d2939),
            muted: rgb(0x667085),
            accent: rgb(0x101828),
            on_accent: rgb(0xffffff),
            accent_text: rgb(0x20553a),
            accent_soft: rgb(0xe9f2ec),
            danger: rgb(0xd92d20),
            selection: rgb(0xbfdcc9),
            pill: 10,
            title: semibold(28.0),
        },
        Mode::Dark => Palette {
            bg: rgb(0x141715),
            sidebar: rgb(0x0f1210),
            border: rgb(0x262b28),
            hover: rgb(0x1e2320),
            raised: rgb(0x2e3632),
            text: rgb(0xe4e7ec),
            muted: rgb(0x8b948f),
            accent: rgb(0xffffff),
            on_accent: rgb(0x101828),
            accent_text: rgb(0x8cc4a0),
            accent_soft: rgb(0x1b2e23),
            danger: rgb(0xd92d20),
            selection: rgb(0x2c4d3a),
            pill: 10,
            title: semibold(28.0),
        },
    }
}

fn visuals(mode: Mode) -> egui::Visuals {
    let p = palette(mode);
    let mut v = match mode.egui_theme() {
        Theme::Light => egui::Visuals::light(),
        Theme::Dark => egui::Visuals::dark(),
    };
    v.panel_fill = p.bg;
    v.window_fill = p.bg;
    v.extreme_bg_color = p.bg;
    v.faint_bg_color = p.hover;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(10);
    v.hyperlink_color = p.accent_text;
    v.selection.bg_fill = p.selection;
    v.selection.stroke = Stroke::new(1.0, p.accent_text);
    v.text_cursor.stroke = Stroke::new(2.0, p.accent_text);

    let w = &mut v.widgets;
    for state in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        state.corner_radius = CornerRadius::same(8);
        state.bg_fill = p.hover;
        state.weak_bg_fill = p.hover;
        state.fg_stroke.color = p.text;
        state.bg_stroke = Stroke::new(1.0, p.border);
        state.expansion = 0.0;
    }
    w.noninteractive.bg_fill = p.bg;
    w.active.bg_stroke = Stroke::new(1.0, p.accent);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferencias_ida_y_vuelta() {
        for theme in Mode::ALL {
            for view in [View::Text, View::Split, View::Preview] {
                for show_list in [false, true] {
                    let s = Settings {
                        theme,
                        view,
                        show_list,
                    };
                    assert_eq!(Settings::parse(&s.serialize()), s);
                }
            }
        }
        assert_eq!(Settings::parse("basura"), Settings::default());
    }
}
