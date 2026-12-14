//! Tipografía, temas claro y oscuro, y las preferencias que se recuerdan entre sesiones.

use eframe::egui::{self, Color32, FontFamily, FontId, TextStyle, Theme};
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
pub struct Settings {
    pub theme: Theme,
    pub view: View,
    /// La lista de notas de la izquierda está desplegada.
    pub show_list: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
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
                "tema=claro" => s.theme = Theme::Light,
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
            Theme::Light => "claro",
            Theme::Dark => "oscuro",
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
        style.spacing.button_padding = egui::vec2(8.0, 3.0);
    });

    let mut light = egui::Visuals::light();
    light.panel_fill = Color32::WHITE;
    light.window_fill = Color32::WHITE;
    light.extreme_bg_color = Color32::WHITE;
    light.widgets.noninteractive.fg_stroke.color = Color32::from_gray(40);
    ctx.set_visuals_of(Theme::Light, light);

    let mut dark = egui::Visuals::dark();
    dark.widgets.noninteractive.fg_stroke.color = Color32::from_gray(200);
    ctx.set_visuals_of(Theme::Dark, dark);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferencias_ida_y_vuelta() {
        for theme in [Theme::Light, Theme::Dark] {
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
