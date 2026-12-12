//! Rutas: el programa es portable (busca junto al .exe) y usa la carpeta de
//! datos del usuario cuando la del programa no se puede escribir.

use std::path::PathBuf;

pub const APP_ID: &str = "BibleProyector";

pub fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(|p| p.to_path_buf())
}

pub fn data_dir() -> Option<PathBuf> {
    eframe::storage_dir(APP_ID)
}

/// Carpetas donde se buscan Biblias, en orden de prioridad.
pub fn bible_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = exe_dir() {
        v.push(d.join("biblias"));
        // Durante el desarrollo (cargo run) el .exe está en target/…
        if let Some(root) = d.ancestors().find(|a| a.join("Cargo.toml").is_file()) {
            v.push(root.join("biblias"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        v.push(cwd.join("biblias"));
    }
    if let Some(d) = data_dir() {
        v.push(d.join("biblias"));
    }
    v.dedup();
    v
}

/// Carpetas con fondos incluidos (imágenes y videos).
pub fn background_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    for base in [exe_dir(), std::env::current_dir().ok()].into_iter().flatten() {
        for a in base.ancestors().take(4) {
            for sub in ["fondos", "assets/imagenes", "assets/videos"] {
                let p = a.join(sub);
                if p.is_dir() && !v.contains(&p) {
                    v.push(p);
                }
            }
        }
    }
    v
}

/// Carpeta escribible para guardar Biblias importadas.
pub fn writable_bible_dir() -> Option<PathBuf> {
    if let Some(d) = exe_dir().map(|d| d.join("biblias"))
        && std::fs::create_dir_all(&d).is_ok()
    {
        let probe = d.join(".escritura");
        if std::fs::write(&probe, b"ok").is_ok() {
            let _ = std::fs::remove_file(probe);
            return Some(d);
        }
    }
    let d = data_dir()?.join("biblias");
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}
