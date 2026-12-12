//! Dibujo de la interfaz de control.

use egui::{
    Align, Align2, Button, Color32, ComboBox, CornerRadius, FontId, Frame, Grid, Id, Key, Layout, Margin, Modifiers,
    Order, Rect, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, pos2,
    text::{CCursor, CCursorRange, LayoutJob, TextFormat},
    vec2,
};
use egui_phosphor::regular as ic;

use crate::{
    app::{App, Pick, ToastKind},
    background,
    fonts::{self, FontManager},
    output,
    settings::{BgMode, LayoutMode, PRESETS, RefPosition, TextAlign, TextStyle, Transition, VAlign},
    text::fold,
    theme::{self, Palette, heading_font},
};

// ───────────────────────── Ayudantes ─────────────────────────

fn section(ui: &mut Ui, p: Palette, title: &str) {
    ui.add_space(2.0);
    ui.label(RichText::new(title).size(11.5).color(p.muted).strong());
}

/// Botones segmentados. Devuelve el elemento pulsado (aunque ya estuviera activo).
fn segmented<T: PartialEq + Copy>(ui: &mut Ui, p: Palette, value: &mut T, items: &[(T, &str)]) -> Option<T> {
    let mut clicked = None;
    let n = items.len().max(1) as f32;
    let gap = 4.0;
    let w = ((ui.available_width() - gap * (n - 1.0)) / n).max(40.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (v, label) in items {
            let sel = *value == *v;
            let text = RichText::new(*label).size(13.5).color(if sel { p.accent_text } else { p.text });
            let b = Button::new(text)
                .fill(if sel { p.accent } else { p.card })
                .stroke(Stroke::new(1.0, if sel { p.accent } else { p.border }))
                .corner_radius(CornerRadius::same(6))
                .min_size(vec2(w, 30.0));
            if ui.add(b).clicked() {
                *value = *v;
                clicked = Some(*v);
            }
        }
    });
    clicked
}

fn primary_button(ui: &mut Ui, p: Palette, text: &str, width: f32, enabled: bool) -> egui::Response {
    let b = Button::new(RichText::new(text).size(15.0).strong().color(p.accent_text))
        .fill(if enabled { p.accent } else { p.accent.gamma_multiply(0.35) })
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(7))
        .min_size(vec2(width, 38.0));
    ui.add_enabled(enabled, b)
}

fn key_chip(ui: &mut Ui, p: Palette, key: &str, label: &str) {
    Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(5, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(key).size(11.5).color(p.text));
        });
    ui.label(RichText::new(label).size(11.5).color(p.muted));
    ui.add_space(6.0);
}

fn monitor_frame(ui: &mut Ui, p: Palette, live: bool, active: bool) -> Rect {
    let w = ui.available_width();
    let h = (w * 9.0 / 16.0).round();
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let stroke = if live && active { Stroke::new(2.0, p.live) } else { Stroke::new(1.0, p.border) };
    ui.painter().rect_stroke(rect.expand(1.0), CornerRadius::same(4), stroke, egui::StrokeKind::Outside);
    rect
}

fn highlight_job(marked: &str, p: Palette, size: f32, wrap: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    let normal = TextFormat { font_id: FontId::proportional(size), color: p.text, ..Default::default() };
    let hl = TextFormat {
        font_id: FontId::new(size, egui::FontFamily::Name(fonts::UI_HEADING.into())),
        color: p.accent,
        background: p.accent.gamma_multiply(0.16),
        ..Default::default()
    };
    let mut on = false;
    let mut buf = String::new();
    for c in marked.chars() {
        match c {
            crate::bible::HL_START | crate::bible::HL_END => {
                if !buf.is_empty() {
                    job.append(&buf, 0.0, if on { hl.clone() } else { normal.clone() });
                    buf.clear();
                }
                on = c == crate::bible::HL_START;
            }
            '\n' => buf.push(' '),
            _ => buf.push(c),
        }
    }
    if !buf.is_empty() {
        job.append(&buf, 0.0, if on { hl } else { normal });
    }
    job
}

/// Selector de fuente con filtro (incluidas + del sistema).
fn font_combo(ui: &mut Ui, id: &str, value: &mut String, filter: &mut String, fm: &FontManager, allow_same: bool) {
    let shown = if value.is_empty() { "Igual que el texto".to_string() } else { value.clone() };
    ComboBox::from_id_salt(id).selected_text(shown).width(ui.available_width().min(230.0)).height(380.0).show_ui(ui, |ui| {
        ui.add(TextEdit::singleline(filter).hint_text(format!("{} Filtrar…", ic::MAGNIFYING_GLASS)).desired_width(f32::INFINITY));
        let f = fold(filter);
        if allow_same && f.is_empty() {
            ui.selectable_value(value, String::new(), "Igual que el texto");
        }
        ui.label(RichText::new("INCLUIDAS").size(11.0).weak());
        for (name, _) in fonts::BUNDLED {
            if f.is_empty() || fold(name).contains(&f) {
                let txt = RichText::new(*name).font(FontId::new(16.0, egui::FontFamily::Name((*name).into())));
                ui.selectable_value(value, (*name).to_string(), txt);
            }
        }
        ui.label(RichText::new("DEL SISTEMA").size(11.0).weak());
        if !fm.system_ready() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Buscando fuentes…");
            });
        } else {
            let fams = fm.system_families();
            for (shown, name) in fams.iter().filter(|n| f.is_empty() || fold(n).contains(&f)).enumerate() {
                if shown > 300 {
                    ui.label(RichText::new("… escribe para filtrar").weak());
                    break;
                }
                ui.selectable_value(value, name.clone(), name.as_str());
            }
            if fams.is_empty() {
                ui.label(RichText::new("No se encontraron").weak());
            }
        }
    });
}

impl App {
    pub fn draw(&mut self, ui: &mut Ui) {
        let p = theme::palette(self.s.dark);
        let ctx = ui.ctx().clone();

        egui::Panel::top("barra")
            .frame(Frame::new().fill(p.panel).inner_margin(Margin::symmetric(14, 9)).stroke(Stroke::new(1.0, p.border)))
            .show(ui, |ui| self.top_bar(ui, p));
        egui::Panel::bottom("estado")
            .frame(Frame::new().fill(p.panel).inner_margin(Margin::symmetric(14, 5)).stroke(Stroke::new(1.0, p.border)))
            .show(ui, |ui| self.status_bar(ui, p));
        egui::Panel::left("izquierda")
            .resizable(true)
            .default_size(272.0)
            .min_size(220.0)
            .max_size(440.0)
            .frame(Frame::new().fill(p.panel).inner_margin(Margin::same(12)))
            .show(ui, |ui| self.left_panel(ui, p));
        egui::Panel::right("derecha")
            .resizable(true)
            .default_size(410.0)
            .min_size(330.0)
            .max_size(700.0)
            .frame(Frame::new().fill(p.panel).inner_margin(Margin::same(12)))
            .show(ui, |ui| self.right_panel(ui, p));
        egui::CentralPanel::default()
            .frame(Frame::new().fill(p.bg).inner_margin(Margin::symmetric(18, 12)))
            .show(ui, |ui| self.center(ui, p));

        self.toasts_ui(&ctx, p);
        self.help_ui(&ctx, p);
    }

    // ───────────────────────── Barra superior ─────────────────────────

    fn top_bar(&mut self, ui: &mut Ui, p: Palette) {
        ui.horizontal(|ui| {
            if let Some(logo) = &self.logo {
                ui.add(egui::Image::new((logo.id(), vec2(26.0, 26.0))));
            }
            ui.label(RichText::new("BibleProyector").font(heading_font(17.0)).color(p.text));
            ui.add_space(10.0);

            // Versión
            let current = self.bible.as_ref().map(|b| b.meta.abbreviation.clone()).unwrap_or_else(|| "—".into());
            let mut open_path = None;
            let mut import = false;
            ComboBox::from_id_salt("version")
                .selected_text(RichText::new(format!("{} {current}", ic::BOOKS)).strong())
                .width(120.0)
                .show_ui(ui, |ui| {
                    for (path, meta) in &self.bibles {
                        let sel = self.bible.as_ref().is_some_and(|b| &b.path == path);
                        if ui.selectable_label(sel, format!("{} — {}", meta.abbreviation, meta.title)).clicked() && !sel {
                            open_path = Some(path.clone());
                        }
                    }
                    ui.separator();
                    if ui.button(format!("{} Importar Biblia (JSON)…", ic::FILE_ARROW_UP)).clicked() {
                        import = true;
                    }
                })
                .response
                .on_hover_text("Versión de la Biblia");
            if let Some(pth) = open_path {
                self.open_bible(&pth);
            }
            if import {
                self.pick_file(Pick::BibleJson);
            }

            ui.add_space(6.0);
            let right_w = 330.0;
            let search_w = (ui.available_width() - right_w).clamp(180.0, 720.0);
            self.search_box(ui, p, search_w);

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (txt, fill) = if self.output_open {
                    (format!("{}  Salida activa", ic::BROADCAST), p.live)
                } else {
                    (format!("{}  Activar salida", ic::PROJECTOR_SCREEN), p.accent)
                };
                let b = Button::new(RichText::new(txt).strong().color(Color32::WHITE))
                    .fill(fill)
                    .corner_radius(CornerRadius::same(7))
                    .min_size(vec2(160.0, 34.0));
                if ui.add(b).on_hover_text("Abrir o cerrar la ventana del proyector (F5)").clicked() {
                    self.toggle_output();
                }
                if self.output_open {
                    let fs = self.shared.lock().map(|s| s.fullscreen).unwrap_or(false);
                    let icon = if fs { ic::ARROWS_IN } else { ic::ARROWS_OUT };
                    if ui
                        .add(Button::new(RichText::new(icon).size(17.0)).min_size(vec2(34.0, 34.0)))
                        .on_hover_text("Pantalla completa / ventana (F11 o doble clic en la salida)")
                        .clicked()
                    {
                        self.toggle_output_fullscreen();
                    }
                }
                if self.is_black() {
                    ui.label(RichText::new(format!("{} PANTALLA EN NEGRO", ic::EYE_SLASH)).strong().color(p.warn));
                }
            });
        });
    }

    fn search_box(&mut self, ui: &mut Ui, p: Palette, width: f32) {
        let id = Id::unique("busqueda");
        let focused = ui.memory(|m| m.has_focus(id));
        if focused {
            let (down, up, esc, shift_enter, enter) = ui.input_mut(|i| {
                (
                    i.consume_key(Modifiers::NONE, Key::ArrowDown),
                    i.consume_key(Modifiers::NONE, Key::ArrowUp),
                    i.consume_key(Modifiers::NONE, Key::Escape),
                    i.consume_key(Modifiers::SHIFT, Key::Enter),
                    i.consume_key(Modifiers::NONE, Key::Enter),
                )
            });
            if down && !self.hits.is_empty() {
                let n = (self.hit_sel + 1).min(self.hits.len() - 1);
                self.select_hit(n);
                self.hits_scroll = true;
            }
            if up && !self.hits.is_empty() {
                let n = self.hit_sel.saturating_sub(1);
                self.select_hit(n);
                self.hits_scroll = true;
            }
            if esc {
                self.search.clear();
                ui.memory_mut(|m| m.surrender_focus(id));
            }
            if enter || shift_enter {
                self.activate_search(shift_enter);
                ui.memory_mut(|m| m.surrender_focus(id));
            }
        }
        let stroke = if focused { Stroke::new(1.5, p.accent) } else { Stroke::new(1.0, p.border) };
        Frame::new()
            .fill(ui.visuals().extreme_bg_color)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(10, 4))
            .show(ui, |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(ic::MAGNIFYING_GLASS).size(17.0).color(if focused { p.accent } else { p.muted }));
                    let clear_w = if self.search.is_empty() { 0.0 } else { 26.0 };
                    let te = TextEdit::singleline(&mut self.search)
                        .id(id)
                        .frame(Frame::NONE)
                        .hint_text("Escribe una cita (Jn 3:16, 1 Co 13:4-7, Sal 23) o palabras…")
                        .font(FontId::proportional(15.5))
                        .event_filter(egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, escape: true, tab: false })
                        .desired_width(ui.available_width() - clear_w);
                    let resp = ui.add(te);
                    if self.focus_search {
                        resp.request_focus();
                        self.focus_search = false;
                    }
                    if self.search_cursor_end {
                        self.search_cursor_end = false;
                        if let Some(mut st) = egui::text_edit::TextEditState::load(ui.ctx(), id) {
                            let end = CCursor::new(self.search.chars().count());
                            st.cursor.set_char_range(Some(CCursorRange::one(end)));
                            st.store(ui.ctx(), id);
                        }
                    }
                    if !self.search.is_empty()
                        && ui.add(Button::new(RichText::new(ic::X).color(p.muted)).frame(false)).on_hover_text("Limpiar (Esc)").clicked()
                    {
                        self.search.clear();
                    }
                });
            });
    }

    // ───────────────────────── Barra de estado ─────────────────────────

    fn status_bar(&mut self, ui: &mut Ui, p: Palette) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            key_chip(ui, p, "↑↓", "elegir");
            key_chip(ui, p, "Enter", "proyectar");
            key_chip(ui, p, "←→", "anterior/siguiente en vivo");
            key_chip(ui, p, "Esc", "quitar texto");
            key_chip(ui, p, "F8", "negro");
            key_chip(ui, p, "F5", "salida");
            key_chip(ui, p, "F1", "ayuda");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(b) = &self.bible {
                    let t = if b.meta.copyright.is_empty() { b.meta.title.clone() } else { format!("{} · {}", b.meta.title, b.meta.copyright) };
                    ui.label(RichText::new(t).size(11.5).color(p.muted));
                }
            });
        });
    }

    // ───────────────────────── Panel izquierdo ─────────────────────────

    fn left_panel(&mut self, ui: &mut Ui, p: Palette) {
        let mut tab = self.s.left_tab;
        segmented(
            ui,
            p,
            &mut tab,
            &[
                (0, &format!("{} Libros", ic::BOOK_OPEN)),
                (1, &format!("{} Servicio", ic::LIST_BULLETS)),
                (2, &format!("{} Historial", ic::CLOCK_COUNTER_CLOCKWISE)),
            ],
        );
        self.s.left_tab = tab;
        ui.add_space(6.0);
        match tab {
            1 => self.service_tab(ui, p),
            2 => self.history_tab(ui, p),
            _ => self.books_tab(ui, p),
        }
    }

    fn books_tab(&mut self, ui: &mut Ui, p: Palette) {
        let Some(bible) = &self.bible else {
            ui.label(RichText::new("No hay ninguna Biblia cargada.").color(p.muted));
            return;
        };
        let resp = ui.add(
            TextEdit::singleline(&mut self.book_filter)
                .hint_text(format!("{} Filtrar libros…", ic::FUNNEL))
                .desired_width(f32::INFINITY),
        );
        let f = fold(&self.book_filter);
        let books: Vec<_> = bible.books.iter().filter(|b| f.is_empty() || fold(&b.name).contains(&f)).cloned().collect();
        if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !books.is_empty() {
            self.goto(books[0].number, 1, None, None);
            self.book_filter.clear();
        }
        if books.len() == 1 && !f.is_empty() {
            self.open_book = Some(books[0].number);
        }
        ui.add_space(4.0);
        let mut nav: Option<(u16, u16)> = None;
        let mut toggle: Option<u16> = None;
        ScrollArea::vertical().id_salt("libros").auto_shrink(false).show(ui, |ui| {
            let mut last_ot: Option<bool> = None;
            for b in &books {
                if last_ot != Some(b.old_testament) {
                    last_ot = Some(b.old_testament);
                    ui.add_space(4.0);
                    section(ui, p, if b.old_testament { "ANTIGUO TESTAMENTO" } else { "NUEVO TESTAMENTO" });
                }
                let open = self.open_book == Some(b.number);
                let current = self.book == b.number;
                let w = ui.available_width();
                let (rect, r) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click());
                let bg = if current {
                    p.accent.gamma_multiply(0.18)
                } else if r.hovered() {
                    p.card_hover
                } else {
                    Color32::TRANSPARENT
                };
                ui.painter().rect_filled(rect, CornerRadius::same(5), bg);
                let caret = if open { ic::CARET_DOWN } else { ic::CARET_RIGHT };
                ui.painter().text(
                    rect.left_center() + vec2(8.0, 0.0),
                    Align2::LEFT_CENTER,
                    format!("{caret}  {}", b.name),
                    FontId::proportional(14.5),
                    if current { p.accent } else { p.text },
                );
                ui.painter().text(
                    rect.right_center() - vec2(8.0, 0.0),
                    Align2::RIGHT_CENTER,
                    b.chapters.to_string(),
                    FontId::proportional(12.0),
                    p.muted,
                );
                if r.double_clicked() {
                    nav = Some((b.number, 1));
                } else if r.clicked() {
                    toggle = Some(b.number);
                }
                if open {
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                        for c in 1..=b.chapters {
                            let sel = current && self.chapter == c;
                            let btn = Button::new(RichText::new(c.to_string()).size(13.0).color(if sel { p.accent_text } else { p.text }))
                                .fill(if sel { p.accent } else { p.card })
                                .stroke(Stroke::new(1.0, if sel { p.accent } else { p.border }))
                                .min_size(vec2(36.0, 26.0));
                            if ui.add(btn).clicked() {
                                nav = Some((b.number, c));
                            }
                        }
                    });
                    ui.add_space(6.0);
                }
            }
        });
        if let Some(t) = toggle {
            self.open_book = if self.open_book == Some(t) { None } else { Some(t) };
        }
        if let Some((b, c)) = nav {
            self.goto(b, c, None, None);
        }
    }

    fn passage_row(&self, ui: &mut Ui, p: Palette, label: &str, sub: &str, is_live: bool) -> egui::Response {
        let w = ui.available_width();
        let h = if sub.is_empty() { 30.0 } else { 44.0 };
        let (rect, r) = ui.allocate_exact_size(vec2(w, h), Sense::click());
        let bg = if r.hovered() { p.card_hover } else { p.card };
        ui.painter().rect(rect, CornerRadius::same(6), bg, Stroke::new(1.0, if is_live { p.live } else { p.border }), egui::StrokeKind::Inside);
        let y = if sub.is_empty() { rect.center().y } else { rect.top() + 14.0 };
        let mut x = rect.left() + 10.0;
        if is_live {
            ui.painter().circle_filled(pos2(x + 3.0, y), 4.0, p.live);
            x += 14.0;
        }
        ui.painter().text(pos2(x, y), Align2::LEFT_CENTER, label, FontId::new(14.5, egui::FontFamily::Name(fonts::UI_HEADING.into())), p.text);
        if !sub.is_empty() {
            let max_chars = ((w - 24.0) / 6.6) as usize;
            let s: String = sub.chars().take(max_chars).collect();
            let s = if s.len() < sub.len() { format!("{s}…") } else { s };
            ui.painter().text(pos2(rect.left() + 10.0, rect.top() + 32.0), Align2::LEFT_CENTER, s, FontId::proportional(12.0), p.muted);
        }
        r
    }

    fn service_tab(&mut self, ui: &mut Ui, p: Palette) {
        ui.horizontal(|ui| {
            if ui
                .add_enabled(self.sel.is_some(), Button::new(format!("{} Agregar selección", ic::PLUS)))
                .on_hover_text("Agrega el pasaje seleccionado (Ctrl+D)")
                .clicked()
            {
                self.add_to_service();
            }
            if !self.s.service.is_empty() {
                if self.confirm_clear_service {
                    if ui.button(RichText::new("¿Vaciar? Sí").color(p.live)).clicked() {
                        self.s.service.clear();
                        self.confirm_clear_service = false;
                    }
                    if ui.button("No").clicked() {
                        self.confirm_clear_service = false;
                    }
                } else if ui.button(format!("{} Vaciar", ic::TRASH)).clicked() {
                    self.confirm_clear_service = true;
                }
            }
        });
        ui.add_space(4.0);
        if self.s.service.is_empty() {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(ic::QUEUE).size(34.0).color(p.muted));
                ui.label(RichText::new("Prepara aquí los pasajes del sermón").color(p.text));
                ui.label(
                    RichText::new("Selecciona un versículo (o varios con Shift) y pulsa «Agregar» o Ctrl+D. Durante el servicio, doble clic para proyectar.")
                        .size(12.5)
                        .color(p.muted),
                );
            });
            return;
        }
        let mut action: Option<(usize, u8)> = None; // 0 ir, 1 proyectar, 2 subir, 3 bajar, 4 quitar
        ScrollArea::vertical().id_salt("servicio").auto_shrink(false).show(ui, |ui| {
            for (i, item) in self.s.service.iter().enumerate() {
                let label = format!("{}. {}", i + 1, self.passage_label(&item.passage));
                let snippet = self.slide_for(&item.passage).map(|s| s.segments.iter().map(|g| g.text.as_str()).collect::<Vec<_>>().join(" ")).unwrap_or_default();
                let is_live = self.live.as_ref() == Some(&item.passage);
                let r = self.passage_row(ui, p, &label, &snippet, is_live).on_hover_text("Clic: ver · Doble clic: proyectar");
                if r.double_clicked() {
                    action = Some((i, 1));
                } else if r.clicked() {
                    action = Some((i, 0));
                }
                r.context_menu(|ui| {
                    if ui.button(format!("{} Proyectar", ic::PLAY)).clicked() {
                        action = Some((i, 1));
                    }
                    if ui.button(format!("{} Subir", ic::ARROW_UP)).clicked() {
                        action = Some((i, 2));
                    }
                    if ui.button(format!("{} Bajar", ic::ARROW_DOWN)).clicked() {
                        action = Some((i, 3));
                    }
                    if ui.button(format!("{} Quitar", ic::TRASH)).clicked() {
                        action = Some((i, 4));
                    }
                });
                ui.add_space(2.0);
            }
            ui.label(RichText::new("Clic derecho para ordenar o quitar").size(11.5).color(p.muted));
        });
        if let Some((i, a)) = action {
            let item = self.s.service[i].passage.clone();
            match a {
                0 => self.goto_passage(&item),
                1 => {
                    self.goto_passage(&item);
                    self.project(item);
                }
                2 if i > 0 => self.s.service.swap(i, i - 1),
                3 if i + 1 < self.s.service.len() => self.s.service.swap(i, i + 1),
                4 => {
                    self.s.service.remove(i);
                }
                _ => {}
            }
        }
    }

    fn history_tab(&mut self, ui: &mut Ui, p: Palette) {
        if self.s.history.is_empty() {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(ic::CLOCK_COUNTER_CLOCKWISE).size(34.0).color(p.muted));
                ui.label(RichText::new("Aquí aparecerá lo que proyectes").color(p.muted));
            });
            return;
        }
        if ui.button(format!("{} Borrar historial", ic::TRASH)).clicked() {
            self.s.history.clear();
            return;
        }
        let mut action: Option<(usize, bool)> = None;
        ScrollArea::vertical().id_salt("historial").auto_shrink(false).show(ui, |ui| {
            for (i, h) in self.s.history.iter().enumerate() {
                let label = self.passage_label(h);
                let is_live = self.live.as_ref() == Some(h);
                let r = self.passage_row(ui, p, &label, "", is_live).on_hover_text("Clic: ver · Doble clic: proyectar");
                if r.double_clicked() {
                    action = Some((i, true));
                } else if r.clicked() {
                    action = Some((i, false));
                }
                ui.add_space(2.0);
            }
        });
        if let Some((i, proj)) = action {
            let h = self.s.history[i].clone();
            self.goto_passage(&h);
            if proj {
                self.project(h);
            }
        }
    }

    // ───────────────────────── Centro ─────────────────────────

    fn center(&mut self, ui: &mut Ui, p: Palette) {
        if self.s.right_tab < 3 {
            self.settings_page(ui, p);
        } else if self.bible.is_none() {
            self.onboarding(ui, p);
        } else if self.searching() {
            self.results_view(ui, p);
        } else {
            self.chapter_view(ui, p);
        }
    }

    fn onboarding(&mut self, ui: &mut Ui, p: Palette) {
        ui.add_space(ui.available_height() * 0.2);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(ic::BOOK_OPEN_TEXT).size(56.0).color(p.accent));
            ui.label(RichText::new("Agrega una Biblia para comenzar").font(heading_font(24.0)));
            ui.add_space(4.0);
            ui.label(
                RichText::new("Importa un archivo JSON (formato del proyecto original o lista simple de capítulos).\nSe convertirá una sola vez a SQLite para cargar al instante.")
                    .color(p.muted),
            );
            ui.add_space(12.0);
            if self.importing {
                ui.spinner();
                ui.label("Convirtiendo…");
            } else if primary_button(ui, p, &format!("{}  Importar Biblia (JSON)…", ic::FILE_ARROW_UP), 280.0, true).clicked() {
                self.pick_file(Pick::BibleJson);
            }
            ui.add_space(6.0);
            ui.label(RichText::new("También puedes arrastrar el archivo a esta ventana.").size(12.5).color(p.muted));
        });
    }

    fn chapter_view(&mut self, ui: &mut Ui, p: Palette) {
        let title = self.book_info(self.chap.book).map(|b| format!("{} {}", b.name, self.chap.chapter)).unwrap_or_default();
        ui.horizontal(|ui| {
            if ui.add(Button::new(RichText::new(ic::CARET_LEFT).size(18.0)).min_size(vec2(32.0, 32.0))).on_hover_text("Capítulo anterior (Ctrl+←)").clicked() {
                self.chapter_step(-1);
            }
            ui.label(RichText::new(&title).font(heading_font(26.0)).color(p.text));
            if ui.add(Button::new(RichText::new(ic::CARET_RIGHT).size(18.0)).min_size(vec2(32.0, 32.0))).on_hover_text("Capítulo siguiente (Ctrl+→)").clicked() {
                self.chapter_step(1);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(self.sel.is_some(), Button::new(format!("{} A la lista", ic::LIST_PLUS)))
                    .on_hover_text("Agregar a la lista del servicio (Ctrl+D)")
                    .clicked()
                {
                    self.add_to_service();
                }
                if let Some(sp) = self.sel_passage()
                    && sp.verse_end > sp.verse
                {
                    ui.label(RichText::new(format!("{} versículos seleccionados", self.sel.map(|(a, b)| b - a + 1).unwrap_or(0))).color(p.muted));
                }
            });
        });
        ui.add_space(6.0);

        let live = self.live.clone();
        let live_here = live.as_ref().filter(|l| {
            self.book_info(self.chap.book).is_some_and(|b| b.usfm == l.usfm) && l.chapter == self.chap.chapter
        });
        let sel = self.sel;
        let mut clicked: Option<(usize, bool, bool)> = None;
        let scroll = std::mem::take(&mut self.scroll_sel);
        let center = std::mem::take(&mut self.scroll_center);
        ScrollArea::vertical()
            .id_salt(("capitulo", self.chap.book, self.chap.chapter))
            .auto_shrink(false)
            .show(ui, |ui| {
                let width = ui.available_width() - 6.0;
                for (i, v) in self.chap.verses.iter().enumerate() {
                    for h in self.chap.headings.iter().filter(|h| h.before_verse == v.number) {
                        ui.add_space(if i == 0 { 2.0 } else { 10.0 });
                        let (size, color) = match h.kind {
                            3 => (13.0, p.muted),
                            _ => (14.5, p.accent),
                        };
                        let mut rt = RichText::new(&h.text).size(size).color(color);
                        if h.kind != 3 {
                            rt = rt.font(heading_font(size));
                        } else {
                            rt = rt.italics();
                        }
                        ui.add(egui::Label::new(rt).wrap());
                        ui.add_space(2.0);
                    }
                    let num_w = 40.0;
                    let galley = ui.painter().layout(v.text.clone(), FontId::proportional(16.0), p.text, width - num_w - 18.0);
                    let h = galley.size().y + 14.0;
                    let (rect, r) = ui.allocate_exact_size(vec2(width, h), Sense::click());
                    let selected = sel.is_some_and(|(a, b)| i >= a && i <= b);
                    let is_live = live_here.is_some_and(|l| v.end >= l.verse && v.number <= l.verse_end);
                    let bg = if selected {
                        p.accent.gamma_multiply(0.20)
                    } else if is_live {
                        p.live.gamma_multiply(0.10)
                    } else if r.hovered() {
                        p.card_hover.gamma_multiply(0.8)
                    } else {
                        Color32::TRANSPARENT
                    };
                    ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
                    if is_live {
                        ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(4.0, rect.height())), CornerRadius::same(2), p.live);
                    } else if selected {
                        ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(4.0, rect.height())), CornerRadius::same(2), p.accent);
                    }
                    ui.painter().text(
                        rect.left_top() + vec2(12.0, 8.0),
                        Align2::LEFT_TOP,
                        v.label(),
                        FontId::new(13.5, egui::FontFamily::Name(fonts::UI_HEADING.into())),
                        if is_live { p.live } else if selected { p.accent } else { p.muted },
                    );
                    ui.painter().galley(rect.left_top() + vec2(num_w + 10.0, 7.0), galley, p.text);
                    if scroll && sel.is_some_and(|(a, b)| i == a || (i == b && !center)) {
                        r.scroll_to_me(if center { Some(Align::Center) } else { None });
                    }
                    if r.clicked() || r.double_clicked() {
                        let shift = ui.input(|i| i.modifiers.shift);
                        clicked = Some((i, shift, r.double_clicked()));
                    }
                    r.on_hover_cursor(egui::CursorIcon::PointingHand);
                }
                if self.chap.verses.is_empty() {
                    ui.label(RichText::new("Este capítulo no tiene versículos en esta versión.").color(p.muted));
                }
                ui.add_space(30.0);
            });
        if let Some((i, shift, double)) = clicked {
            self.select(i, shift);
            self.scroll_sel = false;
            if double {
                self.project_selection();
            }
        }
    }

    fn results_view(&mut self, ui: &mut Ui, p: Palette) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Búsqueda").font(heading_font(24.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(format!("{} Cerrar (Esc)", ic::X)).clicked() {
                    self.search.clear();
                }
            });
        });
        ui.add_space(6.0);

        if let Some(r) = self.search_ref {
            let label = self
                .book_info(r.book)
                .map(|b| match r.chapter {
                    Some(c) => crate::reference::format_ref(&b.name, c, r.verse.unwrap_or(0), r.verse_end.unwrap_or(0)),
                    None => b.name.clone(),
                })
                .unwrap_or_default();
            let w = ui.available_width();
            let snippet = if self.ref_snippet.is_empty() {
                None
            } else {
                let mut job = LayoutJob::simple(self.ref_snippet.clone(), FontId::proportional(14.5), p.text, w - 32.0);
                job.wrap.max_rows = 3;
                Some(ui.painter().layout_job(job))
            };
            let extra = snippet.as_ref().map_or(0.0, |g| g.size().y + 8.0);
            let (rect, resp) = ui.allocate_exact_size(vec2(w, 58.0 + extra), Sense::click());
            let fill = if resp.hovered() { p.accent.gamma_multiply(0.28) } else { p.accent.gamma_multiply(0.18) };
            ui.painter().rect(rect, CornerRadius::same(8), fill, Stroke::new(1.0, p.accent), egui::StrokeKind::Inside);
            ui.painter().text(
                rect.left_top() + vec2(16.0, 20.0),
                Align2::LEFT_CENTER,
                format!("{}  Ir a {label}", ic::ARROW_SQUARE_OUT),
                heading_font(17.0),
                p.text,
            );
            if let Some(g) = snippet {
                ui.painter().galley(rect.left_top() + vec2(16.0, 40.0), g, p.text);
            }
            ui.painter().text(
                rect.left_bottom() + vec2(16.0, -16.0),
                Align2::LEFT_CENTER,
                "Enter: ir  ·  Shift+Enter: ir y proyectar",
                FontId::proportional(12.5),
                p.muted,
            );
            if resp.clicked() {
                self.activate_search(false);
                return;
            }
            ui.add_space(8.0);
        }

        let busy = self.searching() && self.hits.is_empty() && self.search.trim().chars().count() >= 3 && self.search_ref.is_none_or(|r| r.chapter.is_none());
        if self.hits.is_empty() {
            if busy {
                ui.label(RichText::new("Sin resultados").color(p.muted));
            } else if self.search_ref.is_none() {
                ui.label(RichText::new("Sigue escribiendo… (mínimo 3 letras)").color(p.muted));
            }
            return;
        }
        ui.label(RichText::new(format!("{} resultados{}", self.hits.len(), if self.hits.len() >= 300 { " (los 300 más relevantes)" } else { "" })).color(p.muted));
        ui.add_space(4.0);
        let mut clicked: Option<(usize, bool)> = None;
        let scroll = std::mem::take(&mut self.hits_scroll);
        let names: Vec<String> = self.hits.iter().map(|h| self.book_info(h.book).map(|b| b.name.clone()).unwrap_or_default()).collect();
        ScrollArea::vertical().id_salt("resultados").auto_shrink(false).show(ui, |ui| {
            let width = ui.available_width() - 6.0;
            for (i, h) in self.hits.iter().enumerate() {
                let job = highlight_job(&h.marked, p, 15.0, width - 24.0);
                let galley = ui.painter().layout_job(job);
                let height = galley.size().y + 40.0;
                let (rect, r) = ui.allocate_exact_size(vec2(width, height), Sense::click());
                let sel = i == self.hit_sel;
                let bg = if sel { p.accent.gamma_multiply(0.18) } else if r.hovered() { p.card_hover } else { p.card };
                ui.painter().rect(rect, CornerRadius::same(7), bg, Stroke::new(1.0, if sel { p.accent } else { p.border }), egui::StrokeKind::Inside);
                ui.painter().text(
                    rect.left_top() + vec2(12.0, 9.0),
                    Align2::LEFT_TOP,
                    format!("{} {}:{}", names[i], h.chapter, h.verse),
                    FontId::new(14.0, egui::FontFamily::Name(fonts::UI_HEADING.into())),
                    if sel { p.accent } else { p.text },
                );
                ui.painter().galley(rect.left_top() + vec2(12.0, 31.0), galley, p.text);
                if scroll && sel {
                    r.scroll_to_me(None);
                }
                if r.double_clicked() {
                    clicked = Some((i, true));
                } else if r.clicked() {
                    clicked = Some((i, false));
                }
                ui.add_space(4.0);
            }
        });
        if let Some((i, proj)) = clicked {
            self.select_hit(i);
            if proj {
                self.project_selection();
            }
        }
    }

    // ───────────────────────── Panel derecho ─────────────────────────

    fn right_panel(&mut self, ui: &mut Ui, p: Palette) {
        let ctx = ui.ctx().clone();
        // Monitores lo más grandes posible; los ajustes se abren en el área central.
        let full_w = ui.available_width();
        let budget = (ui.available_height() - 300.0).max(150.0);
        let mon_w = (budget / 2.0 * 16.0 / 9.0).min(full_w).min(640.0).floor();
        ui.horizontal(|ui| {
            ui.add_space(((full_w - mon_w) / 2.0).max(0.0));
            ui.vertical(|ui| {
            ui.set_width(mon_w);
            // Vista previa
            ui.horizontal(|ui| {
                section(ui, p, "VISTA PREVIA");
                if let Some(sl) = &self.preview {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(&sl.reference).size(12.5).color(p.text));
                    });
                }
            });
            let rect = monitor_frame(ui, p, false, false);
            if let Ok(mut st) = self.shared.lock() {
                output::paint_preview(&ctx, &ui.painter_at(rect), rect, &mut st, self.preview.as_ref());
            }
            ui.add_space(6.0);
            let already = self.preview.is_some() && self.live.is_some() && self.sel_passage() == self.live;
            let label = if already { format!("{}  En vivo", ic::CHECK) } else { format!("{}  Proyectar   (Enter)", ic::PLAY) };
            if primary_button(ui, p, &label, ui.available_width(), self.preview.is_some() && !already).clicked() {
                self.project_selection();
            }

            ui.add_space(12.0);
            // En vivo
            let has_live = self.live.is_some();
            ui.horizontal(|ui| {
                section(ui, p, "EN VIVO");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (txt, col) = if !self.output_open {
                        (format!("{} Salida cerrada", ic::MONITOR), p.muted)
                    } else if self.is_black() {
                        (format!("{} EN NEGRO", ic::EYE_SLASH), p.warn)
                    } else if has_live {
                        (format!("{} AL AIRE", ic::BROADCAST), p.live)
                    } else {
                        (format!("{} Solo fondo", ic::IMAGE), p.ok)
                    };
                    ui.label(RichText::new(txt).size(12.0).strong().color(col));
                });
            });
            let rect = monitor_frame(ui, p, true, self.output_open && has_live);
            if let Ok(mut st) = self.shared.lock() {
                output::paint_live(&ctx, &ui.painter_at(rect), rect, &mut st);
            }
            ui.add_space(6.0);
            let black = self.is_black();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let w = (ui.available_width() - 12.0) / 4.0;
                let b = |t: String| Button::new(RichText::new(t).size(13.0)).min_size(vec2(w, 32.0));
                if ui.add(b(format!("{} Anterior", ic::CARET_LEFT))).on_hover_text("Versículo anterior (←)").clicked() {
                    self.step(-1);
                }
                if ui.add(b(format!("{} Quitar", ic::BROOM))).on_hover_text("Quitar el texto y dejar el fondo (Esc)").clicked() {
                    self.clear_live();
                }
                let bb = Button::new(RichText::new(format!("{} Negro", ic::EYE_SLASH)).size(13.0).color(if black { Color32::BLACK } else { p.text }))
                    .fill(if black { p.warn } else { p.card })
                    .min_size(vec2(w, 32.0));
                if ui.add(bb).on_hover_text("Pantalla en negro (F8)").clicked() {
                    self.toggle_black();
                }
                if ui.add(b(format!("Siguiente {}", ic::CARET_RIGHT))).on_hover_text("Versículo siguiente (→)").clicked() {
                    self.step(1);
                }
            });

        });
        });
        ui.add_space(12.0);
        section(ui, p, "PERSONALIZAR");
        let mut tab = self.s.right_tab;
        let before = tab;
        let hit = segmented(
            ui,
            p,
            &mut tab,
            &[
                (0, &format!("{} Texto", ic::TEXT_AA)),
                (1, &format!("{} Fondo", ic::IMAGE)),
                (2, &format!("{} Ajustes", ic::GEAR)),
            ],
        );
        // Clic en la pestaña activa: cerrar el panel de ajustes.
        self.s.right_tab = if hit.is_some() && hit == Some(before) { 3 } else { tab };
        if self.s.right_tab >= 3 {
            ui.add_space(2.0);
            ui.label(RichText::new("Los cambios se ven al instante en los monitores y en el proyector.").size(12.0).color(p.muted));
        }
    }

    /// Ajustes en el área central (amplia), mientras los monitores siguen a la vista.
    fn settings_page(&mut self, ui: &mut Ui, p: Palette) {
        let tab = self.s.right_tab;
        ui.horizontal(|ui| {
            let title = match tab {
                1 => "Fondo",
                2 => "Ajustes",
                _ => "Texto en pantalla",
            };
            ui.label(RichText::new(title).font(heading_font(26.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, p, &format!("{}  Listo", ic::CHECK), 110.0, true).clicked() {
                    self.s.right_tab = 3;
                }
            });
        });
        ui.add_space(6.0);
        ScrollArea::vertical().id_salt(("ajustes", tab)).auto_shrink(false).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(620.0));
            Frame::new().inner_margin(Margin { left: 0, right: 12, top: 2, bottom: 24 }).show(ui, |ui| match tab {
                1 => self.background_tab(ui, p),
                2 => self.settings_tab(ui, p),
                _ => self.style_tab(ui, p),
            });
        });
    }

    fn style_tab(&mut self, ui: &mut Ui, p: Palette) {
        section(ui, p, "ESTILOS RÁPIDOS");
        ui.horizontal_wrapped(|ui| {
            for name in PRESETS {
                if ui.button(*name).clicked()
                    && let Some(st) = TextStyle::preset(name)
                {
                    self.s.style = st;
                }
            }
        });
        ui.add_space(6.0);
        let st = &mut self.s.style;
        section(ui, p, "TEXTO");
        Grid::new("estilo").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            ui.label("Fuente");
            font_combo(ui, "fuente", &mut st.font, &mut self.font_filter, &self.fonts, false);
            ui.end_row();
            ui.label("Tamaño máx.");
            ui.add(egui::Slider::new(&mut st.max_size, 30.0..=180.0).suffix(" px").integer());
            ui.end_row();
            ui.label("Tamaño mín.");
            let max = st.max_size;
            ui.add(egui::Slider::new(&mut st.min_size, 14.0..=max).suffix(" px").integer())
                .on_hover_text("Los textos largos se reducen automáticamente hasta este tamaño");
            ui.end_row();
            ui.label("Color");
            ui.horizontal(|ui| {
                ui.color_edit_button_srgba_unmultiplied(&mut st.color);
                ui.label(RichText::new("Contorno").color(p.muted));
                ui.color_edit_button_srgba_unmultiplied(&mut st.outline_color);
            });
            ui.end_row();
            ui.label("Alineación");
            ui.horizontal(|ui| {
                for (v, icon, tip) in [
                    (TextAlign::Left, ic::TEXT_ALIGN_LEFT, "Izquierda"),
                    (TextAlign::Center, ic::TEXT_ALIGN_CENTER, "Centro"),
                    (TextAlign::Right, ic::TEXT_ALIGN_RIGHT, "Derecha"),
                    (TextAlign::Justify, ic::TEXT_ALIGN_JUSTIFY, "Justificado"),
                ] {
                    if ui.add(Button::new(RichText::new(icon).size(16.0)).selected(st.align == v).min_size(vec2(32.0, 28.0))).on_hover_text(tip).clicked() {
                        st.align = v;
                    }
                }
            });
            ui.end_row();
            ui.label("Vertical");
            ComboBox::from_id_salt("valign")
                .selected_text(match st.valign {
                    VAlign::Top => "Arriba",
                    VAlign::Center => "Centro",
                    VAlign::Bottom => "Abajo",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut st.valign, VAlign::Top, "Arriba");
                    ui.selectable_value(&mut st.valign, VAlign::Center, "Centro");
                    ui.selectable_value(&mut st.valign, VAlign::Bottom, "Abajo");
                });
            ui.end_row();
            ui.label("Interlineado");
            ui.add(egui::Slider::new(&mut st.line_height, 0.9..=2.0).fixed_decimals(2));
            ui.end_row();
            ui.label("Contorno");
            ui.add(egui::Slider::new(&mut st.outline, 0.0..=8.0).suffix(" px").fixed_decimals(1));
            ui.end_row();
            ui.label("Márgenes");
            ui.add(egui::Slider::new(&mut st.margin, 2.0..=20.0).suffix(" %").integer());
            ui.end_row();
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut st.shadow, "Sombra");
            ui.checkbox(&mut st.verse_numbers, "Números de versículo");
            ui.checkbox(&mut st.uppercase, "MAYÚSCULAS");
            ui.checkbox(&mut st.keep_line_breaks, "Saltos de línea (poesía)");
        });

        ui.add_space(8.0);
        section(ui, p, "REFERENCIA");
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut st.ref_show, "Mostrar");
            ui.checkbox(&mut st.ref_version, "Incluir versión");
            ui.checkbox(&mut st.ref_italic, "Cursiva");
        });
        ui.add_enabled_ui(st.ref_show, |ui| {
            Grid::new("referencia").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label("Posición");
                ComboBox::from_id_salt("refpos")
                    .selected_text(match st.ref_position {
                        RefPosition::BelowText => "Debajo del texto",
                        RefPosition::AboveText => "Arriba del texto",
                        RefPosition::BottomRight => "Esquina inferior",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut st.ref_position, RefPosition::BelowText, "Debajo del texto");
                        ui.selectable_value(&mut st.ref_position, RefPosition::AboveText, "Arriba del texto");
                        ui.selectable_value(&mut st.ref_position, RefPosition::BottomRight, "Esquina inferior");
                    });
                ui.end_row();
                ui.label("Tamaño");
                ui.add(egui::Slider::new(&mut st.ref_scale, 0.3..=1.0).fixed_decimals(2).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)));
                ui.end_row();
                ui.label("Color");
                ui.color_edit_button_srgba_unmultiplied(&mut st.ref_color);
                ui.end_row();
                ui.label("Fuente");
                font_combo(ui, "fuente-ref", &mut st.ref_font, &mut self.font_filter, &self.fonts, true);
                ui.end_row();
            });
        });

        ui.add_space(8.0);
        section(ui, p, "DISEÑO Y TRANSICIÓN");
        segmented(ui, p, &mut st.layout, &[(LayoutMode::Full, "Pantalla completa"), (LayoutMode::LowerThird, "Tercio inferior")]);
        if st.layout == LayoutMode::LowerThird {
            ui.horizontal(|ui| {
                ui.label("Franja");
                ui.color_edit_button_srgba_unmultiplied(&mut st.lower_bar);
                ui.label(RichText::new("Ideal para transmisiones (OBS)").size(12.0).color(p.muted));
            });
        }
        ui.add_space(4.0);
        Grid::new("transicion").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            ui.label("Transición");
            ComboBox::from_id_salt("trans")
                .selected_text(match st.transition {
                    Transition::None => "Ninguna",
                    Transition::Fade => "Fundido",
                    Transition::Rise => "Fundido y elevar",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut st.transition, Transition::None, "Ninguna");
                    ui.selectable_value(&mut st.transition, Transition::Fade, "Fundido");
                    ui.selectable_value(&mut st.transition, Transition::Rise, "Fundido y elevar");
                });
            ui.end_row();
            ui.label("Duración");
            ui.add_enabled(
                st.transition != Transition::None,
                egui::Slider::new(&mut st.transition_ms, 100..=1500).suffix(" ms"),
            );
            ui.end_row();
        });
        ui.add_space(6.0);
        if ui.button(format!("{} Restablecer estilo", ic::ARROW_COUNTER_CLOCKWISE)).clicked() {
            self.s.style = TextStyle::default();
        }
    }

    fn background_tab(&mut self, ui: &mut Ui, p: Palette) {
        let mut mode = self.s.background.mode;
        segmented(
            ui,
            p,
            &mut mode,
            &[(BgMode::Color, "Color"), (BgMode::Gradient, "Degradado"), (BgMode::Image, "Imagen"), (BgMode::Video, "Video")],
        );
        if self.s.background.mode != mode {
            // Al cambiar a Imagen/Video sin nada elegido, usar el primero disponible.
            let pick = |want_video: bool| {
                self.library
                    .iter()
                    .find(|f| {
                        let p = std::path::Path::new(f);
                        if want_video { background::is_video(p) } else { background::is_image(p) }
                    })
                    .cloned()
            };
            match mode {
                BgMode::Image if self.s.background.image.is_none() => self.s.background.image = pick(false),
                BgMode::Video if self.s.background.video.is_none() => self.s.background.video = pick(true),
                _ => {}
            }
        }
        self.s.background.mode = mode;
        ui.add_space(8.0);
        match mode {
            BgMode::Color => {
                let bg = &mut self.s.background;
                ui.horizontal(|ui| {
                    ui.label("Color");
                    ui.color_edit_button_srgba_unmultiplied(&mut bg.color);
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (c, tip) in [
                        ([0, 0, 0, 255], "Negro"),
                        ([12, 14, 22, 255], "Azul noche"),
                        ([20, 34, 70, 255], "Azul"),
                        ([58, 16, 24, 255], "Vino"),
                        ([16, 44, 32, 255], "Verde bosque"),
                        ([40, 40, 44, 255], "Gris"),
                        ([0, 177, 64, 255], "Verde croma (OBS)"),
                        ([0, 71, 187, 255], "Azul croma"),
                    ] {
                        let (rect, r) = ui.allocate_exact_size(vec2(34.0, 24.0), Sense::click());
                        ui.painter().rect(rect, CornerRadius::same(5), crate::settings::rgba(c), Stroke::new(if bg.color == c { 2.0 } else { 1.0 }, if bg.color == c { p.accent } else { p.border }), egui::StrokeKind::Inside);
                        if r.on_hover_text(tip).clicked() {
                            bg.color = c;
                        }
                    }
                });
            }
            BgMode::Gradient => {
                let bg = &mut self.s.background;
                ui.horizontal_wrapped(|ui| {
                    for (a, b, ang) in [
                        ([30, 64, 140, 255], [6, 10, 28, 255], 135.0),
                        ([92, 36, 130, 255], [14, 8, 36, 255], 120.0),
                        ([16, 110, 120, 255], [4, 18, 30, 255], 160.0),
                        ([170, 80, 30, 255], [30, 10, 6, 255], 110.0),
                        ([150, 30, 60, 255], [24, 6, 16, 255], 130.0),
                        ([30, 110, 70, 255], [4, 20, 14, 255], 140.0),
                        ([70, 70, 80, 255], [6, 6, 8, 255], 90.0),
                        ([18, 32, 64, 255], [6, 8, 16, 255], 135.0),
                    ] {
                        let (rect, r) = ui.allocate_exact_size(vec2(48.0, 28.0), Sense::click());
                        output::gradient(&ui.painter_at(rect), rect, crate::settings::rgba(a), crate::settings::rgba(b), ang);
                        let selected = bg.grad_a == a && bg.grad_b == b;
                        ui.painter().rect_stroke(rect, CornerRadius::same(4), Stroke::new(if selected { 2.0 } else { 1.0 }, if selected { p.accent } else { p.border }), egui::StrokeKind::Inside);
                        if r.clicked() {
                            bg.grad_a = a;
                            bg.grad_b = b;
                            bg.grad_angle = ang;
                        }
                    }
                });
                ui.add_space(4.0);
                Grid::new("degradado").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label("Colores");
                    ui.horizontal(|ui| {
                        ui.color_edit_button_srgba_unmultiplied(&mut bg.grad_a);
                        ui.label(ic::ARROW_RIGHT);
                        ui.color_edit_button_srgba_unmultiplied(&mut bg.grad_b);
                    });
                    ui.end_row();
                    ui.label("Ángulo");
                    ui.add(egui::Slider::new(&mut bg.grad_angle, 0.0..=360.0).suffix("°").integer());
                    ui.end_row();
                });
                ui.checkbox(&mut bg.grad_animate, "Animado (giro lento y suave)");
            }
            BgMode::Image | BgMode::Video => self.media_grid(ui, p, mode),
        }
        ui.add_space(8.0);
        let bg = &mut self.s.background;
        Grid::new("fondo-ajustes").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            if mode == BgMode::Image {
                ui.label("Desenfoque");
                ui.add(egui::Slider::new(&mut bg.blur, 0..=20));
                ui.end_row();
            }
            ui.label("Oscurecer");
            ui.add(egui::Slider::new(&mut bg.dim, 0.0..=0.9).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)))
                .on_hover_text("Mejora la lectura del texto sobre fondos claros");
            ui.end_row();
            if mode == BgMode::Video {
                ui.label("Calidad");
                ComboBox::from_id_salt("vcal")
                    .selected_text(format!("{}p", bg.video_height))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut bg.video_height, 480, "480p (equipos modestos)");
                        ui.selectable_value(&mut bg.video_height, 720, "720p (recomendado)");
                        ui.selectable_value(&mut bg.video_height, 1080, "1080p");
                    });
                ui.end_row();
                ui.label("Cuadros/s");
                ComboBox::from_id_salt("vfps").selected_text(format!("{}", bg.video_fps)).show_ui(ui, |ui| {
                    ui.selectable_value(&mut bg.video_fps, 24, "24");
                    ui.selectable_value(&mut bg.video_fps, 30, "30");
                    ui.selectable_value(&mut bg.video_fps, 60, "60");
                });
                ui.end_row();
            }
        });
    }

    fn media_grid(&mut self, ui: &mut Ui, p: Palette, mode: BgMode) {
        let video = mode == BgMode::Video;
        if video && self.ffmpeg_ok == Some(false) {
            Frame::new().fill(p.warn.gamma_multiply(0.15)).stroke(Stroke::new(1.0, p.warn)).corner_radius(CornerRadius::same(6)).inner_margin(Margin::same(8)).show(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} Los fondos de video necesitan FFmpeg. Copia ffmpeg{} en la carpeta del programa y vuelve a abrirlo.",
                        ic::WARNING,
                        if cfg!(windows) { ".exe" } else { "" }
                    ))
                    .color(p.text),
                );
            });
            ui.add_space(6.0);
        }
        let items: Vec<String> = self
            .library
            .iter()
            .filter(|f| {
                let pth = std::path::Path::new(f);
                if video { background::is_video(pth) } else { background::is_image(pth) }
            })
            .cloned()
            .collect();
        let current = if video { self.s.background.video.clone() } else { self.s.background.image.clone() };
        let mut chosen: Option<String> = None;
        let mut remove: Option<String> = None;
        let tile_w = ((ui.available_width() - 8.0) / 3.0).floor().max(80.0);
        let tile = vec2(tile_w, (tile_w * 9.0 / 16.0).round());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            for f in &items {
                let (rect, r) = ui.allocate_exact_size(tile, Sense::click());
                if ui.is_rect_visible(rect) {
                    match self.thumbnail(f) {
                        Some(t) => output::cover(&ui.painter_at(rect), rect, &t),
                        None => {
                            ui.painter().rect_filled(rect, CornerRadius::same(4), p.card);
                            ui.painter().text(rect.center(), Align2::CENTER_CENTER, if video { ic::FILM_STRIP } else { ic::IMAGE }, FontId::proportional(22.0), p.muted);
                        }
                    }
                }
                let sel = current.as_deref() == Some(f.as_str());
                let stroke = if sel {
                    Stroke::new(2.5, p.accent)
                } else if r.hovered() {
                    Stroke::new(1.5, p.text)
                } else {
                    Stroke::new(1.0, p.border)
                };
                ui.painter().rect_stroke(rect, CornerRadius::same(4), stroke, egui::StrokeKind::Inside);
                let name = std::path::Path::new(f).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let user_added = self.s.background.library.contains(f);
                let r = r.on_hover_text(&name);
                if r.clicked() {
                    chosen = Some(f.clone());
                }
                if user_added {
                    r.context_menu(|ui| {
                        if ui.button(format!("{} Quitar de la lista", ic::TRASH)).clicked() {
                            remove = Some(f.clone());
                        }
                    });
                }
            }
        });
        if items.is_empty() {
            ui.label(RichText::new(if video { "No hay videos todavía." } else { "No hay imágenes todavía." }).color(p.muted));
        }
        ui.add_space(4.0);
        let label = if video { format!("{} Agregar video…", ic::PLUS) } else { format!("{} Agregar imagen…", ic::PLUS) };
        if ui.button(label).on_hover_text("También puedes arrastrar archivos a la ventana").clicked() {
            self.pick_file(if video { Pick::Video } else { Pick::Image });
        }
        if let Some(c) = chosen {
            if video {
                self.s.background.video = Some(c);
            } else {
                self.s.background.image = Some(c);
            }
        }
        if let Some(r) = remove {
            self.remove_from_library(&r);
        }
    }

    fn settings_tab(&mut self, ui: &mut Ui, p: Palette) {
        section(ui, p, "PANTALLA DE SALIDA");
        let mut mon = self.s.output.monitor;
        Grid::new("salida").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            ui.label("Pantalla");
            let auto_label = match self.target_monitor() {
                Some(i) if self.s.output.monitor.is_none() => format!("Automática ({})", i + 1),
                _ if self.s.output.monitor.is_none() => "Automática".to_string(),
                _ => String::new(),
            };
            let shown = match mon {
                Some(i) => self.monitors.get(i).cloned().unwrap_or_else(|| format!("Pantalla {}", i + 1)),
                None => auto_label,
            };
            ComboBox::from_id_salt("monitor").selected_text(shown).width(230.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut mon, None, "Automática (la que no es del panel)");
                for (i, m) in self.monitors.iter().enumerate() {
                    ui.selectable_value(&mut mon, Some(i), m);
                }
            });
            ui.end_row();
        });
        if mon != self.s.output.monitor {
            self.move_output_to(mon);
        }
        ui.checkbox(&mut self.s.output.fullscreen, "Abrir en pantalla completa");
        ui.label(
            RichText::new("Para OBS: desactiva la pantalla completa y captura la ventana «BibleProyector — Salida», o usa el diseño «Tercio inferior» con fondo verde croma.")
                .size(12.0)
                .color(p.muted),
        );

        ui.add_space(10.0);
        section(ui, p, "INTERFAZ");
        ui.horizontal(|ui| {
            let mut dark = self.s.dark;
            segmented(ui, p, &mut dark, &[(true, &format!("{} Oscuro", ic::MOON)), (false, &format!("{} Claro", ic::SUN))]);
            self.s.dark = dark;
        });
        ui.horizontal(|ui| {
            ui.label("Tamaño");
            let mut z = self.ctx.zoom_factor();
            if ui.add(egui::Slider::new(&mut z, 0.7..=1.8).custom_formatter(|v, _| format!("{:.0} %", v * 100.0))).changed() {
                self.ctx.set_zoom_factor(z);
            }
        });
        ui.label(RichText::new("Ctrl + / Ctrl − también cambian el tamaño.").size(12.0).color(p.muted));

        ui.add_space(10.0);
        section(ui, p, "BIBLIAS");
        let mut open = None;
        for (path, meta) in &self.bibles {
            let sel = self.bible.as_ref().is_some_and(|b| &b.path == path);
            if ui.radio(sel, format!("{} — {}", meta.abbreviation, meta.title)).on_hover_text(path.display().to_string()).clicked() && !sel {
                open = Some(path.clone());
            }
        }
        if let Some(pth) = open {
            self.open_bible(&pth);
        }
        ui.horizontal(|ui| {
            if self.importing {
                ui.spinner();
                ui.label("Importando…");
            } else if ui.button(format!("{} Importar Biblia (JSON)…", ic::FILE_ARROW_UP)).clicked() {
                self.pick_file(Pick::BibleJson);
            }
            if ui.button(format!("{} Volver a buscar", ic::ARROWS_CLOCKWISE)).clicked() {
                self.discover_bibles();
                self.scan_library();
                self.toast(ToastKind::Info, format!("{} Biblias encontradas", self.bibles.len()));
            }
        });
        if let Some(d) = crate::paths::writable_bible_dir() {
            ui.label(RichText::new(format!("Carpeta: {}", d.display())).size(11.5).color(p.muted));
        }

        ui.add_space(10.0);
        section(ui, p, "ACERCA DE");
        ui.label(RichText::new(format!("BibleProyector {} · Rust + egui", env!("CARGO_PKG_VERSION"))).color(p.text));
        if let Some(b) = &self.bible
            && !b.meta.copyright.is_empty()
        {
            ui.label(RichText::new(format!("{}: {}", b.meta.title, b.meta.copyright)).size(12.0).color(p.muted));
        }
        if ui.button(format!("{} Atajos de teclado (F1)", ic::KEYBOARD)).clicked() {
            self.show_help = true;
        }
    }

    // ───────────────────────── Avisos y ayuda ─────────────────────────

    fn toasts_ui(&mut self, ctx: &egui::Context, p: Palette) {
        self.toasts.retain(|t| t.at.elapsed().as_secs_f32() < if t.kind == ToastKind::Error { 9.0 } else { 5.0 });
        if self.toasts.is_empty() {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(300));
        let mut close: Option<usize> = None;
        egui::Area::new(Id::unique("avisos"))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -44.0))
            .order(Order::Foreground)
            .interactable(true)
            .show(ctx, |ui| {
                for (i, t) in self.toasts.iter().enumerate() {
                    let (icon, col) = match t.kind {
                        ToastKind::Info => (ic::INFO, p.accent),
                        ToastKind::Ok => (ic::CHECK_CIRCLE, p.ok),
                        ToastKind::Error => (ic::WARNING, p.live),
                    };
                    let r = Frame::new()
                        .fill(p.card)
                        .stroke(Stroke::new(1.0, col))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 9))
                        .shadow(egui::Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(90) })
                        .show(ui, |ui| {
                            ui.set_max_width(380.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(icon).size(18.0).color(col));
                                ui.add(egui::Label::new(RichText::new(&t.text).color(p.text)).wrap());
                            });
                        })
                        .response
                        .interact(Sense::click());
                    if r.clicked() {
                        close = Some(i);
                    }
                    ui.add_space(6.0);
                }
            });
        if let Some(i) = close {
            self.toasts.remove(i);
        }
    }

    fn help_ui(&mut self, ctx: &egui::Context, p: Palette) {
        if !self.show_help {
            return;
        }
        let resp = egui::Modal::new(Id::unique("ayuda")).show(ctx, |ui| {
            ui.set_width(560.0);
            ui.horizontal(|ui| {
                if let Some(logo) = &self.logo {
                    ui.add(egui::Image::new((logo.id(), vec2(34.0, 34.0))));
                }
                ui.label(RichText::new("Bienvenido a BibleProyector").font(heading_font(22.0)));
            });
            ui.add_space(6.0);
            ui.label(RichText::new("Cómo se usa en 3 pasos").strong());
            ui.label("1. Pulsa «Activar salida» (F5): se abre la pantalla del proyector.");
            ui.label("2. Escribe la cita en cualquier momento, por ejemplo «jn 3 16» o «1 co 13 4-7», y pulsa Enter.");
            ui.label("3. Pulsa Enter otra vez para proyectarla. Con → y ← avanzas versículo por versículo.");
            ui.add_space(10.0);
            ui.label(RichText::new("Atajos de teclado").strong());
            Grid::new("atajos").num_columns(2).spacing([18.0, 5.0]).striped(true).show(ui, |ui| {
                for (k, d) in [
                    ("Escribir", "Buscar cita o palabras (no hace falta hacer clic)"),
                    ("Enter / Espacio", "Proyectar la selección"),
                    ("Shift + Enter (en la búsqueda)", "Ir y proyectar de inmediato"),
                    ("↑ ↓", "Elegir versículo (Shift para varios)"),
                    ("→ ← / AvPág RePág", "Siguiente / anterior en vivo"),
                    ("Ctrl + → ←", "Capítulo siguiente / anterior"),
                    ("Esc", "Quitar el texto (queda el fondo)"),
                    ("F8 o Ctrl + B", "Pantalla en negro"),
                    ("F5", "Activar / cerrar salida"),
                    ("F11 o doble clic en la salida", "Pantalla completa / ventana"),
                    ("Ctrl + D", "Agregar a la lista del servicio"),
                    ("Ctrl + F", "Ir al buscador"),
                    ("Ctrl + / Ctrl −", "Tamaño de la interfaz"),
                ] {
                    ui.label(RichText::new(k).color(p.accent).strong());
                    ui.label(d);
                    ui.end_row();
                }
            });
            ui.add_space(8.0);
            ui.label(RichText::new("Las flechas también funcionan con la ventana de salida enfocada (útil con un control remoto de presentaciones).").size(12.5).color(p.muted));
            ui.add_space(10.0);
            ui.vertical_centered(|ui| primary_button(ui, p, "Entendido", 200.0, true).clicked()).inner
        });
        if resp.inner || resp.should_close() {
            self.show_help = false;
            self.s.seen_help = true;
        }
    }
}
