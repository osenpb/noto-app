//! Dibujo de la interfaz: barra lateral, barra superior, editor, vista Markdown y diálogos.

use crate::{
    Action, Group, GroupDialog, NotesApp,
    i18n::Lang,
    theme::{self, ColorTarget, Mode, Palette, View},
};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Key, Layout, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, pos2, text::LayoutJob, vec2,
};
use egui_commonmark::CommonMarkViewer;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

/// Ancho máximo de la columna de escritura, para que las líneas no se hagan eternas.
const COLUMN: f32 = 720.0;
const PADDING: f32 = 28.0;
const VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION_MAJOR"),
    ".",
    env!("CARGO_PKG_VERSION_MINOR")
);

fn credits(lang: Lang) -> String {
    format!(
        "Noto {VERSION} · {} Osen",
        lang.t("creado por", "created by")
    )
}

/// Lo que viaja con el puntero al arrastrar una nota.
struct DraggedNote {
    path: PathBuf,
    title: String,
    group: Option<String>,
}

fn note_id(path: &Path) -> egui::Id {
    egui::Id::unique(("note", path))
}

#[derive(Clone, Copy)]
enum Icon {
    Sidebar,
    Plus,
    Trash,
    Sun,
    /// Sol en el horizonte: el modo cálido.
    Sunset,
    Moon,
}

/// Botón cuadrado con un icono dibujado, sin depender de los glifos de la fuente.
fn icon_button(ui: &mut Ui, p: &Palette, icon: Icon, hint: &str, enabled: bool) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), sense);
    let hovered = enabled && resp.hovered();
    let painter = ui.painter();
    if hovered {
        painter.rect_filled(rect, CornerRadius::same(8), p.hover);
    }
    let color = if !enabled {
        p.muted.gamma_multiply(0.45)
    } else if hovered {
        p.text
    } else {
        p.muted
    };
    let line = Stroke::new(1.5, color);
    let c = rect.center();
    let at = |x: f32, y: f32| pos2(c.x + x, c.y + y);
    let segment = |a, b| {
        painter.line_segment([a, b], line);
    };
    match icon {
        Icon::Sidebar => {
            let outer = Rect::from_center_size(c, vec2(16.0, 14.0));
            painter.rect_stroke(outer, CornerRadius::same(3), line, StrokeKind::Middle);
            segment(at(-3.0, -7.0), at(-3.0, 7.0));
        }
        Icon::Plus => {
            segment(at(-6.0, 0.0), at(6.0, 0.0));
            segment(at(0.0, -6.0), at(0.0, 6.0));
        }
        Icon::Trash => {
            segment(at(-7.0, -4.5), at(7.0, -4.5));
            segment(at(-2.5, -7.0), at(2.5, -7.0));
            segment(at(-5.0, -4.5), at(-4.0, 7.0));
            segment(at(5.0, -4.5), at(4.0, 7.0));
            segment(at(-4.0, 7.0), at(4.0, 7.0));
        }
        Icon::Sun => {
            painter.circle_stroke(c, 3.5, line);
            for k in 0..8 {
                let (sin, cos) = (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                segment(at(cos * 6.0, sin * 6.0), at(cos * 8.0, sin * 8.0));
            }
        }
        Icon::Sunset => {
            let horizon = 3.0;
            let arc = (0..=12)
                .map(|k| {
                    let (sin, cos) = (k as f32 * std::f32::consts::PI / 12.0).sin_cos();
                    at(-cos * 5.0, horizon - sin * 5.0)
                })
                .collect();
            painter.line(arc, line);
            segment(at(-8.0, horizon), at(8.0, horizon));
            segment(at(-5.0, horizon + 3.5), at(5.0, horizon + 3.5));
            segment(at(0.0, -7.0), at(0.0, -5.0));
            segment(at(-6.5, -4.0), at(-5.0, -2.5));
            segment(at(6.5, -4.0), at(5.0, -2.5));
        }
        Icon::Moon => {
            painter.circle_filled(c, 6.5, color);
            let cut = if hovered { p.hover } else { p.bg };
            painter.circle_filled(at(3.5, -2.5), 5.5, cut);
        }
    }
    resp.on_hover_text(hint)
}

/// Selector de vista: una píldora con la opción activa resaltada.
fn view_switch(ui: &mut Ui, p: &Palette, lang: Lang, current: View) -> Option<View> {
    let options = [
        (View::Text, lang.t("Texto", "Text")),
        (View::Split, lang.t("Dividida", "Split")),
        (View::Preview, "Markdown"),
    ];
    const SEGMENT: egui::Vec2 = vec2(76.0, 26.0);
    let size = vec2(SEGMENT.x * options.len() as f32 + 6.0, SEGMENT.y + 6.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(10), p.hover);
    let mut chosen = None;
    for (i, (view, label)) in options.into_iter().enumerate() {
        let segment =
            Rect::from_min_size(rect.min + vec2(3.0 + SEGMENT.x * i as f32, 3.0), SEGMENT);
        let resp = ui
            .interact(segment, ui.scope_id().with(("view", i)), Sense::click())
            .on_hover_text(lang.t("Ctrl+M cambia de vista", "Ctrl+M switches view"));
        let active = view == current;
        if active {
            ui.painter()
                .rect_filled(segment, CornerRadius::same(8), p.switch_fill);
        }
        let color = if active {
            p.switch_ink
        } else if resp.hovered() {
            p.text
        } else {
            p.muted
        };
        ui.painter().text(
            segment.center(),
            egui::Align2::CENTER_CENTER,
            label,
            FontId::proportional(14.0),
            color,
        );
        if resp.clicked() {
            chosen = Some(view);
        }
    }
    chosen
}

/// Botón relleno (acción principal o de peligro).
fn filled_button(text: &str, fill: Color32, ink: Color32, radius: u8) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).color(ink))
        .fill(fill)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(radius))
}

/// Texto de una sola línea recortado con "…".
fn one_line(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> Arc<egui::Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    ui.painter().layout_job(job)
}

/// Coloca el contenido en una columna centrada.
fn column<R>(ui: &mut Ui, max: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let available = ui.available_width();
    let width = (available - PADDING * 2.0).clamp(0.0, max);
    ui.horizontal_top(|ui| {
        let spacing = ui.spacing().item_spacing.x;
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space((available - width) / 2.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.x = spacing;
            ui.set_width(width);
            add(ui)
        })
        .inner
    })
    .inner
}

impl NotesApp {
    /// Cambia el idioma; el último aviso se borra porque quedó en el anterior.
    fn set_lang(&mut self, lang: Lang) {
        self.settings.lang = lang;
        self.status.clear();
        self.settings.store();
    }

    pub(crate) fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.handle_shortcuts(&ctx);
        self.handle_zoom(&ctx);
        self.window_title(&ctx);

        let p = self.settings.palette();
        let mut action: Option<Action> = None;

        self.logo.get_or_insert_with(|| {
            let image = egui::ColorImage::from_rgba_unmultiplied([64, 64], crate::LOGO_RGBA);
            // Con mipmaps no se ve dentado al reducirlo.
            let options = egui::TextureOptions {
                mipmap_mode: Some(egui::TextureFilter::Linear),
                ..egui::TextureOptions::LINEAR
            };
            ctx.load_texture("logo", image, options)
        });

        // La barra lateral va primero para ocupar toda la altura.
        if self.settings.show_list {
            egui::Panel::left("list")
                .resizable(true)
                .default_size(248.0)
                .size_range(200.0..=380.0)
                .frame(egui::Frame::new().fill(p.sidebar).inner_margin(12.0))
                .show(ui, |ui| self.sidebar(ui, &p, &mut action));
        }

        egui::Panel::top("toolbar")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(p.bg)
                    .inner_margin(egui::Margin::symmetric(12, 10)),
            )
            .show(ui, |ui| self.toolbar(ui, &p, &mut action));

        // En la vista dividida las dos mitades usan todo el ancho.
        let max = match self.settings.view {
            View::Split => f32::INFINITY,
            View::Text | View::Preview => COLUMN,
        };
        egui::Panel::top("header")
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(p.bg).inner_margin(egui::Margin {
                top: 8,
                bottom: 10,
                ..Default::default()
            }))
            .show(ui, |ui| {
                column(ui, max, |ui| self.header(ui, &p, &mut action));
            });

        if let Some(action) = action {
            self.apply(action);
        }
        self.dialogs(&ctx, &p);

        let body = egui::Frame::new().fill(p.bg);
        match self.settings.view {
            View::Text => {
                egui::CentralPanel::default()
                    .frame(body)
                    .show(ui, |ui| self.editor(ui, &p, COLUMN));
            }
            View::Split => {
                let half = ui.available_width() / 2.0;
                egui::Panel::right("preview")
                    .resizable(true)
                    .default_size(half)
                    .frame(body)
                    .show(ui, |ui| self.preview(ui, &p, f32::INFINITY));
                egui::CentralPanel::default()
                    .frame(body)
                    .show(ui, |ui| self.editor(ui, &p, f32::INFINITY));
            }
            View::Preview => {
                egui::CentralPanel::default()
                    .frame(body)
                    .show(ui, |ui| self.preview(ui, &p, COLUMN));
            }
        }
    }

    fn window_title(&self, ctx: &egui::Context) {
        let title = self.title.trim();
        let name = if !title.is_empty() {
            title.to_owned()
        } else {
            match &self.path {
                Some(path) => path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("nota")
                    .to_owned(),
                None => self.settings.lang.t("Nota nueva", "New note").to_owned(),
            }
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("{name} — Noto")));
    }

    fn toolbar(&mut self, ui: &mut Ui, p: &Palette, action: &mut Option<Action>) {
        let lang = self.settings.lang;
        ui.horizontal(|ui| {
            // Con la lista oculta, sus controles viven aquí.
            if !self.settings.show_list {
                if icon_button(
                    ui,
                    p,
                    Icon::Sidebar,
                    lang.t("Mostrar lista (Ctrl+L)", "Show list (Ctrl+L)"),
                    true,
                )
                .clicked()
                {
                    *action = Some(Action::ToggleList);
                }
                if icon_button(
                    ui,
                    p,
                    Icon::Plus,
                    lang.t("Nueva nota (Ctrl+N)", "New note (Ctrl+N)"),
                    true,
                )
                .clicked()
                {
                    self.new_note();
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let icon = match self.settings.theme {
                    Mode::Light => Icon::Sun,
                    Mode::Warm => Icon::Sunset,
                    Mode::Dark => Icon::Moon,
                };
                let button = icon_button(ui, p, icon, lang.t("Tema", "Theme"), true);
                egui::Popup::menu(&button).show(|ui| {
                    for mode in Mode::ALL {
                        let selected = self.settings.theme == mode;
                        if ui.selectable_label(selected, mode.label(lang)).clicked() {
                            let ctx = ui.ctx().clone();
                            self.set_theme(&ctx, mode);
                        }
                    }
                    ui.separator();
                    if ui
                        .button(lang.t("Personalizar colores…", "Customize colors…"))
                        .clicked()
                    {
                        self.color_dialog = Some(ColorTarget::Button);
                    }
                    ui.separator();
                    ui.label(RichText::new(credits(lang)).size(12.0).color(p.muted));
                });
                let code = lang.code().to_uppercase();
                let language = ui
                    .add(
                        egui::Button::new(RichText::new(code).size(13.0).color(p.muted))
                            .frame(false)
                            .min_size(vec2(30.0, 30.0)),
                    )
                    .on_hover_text(lang.t("Idioma", "Language"));
                egui::Popup::menu(&language).show(|ui| {
                    for option in Lang::ALL {
                        if ui.selectable_label(lang == option, option.name()).clicked() {
                            self.set_lang(option);
                        }
                    }
                });
                let can_delete = self.path.is_some();
                if icon_button(
                    ui,
                    p,
                    Icon::Trash,
                    lang.t("Eliminar nota", "Delete note"),
                    can_delete,
                )
                .clicked()
                {
                    // Guarda antes para que la etiqueta refleje lo último escrito.
                    self.flush();
                    if let Some(path) = self.path.clone() {
                        self.ask_delete(path);
                    }
                }
                ui.add_space(4.0);
                if let Some(view) = view_switch(ui, p, lang, self.settings.view) {
                    self.set_view(view);
                }
            });
        });
    }

    fn sidebar(&self, ui: &mut Ui, p: &Palette, action: &mut Option<Action>) {
        let lang = self.settings.lang;
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            if let Some(logo) = &self.logo {
                ui.add(egui::Image::new((logo.id(), vec2(28.0, 28.0))));
            }
            ui.label(RichText::new("Noto").font(theme::semibold(20.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(
                    ui,
                    p,
                    Icon::Sidebar,
                    lang.t("Ocultar lista (Ctrl+L)", "Hide list (Ctrl+L)"),
                    true,
                )
                .clicked()
                {
                    *action = Some(Action::ToggleList);
                }
            });
        });
        ui.add_space(6.0);
        let new = filled_button(
            lang.t("+  Nueva nota", "+  New note"),
            p.accent,
            p.on_accent,
            p.pill,
        )
        .min_size(vec2(ui.available_width(), 36.0));
        if ui.add(new).on_hover_text("Ctrl+N").clicked() {
            *action = Some(Action::NewIn(self.group.clone()));
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            ui.label(
                RichText::new(lang.t("NOTAS", "NOTES"))
                    .size(11.0)
                    .color(p.muted),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let add = egui::Button::new(
                    RichText::new(lang.t("+ Grupo", "+ Group"))
                        .size(12.5)
                        .color(p.muted),
                )
                .frame(false);
                if ui.add(add).clicked() {
                    *action = Some(Action::CreateGroup { move_note: false });
                }
            });
        });
        // Los créditos quedan fijos al pie; la lista ocupa el resto.
        egui::Panel::bottom("credits")
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                top: 8,
                ..Default::default()
            }))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(credits(lang)).size(11.5).color(p.muted));
                });
            });
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| self.note_list(ui, p, action));
    }

    fn note_list(&self, ui: &mut Ui, p: &Palette, action: &mut Option<Action>) {
        let lang = self.settings.lang;
        ui.spacing_mut().item_spacing.y = 2.0;
        let has_groups = self.groups.len() > 1;
        let dragged = egui::DragAndDrop::payload::<DraggedNote>(ui.ctx());
        for group in &self.groups {
            let zone = ui.scope(|ui| {
                // La zona donde soltar ocupa todo el ancho de la lista.
                ui.set_min_width(ui.available_width());
                let Some(name) = &group.name else {
                    // Al arrastrar, "Sin grupo" aparece aunque esté vacío para poder soltar ahí.
                    if has_groups && (!group.notes.is_empty() || dragged.is_some()) {
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(lang.t("Sin grupo", "No group"))
                                    .size(12.0)
                                    .color(p.muted),
                            );
                        });
                        // Hueco cómodo para soltar cuando no hay notas sueltas.
                        ui.add_space(if dragged.is_some() { 24.0 } else { 4.0 });
                    } else if !has_groups && group.notes.is_empty() {
                        ui.add_space(8.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(lang.t("Aún no hay notas", "No notes yet"))
                                    .color(p.muted),
                            );
                        });
                    }
                    self.note_rows(ui, p, group, 0.0, action);
                    return;
                };
                let open = !self.collapsed.contains(name);
                group_row(ui, p, lang, name, group.notes.len(), open, action);
                if open {
                    self.note_rows(ui, p, group, 14.0, action);
                }
            });
            if let Some(note) = &dragged
                && note.group != group.name
                && ui.rect_contains_pointer(zone.response.rect)
            {
                ui.painter().rect_stroke(
                    zone.response.rect,
                    CornerRadius::same(8),
                    Stroke::new(1.5, p.accent_text),
                    StrokeKind::Inside,
                );
                if ui.input(|i| i.pointer.any_released()) {
                    *action = Some(Action::MoveNote(note.path.clone(), group.name.clone()));
                }
            }
        }
        if let Some(note) = &dragged {
            drag_preview(ui.ctx(), p, &note.title);
        }
    }

    fn note_rows(
        &self,
        ui: &mut Ui,
        p: &Palette,
        group: &Group,
        indent: f32,
        action: &mut Option<Action>,
    ) {
        let lang = self.settings.lang;
        for note in &group.notes {
            let shown_title = if note.title.is_empty() {
                lang.t("Sin título", "Untitled")
            } else {
                &note.title
            };
            let selected = self.path.as_ref() == Some(&note.path);
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
            let resp = ui.interact(rect, note_id(&note.path), Sense::click_and_drag());
            if resp.drag_started() {
                egui::DragAndDrop::set_payload(
                    ui.ctx(),
                    DraggedNote {
                        path: note.path.clone(),
                        title: shown_title.to_owned(),
                        group: group.name.clone(),
                    },
                );
            }
            let card = Rect::from_min_max(pos2(rect.left() + indent, rect.top()), rect.max);
            if selected {
                ui.painter()
                    .rect_filled(card, CornerRadius::same(8), p.accent_soft);
            } else if resp.hovered() {
                ui.painter()
                    .rect_filled(card, CornerRadius::same(8), p.hover);
            }
            let color = if selected { p.selected_ink } else { p.text };
            let width = card.width() - 20.0;
            let title = one_line(ui, shown_title, FontId::proportional(14.5), color, width);
            ui.painter()
                .galley(card.min + vec2(10.0, 6.0), title, color);
            let faded = if selected {
                p.selected_ink.gamma_multiply(0.7)
            } else {
                p.muted
            };
            let when = one_line(ui, &note.when, FontId::proportional(11.5), faded, width);
            ui.painter()
                .galley(card.min + vec2(10.0, 26.0), when, faded);
            if resp.clicked() {
                *action = Some(Action::Open(note.path.clone(), group.name.clone()));
            }
            resp.context_menu(|ui| {
                if ui.button(lang.t("Eliminar", "Delete")).clicked() {
                    *action = Some(Action::DeleteNote(note.path.clone()));
                    ui.close();
                }
            });
        }
    }

    fn header(&mut self, ui: &mut Ui, p: &Palette, action: &mut Option<Action>) {
        let lang = self.settings.lang;
        let title_edit = egui::TextEdit::singleline(&mut self.title)
            .hint_text(
                RichText::new(lang.t("Sin título", "Untitled")).color(p.muted.gamma_multiply(0.7)),
            )
            .font(p.title.clone())
            .frame(egui::Frame::NONE)
            .desired_width(f32::INFINITY);
        let title_resp = ui.add(title_edit);
        if title_resp.changed() {
            self.dirty_since = Some(Instant::now());
        }
        if title_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            self.focus_editor = true; // Enter pasa al cuerpo
        }
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            ui.scope(|ui| {
                let widgets = &mut ui.visuals_mut().widgets;
                for state in [
                    &mut widgets.inactive,
                    &mut widgets.hovered,
                    &mut widgets.active,
                    &mut widgets.open,
                ] {
                    state.weak_bg_fill = p.group_fill;
                    state.fg_stroke.color = p.group_ink;
                }
                egui::ComboBox::from_id_salt("group")
                    .selected_text(
                        RichText::new(
                            self.group
                                .as_deref()
                                .unwrap_or(lang.t("Sin grupo", "No group")),
                        )
                        .size(13.0),
                    )
                    .show_ui(ui, |ui| {
                        for group in &self.groups {
                            let selected = self.group == group.name;
                            let label = group
                                .name
                                .as_deref()
                                .unwrap_or(lang.t("Sin grupo", "No group"));
                            if ui.selectable_label(selected, label).clicked() && !selected {
                                *action = Some(Action::MoveCurrent(group.name.clone()));
                            }
                        }
                        ui.separator();
                        if ui
                            .selectable_label(false, lang.t("+ Nuevo grupo…", "+ New group…"))
                            .clicked()
                        {
                            *action = Some(Action::CreateGroup { move_note: true });
                        }
                    });
            });
            let mut meta = format!(
                "{} {}",
                self.text.chars().count(),
                lang.t("caracteres", "characters")
            );
            if !self.status.is_empty() {
                meta = format!("{meta}  ·  {}", self.status);
            }
            ui.add_space(4.0);
            ui.label(RichText::new(meta).size(12.5).color(p.muted));
            // Solo aparece con un tamaño distinto del normal; un clic lo restablece.
            if self.settings.zoom != 100 {
                let label = format!("{}%", self.settings.zoom);
                let reset = egui::Button::new(RichText::new(label).size(12.5).color(p.muted));
                let hint = lang.t("Volver al 100 % (Ctrl+0)", "Back to 100% (Ctrl+0)");
                if ui.add(reset).on_hover_text(hint).clicked() {
                    ui.ctx().set_zoom_factor(1.0);
                }
            }
        });
    }

    fn editor(&mut self, ui: &mut Ui, p: &Palette, max: f32) {
        let lang = self.settings.lang;
        egui::ScrollArea::vertical()
            .id_salt("editor")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let height = ui.available_height();
                column(ui, max, |ui| {
                    let color = p.text;
                    // Interlineado amplio para que el texto respire.
                    let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, width: f32| {
                        let format = egui::TextFormat {
                            font_id: FontId::proportional(16.0),
                            color,
                            line_height: Some(25.0),
                            ..Default::default()
                        };
                        let mut job = LayoutJob::single_section(text.as_str().to_owned(), format);
                        job.wrap.max_width = width;
                        ui.fonts_mut(|f| f.layout_job(job))
                    };
                    let editor = egui::TextEdit::multiline(&mut self.text)
                        .hint_text(
                            RichText::new(lang.t("Empieza a escribir…", "Start writing…"))
                                .color(p.muted.gamma_multiply(0.7)),
                        )
                        .layouter(&mut layouter)
                        .frame(egui::Frame::NONE)
                        .lock_focus(true) // Tab inserta tabulación
                        .desired_width(f32::INFINITY);
                    let resp = ui.add_sized(vec2(ui.available_width(), height), editor);
                    if self.focus_editor {
                        resp.request_focus();
                        self.focus_editor = false;
                    }
                    if resp.changed() {
                        self.dirty_since = Some(Instant::now());
                    }
                });
            });
    }

    fn preview(&mut self, ui: &mut Ui, p: &Palette, max: f32) {
        let lang = self.settings.lang;
        egui::ScrollArea::vertical()
            .id_salt("preview")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                column(ui, max, |ui| {
                    reading_style(ui, p);
                    if self.text.trim().is_empty() {
                        ui.label(
                            RichText::new(
                                lang.t("Nada que mostrar todavía.", "Nothing to show yet."),
                            )
                            .color(p.muted),
                        );
                    } else {
                        CommonMarkViewer::new().show(ui, &mut self.markdown, &self.text);
                    }
                    ui.add_space(PADDING);
                });
            });
    }

    fn dialogs(&mut self, ctx: &egui::Context, p: &Palette) {
        let lang = self.settings.lang;
        // Confirmación de eliminación de nota
        if let Some((path, label)) = self.pending_delete.clone() {
            match confirm(
                ctx,
                p,
                lang,
                lang.t("¿Eliminar nota?", "Delete note?"),
                &label,
                lang.t(
                    "Se enviará a la papelera de reciclaje.",
                    "It will go to the recycle bin.",
                ),
            ) {
                Some(true) => {
                    self.pending_delete = None;
                    self.delete_note(path);
                }
                Some(false) => self.pending_delete = None,
                None => {}
            }
        }

        if let Some(name) = self.pending_delete_group.clone() {
            match confirm(
                ctx,
                p,
                lang,
                lang.t("¿Eliminar grupo?", "Delete group?"),
                &name,
                lang.t(
                    "Sus notas no se borran: quedan sin grupo.",
                    "Its notes are kept, with no group.",
                ),
            ) {
                Some(true) => {
                    self.pending_delete_group = None;
                    self.delete_group(&name);
                }
                Some(false) => self.pending_delete_group = None,
                None => {}
            }
        }

        self.color_picker(ctx, p);

        // Nombre de un grupo nuevo o renombrado
        if let Some((dialog, mut name, mut error)) = self.group_dialog.take() {
            let mut decision: Option<bool> = None;
            let modal = egui::Modal::new(egui::Id::unique("group_name")).show(ctx, |ui| {
                ui.set_width(280.0);
                ui.heading(match dialog {
                    GroupDialog::Create { .. } => lang.t("Nuevo grupo", "New group"),
                    GroupDialog::Rename(_) => lang.t("Renombrar grupo", "Rename group"),
                });
                ui.add_space(6.0);
                let input = ui.add(
                    egui::TextEdit::singleline(&mut name)
                        .hint_text(lang.t("Nombre", "Name"))
                        .margin(egui::Margin::symmetric(10, 7))
                        .desired_width(f32::INFINITY),
                );
                if input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    decision = Some(true);
                } else if std::mem::take(&mut self.focus_dialog) {
                    input.request_focus();
                }
                if !error.is_empty() {
                    ui.colored_label(p.danger, &error);
                }
                ui.add_space(10.0);
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if ui
                        .add(filled_button(
                            lang.t("Aceptar", "OK"),
                            p.accent,
                            p.on_accent,
                            p.pill,
                        ))
                        .clicked()
                    {
                        decision = Some(true);
                    }
                    if ui.button(lang.t("Cancelar", "Cancel")).clicked() {
                        decision = Some(false);
                    }
                });
            });
            if modal.should_close() {
                decision = Some(false);
            }
            match decision {
                Some(true) => {
                    if let Err(e) = self.submit_group(&dialog, &name) {
                        error = e.message(lang);
                        self.group_dialog = Some((dialog, name, error));
                    }
                }
                Some(false) => {}
                None => self.group_dialog = Some((dialog, name, error)),
            }
        }
    }
}

/// Ajustes solo para el Markdown renderizado: el texto baja un tono para que la negrita
/// destaque, y las casillas de tareas son cuadradas.
fn reading_style(ui: &mut Ui, p: &Palette) {
    let body = p.text.lerp_to_gamma(p.muted, 0.35);
    let strong = if ui.visuals().dark_mode {
        Color32::WHITE
    } else {
        Color32::BLACK
    };
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.noninteractive.fg_stroke.color = body;
    widgets.active.fg_stroke.color = strong;
    widgets.noninteractive.corner_radius = CornerRadius::same(4);
    widgets.inactive.corner_radius = CornerRadius::same(4);
}

impl NotesApp {
    /// Selector de colores del tema actual. Los cambios se ven al momento.
    fn color_picker(&mut self, ctx: &egui::Context, p: &Palette) {
        let lang = self.settings.lang;
        let Some(mut target) = self.color_dialog else {
            return;
        };
        let mode = self.settings.theme;
        let before = self.settings;
        let mut done = false;
        let modal = egui::Modal::new(egui::Id::unique("colors")).show(ctx, |ui| {
            ui.set_width(290.0);
            ui.heading(match lang {
                Lang::Es => format!("Colores · tema {}", mode.label(lang)),
                Lang::En => format!("Colors · {} theme", mode.label(lang)),
            });
            ui.add_space(6.0);
            egui::Grid::new("color_targets")
                .num_columns(2)
                .show(ui, |ui| {
                    for (i, option) in ColorTarget::ALL.into_iter().enumerate() {
                        if ui
                            .selectable_label(target == option, option.label(lang))
                            .clicked()
                        {
                            target = option;
                        }
                        if i % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
            ui.add_space(6.0);

            let shown = self.settings.palette();
            let mut color = match target {
                ColorTarget::Button => shown.accent,
                ColorTarget::Selected => shown.accent_soft,
                ColorTarget::Switch => shown.switch_fill,
                ColorTarget::Group => shown.group_fill,
            };
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                for hex in theme::SWATCHES {
                    let option = theme::rgb(hex);
                    if swatch(ui, p, option, option == color) {
                        color = option;
                        changed = true;
                    }
                }
            });
            ui.add_space(8.0);
            ui.spacing_mut().slider_width = 240.0;
            changed |= egui::color_picker::color_picker_color32(
                ui,
                &mut color,
                egui::color_picker::Alpha::Opaque,
            );
            if changed {
                self.settings.set_color(mode, target, Some(color));
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button(lang.t("Restablecer", "Reset")).clicked() {
                    self.settings.set_color(mode, target, None);
                }
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    let ok = filled_button(
                        lang.t("Listo", "Done"),
                        shown.accent,
                        shown.on_accent,
                        shown.pill,
                    );
                    done = ui.add(ok).clicked();
                });
            });
        });
        done |= modal.should_close();
        self.color_dialog = (!done).then_some(target);
        if before != self.settings {
            theme::apply(ctx, &self.settings);
        }
        // Mientras se arrastra en la paleta no se escribe a disco en cada fotograma.
        if done || (before != self.settings && !ctx.input(|i| i.pointer.any_down())) {
            self.settings.store();
        }
    }
}

/// Muestra redonda de color; la activa lleva un anillo.
fn swatch(ui: &mut Ui, p: &Palette, color: Color32, active: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
    let painter = ui.painter();
    painter.circle(rect.center(), 9.0, color, Stroke::new(1.0, p.border));
    if active || resp.hovered() {
        painter.circle_stroke(rect.center(), 11.5, Stroke::new(1.5, p.text));
    }
    resp.clicked()
}

/// Etiqueta con el título que sigue al puntero mientras se arrastra.
fn drag_preview(ctx: &egui::Context, p: &Palette, title: &str) {
    let Some(pointer) = ctx.pointer_interact_pos() else {
        return;
    };
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::unique("drag_preview"),
    ));
    let mut job =
        LayoutJob::simple_singleline(title.to_owned(), FontId::proportional(14.0), p.text);
    job.wrap = egui::text::TextWrapping::truncate_at_width(200.0);
    let galley = painter.layout_job(job);
    let rect = Rect::from_min_size(pointer + vec2(14.0, 6.0), galley.size() + vec2(20.0, 12.0));
    painter.rect(
        rect,
        CornerRadius::same(8),
        p.raised,
        Stroke::new(1.0, p.border),
        StrokeKind::Inside,
    );
    painter.galley(rect.min + vec2(10.0, 6.0), galley, p.text);
}

/// Cabecera de un grupo: flecha, nombre y número de notas.
fn group_row(
    ui: &mut Ui,
    p: &Palette,
    lang: Lang,
    name: &str,
    count: usize,
    open: bool,
    action: &mut Option<Action>,
) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), p.hover);
    }
    // Flecha: abajo si está desplegado, a la derecha si está plegado.
    let c = pos2(rect.left() + 11.0, rect.center().y);
    let points = if open {
        [vec2(-4.0, -2.0), vec2(0.0, 2.5), vec2(4.0, -2.0)]
    } else {
        [vec2(-2.0, -4.0), vec2(2.5, 0.0), vec2(-2.0, 4.0)]
    };
    ui.painter().line(
        points.iter().map(|d| c + *d).collect(),
        Stroke::new(1.5, p.muted),
    );
    let galley = one_line(ui, name, theme::semibold(14.0), p.text, rect.width() - 52.0);
    ui.painter().galley(
        pos2(rect.left() + 22.0, rect.center().y - galley.size().y / 2.0),
        galley,
        p.text,
    );
    ui.painter().text(
        pos2(rect.right() - 10.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        count,
        FontId::proportional(12.0),
        p.muted,
    );
    if resp.clicked() {
        *action = Some(Action::ToggleGroup(name.to_owned()));
    }
    resp.on_hover_text(lang.t(
        "Clic derecho para más opciones",
        "Right-click for more options",
    ))
    .context_menu(|ui| {
        if ui
            .button(lang.t("Nueva nota aquí", "New note here"))
            .clicked()
        {
            *action = Some(Action::NewIn(Some(name.to_owned())));
            ui.close();
        }
        if ui.button(lang.t("Renombrar", "Rename")).clicked() {
            *action = Some(Action::RenameGroup(name.to_owned()));
            ui.close();
        }
        if ui
            .button(lang.t("Eliminar grupo", "Delete group"))
            .clicked()
        {
            *action = Some(Action::DeleteGroup(name.to_owned()));
            ui.close();
        }
    });
}

/// Diálogo Eliminar / Cancelar. Some(true) confirma, Some(false) cancela (también Esc).
fn confirm(
    ctx: &egui::Context,
    p: &Palette,
    lang: Lang,
    heading: &str,
    subject: &str,
    note: &str,
) -> Option<bool> {
    let mut decision = None;
    let modal = egui::Modal::new(egui::Id::unique("confirm_delete")).show(ctx, |ui| {
        ui.set_width(300.0);
        ui.heading(heading);
        ui.add_space(6.0);
        ui.label(subject);
        ui.label(RichText::new(note).color(p.muted));
        ui.add_space(12.0);
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if ui
                .add(filled_button(
                    lang.t("Eliminar", "Delete"),
                    p.danger,
                    Color32::WHITE,
                    p.pill,
                ))
                .clicked()
            {
                decision = Some(true);
            }
            if ui.button(lang.t("Cancelar", "Cancel")).clicked() {
                decision = Some(false);
            }
        });
    });
    if modal.should_close() {
        decision = Some(false);
    }
    decision
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Settings;
    use eframe::egui::{Event, Modifiers, PointerButton, Pos2, RawInput};
    use std::fs;

    fn frame(ctx: &egui::Context, app: &mut NotesApp, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(940.0, 620.0))),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| app.draw(ui));
        // Sin ventana no hay a quién entregar las texturas.
        output.textures_delta.clear();
    }

    fn button(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    fn drag(ctx: &egui::Context, app: &mut NotesApp, from: Pos2, to: Pos2) {
        frame(ctx, app, vec![Event::PointerMoved(from)]);
        frame(ctx, app, vec![button(from, true)]);
        frame(ctx, app, vec![Event::PointerMoved(from.lerp(to, 0.5))]);
        frame(ctx, app, vec![Event::PointerMoved(to)]);
        frame(ctx, app, vec![button(to, false)]);
        frame(ctx, app, vec![]);
    }

    fn center(ctx: &egui::Context, path: &Path) -> Pos2 {
        ctx.read_response(note_id(path))
            .expect("la nota está en la lista")
            .rect
            .center()
    }

    #[test]
    fn arrastrar_una_nota_la_mueve_de_grupo() {
        let root = std::env::temp_dir().join(format!("noto-arrastrar-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("Trabajo")).unwrap();
        let loose = root.join("2026-01-02_10-00-00.md");
        let grouped = root.join("Trabajo").join("2026-01-01_10-00-00.md");
        fs::write(&loose, "suelta").unwrap();
        fs::write(&grouped, "agrupada").unwrap();

        let settings = Settings {
            show_list: true,
            ..Settings::default()
        };
        let mut app = NotesApp::new(root.clone(), settings);
        let ctx = egui::Context::default();
        theme::setup(&ctx);
        theme::apply(&ctx, &settings);
        frame(&ctx, &mut app, vec![]);
        frame(&ctx, &mut app, vec![]);

        // Soltarla sobre una nota del grupo la mete en él.
        let (from, to) = (center(&ctx, &loose), center(&ctx, &grouped));
        drag(&ctx, &mut app, from, to);
        let moved = root.join("Trabajo").join("2026-01-02_10-00-00.md");
        assert!(moved.exists() && !loose.exists());

        // Y de vuelta a "Sin grupo", que solo aparece mientras se arrastra.
        let from = center(&ctx, &moved);
        frame(&ctx, &mut app, vec![Event::PointerMoved(from)]);
        let below = center(&ctx, &grouped) + vec2(0.0, 45.0);
        drag(&ctx, &mut app, from, below);
        assert!(loose.exists() && !moved.exists(), "debe volver a la raíz");

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn el_zoom_cambia_el_tamano_y_tiene_limites() {
        let dir = std::env::temp_dir().join(format!("noto-zoom-{}", std::process::id()));
        let mut app = NotesApp::new(dir, Settings::default());
        let ctx = egui::Context::default();
        theme::setup(&ctx);
        frame(&ctx, &mut app, vec![]);

        frame(&ctx, &mut app, vec![Event::Zoom(1.5)]);
        frame(&ctx, &mut app, vec![]);
        assert_eq!(app.settings.zoom, 150);
        assert!((ctx.zoom_factor() - 1.5).abs() < 0.01);

        frame(&ctx, &mut app, vec![Event::Zoom(100.0)]);
        frame(&ctx, &mut app, vec![]);
        assert_eq!(app.settings.zoom, 250);
    }
}
