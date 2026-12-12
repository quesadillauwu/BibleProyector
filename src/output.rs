//! Escena de proyección: fondo + texto auto-ajustado + transiciones.
//!
//! La misma función dibuja la ventana de salida (proyector) y los monitores
//! "Vista previa" / "En vivo" del panel de control, así lo que ves es lo que sale.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use egui::{
    Align, Color32, Context, CursorIcon, FontId, Galley, Key, Mesh, Painter, Pos2, Rect, Sense, TextureHandle, Vec2,
    ViewportBuilder, ViewportCommand, ViewportId, pos2,
    epaint::TextShape,
    text::{LayoutJob, TextFormat},
    vec2,
};

use crate::{
    fonts,
    settings::{BgMode, LayoutMode, RefPosition, TextAlign, TextStyle, Transition, VAlign, rgba},
};

pub fn output_id() -> ViewportId {
    ViewportId::from_hash_of("bibleproyector-salida")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub number: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slide {
    pub segments: Vec<Segment>,
    pub reference: String,
    pub version: String,
    pub key: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputRequest {
    Next,
    Prev,
    ToggleBlack,
    Clear,
    Close,
    ToggleFullscreen,
}

pub struct BgVisual {
    pub mode: BgMode,
    pub color: Color32,
    pub grad_a: Color32,
    pub grad_b: Color32,
    pub angle: f32,
    pub animate: bool,
    pub dim: f32,
    pub image: Option<TextureHandle>,
    pub video: Option<(TextureHandle, Arc<AtomicBool>)>,
}

impl Default for BgVisual {
    fn default() -> Self {
        Self {
            mode: BgMode::Color,
            color: Color32::BLACK,
            grad_a: Color32::BLACK,
            grad_b: Color32::BLACK,
            angle: 0.0,
            animate: false,
            dim: 0.0,
            image: None,
            video: None,
        }
    }
}

pub struct OutputState {
    pub style: TextStyle,
    pub bg: BgVisual,
    pub live: Option<Slide>,
    prev: Option<Slide>,
    changed_at: Instant,
    pub black: bool,
    black_at: Instant,
    pub open: bool,
    pub fullscreen: bool,
    pub requests: Vec<OutputRequest>,
    last_pointer_move: Instant,
    fit: HashMap<u64, f32>,
    start: Instant,
}

pub type Shared = Arc<Mutex<OutputState>>;

impl Default for OutputState {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            style: TextStyle::default(),
            bg: BgVisual::default(),
            live: None,
            prev: None,
            changed_at: now,
            black: false,
            black_at: now,
            open: false,
            fullscreen: false,
            requests: Vec::new(),
            last_pointer_move: now,
            fit: HashMap::new(),
            start: now,
        }
    }
}

impl OutputState {
    pub fn set_live(&mut self, slide: Option<Slide>) {
        if self.live == slide {
            return;
        }
        // Si había una transición a medias, se parte de lo que se ve ahora.
        self.prev = self.live.take();
        self.live = slide;
        self.changed_at = Instant::now();
    }

    pub fn set_black(&mut self, black: bool) {
        if self.black != black {
            self.black = black;
            self.black_at = Instant::now();
        }
    }

    pub fn is_animating(&self) -> bool {
        let dur = self.style.transition_ms as f32 / 1000.0;
        self.changed_at.elapsed().as_secs_f32() < dur || self.black_at.elapsed().as_secs_f32() < BLACK_FADE || self.bg.animate_any()
    }
}

impl BgVisual {
    fn animate_any(&self) -> bool {
        self.mode == BgMode::Gradient && self.animate
    }
}

const BLACK_FADE: f32 = 0.35;

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

// ───────────────────────────── Fondo ─────────────────────────────

pub fn paint_background(painter: &Painter, rect: Rect, bg: &BgVisual, time: f64) {
    match bg.mode {
        BgMode::Color => {
            painter.rect_filled(rect, 0.0, bg.color);
        }
        BgMode::Gradient => {
            let angle = bg.angle + if bg.animate { (time * 9.0 % 360.0) as f32 } else { 0.0 };
            gradient(painter, rect, bg.grad_a, bg.grad_b, angle);
        }
        BgMode::Image => match &bg.image {
            Some(tex) => cover(painter, rect, tex),
            None => {
                painter.rect_filled(rect, 0.0, bg.color);
            }
        },
        BgMode::Video => match &bg.video {
            Some((tex, ready)) if ready.load(Ordering::Relaxed) => cover(painter, rect, tex),
            _ => {
                painter.rect_filled(rect, 0.0, Color32::BLACK);
            }
        },
    }
    if bg.dim > 0.0 {
        painter.rect_filled(rect, 0.0, Color32::from_black_alpha((bg.dim.clamp(0.0, 1.0) * 255.0) as u8));
    }
}

pub fn gradient(painter: &Painter, rect: Rect, a: Color32, b: Color32, angle_deg: f32) {
    let (s, c) = angle_deg.to_radians().sin_cos();
    let dir = vec2(c, s);
    let center = rect.center();
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    let proj: Vec<f32> = corners.iter().map(|p| (*p - center).dot(dir)).collect();
    let max = proj.iter().fold(1e-3_f32, |m, p| m.max(p.abs()));
    let mut mesh = Mesh::default();
    for (p, d) in corners.iter().zip(&proj) {
        let t = (d / max + 1.0) * 0.5;
        mesh.colored_vertex(*p, a.lerp_to_gamma(b, t));
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

/// Dibuja la textura cubriendo todo el rectángulo (recorta lo que sobre).
pub fn cover(painter: &Painter, rect: Rect, tex: &TextureHandle) {
    let [w, h] = tex.resolution();
    let ia = w as f32 / h.max(1) as f32;
    let ra = rect.width() / rect.height().max(1.0);
    let uv = if ia > ra {
        let uw = ra / ia;
        Rect::from_min_max(pos2((1.0 - uw) / 2.0, 0.0), pos2((1.0 + uw) / 2.0, 1.0))
    } else {
        let uh = ia / ra;
        Rect::from_min_max(pos2(0.0, (1.0 - uh) / 2.0), pos2(1.0, (1.0 + uh) / 2.0))
    };
    painter.image(tex.id(), rect, uv, Color32::WHITE);
}

// ───────────────────────────── Texto ─────────────────────────────

fn prepared_text(style: &TextStyle, s: &str) -> String {
    let t = if style.keep_line_breaks { s.to_string() } else { s.replace('\n', " ") };
    if style.uppercase { t.to_uppercase() } else { t }
}

fn text_job(slide: &Slide, style: &TextStyle, family: &egui::FontFamily, px: f32, wrap: f32) -> LayoutJob {
    let color = rgba(style.color);
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    job.halign = match style.align {
        TextAlign::Left | TextAlign::Justify => Align::LEFT,
        TextAlign::Center => Align::Center,
        TextAlign::Right => Align::RIGHT,
    };
    job.justify = style.align == TextAlign::Justify;
    let fmt = TextFormat {
        font_id: FontId::new(px, family.clone()),
        color,
        line_height: Some(px * style.line_height),
        ..Default::default()
    };
    let num_fmt = TextFormat {
        font_id: FontId::new(px * 0.5, family.clone()),
        color: color.gamma_multiply(0.72),
        line_height: Some(px * style.line_height),
        valign: Align::TOP,
        ..Default::default()
    };
    let numbers = style.verse_numbers && slide.segments.len() > 1;
    for (i, seg) in slide.segments.iter().enumerate() {
        if i > 0 {
            job.append(if style.keep_line_breaks { "\n" } else { " " }, 0.0, fmt.clone());
        }
        if numbers && !seg.number.is_empty() {
            job.append(&seg.number, 0.0, num_fmt.clone());
            job.append("\u{2009}", 0.0, fmt.clone());
        }
        job.append(&prepared_text(style, &seg.text), 0.0, fmt.clone());
    }
    job
}

fn ref_text(slide: &Slide, style: &TextStyle) -> String {
    let mut r = slide.reference.clone();
    if style.ref_version && !slide.version.is_empty() {
        r.push_str(" · ");
        r.push_str(&slide.version);
    }
    if style.uppercase { r.to_uppercase() } else { r }
}

fn ref_job(text: &str, style: &TextStyle, family: &egui::FontFamily, px: f32, wrap: f32) -> LayoutJob {
    let mut job = LayoutJob::single_section(
        text.to_string(),
        TextFormat {
            font_id: FontId::new(px, family.clone()),
            color: rgba(style.ref_color),
            italics: style.ref_italic,
            ..Default::default()
        },
    );
    job.wrap.max_width = wrap;
    job
}

fn ref_px(style: &TextStyle, text_px: f32, s: f32) -> f32 {
    (text_px * style.ref_scale).max(14.0 * s).max(6.0)
}

struct Layout {
    area: Rect,
    bar: Option<Rect>,
    ref_corner: bool,
}

fn layout_rects(rect: Rect, style: &TextStyle) -> Layout {
    let mx = rect.width() * style.margin / 100.0;
    let my = rect.height() * style.margin / 100.0 * 0.8;
    match style.layout {
        LayoutMode::Full => {
            let mut area = rect.shrink2(vec2(mx, my));
            let ref_corner = style.ref_show && style.ref_position == RefPosition::BottomRight;
            if ref_corner {
                area.max.y -= ref_px(style, style.max_size, 1.0) * rect.height() / 1080.0 * 1.7;
            }
            Layout { area, bar: None, ref_corner }
        }
        LayoutMode::LowerThird => {
            let pad = rect.height() * 0.045;
            let bar = Rect::from_min_max(pos2(rect.left(), rect.bottom() - rect.height() * 0.30 - pad), pos2(rect.right(), rect.bottom() - pad));
            let area = bar.shrink2(vec2(mx, bar.height() * 0.13));
            Layout { area, bar: Some(bar), ref_corner: false }
        }
    }
}

/// Tamaño de letra máximo que cabe en el área (búsqueda binaria, con caché).
#[allow(clippy::too_many_arguments)]
fn fit_size(
    painter: &Painter,
    slide: &Slide,
    style: &TextStyle,
    family: &egui::FontFamily,
    ref_family: &egui::FontFamily,
    area: Rect,
    s: f32,
    stacked_ref: bool,
    cache: &mut HashMap<u64, f32>,
) -> f32 {
    let mut h = DefaultHasher::new();
    slide.key.hash(&mut h);
    format!("{style:?}{family:?}").hash(&mut h);
    ((area.width() / 2.0) as i32, (area.height() / 2.0) as i32).hash(&mut h);
    let key = h.finish();
    if let Some(v) = cache.get(&key) {
        return *v;
    }
    let min = (style.min_size * s).max(4.0);
    let max = (style.max_size * s).max(min);
    let rtext = ref_text(slide, style);
    let fits = |px: f32| -> bool {
        let g = painter.layout_job(text_job(slide, style, family, px, area.width()));
        let mut total = g.rect.height();
        if g.rect.width() > area.width() + 1.0 {
            return false; // una palabra demasiado larga
        }
        if stacked_ref {
            let rp = ref_px(style, px, s);
            total += rp * 0.6 + painter.layout_job(ref_job(&rtext, style, ref_family, rp, area.width())).rect.height();
        }
        total <= area.height()
    };
    let size = if fits(max) {
        max
    } else {
        let (mut lo, mut hi) = (min, max);
        for _ in 0..8 {
            let mid = (lo + hi) * 0.5;
            if fits(mid) { lo = mid } else { hi = mid }
        }
        lo
    };
    if cache.len() > 400 {
        cache.clear();
    }
    cache.insert(key, size);
    size
}

fn draw_galley(painter: &Painter, origin: Pos2, galley: &Arc<Galley>, color: Color32, alpha: f32, style: &TextStyle, s: f32) {
    if style.shadow {
        for (off, a) in [(vec2(3.0, 4.0), 0.30), (vec2(1.5, 2.0), 0.45)] {
            painter.add(
                TextShape::new(origin + off * s.max(0.35), galley.clone(), Color32::BLACK)
                    .with_override_text_color(Color32::from_black_alpha((a * 255.0) as u8))
                    .with_opacity_factor(alpha),
            );
        }
    }
    if style.outline > 0.0 {
        let r = (style.outline * s).max(0.6);
        let oc = rgba(style.outline_color);
        let n = if r > 2.5 { 16 } else { 8 };
        for i in 0..n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            painter.add(
                TextShape::new(origin + vec2(a.cos(), a.sin()) * r, galley.clone(), oc)
                    .with_override_text_color(oc)
                    .with_opacity_factor(alpha),
            );
        }
    }
    painter.add(TextShape::new(origin, galley.clone(), color).with_opacity_factor(alpha));
}

/// Dibuja un texto (diapositiva) con opacidad `alpha` y desplazamiento vertical `dy`.
#[allow(clippy::too_many_arguments)]
pub fn paint_slide(
    ctx: &Context,
    painter: &Painter,
    rect: Rect,
    style: &TextStyle,
    slide: &Slide,
    alpha: f32,
    dy: f32,
    cache: &mut HashMap<u64, f32>,
) {
    if alpha <= 0.002 || rect.height() < 8.0 {
        return;
    }
    let s = rect.height() / 1080.0;
    let family = fonts::family_for(ctx, &style.font);
    let ref_family = fonts::family_for(ctx, if style.ref_font.is_empty() { &style.font } else { &style.ref_font });
    let lay = layout_rects(rect, style);
    let area = lay.area;
    let show_ref = style.ref_show && !slide.reference.is_empty();
    let stacked = show_ref && !lay.ref_corner;

    if let Some(bar) = lay.bar {
        let c = rgba(style.lower_bar);
        painter.rect_filled(bar, 0.0, c.gamma_multiply(alpha));
        // Línea de acento arriba de la franja
        let accent = rgba(style.ref_color).gamma_multiply(0.9 * alpha);
        painter.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width(), (3.0 * s).max(1.0))), 0.0, accent);
    }

    let px = fit_size(painter, slide, style, &family, &ref_family, area, s, stacked, cache);
    let text_color = rgba(style.color);
    let galley = painter.layout_job(text_job(slide, style, &family, px, area.width()));
    let rtext = ref_text(slide, style);
    let rp = ref_px(style, px, s);
    let rgalley = show_ref.then(|| painter.layout_job(ref_job(&rtext, style, &ref_family, rp, area.width())));
    let gap = rp * 0.6;

    let text_h = galley.rect.height();
    let total = text_h + if stacked { gap + rgalley.as_ref().map_or(0.0, |g| g.rect.height()) } else { 0.0 };
    let valign = if style.layout == LayoutMode::LowerThird { VAlign::Center } else { style.valign };
    let top = match valign {
        VAlign::Top => area.top(),
        VAlign::Center => area.center().y - total / 2.0,
        VAlign::Bottom => area.bottom() - total,
    }
    .max(area.top() - 2.0)
        + dy;

    let x_for = |w: f32, align: TextAlign| -> f32 {
        match align {
            TextAlign::Left | TextAlign::Justify => area.left(),
            TextAlign::Center => area.center().x - w / 2.0,
            TextAlign::Right => area.right() - w,
        }
    };
    let ref_align = match style.align {
        TextAlign::Justify => TextAlign::Right,
        a => a,
    };

    let clip = painter.with_clip_rect(rect);
    let mut text_top = top;
    if let Some(rg) = &rgalley {
        let rw = rg.rect.width();
        let rpos = if lay.ref_corner {
            pos2(area.right() - rw, rect.bottom() - rect.height() * style.margin / 100.0 * 0.8 - rg.rect.height())
        } else if style.ref_position == RefPosition::AboveText {
            text_top = top + rg.rect.height() + gap;
            pos2(x_for(rw, ref_align), top)
        } else {
            pos2(x_for(rw, ref_align), top + text_h + gap)
        };
        let origin = rpos - rg.rect.min.to_vec2() + vec2(0.0, if lay.ref_corner { dy } else { 0.0 });
        let mut rs = style.clone();
        rs.outline = style.outline * 0.6;
        draw_galley(&clip, origin, rg, rgba(style.ref_color), alpha, &rs, s);
    }
    let origin = pos2(x_for(galley.rect.width(), style.align), text_top) - galley.rect.min.to_vec2();
    draw_galley(&clip, origin, &galley, text_color, alpha, style, s);
}

/// Dibuja lo que está "en vivo" con transiciones y pantalla negra.
/// Devuelve `true` si hay una animación en curso.
pub fn paint_live(ctx: &Context, painter: &Painter, rect: Rect, st: &mut OutputState) -> bool {
    let time = st.start.elapsed().as_secs_f64();
    paint_background(painter, rect, &st.bg, time);

    let s = rect.height() / 1080.0;
    let dur = st.style.transition_ms as f32 / 1000.0;
    let t = if st.style.transition == Transition::None || dur <= 0.0 {
        1.0
    } else {
        (st.changed_at.elapsed().as_secs_f32() / dur).min(1.0)
    };
    let rise = st.style.transition == Transition::Rise;
    let style = st.style.clone();
    let (prev, live) = (st.prev.clone(), st.live.clone());
    match (&prev, &live) {
        _ if t >= 1.0 => {
            if let Some(l) = &live {
                paint_slide(ctx, painter, rect, &style, l, 1.0, 0.0, &mut st.fit);
            }
        }
        (Some(p), Some(l)) => {
            if t < 0.5 {
                let a = 1.0 - ease(t * 2.0);
                paint_slide(ctx, painter, rect, &style, p, a, if rise { -(1.0 - a) * 14.0 * s } else { 0.0 }, &mut st.fit);
            } else {
                let a = ease((t - 0.5) * 2.0);
                paint_slide(ctx, painter, rect, &style, l, a, if rise { (1.0 - a) * 24.0 * s } else { 0.0 }, &mut st.fit);
            }
        }
        (None, Some(l)) => {
            let a = ease(t);
            paint_slide(ctx, painter, rect, &style, l, a, if rise { (1.0 - a) * 24.0 * s } else { 0.0 }, &mut st.fit);
        }
        (Some(p), None) => {
            let a = 1.0 - ease(t);
            paint_slide(ctx, painter, rect, &style, p, a, 0.0, &mut st.fit);
        }
        (None, None) => {}
    }
    if t >= 1.0 {
        st.prev = None;
    }

    let bt = (st.black_at.elapsed().as_secs_f32() / BLACK_FADE).min(1.0);
    let black = if st.black { ease(bt) } else { 1.0 - ease(bt) };
    if black > 0.0 {
        painter.rect_filled(rect, 0.0, Color32::from_black_alpha((black * 255.0) as u8));
    }
    st.is_animating()
}

/// Vista previa: fondo actual + texto seleccionado (sin transiciones).
pub fn paint_preview(ctx: &Context, painter: &Painter, rect: Rect, st: &mut OutputState, slide: Option<&Slide>) {
    let time = st.start.elapsed().as_secs_f64();
    paint_background(painter, rect, &st.bg, time);
    if let Some(sl) = slide {
        let style = st.style.clone();
        paint_slide(ctx, painter, rect, &style, sl, 1.0, 0.0, &mut st.fit);
    }
}

// ───────────────────────────── Ventana de salida ─────────────────────────────

pub fn show_output_window(ctx: &Context, shared: Shared, builder: ViewportBuilder) {
    ctx.show_viewport_deferred(output_id(), builder, move |ui, _class| {
        let ctx = ui.ctx().clone();
        let rect = ctx.content_rect();
        let Ok(mut st) = shared.lock() else { return };

        let push = |st: &mut OutputState, r: OutputRequest| {
            st.requests.push(r);
            ctx.request_repaint_of(ViewportId::ROOT);
        };
        if ui.input(|i| i.viewport().close_requested()) {
            push(&mut st, OutputRequest::Close);
        }
        let keys: Vec<OutputRequest> = ui.input(|i| {
            let mut v = Vec::new();
            for (k, r) in [
                (Key::ArrowRight, OutputRequest::Next),
                (Key::ArrowDown, OutputRequest::Next),
                (Key::PageDown, OutputRequest::Next),
                (Key::Space, OutputRequest::Next),
                (Key::ArrowLeft, OutputRequest::Prev),
                (Key::ArrowUp, OutputRequest::Prev),
                (Key::PageUp, OutputRequest::Prev),
                (Key::F8, OutputRequest::ToggleBlack),
                (Key::Escape, OutputRequest::Clear),
                (Key::F11, OutputRequest::ToggleFullscreen),
            ] {
                if i.key_pressed(k) {
                    v.push(r);
                }
            }
            v
        });
        for k in keys {
            push(&mut st, k);
        }

        let resp = ui.interact(rect, ui.scope_id().with("lienzo"), Sense::click());
        if resp.double_clicked() {
            push(&mut st, OutputRequest::ToggleFullscreen);
        }
        // Ocultar el cursor sobre la proyección.
        if ui.input(|i| i.pointer.delta() != Vec2::ZERO) {
            st.last_pointer_move = Instant::now();
        }
        let idle = st.last_pointer_move.elapsed().as_secs_f32();
        if resp.hovered() && idle > 1.5 {
            ctx.set_cursor_icon(CursorIcon::None);
        } else if resp.hovered() {
            ctx.request_repaint_after(std::time::Duration::from_millis(1600));
        }

        let painter = ui.painter_at(rect);
        if paint_live(&ctx, &painter, rect, &mut st) {
            ctx.request_repaint();
        }
    });
}

pub fn fullscreen_cmd(monitor: Option<usize>, fullscreen: bool) -> ViewportCommand {
    match (fullscreen, monitor) {
        (true, Some(i)) => ViewportCommand::SetMonitor(i),
        (true, None) => ViewportCommand::Fullscreen(true),
        (false, _) => ViewportCommand::Fullscreen(false),
    }
}
