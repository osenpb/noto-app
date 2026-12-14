//! Tipografía, temas claro y oscuro, y las preferencias que se recuerdan entre sesiones.

use crate::i18n::Lang;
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

    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Mode::Light => lang.t("Claro", "Light"),
            Mode::Warm => lang.t("Cálido", "Warm"),
            Mode::Dark => lang.t("Oscuro", "Dark"),
        }
    }

    fn egui_theme(self) -> Theme {
        match self {
            Mode::Light | Mode::Warm => Theme::Light,
            Mode::Dark => Theme::Dark,
        }
    }
}

/// Parte de la interfaz cuyo color puede elegir el usuario.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ColorTarget {
    /// Botones principales, como "Nueva nota".
    Button,
    /// Fondo de la nota seleccionada y de las opciones marcadas.
    Selected,
    /// Opción activa del selector Texto / Dividida / Markdown.
    Switch,
    /// Selector de grupo bajo el título.
    Group,
}

impl ColorTarget {
    pub const ALL: [ColorTarget; 4] = [
        ColorTarget::Button,
        ColorTarget::Selected,
        ColorTarget::Switch,
        ColorTarget::Group,
    ];

    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            ColorTarget::Button => lang.t("Botones", "Buttons"),
            ColorTarget::Selected => lang.t("Selección", "Selection"),
            ColorTarget::Switch => lang.t("Selector de vista", "View switcher"),
            ColorTarget::Group => lang.t("Selector de grupo", "Group picker"),
        }
    }

    fn key(self) -> &'static str {
        match self {
            ColorTarget::Button => "boton",
            ColorTarget::Selected => "seleccion",
            ColorTarget::Switch => "vista",
            ColorTarget::Group => "grupo",
        }
    }
}

/// Muestras rápidas del selector de colores.
pub const SWATCHES: [u32; 10] = [
    0x101828, 0xffffff, 0x2a6a47, 0x1d4ed8, 0x6d28d9, 0xbe185d, 0xb42318, 0xc2410c, 0xf2c94c,
    0x0f766e,
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    pub theme: Mode,
    pub view: View,
    /// La lista de notas de la izquierda está desplegada.
    pub show_list: bool,
    pub lang: Lang,
    /// Tamaño de la interfaz en porcentaje.
    pub zoom: u16,
    /// Colores propios por tema y parte; None usa el del tema.
    pub colors: [[Option<Color32>; 4]; 3],
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Mode::Dark,
            view: View::Text,
            show_list: false,
            lang: Lang::default(),
            zoom: 100,
            colors: [[None; 4]; 3],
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
        // Los tests no deben pisar las preferencias reales.
        if cfg!(test) {
            return;
        }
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
                "idioma=en" => s.lang = Lang::En,
                "vista=dividida" => s.view = View::Split,
                "vista=markdown" => s.view = View::Preview,
                other => match other.strip_prefix("zoom=").and_then(|v| v.parse().ok()) {
                    Some(zoom) => s.zoom = clamp_zoom(zoom),
                    None => s.parse_color(other),
                },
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
        let lang = self.lang.code();
        let mut text = format!(
            "tema={theme}\nvista={view}\nlista={list}\nidioma={lang}\nzoom={}\n",
            self.zoom
        );
        for mode in Mode::ALL {
            for target in ColorTarget::ALL {
                if let Some(c) = self.color(mode, target) {
                    let [r, g, b, _] = c.to_array();
                    let key = color_key(mode, target);
                    text.push_str(&format!("{key}=#{r:02x}{g:02x}{b:02x}\n"));
                }
            }
        }
        text
    }

    fn parse_color(&mut self, line: &str) {
        let Some((key, value)) = line.split_once("=#") else {
            return;
        };
        let Some(hex) = (value.len() == 6)
            .then(|| u32::from_str_radix(value, 16).ok())
            .flatten()
        else {
            return;
        };
        for mode in Mode::ALL {
            for target in ColorTarget::ALL {
                if key == color_key(mode, target) {
                    self.set_color(mode, target, Some(rgb(hex)));
                }
            }
        }
    }

    pub fn color(&self, mode: Mode, target: ColorTarget) -> Option<Color32> {
        self.colors[mode as usize][target as usize]
    }

    pub fn set_color(&mut self, mode: Mode, target: ColorTarget, color: Option<Color32>) {
        self.colors[mode as usize][target as usize] = color;
    }

    /// La paleta del tema actual con los colores del usuario aplicados.
    pub fn palette(&self) -> Palette {
        let mut p = palette(self.theme);
        if let Some(c) = self.color(self.theme, ColorTarget::Button) {
            p.accent = c;
            p.on_accent = ink_for(c);
            p.accent_soft = p.bg.lerp_to_gamma(c, 0.22);
            p.accent_text = c.lerp_to_gamma(p.text, 0.35);
            p.selected_ink = p.text;
        }
        if let Some(c) = self.color(self.theme, ColorTarget::Selected) {
            p.accent_soft = c;
            p.selected_ink = ink_for(c);
        }
        if let Some(c) = self.color(self.theme, ColorTarget::Switch) {
            p.switch_fill = c;
            p.switch_ink = ink_for(c);
        }
        if let Some(c) = self.color(self.theme, ColorTarget::Group) {
            p.group_fill = c;
            p.group_ink = ink_for(c);
        }
        p
    }
}

/// Entre 60 % y 250 %, para que la interfaz siga siendo usable.
pub fn clamp_zoom(percent: u16) -> u16 {
    percent.clamp(60, 250)
}

fn color_key(mode: Mode, target: ColorTarget) -> String {
    let theme = match mode {
        Mode::Light => "claro",
        Mode::Warm => "calido",
        Mode::Dark => "oscuro",
    };
    format!("color.{theme}.{}", target.key())
}

/// Texto oscuro o blanco, el que más contraste dé sobre `fill`.
pub fn ink_for(fill: Color32) -> Color32 {
    let linear = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance =
        0.2126 * linear(fill.r()) + 0.7152 * linear(fill.g()) + 0.0722 * linear(fill.b());
    // Por encima de este punto el negro contrasta más que el blanco.
    if luminance > 0.179 {
        rgb(0x101828)
    } else {
        Color32::WHITE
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

/// Aplica el tema y los colores del usuario a los controles de egui.
pub fn apply(ctx: &egui::Context, settings: &Settings) {
    let theme = settings.theme.egui_theme();
    ctx.set_visuals_of(theme, visuals(settings));
    ctx.set_theme(theme);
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
    /// Texto de la nota seleccionada, sobre `accent_soft`.
    pub selected_ink: Color32,
    pub switch_fill: Color32,
    pub switch_ink: Color32,
    pub group_fill: Color32,
    pub group_ink: Color32,
    pub danger: Color32,
    /// Redondez de los botones principales.
    pub pill: u8,
    /// Tamaño y peso del título de la nota.
    pub title: FontId,
}

pub const fn rgb(hex: u32) -> Color32 {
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
            selected_ink: rgb(0x17150f),
            danger: rgb(0xb42318),
            switch_fill: rgb(0xfbf7e6),
            switch_ink: rgb(0x17150f),
            group_fill: rgb(0xe9dfba),
            group_ink: rgb(0x17150f),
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
            accent_text: rgb(0x101828),
            accent_soft: rgb(0xe4e7ec),
            selected_ink: rgb(0x101828),
            danger: rgb(0xd92d20),
            switch_fill: rgb(0xffffff),
            switch_ink: rgb(0x1d2939),
            group_fill: rgb(0xf2f4f7),
            group_ink: rgb(0x1d2939),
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
            accent_text: rgb(0xe4e7ec),
            accent_soft: rgb(0x2e3431),
            selected_ink: rgb(0xffffff),
            danger: rgb(0xd92d20),
            switch_fill: rgb(0x2e3632),
            switch_ink: rgb(0xe4e7ec),
            group_fill: rgb(0x1e2320),
            group_ink: rgb(0xe4e7ec),
            pill: 10,
            title: semibold(28.0),
        },
    }
}

fn visuals(settings: &Settings) -> egui::Visuals {
    let p = settings.palette();
    let mut v = match settings.theme.egui_theme() {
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
    // Los enlaces siguen en azul para distinguirse del texto.
    v.hyperlink_color = match settings.theme {
        Mode::Dark => rgb(0x8ab4f8),
        Mode::Light | Mode::Warm => rgb(0x1d4ed8),
    };
    // Opciones marcadas de menús y diálogos, y texto seleccionado.
    v.selection.bg_fill = p.accent_soft;
    v.selection.stroke = Stroke::new(1.0, p.selected_ink);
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
                    let mut s = Settings {
                        theme,
                        view,
                        show_list,
                        lang: Lang::En,
                        zoom: 130,
                        ..Settings::default()
                    };
                    s.set_color(theme, ColorTarget::Selected, Some(rgb(0x1d4ed8)));
                    assert_eq!(Settings::parse(&s.serialize()), s);
                }
            }
        }
        assert_eq!(Settings::parse("basura"), Settings::default());
        assert_eq!(
            Settings::parse("color.claro.boton=#zz"),
            Settings::default()
        );
    }

    #[test]
    fn color_propio_cambia_la_paleta_con_texto_legible() {
        let mut s = Settings::default();
        s.set_color(Mode::Dark, ColorTarget::Button, Some(rgb(0x1d4ed8)));
        assert_eq!(s.palette().accent, rgb(0x1d4ed8));
        assert_eq!(s.palette().on_accent, Color32::WHITE);
        assert_eq!(ink_for(rgb(0xf2c94c)), rgb(0x101828));
        // Los resaltados siguen al color de los botones, salvo que tengan el suyo.
        assert_ne!(s.palette().accent_soft, palette(Mode::Dark).accent_soft);
        s.set_color(Mode::Dark, ColorTarget::Selected, Some(rgb(0xf2c94c)));
        assert_eq!(s.palette().accent_soft, rgb(0xf2c94c));
        s.theme = Mode::Light;
        assert_eq!(s.palette().accent, palette(Mode::Light).accent);
    }
}
