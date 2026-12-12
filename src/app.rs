//! Estado y lógica de la aplicación (navegación, proyección, fondos, atajos).
//! El dibujo de los paneles está en `ui.rs`.

use std::{
    borrow::Cow,
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

use egui::{Context, Event, Key, Modifiers, TextureHandle, TextureOptions, ViewportBuilder};

use crate::{
    background::{self, ImageLoader, Mailbox, Msg, VideoPlayer},
    bible::{Bible, BibleMeta, Chapter, SearchHit},
    fonts::FontManager,
    import,
    output::{self, OutputRequest, OutputState, Segment, Shared, Slide},
    paths,
    reference::{self, ParsedRef, Passage, format_ref},
    settings::{Background, BgMode, ServiceItem, Settings, rgba},
    theme,
};

pub const SETTINGS_KEY: &str = "ajustes";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Image,
    Video,
    BibleJson,
}

pub enum AsyncMsg {
    Picked(Pick, PathBuf),
    Imported(Result<PathBuf, String>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Ok,
    Error,
}

pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub at: Instant,
}

pub enum Thumb {
    Loading,
    Ready(TextureHandle),
    Failed,
}

pub struct App {
    pub s: Settings,
    pub fonts: FontManager,
    pub bible: Option<Bible>,
    pub bibles: Vec<(PathBuf, BibleMeta)>,

    pub book: u16,
    pub chapter: u16,
    pub chap: Chapter,
    pub sel: Option<(usize, usize)>,
    pub anchor: usize,
    pub scroll_sel: bool,
    pub preview: Option<Slide>,
    pub live: Option<Passage>,

    pub search: String,
    search_seen: String,
    pub search_ref: Option<ParsedRef>,
    pub ref_snippet: String,
    pub hits: Vec<SearchHit>,
    pub hit_sel: usize,
    pub hits_scroll: bool,
    search_due: Option<Instant>,
    pub focus_search: bool,
    pub search_cursor_end: bool,
    pub book_filter: String,
    pub open_book: Option<u16>,

    pub shared: Shared,
    pub output_open: bool,
    output_builder: Option<ViewportBuilder>,
    pub monitors: Vec<String>,
    pub current_monitor: Option<usize>,
    monitors_at: Option<Instant>,

    pub mailbox: Mailbox,
    images: ImageLoader,
    image_gen: u64,
    image_pending: bool,
    image_req_at: Instant,
    video: Option<VideoPlayer>,
    bg_applied: Option<Background>,
    pub thumbs: HashMap<String, Thumb>,
    pub library: Vec<String>,
    pub ffmpeg_ok: Option<bool>,

    pub tx: mpsc::Sender<AsyncMsg>,
    rx: mpsc::Receiver<AsyncMsg>,
    pub toasts: Vec<Toast>,
    pub show_help: bool,
    pub importing: bool,
    pub confirm_clear_service: bool,
    pub font_filter: String,
    dark_applied: Option<bool>,
    icon: Option<Arc<egui::IconData>>,
    pub logo: Option<TextureHandle>,
    pub scroll_center: bool,
    pub ctx: Context,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = cc.egui_ctx.clone();
        let s: Settings = cc.storage.and_then(|st| eframe::get_value(st, SETTINGS_KEY)).unwrap_or_default();
        let fonts = FontManager::new(&ctx);
        ctx.set_zoom_factor(s.ui_zoom.clamp(0.6, 2.5));
        let mailbox = Mailbox::new(&ctx);
        let (tx, rx) = mpsc::channel();
        let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).ok().map(Arc::new);

        let mut app = Self {
            show_help: !s.seen_help,
            s,
            fonts,
            bible: None,
            bibles: Vec::new(),
            book: 1,
            chapter: 1,
            chap: Chapter::default(),
            sel: None,
            anchor: 0,
            scroll_sel: false,
            preview: None,
            live: None,
            search: String::new(),
            search_seen: String::new(),
            search_ref: None,
            ref_snippet: String::new(),
            hits: Vec::new(),
            hit_sel: 0,
            hits_scroll: false,
            search_due: None,
            focus_search: false,
            search_cursor_end: false,
            book_filter: String::new(),
            open_book: None,
            shared: Arc::new(Mutex::new(OutputState::default())),
            output_open: false,
            output_builder: None,
            monitors: Vec::new(),
            current_monitor: None,
            monitors_at: None,
            images: ImageLoader::new(mailbox.clone()),
            mailbox,
            image_gen: 0,
            image_pending: false,
            image_req_at: Instant::now() - Duration::from_secs(1),
            video: None,
            bg_applied: None,
            thumbs: HashMap::new(),
            library: Vec::new(),
            ffmpeg_ok: None,
            tx,
            rx,
            toasts: Vec::new(),
            importing: false,
            confirm_clear_service: false,
            font_filter: String::new(),
            dark_applied: None,
            icon,
            logo: image::load_from_memory(include_bytes!("../assets/icon.png")).ok().map(|i| {
                let i = i.resize(64, 64, image::imageops::FilterType::Triangle).to_rgba8();
                ctx.load_texture("logo", egui::ColorImage::from_rgba_unmultiplied([64, 64], i.as_raw()), TextureOptions::LINEAR)
            }),
            scroll_center: false,
            ctx: ctx.clone(),
        };
        app.scan_library();
        app.discover_bibles();
        app.open_initial_bible();
        // ¿Hay FFmpeg? (se averigua en segundo plano)
        std::thread::spawn(|| {
            let _ = background::ffmpeg_path();
        });
        app
    }

    // ───────────────────────── Mensajes ─────────────────────────

    pub fn toast(&mut self, kind: ToastKind, text: impl Into<String>) {
        let text = text.into();
        if kind == ToastKind::Error {
            log::warn!("{text}");
        }
        self.toasts.retain(|t| t.text != text);
        self.toasts.push(Toast { text, kind, at: Instant::now() });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    // ───────────────────────── Biblias ─────────────────────────

    pub fn discover_bibles(&mut self) {
        self.bibles = crate::bible::discover(&paths::bible_dirs());
    }

    fn open_initial_bible(&mut self) {
        let wanted = self.s.bible.clone().map(PathBuf::from).filter(|p| p.is_file());
        let first = self.bibles.first().map(|(p, _)| p.clone());
        let last = self.s.last.clone();
        for p in [wanted, first].into_iter().flatten() {
            if self.open_bible(&p) {
                if let Some(l) = last {
                    self.goto_passage(&l);
                }
                return;
            }
        }
    }

    pub fn open_bible(&mut self, path: &Path) -> bool {
        match Bible::open(path) {
            Ok(b) => {
                let keep = self.current_passage();
                self.s.bible = Some(path.to_string_lossy().into_owned());
                self.bible = Some(b);
                self.search_seen.clear(); // vuelve a interpretar la búsqueda con los nuevos nombres
                match keep {
                    Some(p) => self.goto_passage(&p),
                    None => self.goto(1, 1, None, None),
                }
                // Si había algo en vivo, se muestra en la nueva versión.
                if let Some(lp) = self.live.clone()
                    && let Some(sl) = self.slide_for(&lp)
                    && let Ok(mut st) = self.shared.lock()
                {
                    st.set_live(Some(sl));
                    drop(st);
                    self.kick_output();
                }
                true
            }
            Err(e) => {
                self.toast(ToastKind::Error, e);
                false
            }
        }
    }

    pub fn import_bible(&mut self, json: PathBuf) {
        if self.importing {
            return;
        }
        self.importing = true;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let res = (|| {
                let b = import::import_json_file(&json)?;
                let dir = paths::writable_bible_dir().ok_or("No hay una carpeta donde guardar la Biblia")?;
                let out = dir.join(import::suggested_file_name(&b));
                import::write_sqlite(&b, &out)?;
                Ok(out)
            })();
            let _ = tx.send(AsyncMsg::Imported(res));
            ctx.request_repaint();
        });
    }

    pub fn pick_file(&self, what: Pick) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let dialog = match what {
            Pick::Image => rfd::FileDialog::new().set_title("Elegir imagen de fondo").add_filter("Imágenes", background::IMAGE_EXT),
            Pick::Video => rfd::FileDialog::new().set_title("Elegir video de fondo").add_filter("Videos", background::VIDEO_EXT),
            Pick::BibleJson => rfd::FileDialog::new().set_title("Importar Biblia (JSON)").add_filter("Biblia JSON", &["json"]),
        };
        // En un hilo aparte para que la proyección no se congele mientras el diálogo está abierto.
        std::thread::spawn(move || {
            if let Some(p) = dialog.pick_file() {
                let _ = tx.send(AsyncMsg::Picked(what, p));
                ctx.request_repaint();
            }
        });
    }

    pub fn handle_dropped(&mut self, path: PathBuf) {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if ext == "json" {
            self.import_bible(path);
        } else if ext == "sqlite" || ext == "bible" {
            if let Some(dir) = paths::writable_bible_dir() {
                let dest = dir.join(path.file_name().unwrap_or_default());
                if std::fs::copy(&path, &dest).is_ok() {
                    self.discover_bibles();
                    self.open_bible(&dest);
                    return;
                }
            }
            self.open_bible(&path);
        } else if background::is_image(&path) {
            self.use_background_file(Pick::Image, path);
        } else if background::is_video(&path) {
            self.use_background_file(Pick::Video, path);
        } else {
            self.toast(ToastKind::Error, "Tipo de archivo no reconocido");
        }
    }

    fn use_background_file(&mut self, what: Pick, path: PathBuf) {
        let p = path.to_string_lossy().into_owned();
        if !self.library.contains(&p) {
            self.library.push(p.clone());
        }
        if !self.s.background.library.contains(&p) {
            self.s.background.library.push(p.clone());
        }
        match what {
            Pick::Image => {
                self.s.background.image = Some(p);
                self.s.background.mode = BgMode::Image;
            }
            Pick::Video => {
                self.s.background.video = Some(p);
                self.s.background.mode = BgMode::Video;
            }
            Pick::BibleJson => {}
        }
    }

    // ───────────────────────── Navegación ─────────────────────────

    pub fn book_info(&self, number: u16) -> Option<&crate::bible::BookInfo> {
        self.bible.as_ref()?.book(number)
    }

    pub fn book_name_usfm(&self, usfm: &str) -> String {
        self.bible
            .as_ref()
            .and_then(|b| b.book_by_usfm(usfm))
            .map(|b| b.name.clone())
            .unwrap_or_else(|| usfm.to_string())
    }

    pub fn passage_label(&self, p: &Passage) -> String {
        format_ref(&self.book_name_usfm(&p.usfm), p.chapter, p.verse, p.verse_end)
    }

    pub fn load_chapter(&mut self, book: u16, chapter: u16) -> bool {
        let Some(bible) = &self.bible else { return false };
        let Some(b) = bible.book(book) else { return false };
        let chapter = chapter.clamp(1, b.chapters.max(1));
        match bible.chapter(book, chapter) {
            Ok(c) => {
                self.chap = c;
                self.book = book;
                self.chapter = chapter;
                self.open_book = Some(book);
                true
            }
            Err(e) => {
                self.toast(ToastKind::Error, e);
                false
            }
        }
    }

    fn index_of(&self, verse: u16) -> Option<usize> {
        self.chap
            .verses
            .iter()
            .position(|v| v.number <= verse && verse <= v.end)
            .or_else(|| self.chap.verses.iter().position(|v| v.number >= verse))
    }

    pub fn goto(&mut self, book: u16, chapter: u16, verse: Option<u16>, verse_end: Option<u16>) {
        if ((self.book, self.chapter) != (book, chapter) || self.chap.verses.is_empty())
            && !self.load_chapter(book, chapter) {
                return;
            }
        if self.chap.verses.is_empty() {
            self.sel = None;
        } else {
            let a = verse.and_then(|v| self.index_of(v)).unwrap_or(0);
            let b = verse_end.and_then(|v| self.index_of(v)).unwrap_or(a).max(a);
            self.sel = Some((a, b));
            self.anchor = a;
        }
        self.scroll_sel = true;
        self.scroll_center = true;
        self.update_preview();
    }

    pub fn goto_passage(&mut self, p: &Passage) {
        let Some(book) = self.bible.as_ref().and_then(|b| b.book_by_usfm(&p.usfm)).map(|b| b.number) else { return };
        self.goto(book, p.chapter, Some(p.verse.max(1)), Some(p.verse_end.max(p.verse)));
    }

    pub fn current_passage(&self) -> Option<Passage> {
        self.sel_passage().or_else(|| {
            let b = self.book_info(self.book)?;
            Some(Passage { usfm: b.usfm.clone(), chapter: self.chapter, verse: 1, verse_end: 1 })
        })
    }

    pub fn sel_passage(&self) -> Option<Passage> {
        let (a, b) = self.sel?;
        let va = self.chap.verses.get(a)?;
        let vb = self.chap.verses.get(b)?;
        let book = self.book_info(self.chap.book)?;
        Some(Passage { usfm: book.usfm.clone(), chapter: self.chap.chapter, verse: va.number, verse_end: vb.end })
    }

    pub fn select(&mut self, idx: usize, extend: bool) {
        if self.chap.verses.is_empty() {
            return;
        }
        let idx = idx.min(self.chap.verses.len() - 1);
        if extend {
            self.sel = Some((self.anchor.min(idx), self.anchor.max(idx)));
        } else {
            self.sel = Some((idx, idx));
            self.anchor = idx;
        }
        self.scroll_sel = true;
        self.update_preview();
    }

    pub fn move_sel(&mut self, delta: i32, extend: bool) {
        let len = self.chap.verses.len();
        if len == 0 {
            return;
        }
        let cur = match self.sel {
            Some((a, b)) => {
                if extend {
                    if a < self.anchor { a } else { b }
                } else if delta > 0 {
                    b
                } else {
                    a
                }
            }
            None => {
                self.select(0, false);
                return;
            }
        };
        let next = (cur as i32 + delta).clamp(0, len as i32 - 1) as usize;
        self.select(next, extend);
    }

    pub fn chapter_step(&mut self, delta: i32) {
        let Some((b, c)) = self.neighbor_chapter(self.book, self.chapter, delta) else { return };
        self.goto(b, c, None, None);
    }

    fn neighbor_chapter(&self, book: u16, chapter: u16, delta: i32) -> Option<(u16, u16)> {
        let bible = self.bible.as_ref()?;
        let idx = bible.books.iter().position(|b| b.number == book)?;
        let cur = &bible.books[idx];
        if delta > 0 {
            if chapter < cur.chapters {
                Some((book, chapter + 1))
            } else {
                bible.books.get(idx + 1).map(|b| (b.number, 1))
            }
        } else if chapter > 1 {
            Some((book, chapter - 1))
        } else {
            idx.checked_sub(1).and_then(|i| bible.books.get(i)).map(|b| (b.number, b.chapters))
        }
    }

    pub fn update_preview(&mut self) {
        self.preview = self.sel_passage().and_then(|p| self.slide_for(&p));
        if let Some(p) = self.sel_passage() {
            self.s.last = Some(p);
        }
    }

    pub fn slide_for(&self, p: &Passage) -> Option<Slide> {
        let bible = self.bible.as_ref()?;
        let book = bible.book_by_usfm(&p.usfm)?;
        let chap: Cow<Chapter> = if self.chap.book == book.number && self.chap.chapter == p.chapter {
            Cow::Borrowed(&self.chap)
        } else {
            Cow::Owned(bible.chapter(book.number, p.chapter).ok()?)
        };
        let verses: Vec<_> = chap.verses.iter().filter(|v| v.end >= p.verse && v.number <= p.verse_end.max(p.verse)).collect();
        let (first, last) = (verses.first()?.number, verses.last()?.end);
        let segments = verses.iter().map(|v| Segment { number: v.label(), text: v.text.clone() }).collect();
        let mut h = DefaultHasher::new();
        (&bible.meta.abbreviation, &book.usfm, p.chapter, first, last).hash(&mut h);
        Some(Slide {
            segments,
            reference: format_ref(&book.name, p.chapter, first, last),
            version: bible.meta.abbreviation.clone(),
            key: h.finish(),
        })
    }

    // ───────────────────────── Proyección ─────────────────────────

    /// Pide a la ventana de salida que se vuelva a dibujar.
    pub fn kick_output(&self) {
        self.ctx.request_repaint_of(output::output_id());
        self.ctx.request_repaint();
    }

    pub fn project(&mut self, p: Passage) {
        let Some(slide) = self.slide_for(&p) else { return };
        if let Ok(mut st) = self.shared.lock() {
            st.set_live(Some(slide));
            st.set_black(false);
        }
        self.kick_output();
        self.s.history.retain(|h| h != &p);
        self.s.history.insert(0, p.clone());
        self.s.history.truncate(100);
        self.live = Some(p);
        if !self.output_open && !self.toasts.iter().any(|t| t.text.contains("F5")) {
            self.toast(ToastKind::Info, "La salida está cerrada: pulsa F5 (o «Activar salida») para mostrarla en el proyector.");
        }
    }

    pub fn project_selection(&mut self) {
        if let Some(p) = self.sel_passage() {
            self.project(p);
        }
    }

    /// Avanza/retrocede un versículo y lo proyecta (cruza capítulos y libros).
    pub fn step(&mut self, delta: i32) {
        let Some(base) = self.live.clone().or_else(|| self.sel_passage()) else { return };
        let Some(book) = self.bible.as_ref().and_then(|b| b.book_by_usfm(&base.usfm)).map(|b| b.number) else { return };
        if (self.chap.book, self.chap.chapter) != (book, base.chapter) && !self.load_chapter(book, base.chapter) {
            return;
        }
        let a = self.index_of(base.verse).unwrap_or(0);
        let b = self.index_of(base.verse_end).unwrap_or(a);
        let target = if delta > 0 { b as i32 + 1 } else { a as i32 - 1 };
        if target < 0 || target as usize >= self.chap.verses.len() {
            let Some((nb, nc)) = self.neighbor_chapter(book, base.chapter, delta) else { return };
            if !self.load_chapter(nb, nc) || self.chap.verses.is_empty() {
                return;
            }
            let idx = if delta > 0 { 0 } else { self.chap.verses.len() - 1 };
            self.select(idx, false);
        } else {
            self.select(target as usize, false);
        }
        self.project_selection();
    }

    pub fn clear_live(&mut self) {
        if let Ok(mut st) = self.shared.lock() {
            st.set_live(None);
        }
        self.live = None;
        self.kick_output();
    }

    pub fn toggle_black(&mut self) {
        if let Ok(mut st) = self.shared.lock() {
            let b = !st.black;
            st.set_black(b);
        }
        self.kick_output();
    }

    pub fn is_black(&self) -> bool {
        self.shared.lock().map(|s| s.black).unwrap_or(false)
    }

    pub fn add_to_service(&mut self) {
        if let Some(p) = self.sel_passage() {
            let label = self.passage_label(&p);
            if self.s.service.iter().any(|i| i.passage == p) {
                self.toast(ToastKind::Info, format!("{label} ya está en la lista"));
            } else {
                self.s.service.push(ServiceItem { passage: p, note: String::new() });
                self.toast(ToastKind::Ok, format!("{label} agregado a la lista del servicio"));
            }
        }
    }

    // ───────────────────────── Salida ─────────────────────────

    pub fn target_monitor(&self) -> Option<usize> {
        if let Some(m) = self.s.output.monitor
            && m < self.monitors.len()
        {
            return Some(m);
        }
        if self.monitors.len() < 2 {
            return None;
        }
        // Automático: la primera pantalla distinta a la del panel de control.
        (0..self.monitors.len()).rev().find(|i| Some(*i) != self.current_monitor)
    }

    pub fn open_output(&mut self) {
        let target = self.target_monitor();
        let fullscreen = self.s.output.fullscreen && target.is_some();
        let mut b = ViewportBuilder::default()
            .with_title("BibleProyector — Salida")
            .with_inner_size([1280.0, 720.0])
            .with_min_inner_size([320.0, 180.0]);
        if let Some(icon) = &self.icon {
            b = b.with_icon(icon.clone());
        }
        if fullscreen && let Some(t) = target {
            b = b.with_monitor(t);
        }
        self.output_builder = Some(b);
        self.output_open = true;
        if let Ok(mut st) = self.shared.lock() {
            st.open = true;
            st.fullscreen = fullscreen;
        }
        if self.s.output.fullscreen && target.is_none() {
            self.toast(
                ToastKind::Info,
                "Solo se detectó una pantalla: la salida se abrió en ventana. Haz doble clic en ella para pantalla completa.",
            );
        }
    }

    pub fn close_output(&mut self) {
        self.output_open = false;
        self.output_builder = None;
        if let Ok(mut st) = self.shared.lock() {
            st.open = false;
        }
    }

    pub fn toggle_output(&mut self) {
        if self.output_open { self.close_output() } else { self.open_output() }
    }

    pub fn toggle_output_fullscreen(&mut self) {
        if !self.output_open {
            return;
        }
        let fs = {
            let Ok(mut st) = self.shared.lock() else { return };
            st.fullscreen = !st.fullscreen;
            st.fullscreen
        };
        let target = if fs { self.target_monitor() } else { None };
        self.ctx.send_viewport_cmd_to(output::output_id(), output::fullscreen_cmd(target, fs));
    }

    pub fn move_output_to(&mut self, monitor: Option<usize>) {
        self.s.output.monitor = monitor;
        if self.output_open {
            let fs = self.shared.lock().map(|s| s.fullscreen).unwrap_or(false);
            if (fs || self.s.output.fullscreen)
                && let Some(t) = self.target_monitor() {
                    if let Ok(mut st) = self.shared.lock() {
                        st.fullscreen = true;
                    }
                    self.ctx.send_viewport_cmd_to(output::output_id(), egui::ViewportCommand::SetMonitor(t));
                }
        }
    }

    fn refresh_monitors(&mut self, frame: &eframe::Frame) {
        if self.monitors_at.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) {
            return;
        }
        self.monitors_at = Some(Instant::now());
        let Some(w) = frame.winit_window() else { return };
        let current = w.current_monitor();
        let mut list = Vec::new();
        self.current_monitor = None;
        for (i, m) in w.available_monitors().enumerate() {
            let sz = m.size();
            let name = m.name().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| format!("Pantalla {}", i + 1));
            let here = current.as_ref() == Some(&m);
            if here {
                self.current_monitor = Some(i);
            }
            list.push(format!("{}. {name} ({}×{}){}", i + 1, sz.width, sz.height, if here { " · panel" } else { "" }));
        }
        self.monitors = list;
    }

    // ───────────────────────── Fondos ─────────────────────────

    pub fn scan_library(&mut self) {
        let mut v: Vec<String> = Vec::new();
        for dir in paths::background_dirs() {
            if let Ok(rd) = std::fs::read_dir(&dir) {
                let mut files: Vec<PathBuf> = rd
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| background::is_image(p) || background::is_video(p))
                    .collect();
                files.sort_by_key(|p| natural_key(p));
                v.extend(files.into_iter().map(|p| p.to_string_lossy().into_owned()));
            }
        }
        for p in &self.s.background.library {
            if Path::new(p).is_file() && !v.contains(p) {
                v.push(p.clone());
            }
        }
        v.dedup();
        self.library = v;
    }

    pub fn remove_from_library(&mut self, path: &str) {
        self.s.background.library.retain(|p| p != path);
        self.library.retain(|p| p != path);
        self.thumbs.remove(path);
    }

    pub fn thumbnail(&mut self, path: &str) -> Option<TextureHandle> {
        match self.thumbs.get(path) {
            Some(Thumb::Ready(t)) => Some(t.clone()),
            Some(_) => None,
            None => {
                self.thumbs.insert(path.to_string(), Thumb::Loading);
                background::request_thumbnail(&self.mailbox, path.to_string());
                None
            }
        }
    }

    fn apply_background(&mut self) {
        let bg = self.s.background.clone();
        if self.bg_applied.as_ref() == Some(&bg) && !self.image_pending {
            return;
        }
        let old = self.bg_applied.clone().unwrap_or_else(|| Background { image: None, video: None, ..bg.clone() });

        // Imagen (con limitador de peticiones mientras se arrastra el desenfoque)
        let want_image = bg.mode == BgMode::Image && bg.image.is_some();
        if want_image {
            let changed = old.image != bg.image || old.blur != bg.blur || old.mode != BgMode::Image || self.image_pending;
            if changed {
                if self.image_req_at.elapsed() > Duration::from_millis(90) {
                    self.image_gen = self.images.request(bg.image.as_deref().unwrap_or_default(), bg.blur);
                    self.image_req_at = Instant::now();
                    self.image_pending = false;
                } else {
                    self.image_pending = true;
                    self.ctx.request_repaint_after(Duration::from_millis(100));
                }
            }
        }

        // Video
        let want_video = bg.mode == BgMode::Video && bg.video.is_some();
        let restart = want_video
            && (self.video.as_ref().map(|v| v.path.as_str()) != bg.video.as_deref()
                || old.video_height != bg.video_height
                || old.video_fps != bg.video_fps
                || old.mode != BgMode::Video);
        if !want_video {
            self.video = None;
        } else if restart {
            self.video = None;
            match VideoPlayer::start(
                &self.ctx,
                bg.video.as_deref().unwrap_or_default(),
                bg.video_height,
                bg.video_fps,
                output::output_id(),
                self.mailbox.clone(),
            ) {
                Ok(v) => self.video = Some(v),
                Err(e) => self.toast(ToastKind::Error, e),
            }
        }

        if let Ok(mut st) = self.shared.lock() {
            st.bg.mode = bg.mode;
            st.bg.color = rgba(bg.color);
            st.bg.grad_a = rgba(bg.grad_a);
            st.bg.grad_b = rgba(bg.grad_b);
            st.bg.angle = bg.grad_angle;
            st.bg.animate = bg.grad_animate;
            st.bg.dim = bg.dim;
            if !want_image {
                st.bg.image = None;
            }
            st.bg.video = self.video.as_ref().map(|v| (v.texture.clone(), v.has_frame.clone()));
        }
        self.ctx.request_repaint_of(output::output_id());
        self.bg_applied = Some(bg);
    }

    fn handle_mail(&mut self) {
        for m in self.mailbox.drain() {
            match m {
                Msg::Image { generation, image } => {
                    if generation == self.image_gen {
                        let tex = self.ctx.load_texture("fondo", image, TextureOptions::LINEAR);
                        if let Ok(mut st) = self.shared.lock() {
                            st.bg.image = Some(tex);
                        }
                        self.ctx.request_repaint_of(output::output_id());
                    }
                }
                Msg::Thumb { path, image } => {
                    let tex = self.ctx.load_texture(format!("mini:{path}"), image, TextureOptions::LINEAR);
                    self.thumbs.insert(path, Thumb::Ready(tex));
                }
                Msg::ThumbFailed { path } => {
                    self.thumbs.insert(path, Thumb::Failed);
                }
                Msg::Error(e) => self.toast(ToastKind::Error, e),
            }
        }
    }

    fn handle_async(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                AsyncMsg::Picked(Pick::BibleJson, p) => self.import_bible(p),
                AsyncMsg::Picked(what, p) => self.use_background_file(what, p),
                AsyncMsg::Imported(res) => {
                    self.importing = false;
                    match res {
                        Ok(path) => {
                            self.discover_bibles();
                            if self.open_bible(&path) {
                                let name = self.bible.as_ref().map(|b| b.meta.title.clone()).unwrap_or_default();
                                self.toast(ToastKind::Ok, format!("Biblia importada: {name}"));
                            }
                        }
                        Err(e) => self.toast(ToastKind::Error, e),
                    }
                }
            }
        }
    }

    fn handle_output_requests(&mut self) {
        let reqs = self.shared.lock().map(|mut s| std::mem::take(&mut s.requests)).unwrap_or_default();
        for r in reqs {
            match r {
                OutputRequest::Next => self.step(1),
                OutputRequest::Prev => self.step(-1),
                OutputRequest::ToggleBlack => self.toggle_black(),
                OutputRequest::Clear => self.clear_live(),
                OutputRequest::Close => self.close_output(),
                OutputRequest::ToggleFullscreen => self.toggle_output_fullscreen(),
            }
        }
    }

    // ───────────────────────── Búsqueda ─────────────────────────

    fn update_search(&mut self) {
        if self.search != self.search_seen {
            self.search_seen = self.search.clone();
            if !self.search.is_empty() {
                self.s.right_tab = 3; // cerrar ajustes para mostrar resultados
            }
            self.search_ref = self.bible.as_ref().and_then(|b| reference::parse(&self.search, &b.books));
            self.ref_snippet = self.ref_text_preview().unwrap_or_default();
            self.hit_sel = 0;
            let words = self.search.trim().chars().count() >= 3;
            if words && self.search_ref.is_none_or(|r| r.chapter.is_none()) {
                self.search_due = Some(Instant::now() + Duration::from_millis(140));
            } else {
                self.hits.clear();
                self.search_due = None;
            }
        }
        if let Some(due) = self.search_due {
            let now = Instant::now();
            if now >= due {
                self.search_due = None;
                if let Some(b) = &self.bible {
                    match b.search(&self.search, 300) {
                        Ok(h) => self.hits = h,
                        Err(e) => {
                            self.hits.clear();
                            log::warn!("{e}");
                        }
                    }
                }
            } else {
                self.ctx.request_repaint_after(due - now);
            }
        }
    }

    fn ref_text_preview(&self) -> Option<String> {
        let r = self.search_ref?;
        let bible = self.bible.as_ref()?;
        let ch = bible.chapter(r.book, r.chapter.unwrap_or(1)).ok()?;
        let from = r.verse.unwrap_or(1);
        let to = r.verse_end.unwrap_or(from);
        let t: Vec<&str> = ch.verses.iter().filter(|v| v.end >= from && v.number <= to).map(|v| v.text.as_str()).collect();
        Some(t.join(" ").replace('\n', " "))
    }

    pub fn searching(&self) -> bool {
        !self.search.trim().is_empty()
    }

    /// Enter en el buscador: ir a la cita (o al resultado elegido).
    pub fn activate_search(&mut self, project_now: bool) {
        if let Some(r) = self.search_ref.filter(|r| r.chapter.is_some() || self.hits.is_empty()) {
            self.goto(r.book, r.chapter.unwrap_or(1), r.verse, r.verse_end);
        } else if let Some(h) = self.hits.get(self.hit_sel).cloned() {
            self.goto(h.book, h.chapter, Some(h.verse), None);
        } else {
            return;
        }
        self.search.clear();
        if project_now {
            self.project_selection();
        }
    }

    pub fn select_hit(&mut self, i: usize) {
        if let Some(h) = self.hits.get(i).cloned() {
            self.hit_sel = i;
            self.goto(h.book, h.chapter, Some(h.verse), None);
        }
    }

    // ───────────────────────── Teclado ─────────────────────────

    fn handle_keys(&mut self, ctx: &Context) {
        let pressed = |k: Key, m: Modifiers| ctx.input_mut(|i| i.consume_key(m, k));
        if pressed(Key::F1, Modifiers::NONE) {
            self.show_help = !self.show_help;
        }
        if pressed(Key::F5, Modifiers::NONE) {
            self.toggle_output();
        }
        if pressed(Key::F8, Modifiers::NONE) || pressed(Key::B, Modifiers::COMMAND) {
            self.toggle_black();
        }
        if pressed(Key::F11, Modifiers::NONE) {
            self.toggle_output_fullscreen();
        }
        if pressed(Key::F, Modifiers::COMMAND) || pressed(Key::F3, Modifiers::NONE) || pressed(Key::L, Modifiers::COMMAND) {
            self.focus_search = true;
        }
        if ctx.text_edit_focused() || self.show_help {
            return;
        }
        // Un botón con foco no debe "robar" las flechas/Enter de la proyección.
        let nav = ctx.input(|i| {
            [Key::ArrowDown, Key::ArrowUp, Key::ArrowLeft, Key::ArrowRight, Key::Enter, Key::Space, Key::PageDown, Key::PageUp]
                .iter()
                .any(|k| i.key_pressed(*k))
        });
        if nav && let Some(id) = ctx.memory(|m| m.focused()) {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
        if pressed(Key::ArrowDown, Modifiers::SHIFT) {
            self.move_sel(1, true);
        }
        if pressed(Key::ArrowUp, Modifiers::SHIFT) {
            self.move_sel(-1, true);
        }
        if pressed(Key::ArrowDown, Modifiers::NONE) {
            self.move_sel(1, false);
        }
        if pressed(Key::ArrowUp, Modifiers::NONE) {
            self.move_sel(-1, false);
        }
        if pressed(Key::Home, Modifiers::NONE) {
            self.select(0, false);
        }
        if pressed(Key::End, Modifiers::NONE) {
            self.select(usize::MAX, false);
        }
        if pressed(Key::Enter, Modifiers::NONE) || pressed(Key::Space, Modifiers::NONE) {
            self.project_selection();
        }
        if pressed(Key::ArrowRight, Modifiers::COMMAND) {
            self.chapter_step(1);
        }
        if pressed(Key::ArrowLeft, Modifiers::COMMAND) {
            self.chapter_step(-1);
        }
        if pressed(Key::ArrowRight, Modifiers::NONE) || pressed(Key::PageDown, Modifiers::NONE) {
            self.step(1);
        }
        if pressed(Key::ArrowLeft, Modifiers::NONE) || pressed(Key::PageUp, Modifiers::NONE) {
            self.step(-1);
        }
        if pressed(Key::Escape, Modifiers::NONE) {
            self.clear_live();
        }
        if pressed(Key::D, Modifiers::COMMAND) {
            self.add_to_service();
        }
        // Escribir en cualquier momento empieza una búsqueda.
        let typed: String = ctx.input_mut(|i| {
            let mut t = String::new();
            if i.modifiers.command || i.modifiers.alt {
                return t;
            }
            i.events.retain(|e| match e {
                Event::Text(s) if s.chars().any(|c| c.is_alphanumeric()) => {
                    t.push_str(s);
                    false
                }
                _ => true,
            });
            t
        });
        if !typed.is_empty() {
            self.search = typed;
            self.focus_search = true;
            self.search_cursor_end = true;
        }
    }

    fn sync_style(&mut self, ctx: &Context) {
        if self.dark_applied != Some(self.s.dark) {
            theme::apply(ctx, self.s.dark);
            self.dark_applied = Some(self.s.dark);
        }
        // Cargar fuentes del sistema si el estilo las usa.
        let (f1, f2) = (self.s.style.font.clone(), self.s.style.ref_font.clone());
        for f in [f1, f2] {
            if !f.is_empty() && !self.fonts.is_loaded(&f) {
                self.fonts.ensure(ctx, &f);
            }
        }
        if let Ok(mut st) = self.shared.lock()
            && st.style != self.s.style
        {
            st.style = self.s.style.clone();
            ctx.request_repaint_of(output::output_id());
        }
    }
}

fn natural_key(p: &Path) -> (u64, String) {
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let n = stem.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(u64::MAX);
    (n, stem.to_lowercase())
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.refresh_monitors(frame);
        self.handle_async();
        self.handle_mail();
        self.handle_output_requests();
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        for p in dropped {
            self.handle_dropped(p);
        }
        self.handle_keys(&ctx);
        self.update_search();
        self.sync_style(&ctx);
        self.apply_background();

        self.draw(ui);

        if self.output_open
            && let Some(b) = self.output_builder.clone()
        {
            output::show_output_window(&ctx, self.shared.clone(), b);
        }
        // Mantener vivas las animaciones del monitor "En vivo".
        let anim = self.shared.lock().map(|s| s.is_animating()).unwrap_or(false);
        if anim {
            ctx.request_repaint_after(Duration::from_millis(33));
            ctx.request_repaint_of(output::output_id());
        }
        if self.ffmpeg_ok.is_none() {
            self.ffmpeg_ok = background::ffmpeg_known();
        }
        self.s.ui_zoom = ctx.zoom_factor();
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, SETTINGS_KEY, &self.s);
    }

    fn auto_save_interval(&self) -> Duration {
        Duration::from_secs(20)
    }
}
