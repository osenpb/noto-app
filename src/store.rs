//! Notas y grupos en disco. Una nota es un `.md` o `.txt`; un grupo es una subcarpeta.

use chrono::Local;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub struct Note {
    pub path: PathBuf,
    /// Título o primera línea con texto.
    pub title: String,
    /// Fecha de creación, tomada del nombre del archivo.
    pub when: String,
}

/// Separa `# Título\n\ncuerpo` en (título, cuerpo). Sin título: ("", contenido).
pub fn split_title(content: &str) -> (String, String) {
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

/// `2026-11-30_14-03-22.md` -> título y `2026-11-30 14:03`.
pub fn describe(path: &Path) -> Note {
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
                .map(|l| l.chars().take(60).collect::<String>())
        })
        .unwrap_or_else(|| "Sin título".to_owned());
    Note {
        path: path.to_owned(),
        title,
        when,
    }
}

/// Notas de una carpeta, la más reciente primero.
pub fn list_notes(dir: &Path) -> Vec<Note> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && is_note(p))
        .collect();
    // Los nombres empiezan por fecha, así que orden alfabético inverso = más reciente primero.
    paths.sort_by(|a, b| b.cmp(a));
    paths.iter().map(|p| describe(p)).collect()
}

fn is_note(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("md" | "txt")
    )
}

pub fn list_groups(root: &Path) -> Vec<String> {
    let mut groups: Vec<String> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.'))
        .collect();
    groups.sort_by_key(|g| g.to_lowercase());
    groups
}

pub fn group_dir(root: &Path, group: Option<&str>) -> PathBuf {
    group.map_or_else(|| root.to_owned(), |g| root.join(g))
}

/// Un grupo es una carpeta: solo se admiten nombres que Windows acepte y que no salgan de la raíz.
pub fn valid_group_name(name: &str) -> Result<&str, &'static str> {
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let name = name.trim();
    if name.is_empty() {
        return Err("Escribe un nombre");
    }
    if name.chars().count() > 60 {
        return Err("Máximo 60 caracteres");
    }
    if name.contains(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c)) {
        return Err(r#"No se permiten < > : " / \ | ? *"#);
    }
    if name.starts_with('.') || name.ends_with('.') {
        return Err("No puede empezar ni terminar con punto");
    }
    let base = name.split('.').next().unwrap_or(name);
    if RESERVED.iter().any(|r| r.eq_ignore_ascii_case(base)) {
        return Err("Windows reserva ese nombre");
    }
    Ok(name)
}

pub fn create_group(root: &Path, name: &str) -> Result<String, String> {
    let name = valid_group_name(name)?;
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    match fs::create_dir(root.join(name)) {
        Ok(()) => Ok(name.to_owned()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err("Ya existe".to_owned()),
        Err(e) => Err(e.to_string()),
    }
}

pub fn rename_group(root: &Path, old: &str, new: &str) -> Result<String, String> {
    let new = valid_group_name(new)?;
    let target = root.join(new);
    // Cambiar solo mayúsculas apunta a la misma carpeta en Windows: se permite.
    if target.exists() && old.to_lowercase() != new.to_lowercase() {
        return Err("Ya existe".to_owned());
    }
    fs::rename(root.join(old), target).map_err(|e| e.to_string())?;
    Ok(new.to_owned())
}

/// Las notas del grupo pasan a la raíz. La carpeta solo se borra si queda vacía.
/// Devuelve dónde quedó cada nota movida, incluso si algo falla después.
pub fn dissolve_group(root: &Path, name: &str) -> (Vec<(PathBuf, PathBuf)>, Result<(), String>) {
    let dir = root.join(name);
    let mut moved = Vec::new();
    for note in list_notes(&dir) {
        match move_note(&note.path, root) {
            Ok(target) => moved.push((note.path, target)),
            Err(e) => return (moved, Err(e.to_string())),
        }
    }
    let removed = fs::remove_dir(&dir)
        .map_err(|_| "la carpeta tiene otros archivos y se conserva".to_owned());
    (moved, removed)
}

/// Mueve una nota a otra carpeta sin pisar ninguna.
pub fn move_note(path: &Path, dest: &Path) -> io::Result<PathBuf> {
    if path.parent() == Some(dest) {
        return Ok(path.to_owned());
    }
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("nota");
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("md");
    let target = free_path(dest, stem, ext);
    fs::create_dir_all(dest)?;
    fs::rename(path, &target)?;
    Ok(target)
}

pub fn new_note_path(dir: &Path) -> PathBuf {
    let stamp = Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
    free_path(dir, &stamp, "md")
}

fn free_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut path = dir.join(format!("{stem}.{ext}"));
    let mut n = 1;
    while path.exists() {
        path = dir.join(format!("{stem}_{n}.{ext}"));
        n += 1;
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("noto-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn mover_no_pisa_notas_con_el_mismo_nombre() {
        let root = temp("mover");
        create_group(&root, "Trabajo").unwrap();
        fs::write(root.join("a.md"), "suelta").unwrap();
        fs::write(root.join("Trabajo/a.md"), "del grupo").unwrap();

        let moved = move_note(&root.join("a.md"), &root.join("Trabajo")).unwrap();

        assert_eq!(moved, root.join("Trabajo").join("a_1.md"));
        assert_eq!(
            fs::read_to_string(root.join("Trabajo/a.md")).unwrap(),
            "del grupo"
        );
        assert_eq!(fs::read_to_string(moved).unwrap(), "suelta");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn eliminar_grupo_conserva_las_notas_y_los_archivos_ajenos() {
        let root = temp("disolver");
        create_group(&root, "Ideas").unwrap();
        fs::write(root.join("Ideas/a.md"), "x").unwrap();
        dissolve_group(&root, "Ideas").1.unwrap();
        assert!(root.join("a.md").exists());
        assert!(!root.join("Ideas").exists());

        create_group(&root, "Fotos").unwrap();
        fs::write(root.join("Fotos/foto.png"), "x").unwrap();
        assert!(dissolve_group(&root, "Fotos").1.is_err());
        assert!(root.join("Fotos/foto.png").exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn crear_y_renombrar_grupos() {
        let root = temp("grupos");
        create_group(&root, " casa ").unwrap();
        assert!(create_group(&root, "casa").is_err());
        create_group(&root, "Banco").unwrap();
        assert!(rename_group(&root, "casa", "Banco").is_err());
        rename_group(&root, "casa", "Casa").unwrap();
        assert_eq!(list_groups(&root), ["Banco", "Casa"]);
        for bad in ["", "..", "a/b", "a\\b", "C:", "nul", "com1.x", "fin."] {
            assert!(valid_group_name(bad).is_err(), "{bad}");
        }
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn titulo_y_cuerpo() {
        assert_eq!(
            split_title("# Hola\n\ncuerpo"),
            ("Hola".into(), "cuerpo".into())
        );
        assert_eq!(
            split_title("## Sub\nx"),
            (String::new(), "## Sub\nx".into())
        );
    }
}
