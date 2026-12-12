//! Carga de fondos en segundo plano: imágenes (con desenfoque), miniaturas y
//! video en bucle decodificado por `ffmpeg` en un proceso aparte.
//!
//! Nada de esto bloquea la interfaz: el resultado llega por un buzón y la
//! interfaz se repinta cuando está listo.

use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use egui::{ColorImage, TextureHandle, TextureOptions, ViewportId};
use image::{RgbaImage, imageops::FilterType};

pub const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "gif"];
pub const VIDEO_EXT: &[&str] = &["mp4", "mov", "webm", "mkv", "avi", "m4v"];

pub fn is_image(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| IMAGE_EXT.contains(&e.to_lowercase().as_str()))
}
pub fn is_video(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| VIDEO_EXT.contains(&e.to_lowercase().as_str()))
}

pub enum Msg {
    Image { generation: u64, image: ColorImage },
    Thumb { path: String, image: ColorImage },
    ThumbFailed { path: String },
    Error(String),
}

#[derive(Clone)]
pub struct Mailbox {
    inner: Arc<Mutex<Vec<Msg>>>,
    ctx: egui::Context,
}

impl Mailbox {
    pub fn new(ctx: &egui::Context) -> Self {
        Self { inner: Arc::default(), ctx: ctx.clone() }
    }
    pub fn send(&self, m: Msg) {
        if let Ok(mut v) = self.inner.lock() {
            v.push(m);
        }
        self.ctx.request_repaint_of(ViewportId::ROOT);
    }
    pub fn drain(&self) -> Vec<Msg> {
        self.inner.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default()
    }
}

// ───────────────────────────── Imágenes ─────────────────────────────

/// Mantiene la última imagen base decodificada para que mover el control de
/// desenfoque no vuelva a leer el archivo.
type BaseCache = Arc<Mutex<Option<(String, Arc<RgbaImage>)>>>;

pub struct ImageLoader {
    mailbox: Mailbox,
    cache: BaseCache,
    pub generation: u64,
}

impl ImageLoader {
    pub fn new(mailbox: Mailbox) -> Self {
        Self { mailbox, cache: Arc::default(), generation: 0 }
    }

    /// Pide cargar `path` con desenfoque `blur`. Devuelve la generación de la petición.
    pub fn request(&mut self, path: &str, blur: u8) -> u64 {
        self.generation += 1;
        let generation = self.generation;
        let path = path.to_string();
        let mb = self.mailbox.clone();
        let cache = self.cache.clone();
        std::thread::spawn(move || {
            let base = {
                let cached = cache.lock().ok().and_then(|c| c.as_ref().filter(|(p, _)| *p == path).map(|(_, i)| i.clone()));
                match cached {
                    Some(img) => img,
                    None => match decode_base(&path) {
                        Ok(img) => {
                            let img = Arc::new(img);
                            if let Ok(mut c) = cache.lock() {
                                *c = Some((path.clone(), img.clone()));
                            }
                            img
                        }
                        Err(e) => {
                            mb.send(Msg::Error(e));
                            return;
                        }
                    },
                }
            };
            let out = if blur == 0 { (*base).clone() } else { blurred(&base, blur) };
            let size = [out.width() as usize, out.height() as usize];
            mb.send(Msg::Image { generation, image: ColorImage::from_rgba_unmultiplied(size, out.as_raw()) });
        });
        generation
    }
}

fn decode_base(path: &str) -> Result<RgbaImage, String> {
    let img = image::open(path).map_err(|e| format!("No se pudo abrir la imagen: {e}"))?;
    // Reducir a lo necesario para 1080p: menos memoria de video y carga más rápida.
    let (w, h) = (img.width() as f32, img.height() as f32);
    let scale = (1920.0 / w).max(1080.0 / h).min(1.0);
    let img = if scale < 0.98 {
        img.resize_exact((w * scale).round() as u32, (h * scale).round() as u32, FilterType::Triangle)
    } else {
        img
    };
    Ok(img.to_rgba8())
}

/// Desenfoque aproximadamente gaussiano: se trabaja a 1/4 del tamaño con tres
/// pasadas de caja (rapidísimo incluso en equipos modestos); la GPU lo amplía.
fn blurred(src: &RgbaImage, blur: u8) -> RgbaImage {
    let factor = 4;
    let w = (src.width() / factor).max(1);
    let h = (src.height() / factor).max(1);
    let mut small = image::imageops::resize(src, w, h, FilterType::Triangle);
    let radius = (blur as usize * 3 / 4).max(1);
    for _ in 0..3 {
        box_blur(&mut small, radius);
    }
    small
}

fn box_blur(img: &mut RgbaImage, r: usize) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let buf: &mut [u8] = img;
    let mut tmp = vec![0u8; buf.len()];
    // Horizontal y vertical, con bordes repetidos.
    for pass in 0..2 {
        let (outer, inner, stride_o, stride_i) = if pass == 0 { (h, w, w * 4, 4) } else { (w, h, 4, w * 4) };
        let src: &[u8] = if pass == 0 { buf } else { &tmp };
        let mut out = vec![0u8; src.len()];
        let div = (2 * r + 1) as u32;
        for o in 0..outer {
            let base = o * stride_o;
            for c in 0..4 {
                let px = |i: isize| -> u32 {
                    let i = i.clamp(0, inner as isize - 1) as usize;
                    src[base + i * stride_i + c] as u32
                };
                let mut acc: u32 = (-(r as isize)..=r as isize).map(px).sum();
                for i in 0..inner {
                    out[base + i * stride_i + c] = (acc / div) as u8;
                    acc += px(i as isize + r as isize + 1);
                    acc -= px(i as isize - r as isize);
                }
            }
        }
        if pass == 0 {
            tmp = out;
        } else {
            buf.copy_from_slice(&out);
        }
    }
}

// ───────────────────────────── Miniaturas ─────────────────────────────

pub const THUMB_W: u32 = 192;
pub const THUMB_H: u32 = 108;

pub fn request_thumbnail(mb: &Mailbox, path: String) {
    let mb = mb.clone();
    std::thread::spawn(move || {
        let p = Path::new(&path);
        let res = if is_video(p) { video_thumbnail(p) } else { image_thumbnail(p) };
        match res {
            Some(image) => mb.send(Msg::Thumb { path, image }),
            None => mb.send(Msg::ThumbFailed { path }),
        }
    });
}

fn image_thumbnail(p: &Path) -> Option<ColorImage> {
    let img = image::open(p).ok()?;
    let img = img.resize_to_fill(THUMB_W, THUMB_H, FilterType::Triangle).to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([THUMB_W as usize, THUMB_H as usize], img.as_raw()))
}

fn video_thumbnail(p: &Path) -> Option<ColorImage> {
    let ffmpeg = ffmpeg_path()?;
    let filter = format!("scale={THUMB_W}:{THUMB_H}:force_original_aspect_ratio=increase,crop={THUMB_W}:{THUMB_H}");
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-ss", "1", "-i"])
        .arg(p)
        .args(["-frames:v", "1", "-vf", &filter, "-f", "rawvideo", "-pix_fmt", "rgba", "-"]);
    no_window(&mut cmd);
    let out = cmd.output().ok()?;
    let need = (THUMB_W * THUMB_H * 4) as usize;
    (out.stdout.len() >= need).then(|| ColorImage::from_rgba_premultiplied([THUMB_W as usize, THUMB_H as usize], &out.stdout[..need]))
}

// ───────────────────────────── Video ─────────────────────────────

fn no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// Busca `ffmpeg` junto al programa (`ffmpeg.exe`, `ffmpeg/bin/ffmpeg.exe`) o en el PATH.
static FFMPEG: OnceLock<Option<PathBuf>> = OnceLock::new();

/// `None` mientras no se sabe todavía (sin bloquear).
pub fn ffmpeg_known() -> Option<bool> {
    FFMPEG.get().map(Option::is_some)
}

pub fn ffmpeg_path() -> Option<PathBuf> {
    FFMPEG
        .get_or_init(|| {
            let exe = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
            if let Some(dir) = crate::paths::exe_dir() {
                for cand in [dir.join(exe), dir.join("ffmpeg").join(exe), dir.join("ffmpeg").join("bin").join(exe)] {
                    if cand.is_file() {
                        return Some(cand);
                    }
                }
            }
            let mut cmd = Command::new(exe);
            cmd.arg("-version").stdout(Stdio::null()).stderr(Stdio::null());
            no_window(&mut cmd);
            cmd.status().ok().filter(|s| s.success()).map(|_| PathBuf::from(exe))
        })
        .clone()
}

pub struct VideoPlayer {
    pub path: String,
    pub texture: TextureHandle,
    pub has_frame: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
}

impl VideoPlayer {
    pub fn start(
        ctx: &egui::Context,
        path: &str,
        height: u32,
        fps: u32,
        output: ViewportId,
        mailbox: Mailbox,
    ) -> Result<Self, String> {
        let ffmpeg = ffmpeg_path().ok_or(
            "Para fondos de video se necesita FFmpeg: copia ffmpeg.exe junto a BibleProyector (o instálalo en el sistema).",
        )?;
        if !Path::new(path).is_file() {
            return Err(format!("No se encontró el video: {path}"));
        }
        let h = (height.clamp(240, 2160) / 2) * 2;
        let w = ((h as f32 * 16.0 / 9.0).round() as u32 / 2) * 2;
        let fps = fps.clamp(10, 60);
        let filter = format!("fps={fps},scale={w}:{h}:force_original_aspect_ratio=increase:flags=bilinear,crop={w}:{h}");
        let mut cmd = Command::new(&ffmpeg);
        cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-re", "-stream_loop", "-1", "-i"])
            .arg(path)
            .args(["-an", "-sn", "-vf", &filter, "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        no_window(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| format!("No se pudo iniciar FFmpeg: {e}"))?;
        let mut stdout = child.stdout.take().ok_or("FFmpeg sin salida")?;
        let mut stderr = child.stderr.take();

        let texture = ctx.load_texture("video", ColorImage::filled([2, 2], egui::Color32::BLACK), TextureOptions::LINEAR);
        let has_frame = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let child = Arc::new(Mutex::new(Some(child)));

        let (tex2, hf2, stop2, ctx2) = (texture.clone(), has_frame.clone(), stop.clone(), ctx.clone());
        std::thread::Builder::new()
            .name("video".into())
            .spawn(move || {
                let mut tex = tex2;
                let frame_len = (w * h * 4) as usize;
                let mut buf = vec![0u8; frame_len];
                let mut last_root = Instant::now();
                let mut frames = 0u64;
                while !stop2.load(Ordering::Relaxed) {
                    if stdout.read_exact(&mut buf).is_err() {
                        break;
                    }
                    frames += 1;
                    tex.set(ColorImage::from_rgba_premultiplied([w as usize, h as usize], &buf), TextureOptions::LINEAR);
                    hf2.store(true, Ordering::Relaxed);
                    ctx2.request_repaint_of(output);
                    // El monitor "En vivo" del panel se refresca a ~8 fps para ahorrar CPU.
                    if last_root.elapsed() > Duration::from_millis(125) {
                        last_root = Instant::now();
                        ctx2.request_repaint_of(ViewportId::ROOT);
                    }
                }
                if !stop2.load(Ordering::Relaxed) {
                    let mut err = String::new();
                    if let Some(se) = stderr.as_mut() {
                        let _ = se.read_to_string(&mut err);
                    }
                    let msg = if frames == 0 {
                        format!("No se pudo reproducir el video. {}", err.lines().last().unwrap_or(""))
                    } else {
                        "La reproducción del video se detuvo.".to_string()
                    };
                    mailbox.send(Msg::Error(msg));
                }
            })
            .map_err(|e| e.to_string())?;

        Ok(Self { path: path.to_string(), texture, has_frame, stop, child })
    }
}

impl Drop for VideoPlayer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(mut c) = self.child.lock()
            && let Some(mut child) = c.take()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blur_keeps_size_and_smooths() {
        let mut img = RgbaImage::new(64, 32);
        img.put_pixel(32, 16, image::Rgba([255, 255, 255, 255]));
        let b = blurred(&img, 8);
        assert_eq!((b.width(), b.height()), (16, 8));
        box_blur(&mut img, 2);
        assert!(img.get_pixel(32, 16)[0] < 255);
        assert!(img.get_pixel(33, 16)[0] > 0);
    }
}
