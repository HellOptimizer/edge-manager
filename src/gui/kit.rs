//! Matières de l'interface : couleurs, polices et commandes dessinées.
//!
//! Fond presque noir, cartes gris anthracite aux coins arrondis, séparateurs très fins,
//! un seul accent (vert) et l'orange réservé à une protection défaite. Aucun dégradé,
//! halo ni effet de verre : la profondeur vient des valeurs de gris, pas des effets.

use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect,
    Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};

// ─── Couleurs ───────────────────────────────────────────────────────────────

pub const BG: Color32 = Color32::from_rgb(0x0C, 0x0C, 0x0E);
/// Carte posée sur le fond.
pub const CARD: Color32 = Color32::from_rgb(0x1A, 0x1A, 0x1D);
/// Commandes posées sur une carte (boutons secondaires).
pub const CONTROL: Color32 = Color32::from_rgb(0x2C, 0x2C, 0x30);
pub const CONTROL_HI: Color32 = Color32::from_rgb(0x38, 0x38, 0x3D);
/// Rainure d'un anneau, piste d'une barre ou d'un contrôle segmenté.
pub const TRACK: Color32 = Color32::from_rgb(0x26, 0x26, 0x2A);
/// Séparateurs à l'intérieur des cartes.
pub const RULE: Color32 = Color32::from_rgb(0x2E, 0x2E, 0x33);
pub const RULE_STRONG: Color32 = Color32::from_rgb(0x48, 0x48, 0x4E);
pub const TEXT: Color32 = Color32::from_rgb(0xF5, 0xF5, 0xF7);
pub const DIM: Color32 = Color32::from_rgb(0xA1, 0xA1, 0xA6);
pub const FAINT: Color32 = Color32::from_rgb(0x86, 0x86, 0x8B);
pub const SIGNAL: Color32 = Color32::from_rgb(0x30, 0xD1, 0x58);
pub const SIGNAL_SOFT: Color32 = Color32::from_rgb(0x14, 0x33, 0x1E);
pub const ON_SIGNAL: Color32 = Color32::from_rgb(0x03, 0x14, 0x08);
pub const AMBER: Color32 = Color32::from_rgb(0xFF, 0x9F, 0x0A);
pub const DANGER: Color32 = Color32::from_rgb(0xFF, 0x45, 0x3A);

pub const R_CARD: CornerRadius = CornerRadius::same(14);
pub const R_CONTROL: CornerRadius = CornerRadius::same(8);

// ─── Polices (celles de Windows, chargées au démarrage) ─────────────────────

pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn ui(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn strong(size: f32) -> FontId {
    FontId::new(size, semibold())
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn install_fonts(ctx: &egui::Context) {
    let dir = std::path::PathBuf::from(crate::win::env("SystemRoot")).join("Fonts");
    let read = |names: &[&str]| names.iter().find_map(|n| std::fs::read(dir.join(n)).ok());
    let mut fonts = FontDefinitions::empty();
    let mut add = |key: &str, data: Option<Vec<u8>>| -> bool {
        match data {
            Some(bytes) => {
                fonts.font_data.insert(key.into(), Arc::new(FontData::from_owned(bytes)));
                true
            }
            None => false,
        }
    };
    let has_ui = add("ui", read(&["segoeui.ttf", "arial.ttf", "tahoma.ttf"]));
    let has_sb = add("ui-semibold", read(&["seguisb.ttf", "segoeuib.ttf", "arialbd.ttf"]));
    let has_mono = add("mono", read(&["CascadiaMono.ttf", "consola.ttf", "cour.ttf"]));
    let has_sym = add("symbols", read(&["seguisym.ttf"]));

    let chain = |first: &[(&str, bool)]| -> Vec<String> {
        let mut v: Vec<String> = first.iter().filter(|(_, ok)| *ok).map(|(k, _)| k.to_string()).collect();
        for (k, ok) in [("ui", has_ui), ("symbols", has_sym)] {
            if ok && !v.iter().any(|x| x == k) {
                v.push(k.into());
            }
        }
        v
    };
    fonts.families.insert(FontFamily::Proportional, chain(&[("ui", has_ui)]));
    fonts.families.insert(FontFamily::Monospace, chain(&[("mono", has_mono)]));
    fonts.families.insert(semibold(), chain(&[("ui-semibold", has_sb)]));
    ctx.set_fonts(fonts);
}

pub fn install_style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|style| {
        let v = &mut style.visuals;
        v.dark_mode = true;
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.window_stroke = Stroke::new(1.0, RULE);
        v.window_corner_radius = R_CARD;
        v.window_shadow = egui::Shadow::NONE;
        v.popup_shadow = egui::Shadow::NONE;
        v.extreme_bg_color = BG;
        v.faint_bg_color = CARD;
        v.override_text_color = Some(TEXT);
        v.hyperlink_color = SIGNAL;
        v.selection.bg_fill = SIGNAL_SOFT;
        v.selection.stroke = Stroke::new(1.0, SIGNAL);
        v.text_cursor.stroke = Stroke::new(1.5, SIGNAL);
        for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = R_CONTROL;
            w.expansion = 0.0;
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, RULE);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, DIM);
        v.widgets.inactive.bg_fill = CONTROL;
        v.widgets.inactive.weak_bg_fill = CONTROL;
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.hovered.bg_fill = CONTROL_HI;
        v.widgets.hovered.weak_bg_fill = CONTROL_HI;
        v.widgets.hovered.bg_stroke = Stroke::NONE;
        v.widgets.active.bg_fill = CONTROL_HI;
        v.widgets.active.bg_stroke = Stroke::new(1.0, SIGNAL);
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.scroll.bar_width = 6.0;
        style.spacing.scroll.floating = true;
        style.text_styles.insert(egui::TextStyle::Body, ui(14.0));
        style.text_styles.insert(egui::TextStyle::Button, ui(14.0));
        style.text_styles.insert(egui::TextStyle::Small, ui(12.0));
        style.text_styles.insert(egui::TextStyle::Monospace, mono(13.0));
        style.text_styles.insert(egui::TextStyle::Heading, strong(28.0));
    });
}

/// Couleur intermédiaire entre `a` et `b`, pour les transitions au survol.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgba_unmultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

fn hover_t(ui: &Ui, response: &Response, enabled: bool) -> f32 {
    ui.ctx().animate_bool_with_time(response.id.with("survol"), enabled && response.hovered(), 0.12)
}

// ─── Texte et mise en page ──────────────────────────────────────────────────

/// Paragraphe qui revient à la ligne.
pub fn para(ui: &mut Ui, text: &str, font: FontId, color: Color32) -> Response {
    ui.add(egui::Label::new(egui::RichText::new(text).font(font).color(color)).wrap())
}

/// Titre de page et phrase d'introduction.
pub fn heading(ui: &mut Ui, title: &str, subtitle: &str) {
    para(ui, title, strong(28.0), TEXT);
    if !subtitle.is_empty() {
        ui.scope(|ui| {
            ui.set_max_width(ui.available_width().min(720.0));
            para(ui, subtitle, ui_font(14.5), DIM);
        });
    }
    ui.add_space(20.0);
}

fn ui_font(size: f32) -> FontId {
    ui(size)
}

/// Intitulé d'un groupe, posé au-dessus de sa carte.
pub fn section(ui: &mut Ui, title: &str) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        para(ui, title, strong(13.0), FAINT);
    });
    ui.add_space(2.0);
}

/// Séparateur entre deux lignes d'une carte, en retrait à gauche.
pub fn separator(ui: &mut Ui, inset: f32) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
    ui.painter().hline(rect.left() + inset..=rect.right(), rect.center().y, Stroke::new(1.0, RULE));
}

/// Carte arrondie sur toute la largeur. `pad` : marge intérieure horizontale.
pub fn card<R>(ui: &mut Ui, pad: i8, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    egui::Frame::new().fill(CARD).corner_radius(R_CARD).inner_margin(egui::Margin::symmetric(pad, 4)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    })
}

/// Texte sur une seule ligne, tronqué par « … » au-delà de `max_width`.
pub fn line(ui: &Ui, text: &str, font: FontId, color: Color32, max_width: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_string(), font, color, max_width);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.painter().layout_job(job)
}

fn focus_ring(ui: &Ui, response: &Response, rect: Rect, radius: CornerRadius) {
    if response.has_focus() {
        ui.painter().rect_stroke(rect.expand(3.0), radius, Stroke::new(2.0, SIGNAL), StrokeKind::Outside);
    }
}

// ─── Boutons ────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Action principale : aplat vert.
    Primary,
    /// Action courante : aplat gris.
    Secondary,
    /// Action destructrice : texte rouge sur aplat gris.
    Danger,
    /// Action discrète : texte seul.
    Quiet,
}

pub fn button(ui: &mut Ui, label: &str, tone: Tone, enabled: bool) -> Response {
    let font = if tone == Tone::Primary { strong(14.0) } else { ui_font(14.0) };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, Color32::PLACEHOLDER);
    let pad = if tone == Tone::Quiet { 10.0 } else { 18.0 };
    let size = vec2(galley.size().x + pad * 2.0, 34.0);
    let (rect, response) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    let t = hover_t(ui, &response, enabled);
    let pressed = enabled && response.is_pointer_button_down_on();
    let (fill, text) = match (tone, enabled) {
        (Tone::Primary, false) => (TRACK, FAINT),
        (_, false) => (Color32::TRANSPARENT, FAINT),
        (Tone::Primary, true) => (mix(SIGNAL, Color32::from_rgb(0x5C, 0xE0, 0x7E), t), ON_SIGNAL),
        (Tone::Secondary, true) => (mix(CONTROL, CONTROL_HI, t), TEXT),
        (Tone::Danger, true) => (mix(CONTROL, Color32::from_rgb(0x42, 0x20, 0x1E), t), DANGER),
        (Tone::Quiet, true) => (mix(Color32::TRANSPARENT, CONTROL, t), mix(DIM, TEXT, t)),
    };
    let fill = if pressed {
        if tone == Tone::Primary { Color32::from_rgb(0x27, 0xB0, 0x4A) } else { mix(fill, Color32::BLACK, 0.15) }
    } else {
        fill
    };
    let p = ui.painter();
    p.rect_filled(rect, R_CONTROL, fill);
    if !enabled && tone != Tone::Primary {
        p.rect_stroke(rect, R_CONTROL, Stroke::new(1.0, RULE), StrokeKind::Inside);
    }
    p.galley(pos2(rect.min.x + pad, rect.center().y - galley.size().y / 2.0), galley, text);
    focus_ring(ui, &response, rect, R_CONTROL);
    if enabled { response.on_hover_cursor(CursorIcon::PointingHand) } else { response }
}

/// Interrupteur en gélule : la piste devient verte quand l'option est active.
pub fn switch(ui: &mut Ui, on: &mut bool, label: &str, enabled: bool) -> Response {
    let (rect, mut response) =
        ui.allocate_exact_size(vec2(46.0, 28.0), if enabled { Sense::click() } else { Sense::hover() });
    response.widget_info(|| WidgetInfo::selected(Role::Switch, enabled, *on, label));
    if enabled && response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(response.id, *on, 0.18);
    let radius = CornerRadius::same(14);
    let p = ui.painter();
    let off = Color32::from_rgb(0x3A, 0x3A, 0x3F);
    p.rect_filled(rect, radius, if enabled { mix(off, SIGNAL, t) } else { TRACK });
    let x = egui::lerp(rect.left() + 14.0..=rect.right() - 14.0, t);
    p.circle_filled(pos2(x, rect.center().y), 12.0, if enabled { Color32::WHITE } else { Color32::from_rgb(0x5A, 0x5A, 0x60) });
    focus_ring(ui, &response, rect, radius);
    if enabled { response.on_hover_cursor(CursorIcon::PointingHand) } else { response }
}

/// Case à cocher arrondie, avec son libellé.
pub fn checkbox(ui: &mut Ui, checked: &mut bool, label: &str, enabled: bool) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), strong(15.0), Color32::PLACEHOLDER);
    let size = vec2(22.0 + 14.0 + galley.size().x, galley.size().y.max(22.0));
    let (rect, mut response) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, *checked, label));
    if enabled && response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(response.id, *checked, 0.12);
    let hover = hover_t(ui, &response, enabled);
    let p = ui.painter();
    let b = Rect::from_min_size(pos2(rect.left(), rect.center().y - 11.0), Vec2::splat(22.0));
    let radius = CornerRadius::same(11);
    p.rect_filled(b, radius, mix(Color32::TRANSPARENT, if enabled { SIGNAL } else { RULE_STRONG }, t));
    if t < 1.0 {
        let ring = mix(Color32::from_rgb(0x56, 0x56, 0x5C), DIM, hover);
        p.rect_stroke(b, radius, Stroke::new(1.5, ring.gamma_multiply(1.0 - t)), StrokeKind::Inside);
    }
    if t > 0.01 {
        let c = ON_SIGNAL.gamma_multiply(t);
        let a = pos2(b.left() + 6.0, b.center().y + 0.5);
        let m = pos2(b.left() + 9.5, b.bottom() - 6.5);
        let z = pos2(b.right() - 5.5, b.top() + 7.0);
        p.line_segment([a, m], Stroke::new(2.2, c));
        p.line_segment([m, z], Stroke::new(2.2, c));
    }
    p.galley(pos2(b.right() + 14.0, rect.center().y - galley.size().y / 2.0), galley, if enabled { TEXT } else { DIM });
    focus_ring(ui, &response, b, radius);
    if enabled { response.on_hover_cursor(CursorIcon::PointingHand) } else { response }
}

/// Contrôle segmenté : une piste grise, le segment choisi en relief.
/// Renvoie `true` si la valeur a changé.
pub fn segmented(ui: &mut Ui, items: &[(&str, &str)], current: &mut String, enabled: bool) -> bool {
    let galleys: Vec<_> = items.iter().map(|(_, l)| ui.painter().layout_no_wrap(l.to_string(), ui_font(13.5), Color32::PLACEHOLDER)).collect();
    let widths: Vec<f32> = galleys.iter().map(|g| g.size().x + 32.0).collect();
    let (track, _) = ui.allocate_exact_size(vec2(widths.iter().sum::<f32>() + 4.0, 32.0), Sense::hover());
    ui.painter().rect_filled(track, R_CONTROL, TRACK);
    let mut changed = false;
    let mut x = track.left() + 2.0;
    for (i, ((id, label), galley)) in items.iter().zip(galleys).enumerate() {
        let rect = Rect::from_min_size(pos2(x, track.top() + 2.0), vec2(widths[i], track.height() - 4.0));
        x += widths[i];
        let selected = current == id;
        let response = ui.interact(rect, ui.scope_id().with(("segment", *id)), if enabled { Sense::click() } else { Sense::hover() });
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, selected, *label));
        if enabled && response.clicked() && !selected {
            *current = id.to_string();
            changed = true;
        }
        let p = ui.painter();
        let radius = CornerRadius::same(6);
        if selected {
            p.rect_filled(rect, radius, if enabled { Color32::from_rgb(0x48, 0x48, 0x4E) } else { CONTROL });
        } else if enabled && response.hovered() {
            p.rect_filled(rect, radius, CONTROL);
        }
        let color = if !enabled { FAINT } else if selected { TEXT } else { DIM };
        p.galley(pos2(rect.center().x - galley.size().x / 2.0, rect.center().y - galley.size().y / 2.0), galley, color);
        focus_ring(ui, &response, rect, radius);
        if enabled && response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }
    changed
}

/// Lien texte, souligné au survol.
pub fn link(ui: &mut Ui, label: &str) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), ui_font(14.0), SIGNAL);
    let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Link, true, label));
    let p = ui.painter();
    if response.hovered() {
        p.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, SIGNAL));
    }
    p.galley(rect.min, galley, SIGNAL);
    focus_ring(ui, &response, rect, CornerRadius::same(4));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

// ─── États ──────────────────────────────────────────────────────────────────

/// Largeur occupée par un mot d'état (pastille comprise).
pub fn state_width(ui: &Ui, word: &str) -> f32 {
    ui.painter().layout_no_wrap(word.to_string(), ui_font(13.0), TEXT).size().x + 15.0
}

/// Mot d'état précédé d'une pastille, pleine ou évidée.
pub fn state_word(painter: &egui::Painter, anchor: Pos2, align: Align2, word: &str, color: Color32, filled: bool) -> Rect {
    let galley = painter.layout_no_wrap(word.to_string(), ui_font(13.0), color);
    let rect = align.anchor_size(anchor, vec2(galley.size().x + 15.0, galley.size().y));
    let dot = pos2(rect.left() + 4.0, rect.center().y + 0.5);
    if filled {
        painter.circle_filled(dot, 4.0, color);
    } else {
        painter.circle_stroke(dot, 3.4, Stroke::new(1.3, color));
    }
    painter.galley(pos2(rect.left() + 15.0, rect.top()), galley, color);
    rect
}

/// Badge en gélule : une pastille de couleur et un mot.
pub fn pill(ui: &mut Ui, word: &str, color: Color32) -> Response {
    let galley = ui.painter().layout_no_wrap(word.to_string(), ui_font(13.0), color);
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 34.0, 28.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(14), TRACK);
    p.circle_filled(pos2(rect.left() + 14.0, rect.center().y), 4.0, color);
    p.galley(pos2(rect.left() + 24.0, rect.center().y - galley.size().y / 2.0), galley, color);
    response
}

/// Bandeau d'alerte : carte avec une pastille de couleur, un titre, un texte et une action.
pub fn banner(ui: &mut Ui, color: Color32, title: &str, text: &str, action: Option<&str>, enabled: bool) -> bool {
    let mut clicked = false;
    let frame = egui::Frame::new().fill(CARD).corner_radius(R_CARD).inner_margin(egui::Margin { left: 18, right: 14, top: 13, bottom: 13 });
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(vec2(12.0, 36.0), Sense::hover());
            ui.painter().circle_filled(pos2(dot.center().x, dot.top() + 10.0), 5.0, color);
            ui.add_space(6.0);
            let button_w = action.map(|a| ui.painter().layout_no_wrap(a.to_string(), ui_font(14.0), TEXT).size().x + 56.0).unwrap_or(0.0);
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - button_w).max(200.0));
                ui.spacing_mut().item_spacing.y = 2.0;
                para(ui, title, strong(14.5), TEXT);
                para(ui, text, ui_font(13.5), DIM);
            });
            if let Some(a) = action {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if button(ui, a, Tone::Secondary, enabled).clicked() {
                        clicked = true;
                    }
                });
            }
        });
    });
    ui.add_space(6.0);
    clicked
}
