// Sin ventana de consola en release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod i18n;
mod store;
mod theme;
mod view;

use chrono::Local;
use eframe::egui::{self, Key, Modifiers};
use egui_commonmark::CommonMarkCache;
use i18n::Lang;
use std::{
    collections::HashSet,
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};
use theme::{ColorTarget, Mode, Settings, View};

/// El logo en RGBA de 64×64: icono de la ventana y de la barra lateral.
const LOGO_RGBA: &[u8] = include_bytes!("../assets/icon_64.rgba");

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
    CreateGroup {
        move_note: bool,
    },
    MoveCurrent(Option<String>),
    /// Nota arrastrada a otro grupo.
    MoveNote(PathBuf, Option<String>),
    ToggleGroup(String),
    ToggleList,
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
    /// Grupos plegados en la lista.
    collapsed: HashSet<String>,
    settings: Settings,
    markdown: CommonMarkCache,
    /// Logo de la barra lateral, subido a la GPU al dibujarla por primera vez.
    logo: Option<egui::TextureHandle>,
    focus_editor: bool,
    /// Última vez que hubo entrada del usuario (para recortar memoria en reposo).
    last_activity: Instant,
    trimmed: bool,
    /// Nota pendiente de confirmar para eliminar (ruta, etiqueta).
    pending_delete: Option<(PathBuf, String)>,
    pending_delete_group: Option<String>,
    /// Selector de colores abierto, con la parte que se está editando.
    color_dialog: Option<ColorTarget>,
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
            collapsed: HashSet::new(),
            settings,
            markdown: CommonMarkCache::default(),
            logo: None,
            focus_editor: true,
            last_activity: Instant::now(),
            trimmed: false,
            pending_delete: None,
            pending_delete_group: None,
            color_dialog: None,
            group_dialog: None,
            focus_dialog: false,
        };
        app.refresh();
        app
    }

    fn ask_delete(&mut self, path: PathBuf) {
        let note = store::describe(&path);
        let title = if note.title.is_empty() {
            self.settings.lang.t("Sin título", "Untitled")
        } else {
            &note.title
        };
        let label = format!("{title} · {}", note.when);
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
        let lang = self.settings.lang;
        match trash::delete(&path) {
            Ok(()) => {
                if self.path.as_ref() == Some(&path) {
                    // Importante: limpiar `dirty_since` para que el autoguardado no la recree.
                    self.clear_editor();
                }
                self.status = lang
                    .t(
                        "Nota enviada a la papelera",
                        "Note moved to the recycle bin",
                    )
                    .to_owned();
                self.refresh();
            }
            Err(e) => {
                self.status = format!("{}: {e}", lang.t("No se pudo eliminar", "Could not delete"))
            }
        }
    }

    /// Guarda solo si hay cambios pendientes, para no pisar ediciones hechas desde fuera.
    fn flush(&mut self) {
        if self.dirty_since.is_some() {
            self.save();
        }
    }

    fn save(&mut self) {
        let lang = self.settings.lang;
        self.dirty_since = None;
        if self.path.is_none() {
            if self.title.trim().is_empty() && self.text.trim().is_empty() {
                return; // no crear archivos vacíos
            }
            let dir = store::group_dir(&self.dir, self.group.as_deref());
            if let Err(e) = fs::create_dir_all(&dir) {
                self.status = format!(
                    "{}: {e}",
                    lang.t("Error creando carpeta", "Could not create folder")
                );
                return;
            }
            self.path = Some(store::new_note_path(&dir));
        }
        if let Some(path) = &self.path {
            match fs::write(path, self.compose()) {
                Ok(()) => {
                    self.status = format!(
                        "{} {}",
                        lang.t("Guardado", "Saved"),
                        Local::now().format("%H:%M:%S")
                    )
                }
                Err(e) => {
                    self.status = format!("{}: {e}", lang.t("Error al guardar", "Could not save"))
                }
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
        let lang = self.settings.lang;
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
            Err(e) => {
                self.status = format!("{}: {e}", lang.t("No se pudo abrir", "Could not open"))
            }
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
        let lang = self.settings.lang;
        self.flush();
        if let Some(path) = &self.path {
            let dest = store::group_dir(&self.dir, group.as_deref());
            match store::move_note(path, &dest) {
                Ok(moved) => self.path = Some(moved),
                Err(e) => {
                    self.status = format!("{}: {e}", lang.t("No se pudo mover", "Could not move"));
                    return;
                }
            }
        }
        self.status = match &group {
            Some(name) => format!("{}: {name}", lang.t("Grupo", "Group")),
            None => lang.t("Sin grupo", "No group").to_owned(),
        };
        self.group = group;
        self.refresh();
    }

    /// Mueve a otro grupo una nota de la lista, esté abierta o no.
    fn move_note(&mut self, path: PathBuf, group: Option<String>) {
        let lang = self.settings.lang;
        if self.path.as_ref() == Some(&path) {
            self.move_current(group);
            return;
        }
        let dest = store::group_dir(&self.dir, group.as_deref());
        self.status = match store::move_note(&path, &dest) {
            Ok(_) => match &group {
                Some(name) => format!("{} {name}", lang.t("Nota movida a", "Note moved to")),
                None => lang
                    .t("Nota sacada del grupo", "Note removed from the group")
                    .to_owned(),
            },
            Err(e) => format!("{}: {e}", lang.t("No se pudo mover", "Could not move")),
        };
        self.refresh();
    }

    /// Aplica el diálogo de grupo. Devuelve el error para mostrarlo sin cerrar.
    fn submit_group(&mut self, dialog: &GroupDialog, name: &str) -> Result<(), store::GroupError> {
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
        let lang = self.settings.lang;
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
            Ok(()) => match lang {
                Lang::Es => format!("Grupo {name} eliminado; sus notas quedaron sin grupo"),
                Lang::En => format!("Group {name} deleted; its notes now have no group"),
            },
            Err(e) => format!("{} {name}: {}", lang.t("Grupo", "Group"), e.message(lang)),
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
            Action::MoveNote(path, group) => self.move_note(path, group),
            Action::ToggleGroup(name) => {
                if !self.collapsed.remove(&name) {
                    self.collapsed.insert(name);
                }
            }
            Action::ToggleList => self.toggle_list(),
        }
    }

    fn set_view(&mut self, view: View) {
        self.settings.view = view;
        self.settings.store();
        self.focus_editor = view != View::Preview;
    }

    fn set_theme(&mut self, ctx: &egui::Context, mode: Mode) {
        self.settings.theme = mode;
        theme::apply(ctx, &self.settings);
        self.settings.store();
    }

    /// Ctrl + rueda cambia el tamaño (Ctrl +, - y 0 ya los atiende egui). Se recuerda.
    fn handle_zoom(&mut self, ctx: &egui::Context) {
        let delta = ctx.input(|i| i.zoom_delta());
        let current = ctx.zoom_factor();
        let percent = (current * delta * 100.0).round() as u16;
        let clamped = theme::clamp_zoom(percent);
        if delta != 1.0 || clamped != percent {
            ctx.set_zoom_factor(f32::from(clamped) / 100.0);
        }
        if clamped != self.settings.zoom {
            self.settings.zoom = clamped;
            self.settings.store();
        }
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
        self.draw(ui);
    }
}

fn main() -> eframe::Result {
    let icon = egui::IconData {
        rgba: LOGO_RGBA.to_vec(),
        width: 64,
        height: 64,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(icon)
            .with_inner_size([940.0, 620.0])
            .with_min_inner_size([560.0, 320.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Noto",
        options,
        Box::new(|cc| {
            let settings = Settings::load();
            theme::setup(&cc.egui_ctx);
            theme::apply(&cc.egui_ctx, &settings);
            cc.egui_ctx
                .set_zoom_factor(f32::from(settings.zoom) / 100.0);
            Ok(Box::new(NotesApp::new(notes_dir(), settings)))
        }),
    )
}
