//! Configuración persistente (se guarda sola al cerrar y cada pocos segundos).

use serde::{Deserialize, Serialize};

use crate::reference::Passage;

pub type Rgba = [u8; 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextAlign {
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VAlign {
    Top,
    Center,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RefPosition {
    /// Debajo del texto, alineada igual que el texto.
    BelowText,
    /// Esquina inferior derecha de la pantalla.
    BottomRight,
    /// Arriba del texto.
    AboveText,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayoutMode {
    /// Texto grande en toda la pantalla (proyector).
    Full,
    /// Franja en el tercio inferior (transmisiones / OBS).
    LowerThird,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Transition {
    None,
    Fade,
    Rise,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextStyle {
    pub font: String,
    /// Tamaño máximo en px (referido a una pantalla de 1080 px de alto).
    pub max_size: f32,
    /// Tamaño mínimo al que puede reducirse un texto largo.
    pub min_size: f32,
    pub color: Rgba,
    pub align: TextAlign,
    pub valign: VAlign,
    pub line_height: f32,
    pub shadow: bool,
    pub outline: f32,
    pub outline_color: Rgba,
    /// Margen en % del ancho de la pantalla.
    pub margin: f32,
    pub keep_line_breaks: bool,
    pub verse_numbers: bool,
    pub uppercase: bool,

    pub ref_show: bool,
    pub ref_position: RefPosition,
    pub ref_scale: f32,
    pub ref_italic: bool,
    pub ref_version: bool,
    pub ref_color: Rgba,
    pub ref_font: String,

    pub layout: LayoutMode,
    pub lower_bar: Rgba,

    pub transition: Transition,
    pub transition_ms: u32,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            font: "Crimson Text".into(),
            max_size: 104.0,
            min_size: 38.0,
            color: [255, 255, 255, 255],
            align: TextAlign::Center,
            valign: VAlign::Center,
            line_height: 1.22,
            shadow: true,
            outline: 0.0,
            outline_color: [0, 0, 0, 255],
            margin: 7.0,
            keep_line_breaks: false,
            verse_numbers: true,
            uppercase: false,
            ref_show: true,
            ref_position: RefPosition::BelowText,
            ref_scale: 0.55,
            ref_italic: true,
            ref_version: true,
            ref_color: [230, 230, 230, 255],
            ref_font: String::new(),
            layout: LayoutMode::Full,
            lower_bar: [8, 10, 16, 200],
            transition: Transition::Fade,
            transition_ms: 350,
        }
    }
}

impl TextStyle {
    pub fn preset(name: &str) -> Option<Self> {
        let d = Self::default();
        Some(match name {
            "Clásico" => d,
            "Moderno" => Self {
                font: "Poppins Medium".into(),
                max_size: 78.0,
                line_height: 1.3,
                ref_font: "Poppins".into(),
                ref_italic: false,
                ref_scale: 0.5,
                transition: Transition::Rise,
                ..d
            },
            "Alto contraste" => Self {
                font: "Fira Sans SemiBold".into(),
                max_size: 92.0,
                min_size: 40.0,
                outline: 3.0,
                shadow: true,
                ref_italic: false,
                color: [255, 255, 255, 255],
                ref_color: [255, 214, 102, 255],
                ..d
            },
            "Transmisión" => Self {
                font: "Fira Sans".into(),
                max_size: 46.0,
                min_size: 26.0,
                align: TextAlign::Left,
                layout: LayoutMode::LowerThird,
                ref_position: RefPosition::AboveText,
                ref_italic: false,
                ref_scale: 0.62,
                ref_color: [255, 214, 102, 255],
                ref_font: "Fira Sans SemiBold".into(),
                margin: 5.0,
                shadow: false,
                ..d
            },
            _ => return None,
        })
    }
}

pub const PRESETS: &[&str] = &["Clásico", "Moderno", "Alto contraste", "Transmisión"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BgMode {
    Color,
    Gradient,
    Image,
    Video,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Background {
    pub mode: BgMode,
    pub color: Rgba,
    pub grad_a: Rgba,
    pub grad_b: Rgba,
    pub grad_angle: f32,
    pub grad_animate: bool,
    pub image: Option<String>,
    pub video: Option<String>,
    /// 0–20
    pub blur: u8,
    /// Oscurecer 0.0–0.9
    pub dim: f32,
    /// Alto en px al que se decodifica el video (menos = menos CPU).
    pub video_height: u32,
    pub video_fps: u32,
    /// Fondos agregados por el usuario (rutas).
    pub library: Vec<String>,
}

impl Default for Background {
    fn default() -> Self {
        Self {
            mode: BgMode::Gradient,
            color: [12, 14, 22, 255],
            grad_a: [18, 32, 64, 255],
            grad_b: [6, 8, 16, 255],
            grad_angle: 135.0,
            grad_animate: false,
            image: None,
            video: None,
            blur: 0,
            dim: 0.25,
            video_height: 720,
            video_fps: 30,
            library: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OutputCfg {
    /// Índice de monitor para pantalla completa. `None` = automático (el último).
    pub monitor: Option<usize>,
    pub fullscreen: bool,
}

impl Default for OutputCfg {
    fn default() -> Self {
        Self { monitor: None, fullscreen: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ServiceItem {
    pub passage: Passage,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub style: TextStyle,
    pub background: Background,
    pub output: OutputCfg,
    pub bible: Option<String>,
    pub ui_zoom: f32,
    pub dark: bool,
    pub history: Vec<Passage>,
    pub service: Vec<ServiceItem>,
    pub last: Option<Passage>,
    pub left_tab: u8,
    pub right_tab: u8,
    pub seen_help: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            style: TextStyle::default(),
            background: Background::default(),
            output: OutputCfg::default(),
            bible: None,
            ui_zoom: 1.0,
            dark: true,
            history: Vec::new(),
            service: Vec::new(),
            last: None,
            left_tab: 0,
            right_tab: 3,
            seen_help: false,
        }
    }
}

pub fn rgba(c: Rgba) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

