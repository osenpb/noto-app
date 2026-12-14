// Sin ventana de consola en release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod store;
mod theme;

use chrono::Local;
use eframe::egui::{self, Key, Modifiers, Theme};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};
use theme::{Settings, View};

/// Tiempo sin teclear antes de guardar automáticamente.
const SAVE_DELAY: Duration = Duration::from_millis(600);

/// Tiempo sin actividad antes de recortar la memoria en reposo.
const TRIM_AFTER: Duration = Duration::from_secs(2);

/// Pide a Windows que saque del conjunto de trabajo las páginas que no se están usando.
/// Se vuelven a cargar solas si hacen falta, así que solo cuesta un instante al volver a escribir.
#[cfg(windows)]
fn trim_memory() {
    use windows_sys::Win32::System::{
        ProcessStatus::K32EmptyWorkingSet, Threading::GetCurrentProcess,
    };
    unsafe {
        K32EmptyWorkingSet(GetCurrentProcess());
    }
}

#[cfg(not(windows))]
fn trim_memory() {}

/// Sección de la lista: las notas de un grupo (o las sueltas, con `name: None`).
struct Group {
    name: Option<String>,
    notes: Vec<store::Note>,
}

/// Qué se está nombrando en el diálogo de grupo.
enum GroupDialog {
    /// Crear un grupo; si `move_note`, la nota actual pasa a él.
    Create {
        move_note: bool,
    },
    Rename(String),
}

/// Acciones de la lista, aplicadas después de dibujarla.
enum Action {
    Open(PathBuf, Option<String>),
    DeleteNote(PathBuf),
    NewIn(Option<String>),
    RenameGroup(String),
    DeleteGroup(String),
    CreateGroup { move_note: bool },
    MoveCurrent(Option<String>),
}

struct NotesApp {
    dir: PathBuf,
    /// Archivo de la nota actual (None hasta que tenga contenido).
    path: Option<PathBuf>,
    /// Grupo de la nota actual (None: sin grupo).
    group: Option<String>,
    title: String,
    text: String,
    dirty_since: Option<Instant>,
    status: String,
    groups: Vec<Group>,
    settings: Settings,
    markdown: CommonMarkCache,
    focus_editor: bool,
    /// Última vez que hubo entrada del usuario (para recortar memoria en reposo).
    last_activity: Instant,
    trimmed: bool,
    /// Nota pendiente de confirmar para eliminar (ruta, etiqueta).
    pending_delete: Option<(PathBuf, String)>,
    pending_delete_group: Option<String>,
    /// Diálogo de grupo abierto, con el nombre tecleado y el último error.
    group_dialog: Option<(GroupDialog, String, String)>,
    /// El diálogo de grupo acaba de abrirse y debe quitarle el teclado al editor.
    focus_dialog: bool,
}

impl NotesApp {
    fn new(dir: PathBuf, settings: Settings) -> Self {
        let mut app = Self {
            dir,
            path: None,
            group: None,
            title: String::new(),
            text: String::new(),
            dirty_since: None,
            status: String::new(),
            groups: Vec::new(),
            settings,
            markdown: CommonMarkCache::default(),
            focus_editor: true,
            last_activity: Instant::now(),
            trimmed: false,
            pending_delete: None,
            pending_delete_group: None,
            group_dialog: None,
            focus_dialog: false,
        };
        app.refresh();
        app
    }

    fn ask_delete(&mut self, path: PathBuf) {
        let note = store::describe(&path);
        let label = format!("{} · {}", note.title, note.when);
        self.pending_delete = Some((path, label));
    }

    fn clear_editor(&mut self) {
        self.path = None;
        self.title.clear();
        self.text.clear();
        self.dirty_since = None;
        self.focus_editor = true;
    }

    /// Envía la nota a la papelera de reciclaje (recuperable).
    fn delete_note(&mut self, path: PathBuf) {
        match trash::delete(&path) {
            Ok(()) => {
                if self.path.as_ref() == Some(&path) {
                    // Importante: limpiar `dirty_since` para que el autoguardado no la recree.
                    self.clear_editor();
                }
                self.status = "Nota enviada a la papelera".to_owned();
                self.refresh();
            }
            Err(e) => self.status = format!("No se pudo eliminar: {e}"),
        }
    }

    /// Guarda solo si hay cambios pendientes, para no pisar ediciones hechas desde fuera.
    fn flush(&mut self) {
        if self.dirty_since.is_some() {
            self.save();
        }
    }

    fn save(&mut self) {
        self.dirty_since = None;
        if self.path.is_none() {
            if self.title.trim().is_empty() && self.text.trim().is_empty() {
                return; // no crear archivos vacíos
            }
            let dir = store::group_dir(&self.dir, self.group.as_deref());
            if let Err(e) = fs::create_dir_all(&dir) {
                self.status = format!("Error creando carpeta: {e}");
                return;
            }
            self.path = Some(store::new_note_path(&dir));
        }
        if let Some(path) = &self.path {
            match fs::write(path, self.compose()) {
                Ok(()) => self.status = format!("Guardado {}", Local::now().format("%H:%M:%S")),
                Err(e) => self.status = format!("Error al guardar: {e}"),
            }
        }
        if self.settings.show_list {
            self.refresh();
        }
    }

    /// Contenido del archivo: el título se guarda como `# Título` en la primera línea.
    fn compose(&self) -> String {
        let title = self.title.trim();
        if title.is_empty() {
            self.text.clone()
        } else {
            format!("# {title}\n\n{}", self.text)
        }
    }

    fn toggle_list(&mut self) {
        self.settings.show_list = !self.settings.show_list;
        self.settings.store();
        if self.settings.show_list {
            self.flush();
            self.refresh();
        } else {
            self.focus_editor = true;
        }
    }

    fn new_note(&mut self) {
        self.flush();
        self.clear_editor();
        self.status.clear();
        // En la vista de solo lectura no se podría escribir la nota nueva.
        if self.settings.view == View::Preview {
            self.set_view(View::Split);
        }
    }

    fn open(&mut self, path: PathBuf, group: Option<String>) {
        self.flush();
        match fs::read_to_string(&path) {
            Ok(content) => {
                let (title, body) = store::split_title(&content);
                self.title = title;
                self.text = body;
                self.path = Some(path);
                self.group = group;
                self.status.clear();
                self.focus_editor = true;
            }
            Err(e) => self.status = format!("No se pudo abrir: {e}"),
        }
    }

    /// Relee del disco los grupos y sus notas.
    fn refresh(&mut self) {
        let mut groups: Vec<Group> = store::list_groups(&self.dir)
            .into_iter()
            .map(|name| Group {
                notes: store::list_notes(&self.dir.join(&name)),
                name: Some(name),
            })
            .collect();
        groups.push(Group {
            name: None,
            notes: store::list_notes(&self.dir),
        });
        self.groups = groups;
    }

    fn move_current(&mut self, group: Option<String>) {
        self.flush();
        if let Some(path) = &self.path {
            let dest = store::group_dir(&self.dir, group.as_deref());
            match store::move_note(path, &dest) {
                Ok(moved) => self.path = Some(moved),
                Err(e) => {
                    self.status = format!("No se pudo mover: {e}");
                    return;
                }
            }
        }
        self.status = match &group {
            Some(name) => format!("Grupo: {name}"),
            None => "Sin grupo".to_owned(),
        };
        self.group = group;
        self.refresh();
    }

    /// Aplica el diálogo de grupo. Devuelve el error para mostrarlo sin cerrar.
    fn submit_group(&mut self, dialog: &GroupDialog, name: &str) -> Result<(), String> {
        match dialog {
            GroupDialog::Create { move_note } => {
                let name = store::create_group(&self.dir, name)?;
                if *move_note {
                    self.move_current(Some(name));
                }
            }
            GroupDialog::Rename(old) => {
                self.flush();
                let new = store::rename_group(&self.dir, old, name)?;
                if self.group.as_ref() == Some(old) {
                    self.path = self
                        .path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|file| self.dir.join(&new).join(file));
                    self.group = Some(new);
                }
            }
        }
        self.refresh();
        Ok(())
    }

    fn delete_group(&mut self, name: &str) {
        self.flush();
        let (moved, result) = store::dissolve_group(&self.dir, name);
        // Si la nota abierta se movió, seguirla a su nueva ruta.
        if let Some((_, new)) = moved
            .iter()
            .find(|(old, _)| self.path.as_ref() == Some(old))
        {
            self.path = Some(new.clone());
            self.group = None;
        } else if self.group.as_deref() == Some(name) && result.is_ok() {
            self.group = None;
        }
        self.status = match result {
            Ok(()) => format!("Grupo {name} eliminado; sus notas quedaron sin grupo"),
            Err(e) => format!("Grupo {name}: {e}"),
        };
        self.refresh();
    }

    fn apply(&mut self, action: Action) {
        self.focus_dialog = matches!(action, Action::RenameGroup(_) | Action::CreateGroup { .. });
        match action {
            Action::Open(path, group) => self.open(path, group),
            Action::DeleteNote(path) => self.ask_delete(path),
            Action::NewIn(group) => {
                self.new_note();
                self.group = group;
            }
            Action::RenameGroup(name) => {
                self.group_dialog = Some((GroupDialog::Rename(name.clone()), name, String::new()));
            }
            Action::DeleteGroup(name) => self.pending_delete_group = Some(name),
            Action::CreateGroup { move_note } => {
                self.group_dialog = Some((
                    GroupDialog::Create { move_note },
                    String::new(),
                    String::new(),
                ));
            }
            Action::MoveCurrent(group) => self.move_current(group),
        }
    }

    fn set_view(&mut self, view: View) {
        self.settings.view = view;
        self.settings.store();
        self.focus_editor = view != View::Preview;
    }

    fn toggle_theme(&mut self, ctx: &egui::Context) {
        self.settings.theme = match self.settings.theme {
            Theme::Dark => Theme::Light,
            Theme::Light => Theme::Dark,
        };
        ctx.set_theme(self.settings.theme);
        self.settings.store();
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let (new, list, save, view) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND, Key::N),
                i.consume_key(Modifiers::COMMAND, Key::L),
                i.consume_key(Modifiers::COMMAND, Key::S),
                i.consume_key(Modifiers::COMMAND, Key::M),
            )
        });
        if new {
            self.new_note();
        }
        if list {
            self.toggle_list();
        }
        if save {
            self.save();
        }
        if view {
            self.set_view(self.settings.view.next());
        }
    }
}

fn notes_dir() -> PathBuf {
    // Prioridad: argumento > variable NOTAS_DIR > Documentos\Notas
    if let Some(arg) = std::env::args_os().nth(1) {
        return PathBuf::from(arg);
    }
    if let Some(var) = std::env::var_os("NOTAS_DIR") {
        return PathBuf::from(var);
    }
    dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Notas")
}

impl eframe::App for NotesApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // En reposo, devolver a Windows las páginas de memoria que no se usan.
        let active = ctx.input(|i| !i.events.is_empty() || i.pointer.is_moving());
        if active {
            self.last_activity = Instant::now();
            self.trimmed = false;
        }
        if !self.trimmed {
            let idle = self.last_activity.elapsed();
            if idle >= TRIM_AFTER {
                trim_memory();
                self.trimmed = true;
            } else {
                ctx.request_repaint_after(TRIM_AFTER - idle);
            }
        }

        // Guardado diferido tras dejar de teclear.
        if let Some(since) = self.dirty_since {
            if since.elapsed() >= SAVE_DELAY {
                self.save();
            } else {
                ctx.request_repaint_after(SAVE_DELAY - since.elapsed());
            }
        }
        // Guardar al cerrar.
        if ctx.input(|i| i.viewport().close_requested()) {
            self.flush();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_shortcuts(&ctx);

        let name = if !self.title.trim().is_empty() {
            self.title.trim().to_owned()
        } else {
            match &self.path {
                Some(p) => p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("nota")
                    .to_owned(),
                None => "Nota nueva".to_owned(),
            }
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("{name} — Noto")));

        // Barra superior
        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                let list_label = if self.settings.show_list {
                    "⏴ Ocultar lista"
                } else {
                    "⏵ Mostrar lista"
                };
                if ui.button(list_label).on_hover_text("Ctrl+L").clicked() {
                    self.toggle_list();
                }
                if ui.button("+ Nueva").on_hover_text("Ctrl+N").clicked() {
                    self.new_note();
                }
                let can_delete = self.path.is_some();
                if ui
                    .add_enabled(can_delete, egui::Button::new("Eliminar"))
                    .on_hover_text("Enviar esta nota a la papelera")
                    .clicked()
                {
                    // Guarda antes para que la etiqueta refleje lo último escrito.
                    self.flush();
                    if let Some(path) = self.path.clone() {
                        self.ask_delete(path);
                    }
                }
                ui.separator();
                for (view, label) in [
                    (View::Text, "Texto"),
                    (View::Split, "Dividida"),
                    (View::Preview, "Markdown"),
                ] {
                    if ui
                        .selectable_label(self.settings.view == view, label)
                        .on_hover_text("Ctrl+M cambia de vista")
                        .clicked()
                    {
                        self.set_view(view);
                    }
                }
                ui.separator();
                let theme_label = match self.settings.theme {
                    Theme::Dark => "Tema claro",
                    Theme::Light => "Tema oscuro",
                };
                if ui.button(theme_label).clicked() {
                    self.toggle_theme(&ctx);
                }
            });
            ui.add_space(2.0);
        });

        // Barra de estado
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.weak(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.weak("Ctrl+N nueva · Ctrl+L lista · Ctrl+M vista");
                    ui.weak(format!("{} car.", self.text.chars().count()));
                });
            });
        });

        // Lista de notas, por grupos
        let mut action: Option<Action> = None;
        if self.settings.show_list {
            egui::Panel::left("list")
                .resizable(true)
                .default_size(230.0)
                .show(ui, |ui| {
                    ui.add_space(4.0);
                    if ui.button("+ Grupo").clicked() {
                        action = Some(Action::CreateGroup { move_note: false });
                    }
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.note_list(ui, &mut action));
                });
        }

        // Título y grupo
        egui::Panel::top("header").show(ui, |ui| {
            ui.add_space(4.0);
            let title_edit = egui::TextEdit::singleline(&mut self.title)
                .hint_text("Título (opcional)")
                .font(egui::TextStyle::Heading)
                .frame(egui::Frame::NONE)
                .desired_width(f32::INFINITY);
            let title_resp = ui.add(title_edit);
            if title_resp.changed() {
                self.dirty_since = Some(Instant::now());
            }
            if title_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                self.focus_editor = true; // Enter pasa al cuerpo
            }
            ui.horizontal(|ui| {
                ui.weak("Grupo");
                egui::ComboBox::from_id_salt("group")
                    .selected_text(self.group.as_deref().unwrap_or("Sin grupo"))
                    .show_ui(ui, |ui| {
                        for group in &self.groups {
                            let selected = self.group == group.name;
                            let label = group.name.as_deref().unwrap_or("Sin grupo");
                            if ui.selectable_label(selected, label).clicked() && !selected {
                                action = Some(Action::MoveCurrent(group.name.clone()));
                            }
                        }
                        ui.separator();
                        if ui.selectable_label(false, "+ Nuevo grupo…").clicked() {
                            action = Some(Action::CreateGroup { move_note: true });
                        }
                    });
            });
            ui.add_space(2.0);
        });
        if let Some(action) = action {
            self.apply(action);
        }

        self.dialogs(&ctx);

        // Editor y vista Markdown
        match self.settings.view {
            View::Text => {
                egui::CentralPanel::default().show(ui, |ui| self.editor(ui));
            }
            View::Split => {
                let half = ui.available_width() / 2.0;
                egui::Panel::right("preview")
                    .resizable(true)
                    .default_size(half)
                    .show(ui, |ui| self.preview(ui));
                egui::CentralPanel::default().show(ui, |ui| self.editor(ui));
            }
            View::Preview => {
                egui::CentralPanel::default().show(ui, |ui| self.preview(ui));
            }
        }
    }
}

impl NotesApp {
    fn note_list(&self, ui: &mut egui::Ui, action: &mut Option<Action>) {
        let has_groups = self.groups.len() > 1;
        for group in &self.groups {
            let Some(name) = &group.name else {
                if has_groups {
                    ui.add_space(6.0);
                    ui.weak("Sin grupo");
                } else if group.notes.is_empty() {
                    ui.weak("Aún no hay notas.");
                }
                self.note_rows(ui, group, action);
                continue;
            };
            let header = egui::CollapsingHeader::new(format!("{name}  ({})", group.notes.len()))
                .id_salt(name)
                .default_open(true)
                .show(ui, |ui| self.note_rows(ui, group, action));
            header
                .header_response
                .on_hover_text("Clic derecho para más opciones")
                .context_menu(|ui| {
                    if ui.button("Nueva nota aquí").clicked() {
                        *action = Some(Action::NewIn(Some(name.clone())));
                        ui.close();
                    }
                    if ui.button("Renombrar").clicked() {
                        *action = Some(Action::RenameGroup(name.clone()));
                        ui.close();
                    }
                    if ui.button("Eliminar grupo").clicked() {
                        *action = Some(Action::DeleteGroup(name.clone()));
                        ui.close();
                    }
                });
        }
    }

    fn note_rows(&self, ui: &mut egui::Ui, group: &Group, action: &mut Option<Action>) {
        for note in &group.notes {
            let selected = self.path.as_ref() == Some(&note.path);
            let resp = ui
                .add(
                    egui::Button::selectable(selected, &note.title)
                        .truncate()
                        .min_size(egui::vec2(ui.available_width(), 0.0)),
                )
                .on_hover_text(format!("{}\nClic derecho para eliminar", note.when));
            if resp.clicked() {
                *action = Some(Action::Open(note.path.clone(), group.name.clone()));
            }
            resp.context_menu(|ui| {
                if ui.button("Eliminar").clicked() {
                    *action = Some(Action::DeleteNote(note.path.clone()));
                    ui.close();
                }
            });
        }
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .id_salt("editor")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let editor = egui::TextEdit::multiline(&mut self.text)
                    .font(egui::TextStyle::Body)
                    .frame(egui::Frame::NONE)
                    .lock_focus(true) // Tab inserta tabulación
                    .desired_width(f32::INFINITY);
                let resp = ui.add_sized(ui.available_size(), editor);
                if self.focus_editor {
                    resp.request_focus();
                    self.focus_editor = false;
                }
                if resp.changed() {
                    self.dirty_since = Some(Instant::now());
                }
            });
    }

    fn preview(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .id_salt("preview")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.text.trim().is_empty() {
                    ui.weak("Nada que mostrar todavía.");
                } else {
                    CommonMarkViewer::new().show(ui, &mut self.markdown, &self.text);
                }
            });
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        // Confirmación de eliminación de nota
        if let Some((path, label)) = self.pending_delete.clone() {
            match confirm(
                ctx,
                "¿Eliminar nota?",
                &label,
                "Se enviará a la papelera de reciclaje.",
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
                "¿Eliminar grupo?",
                &name,
                "Sus notas no se borran: quedan sin grupo.",
            ) {
                Some(true) => {
                    self.pending_delete_group = None;
                    self.delete_group(&name);
                }
                Some(false) => self.pending_delete_group = None,
                None => {}
            }
        }

        // Nombre de un grupo nuevo o renombrado
        if let Some((dialog, mut name, mut error)) = self.group_dialog.take() {
            let mut decision: Option<bool> = None;
            let modal = egui::Modal::new(egui::Id::unique("group_name")).show(ctx, |ui| {
                ui.set_width(260.0);
                ui.heading(match dialog {
                    GroupDialog::Create { .. } => "Nuevo grupo",
                    GroupDialog::Rename(_) => "Renombrar grupo",
                });
                let input = ui.add(
                    egui::TextEdit::singleline(&mut name)
                        .hint_text("Nombre")
                        .desired_width(f32::INFINITY),
                );
                if input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    decision = Some(true);
                } else if std::mem::take(&mut self.focus_dialog) {
                    input.request_focus();
                }
                if !error.is_empty() {
                    ui.colored_label(ui.visuals().error_fg_color, &error);
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Aceptar").clicked() {
                        decision = Some(true);
                    }
                    if ui.button("Cancelar").clicked() {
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
                        error = e;
                        self.group_dialog = Some((dialog, name, error));
                    }
                }
                Some(false) => {}
                None => self.group_dialog = Some((dialog, name, error)),
            }
        }
    }
}

/// Diálogo Eliminar / Cancelar. Some(true) confirma, Some(false) cancela (también Esc).
fn confirm(ctx: &egui::Context, heading: &str, subject: &str, note: &str) -> Option<bool> {
    let mut decision = None;
    let modal = egui::Modal::new(egui::Id::unique("confirm_delete")).show(ctx, |ui| {
        ui.set_width(300.0);
        ui.heading(heading);
        ui.add_space(4.0);
        ui.label(subject);
        ui.weak(note);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Eliminar").clicked() {
                decision = Some(true);
            }
            if ui.button("Cancelar").clicked() {
                decision = Some(false);
            }
        });
    });
    if modal.should_close() {
        decision = Some(false);
    }
    decision
}

fn main() -> eframe::Result {
    let icon = egui::IconData {
        rgba: include_bytes!("../assets/icon_64.rgba").to_vec(),
        width: 64,
        height: 64,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(icon)
            .with_inner_size([760.0, 520.0])
            .with_min_inner_size([240.0, 120.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Noto",
        options,
        Box::new(|cc| {
            let settings = Settings::load();
            theme::setup(&cc.egui_ctx);
            cc.egui_ctx.set_theme(settings.theme);
            Ok(Box::new(NotesApp::new(notes_dir(), settings)))
        }),
    )
}
