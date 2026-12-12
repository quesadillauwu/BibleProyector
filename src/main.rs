//! BibleProyector — proyección de textos bíblicos para iglesias.
#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod app;
mod background;
mod bible;
mod books;
mod fonts;
mod import;
mod output;
mod paths;
mod reference;
mod settings;
mod text;
mod theme;
mod ui;

use std::path::PathBuf;

fn cli_import(args: &[String]) -> i32 {
    let Some(input) = args.get(2) else {
        eprintln!("Uso: BibleProyector --importar biblia.json [salida.sqlite]");
        return 2;
    };
    let t = std::time::Instant::now();
    let bible = match import::import_json_file(std::path::Path::new(input)) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("Error: {e}");
            return 1;
        }
    };
    let out = args.get(3).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("biblias").join(import::suggested_file_name(&bible)));
    if let Err(e) = import::write_sqlite(&bible, &out) {
        eprintln!("Error: {e}");
        return 1;
    }
    println!(
        "{} libros, {} versículos, {} títulos → {} ({:.0?})",
        bible.books.len(),
        bible.verses.len(),
        bible.headings.len(),
        out.display(),
        t.elapsed()
    );
    0
}

fn install_panic_log() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = format!("{info}\n{}\n", std::backtrace::Backtrace::force_capture());
        if let Some(dir) = paths::data_dir() {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(dir.join("error.log"), &msg);
        }
        default(info);
    }));
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|a| a == "--importar" || a == "--import") {
        std::process::exit(cli_import(&args));
    }
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    install_panic_log();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("BibleProyector")
        .with_inner_size([1360.0, 820.0])
        .with_min_inner_size([980.0, 600.0])
        .with_drag_and_drop(true);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        multisampling: 0,
        depth_buffer: 0,
        stencil_buffer: 0,
        renderer: eframe::Renderer::Glow,
        persist_window: true,
        system_font_fallback: false,
        ..Default::default()
    };
    eframe::run_native(paths::APP_ID, options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
