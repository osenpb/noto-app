//! Idiomas de la interfaz. Cada texto lleva sus dos versiones donde se usa.

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Lang {
    #[default]
    Es,
    En,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::Es, Lang::En];

    pub fn t<'a>(self, es: &'a str, en: &'a str) -> &'a str {
        match self {
            Lang::Es => es,
            Lang::En => en,
        }
    }

    /// Código que se guarda en los ajustes y se muestra en el botón.
    pub fn code(self) -> &'static str {
        self.t("es", "en")
    }

    pub fn name(self) -> &'static str {
        self.t("Español", "English")
    }
}
