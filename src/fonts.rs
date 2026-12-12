//! Fuentes: incluidas en el ejecutable (licencia OFL) y fuentes del sistema
//! (Georgia, Arial, etc.), que se buscan en segundo plano y se cargan solo al elegirlas.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use egui::{FontData, FontDefinitions, FontFamily};

macro_rules! font {
    ($f:literal) => {
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/fonts/", $f))
    };
}

/// Fuentes de proyección incluidas.
pub const BUNDLED: &[(&str, &[u8])] = &[
    ("Crimson Text", font!("CrimsonText-Regular.ttf")),
    ("Crimson Text Bold", font!("CrimsonText-Bold.ttf")),
    ("Liberation Serif", font!("LiberationSerif-Regular.ttf")),
    ("Liberation Serif Bold", font!("LiberationSerif-Bold.ttf")),
    ("Fira Sans", font!("FiraSans-Regular.ttf")),
    ("Fira Sans SemiBold", font!("FiraSans-SemiBold.ttf")),
    ("Fira Sans Bold", font!("FiraSans-Bold.ttf")),
    ("Poppins", font!("Poppins-Regular.ttf")),
    ("Poppins Medium", font!("Poppins-Medium.ttf")),
    ("Poppins Bold", font!("Poppins-Bold.ttf")),
    ("Liberation Sans", font!("LiberationSans-Regular.ttf")),
    ("Liberation Sans Bold", font!("LiberationSans-Bold.ttf")),
    ("Anton", font!("Anton-Regular.ttf")),
];

const UI_MEDIUM: &[u8] = font!("FiraSans-Medium.ttf");
pub const DEFAULT_FONT: &str = "Fira Sans";
/// Familia para títulos de la interfaz.
pub const UI_HEADING: &str = "ui-medium";

#[derive(Default)]
struct SystemScan {
    done: bool,
    db: Option<fontdb::Database>,
    families: Vec<String>,
}

pub struct FontManager {
    system: Arc<Mutex<SystemScan>>,
    loaded: BTreeMap<String, FontData>,
    failed: Vec<String>,
}

impl FontManager {
    pub fn new(ctx: &egui::Context) -> Self {
        let system = Arc::new(Mutex::new(SystemScan::default()));
        let s2 = system.clone();
        let ctx2 = ctx.clone();
        std::thread::Builder::new()
            .name("fuentes-sistema".into())
            .spawn(move || {
                let mut db = fontdb::Database::new();
                db.load_system_fonts();
                let mut fam: Vec<String> = db
                    .faces()
                    .filter(|f| f.style == fontdb::Style::Normal)
                    .filter_map(|f| f.families.first().map(|(n, _)| n.clone()))
                    .filter(|n| !n.starts_with('.') && !BUNDLED.iter().any(|(b, _)| b == n))
                    .collect();
                fam.sort_by_key(|a| a.to_lowercase());
                fam.dedup();
                if let Ok(mut s) = s2.lock() {
                    s.db = Some(db);
                    s.families = fam;
                    s.done = true;
                }
                ctx2.request_repaint();
            })
            .ok();
        let me = Self { system, loaded: BTreeMap::new(), failed: Vec::new() };
        ctx.set_fonts(me.definitions());
        me
    }

    pub fn definitions(&self) -> FontDefinitions {
        let mut defs = FontDefinitions::default();
        let fallback: Vec<String> = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();

        for (name, bytes) in BUNDLED {
            defs.font_data.insert((*name).to_string(), Arc::new(FontData::from_static(bytes)));
        }
        defs.font_data.insert(UI_HEADING.into(), Arc::new(FontData::from_static(UI_MEDIUM)));
        for (name, data) in &self.loaded {
            defs.font_data.insert(format!("sys:{name}"), Arc::new(data.clone()));
        }

        // Íconos Phosphor disponibles en todas las familias (después de la fuente principal).
        egui_phosphor::add_to_fonts(&mut defs, egui_phosphor::Variant::Regular);
        let chain = |first: String| -> Vec<String> {
            let mut v = vec![first, "phosphor".to_string(), DEFAULT_FONT.to_string()];
            v.extend(fallback.iter().cloned());
            v.dedup();
            v
        };
        // Interfaz: Fira Sans + íconos Phosphor
        defs.families.insert(FontFamily::Proportional, chain(DEFAULT_FONT.into()));
        defs.families.insert(FontFamily::Name(UI_HEADING.into()), chain(UI_HEADING.into()));
        for (name, _) in BUNDLED {
            defs.families.insert(FontFamily::Name((*name).into()), chain((*name).into()));
        }
        for name in self.loaded.keys() {
            defs.families.insert(FontFamily::Name(name.as_str().into()), chain(format!("sys:{name}")));
        }
        defs
    }

    pub fn system_ready(&self) -> bool {
        self.system.lock().map(|s| s.done).unwrap_or(true)
    }

    pub fn system_families(&self) -> Vec<String> {
        self.system.lock().map(|s| s.families.clone()).unwrap_or_default()
    }

    pub fn is_bundled(name: &str) -> bool {
        BUNDLED.iter().any(|(n, _)| *n == name)
    }

    pub fn is_loaded(&self, name: &str) -> bool {
        Self::is_bundled(name) || self.loaded.contains_key(name)
    }

    /// Asegura que la fuente `name` esté disponible. Devuelve `false` si aún no
    /// se puede (escaneo del sistema en curso) o si no existe.
    pub fn ensure(&mut self, ctx: &egui::Context, name: &str) -> bool {
        if name.is_empty() || self.is_loaded(name) {
            return true;
        }
        if self.failed.iter().any(|f| f == name) {
            return false;
        }
        let Ok(scan) = self.system.lock() else { return false };
        if !scan.done {
            return false;
        }
        let Some(db) = scan.db.as_ref() else { return false };
        let query = fontdb::Query {
            families: &[fontdb::Family::Name(name)],
            weight: fontdb::Weight::NORMAL,
            stretch: fontdb::Stretch::Normal,
            style: fontdb::Style::Normal,
        };
        let data = db
            .query(&query)
            .and_then(|id| db.with_face_data(id, |bytes, index| (bytes.to_vec(), index)));
        drop(scan);
        match data {
            Some((bytes, index)) => {
                let mut fd = FontData::from_owned(bytes);
                fd.index = index;
                self.loaded.insert(name.to_string(), fd);
                ctx.set_fonts(self.definitions());
                true
            }
            None => {
                self.failed.push(name.to_string());
                false
            }
        }
    }
}

/// Familia segura para dibujar: si la fuente aún no está registrada, usa la predeterminada.
pub fn family_for(ctx: &egui::Context, name: &str) -> FontFamily {
    let fam = FontFamily::Name(name.into());
    if !name.is_empty() && ctx.fonts(|f| f.definitions().families.contains_key(&fam)) {
        fam
    } else {
        FontFamily::Name(DEFAULT_FONT.into())
    }
}
