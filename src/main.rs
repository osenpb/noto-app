// Sin ventana de consola en release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use chrono::Local;
use eframe::egui::{self, Key, Modifiers};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

/// Tiempo sin teclear antes de guardar automáticamente.
const SAVE_DELAY: Duration = Duration::from_millis(600);

/// Tiempo sin actividad antes de recortar la memoria en reposo.
const TRIM_AFTER: Duration = Duration::from_secs(2);

/// Pide a Windows que saque del conjunto de trabajo las páginas que no se están usando.
/// Se vuelven a cargar solas si hacen falta, así que solo cuesta un instante al volver a escribir.
#[cfg(windows)]
fn trim_memory() {
    use windows_sys::Win32::System::{ProcessStatus::K32EmptyWorkingSet, Threading::GetCurrentProcess};
    unsafe {
        K32EmptyWorkingSet(GetCurrentProcess());
    }
}

#[cfg(not(windows))]
fn trim_memory() {}

struct Entry {
    path: PathBuf,
    label: String,
}

struct NotesApp {
    dir: PathBuf,
    /// Archivo de la nota actual (None hasta que tenga contenido).
    path: Option<PathBuf>,
    title: String,
    text: String,
    dirty_since: Option<Instant>,
    status: String,
    show_list: bool,
    entries: Vec<Entry>,
    focus_editor: bool,
    /// Última vez que hubo entrada del usuario (para recortar memoria en reposo).
    last_activity: Instant,
    trimmed: bool,
    /// Nota pendiente de confirmar para eliminar (ruta, etiqueta).
    pending_delete: Option<(PathBuf, String)>,
}

impl NotesApp {
    fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            path: None,
            title: String::new(),
            text: String::new(),
            dirty_since: None,
            status: String::new(),
            show_list: false,
            entries: Vec::new(),
            focus_editor: true,
            last_activity: Instant::now(),
            trimmed: false,
            pending_delete: None,
        }
    }

    fn ask_delete(&mut self, path: PathBuf) {
        let label = label_for(&path);
        self.pending_delete = Some((path, label));
    }

    /// Envía la nota a la papelera de reciclaje (recuperable).
    fn delete_note(&mut self, path: PathBuf) {
        match trash::delete(&path) {
            Ok(()) => {
                if self.path.as_ref() == Some(&path) {
                    // Importante: limpiar `dirty_since` para que el autoguardado no la recree.
                    self.path = None;
                    self.title.clear();
                    self.text.clear();
                    self.dirty_since = None;
                    self.focus_editor = true;
                }
                self.status = "Nota enviada a la papelera".to_owned();
                if self.show_list {
                    self.refresh_entries();
                }
            }
            Err(e) => self.status = format!("No se pudo eliminar: {e}"),
        }
    }

    fn save(&mut self) {
        self.dirty_since = None;
        if self.path.is_none() {
            if self.title.trim().is_empty() && self.text.trim().is_empty() {
                return; // no crear archivos vacíos
            }
            if let Err(e) = fs::create_dir_all(&self.dir) {
                self.status = format!("Error creando carpeta: {e}");
                return;
            }
            self.path = Some(unique_path(&self.dir));
            if self.show_list {
                self.refresh_entries();
            }
        }
        if let Some(path) = &self.path {
            match fs::write(path, self.compose()) {
                Ok(()) => self.status = format!("Guardado {}", Local::now().format("%H:%M:%S")),
                Err(e) => self.status = format!("Error al guardar: {e}"),
            }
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
        self.show_list = !self.show_list;
        if self.show_list {
            self.refresh_entries();
        } else {
            self.focus_editor = true;
        }
    }

    fn new_note(&mut self) {
        self.save();
        self.path = None;
        self.title.clear();
        self.text.clear();
        self.status.clear();
        self.focus_editor = true;
    }

    fn open(&mut self, path: PathBuf) {
        self.save();
        match fs::read_to_string(&path) {
            Ok(content) => {
                let (title, body) = split_title(&content);
                self.title = title;
                self.text = body;
                self.path = Some(path);
                self.status.clear();
                self.focus_editor = true;
            }
            Err(e) => self.status = format!("No se pudo abrir: {e}"),
        }
    }

    fn refresh_entries(&mut self) {
        let mut entries: Vec<Entry> = fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| matches!(p.extension().and_then(|e| e.to_str()), Some("md" | "txt")))
            .map(|path| {
                let label = label_for(&path);
                Entry { path, label }
            })
            .collect();
        // Los nombres empiezan por fecha, así que orden alfabético inverso = más reciente primero.
        entries.sort_by(|a, b| b.path.cmp(&a.path));
        self.entries = entries;
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let (new, list, save) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND, Key::N),
                i.consume_key(Modifiers::COMMAND, Key::L),
                i.consume_key(Modifiers::COMMAND, Key::S),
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
    }
}

/// Separa `# Título\n\ncuerpo` en (título, cuerpo). Sin título: ("", contenido).
fn split_title(content: &str) -> (String, String) {
    let (first, rest) = content.split_once('\n').unwrap_or((content, ""));
    match first.trim_end_matches('\r').strip_prefix("# ") {
        Some(title) => {
            let body = rest
                .strip_prefix("\r\n")
                .or_else(|| rest.strip_prefix('\n'))
                .unwrap_or(rest);
            (title.trim().to_owned(), body.to_owned())
        }
        None => (String::new(), content.to_owned()),
    }
}

/// `2026-11-30_14-03-22.md` ->`2026-11-30 14:03 · primera línea`
fn label_for(path: &Path) -> String {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("?");
    let when = match (stem.get(..10), stem.get(11..16)) {
        (Some(d), Some(t)) => format!("{d} {}", t.replace('-', ":")),
        _ => stem.to_owned(),
    };
    let title = fs::read_to_string(path)
        .ok()
        .and_then(|t| {
            t.lines()
                .map(|l| l.trim().trim_start_matches('#').trim())
                .find(|l| !l.is_empty())
                .map(|l| l.chars().take(50).collect::<String>())
        })
        .unwrap_or_default();
    if title.is_empty() { when } else { format!("{when} · {title}") }
}

fn unique_path(dir: &Path) -> PathBuf {
    let base = Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
    let mut path = dir.join(format!("{base}.md"));
    let mut n = 1;
    while path.exists() {
        path = dir.join(format!("{base}_{n}.md"));
        n += 1;
    }
    path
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

fn setup_style(ctx: &egui::Context) {
    // Consolas (como el Bloc de notas) si existe; si no, la fuente monoespaciada por defecto.
    if let Ok(data) = fs::read(r"C:\Windows\Fonts\consola.ttf") {
        let mut fonts = egui::FontDefinitions::default();
        fonts
            .font_data
            .insert("consolas".to_owned(), Arc::new(egui::FontData::from_owned(data)));
        if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
            family.insert(0, "consolas".to_owned());
        }
        ctx.set_fonts(fonts);
    }
    ctx.global_style_mut(|style| {
        style
            .text_styles
            .insert(egui::TextStyle::Monospace, egui::FontId::monospace(16.0));
    });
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
            self.save();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_shortcuts(&ctx);

        let name = if !self.title.trim().is_empty() {
            self.title.trim().to_owned()
        } else {
            match &self.path {
                Some(p) => p.file_name().and_then(|n| n.to_str()).unwrap_or("nota").to_owned(),
                None => "Nota nueva".to_owned(),
            }
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("{name} — Noto")));

        // Barra superior
        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(self.show_list, "Notas previas")
                    .on_hover_text("Ctrl+L")
                    .clicked()
                {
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
                    self.save();
                    if let Some(path) = self.path.clone() {
                        self.ask_delete(path);
                    }
                }
            });
        });

        // Barra de estado
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.weak(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.weak("Ctrl+N nueva · Ctrl+L lista · Ctrl+S guardar");
                    ui.weak(format!("{} car.", self.text.chars().count()));
                });
            });
        });

        // Lista de notas
        let mut to_open: Option<PathBuf> = None;
        let mut to_delete: Option<PathBuf> = None;
        if self.show_list {
            egui::Panel::left("list")
                .resizable(true)
                .default_size(260.0)
                .show(ui, |ui| {
                    ui.add_space(4.0);
                    ui.strong("Notas");
                    ui.separator();
                    if self.entries.is_empty() {
                        ui.weak("Aún no hay notas.");
                    }
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for entry in &self.entries {
                            let selected = self.path.as_ref() == Some(&entry.path);
                            let resp = ui
                                .selectable_label(selected, &entry.label)
                                .on_hover_text("Clic derecho para eliminar");
                            if resp.clicked() {
                                to_open = Some(entry.path.clone());
                            }
                            resp.context_menu(|ui| {
                                if ui.button("Eliminar").clicked() {
                                    to_delete = Some(entry.path.clone());
                                    ui.close();
                                }
                            });
                        }
                    });
                });
        }
        if let Some(path) = to_open {
            self.open(path);
        }
        if let Some(path) = to_delete {
            self.ask_delete(path);
        }

        // Confirmación de eliminación
        if let Some((path, label)) = self.pending_delete.clone() {
            let mut decision: Option<bool> = None;
            #[allow(deprecated)]
            let modal = egui::Modal::new(egui::Id::new("confirm_delete")).show(&ctx, |ui| {
                ui.set_width(300.0);
                ui.heading("¿Eliminar nota?");
                ui.add_space(4.0);
                ui.label(&label);
                ui.weak("Se enviará a la papelera de reciclaje.");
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
                decision = Some(false); // Esc o clic fuera
            }
            match decision {
                Some(true) => {
                    self.pending_delete = None;
                    self.delete_note(path);
                }
                Some(false) => self.pending_delete = None,
                None => {}
            }
        }

        // Editor
        egui::CentralPanel::default().show(ui, |ui| {
            // Título opcional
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
            ui.separator();

            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let editor = egui::TextEdit::multiline(&mut self.text)
                        .font(egui::TextStyle::Monospace)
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
        });
    }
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
            .with_inner_size([640.0, 480.0])
            .with_min_inner_size([240.0, 120.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Noto",
        options,
        Box::new(|cc| {
            setup_style(&cc.egui_ctx);
            Ok(Box::new(NotesApp::new(notes_dir())))
        }),
    )
}
