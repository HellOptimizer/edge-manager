//! Instrument du tableau de bord : msedge.exe au centre, entouré d'un anneau de six segments,
//! un par protection. Segment vert : protection en place ; orange : protection défaite.

use eframe::egui::{Align2, Color32, CursorIcon, Pos2, Rect, Role, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2};

use super::kit::{self, AMBER, DIM, FAINT, RULE_STRONG, SIGNAL, TEXT, TRACK};
use crate::engine::{self, Status};

/// Allure d'un segment selon l'état du module.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Link {
    /// Protection en place.
    Live,
    /// Protection appliquée par Edge Manager mais défaite depuis.
    Dropped,
    /// Rien à protéger sur ce poste (aucun raccourci, aucune tâche…).
    Idle,
    /// En partie en place, sans avoir été appliqué par Edge Manager.
    Partial,
    /// Non appliqué.
    Off,
}

pub fn link_of(status: &Status, id: &str) -> Link {
    if status.undone().iter().any(|m| m == id) {
        return Link::Dropped;
    }
    match status.module_state(id) {
        "Applied" => Link::Live,
        "NotApplicable" => Link::Idle,
        "Partial" => Link::Partial,
        _ => Link::Off,
    }
}

/// Mot, couleur et pastille (pleine ou non) qui décrivent un état.
pub fn state_word(link: Link) -> (&'static str, Color32, bool) {
    match link {
        Link::Live => ("en place", SIGNAL, true),
        Link::Dropped => ("défait", AMBER, true),
        Link::Idle => ("sans objet", DIM, false),
        Link::Partial => ("partiel", DIM, false),
        Link::Off => ("inactif", FAINT, false),
    }
}

/// Angle (en degrés, 0 = droite, sens horaire) du milieu de chaque segment : la moitié gauche
/// se lit de haut en bas, puis la moitié droite, dans l'ordre de la liste des modules.
const ANGLES: [f32; 6] = [-120.0, 180.0, 120.0, -60.0, 0.0, 60.0];
const HALF_SPAN: f32 = 26.0;
/// Largeur maximale d'un libellé (nom de module, en demi-gras).
const LABEL_W: f32 = 180.0;

fn arc(c: Pos2, r: f32, from_deg: f32, to_deg: f32) -> Vec<Pos2> {
    let steps = ((to_deg - from_deg).abs() / 1.5).ceil().max(2.0) as usize;
    (0..=steps)
        .map(|k| c + Vec2::angled((from_deg + (to_deg - from_deg) * k as f32 / steps as f32).to_radians()) * r)
        .collect()
}

/// Arc aux extrémités arrondies, contenu entre `from_deg` et `to_deg`.
fn rounded_arc(shapes: &mut Vec<Shape>, c: Pos2, r: f32, width: f32, from_deg: f32, to_deg: f32, color: Color32) {
    let cap = (width / 2.0 / r).to_degrees();
    let (a, b) = (from_deg + cap, to_deg - cap);
    if b <= a {
        shapes.push(Shape::circle_filled(c + Vec2::angled(((from_deg + to_deg) / 2.0).to_radians()) * r, width / 2.0, color));
        return;
    }
    shapes.push(Shape::line(arc(c, r, a, b), Stroke::new(width, color)));
    shapes.push(Shape::circle_filled(c + Vec2::angled(a.to_radians()) * r, width / 2.0, color));
    shapes.push(Shape::circle_filled(c + Vec2::angled(b.to_radians()) * r, width / 2.0, color));
}

fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

/// Dessine l'instrument. `working` : module en cours de traitement ; `since` : instant de la
/// dernière lecture de l'état (les segments se remplissent à partir de là) ; `min_height` :
/// hauteur minimale, pour s'aligner sur la colonne voisine. Renvoie le module cliqué.
pub fn show(ui: &mut Ui, status: &Status, working: Option<&str>, since: f64, min_height: f32) -> Option<&'static str> {
    let width = ui.available_width();
    // L'anneau prend toute la place que laissent les libellés de gauche et de droite
    let widest = engine::MODULES
        .iter()
        .map(|id| ui.painter().layout_no_wrap(engine::module_info(id).name.to_string(), kit::strong(14.5), TEXT).size().x)
        .fold(0.0, f32::max)
        .min(LABEL_W);
    let r_ring = (width / 2.0 - widest - 34.0).clamp(80.0, 150.0);
    let ring_w = (r_ring * 0.12).clamp(12.0, 17.0);
    let r_label = r_ring + ring_w / 2.0 + 20.0;
    // L'anneau, ses libellés et la légende forment un bloc centré verticalement
    let half = r_label * 0.87 + 26.0;
    let legend_h = 44.0;
    let group = 2.0 * half + legend_h;
    let height = group.max(min_height);
    let (area, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter_at(area.expand(20.0));
    let top = area.top() + ((height - group) / 2.0).floor();
    let c = pos2(area.center().x, top + half);
    let time = ui.input(|i| i.time);
    let mut animating = false;
    let mut shapes = Vec::new();

    let mut clicked = None;
    let mut live = 0;
    for (i, id) in engine::MODULES.iter().enumerate() {
        let link = link_of(status, id);
        let busy = working == Some(*id);
        let mid = ANGLES[i];
        let (a0, a1) = (mid - HALF_SPAN, mid + HALF_SPAN);
        rounded_arc(&mut shapes, c, r_ring, ring_w, a0, a1, TRACK);

        // Remplissage : chaque segment se trace à son tour, du début vers la fin de l'arc
        let p = ease((((time - since) as f32 - 0.08 * i as f32) / 0.55).clamp(0.0, 1.0));
        if p < 1.0 {
            animating = true;
        }
        match link {
            _ if busy => {
                // Traitement en cours : un trait parcourt le segment
                let phase = (time as f32 * 0.8).fract();
                let len = 16.0;
                let s = a0 + (a1 - a0 - len) * phase;
                rounded_arc(&mut shapes, c, r_ring, ring_w, s, s + len, SIGNAL);
                animating = true;
            }
            Link::Live => {
                live += 1;
                rounded_arc(&mut shapes, c, r_ring, ring_w, a0, a0 + (a1 - a0) * p, SIGNAL);
            }
            Link::Dropped => rounded_arc(&mut shapes, c, r_ring, ring_w, a0, a0 + (a1 - a0) * p, AMBER),
            Link::Partial => rounded_arc(&mut shapes, c, r_ring, ring_w, a0, a0 + (a1 - a0) * 0.5 * p, DIM),
            Link::Idle => rounded_arc(&mut shapes, c, r_ring, 4.0, a0 + 3.0, a1 - 3.0, RULE_STRONG),
            Link::Off => {}
        }

        // Libellé cliquable : nom du module et état, à l'extérieur de son segment
        let dir = Vec2::angled(mid.to_radians());
        let right = dir.x > 0.0;
        let anchor = c + dir * r_label;
        let info = engine::module_info(id);
        let name = kit::line(ui, info.name, kit::strong(14.5), Color32::PLACEHOLDER, LABEL_W);
        let (word, word_color, filled) = if busy { ("en cours", SIGNAL, false) } else { state_word(link) };
        let block = vec2(name.size().x.max(kit::state_width(ui, word)), 42.0);
        let label = if right {
            Rect::from_min_size(pos2(anchor.x, anchor.y - block.y / 2.0), block)
        } else {
            Rect::from_min_size(pos2(anchor.x - block.x, anchor.y - block.y / 2.0), block)
        };
        let response = ui.interact(label.expand(6.0), ui.scope_id().with(("module", *id)), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{} : {}", info.name, word)));
        let hovered = response.hovered();
        let name_x = if right { label.left() } else { label.right() - name.size().x };
        painter.galley(pos2(name_x, label.top()), name, if hovered { SIGNAL } else { TEXT });
        let word_x = if right { label.left() } else { label.right() - kit::state_width(ui, word) };
        kit::state_word(&painter, pos2(word_x, label.bottom()), Align2::LEFT_BOTTOM, word, word_color, filled);
        if response.has_focus() {
            painter.rect_stroke(label.expand(6.0), kit::R_CONTROL, Stroke::new(2.0, SIGNAL), eframe::egui::StrokeKind::Outside);
        }
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if response.clicked() {
            clicked = Some(*id);
        }
    }
    painter.extend(shapes);

    // Centre : msedge.exe et son état
    let (state, color) = if working.is_some() {
        ("En cours", SIGNAL)
    } else {
        match status.overall.as_str() {
            "Protected" => ("Bloqué", SIGNAL),
            "Partial" => ("Partiel", AMBER),
            _ if status.edge.installed => ("Actif", TEXT),
            _ => ("Absent", DIM),
        }
    };
    let big = (r_ring * 0.27).clamp(24.0, 36.0);
    painter.text(c - vec2(0.0, big + 2.0), Align2::CENTER_CENTER, "msedge.exe", kit::mono(12.5), FAINT);
    painter.text(c, Align2::CENTER_CENTER, state, kit::strong(big), color);
    painter.text(c + vec2(0.0, big + 3.0), Align2::CENTER_CENTER, format!("{live} sur 6 en place"), kit::ui(13.0), DIM);

    // Légende, centrée sous l'instrument
    let legend = [("en place", SIGNAL, true), ("défait", AMBER, true), ("sans objet", DIM, false), ("inactif", FAINT, false)];
    let gap = 24.0;
    let total: f32 = legend.iter().map(|(w, ..)| kit::state_width(ui, w)).sum::<f32>() + gap * (legend.len() - 1) as f32;
    let mut x = c.x - total / 2.0;
    for (word, color, filled) in legend {
        kit::state_word(&painter, pos2(x, top + group - 4.0), Align2::LEFT_BOTTOM, word, color, filled);
        x += kit::state_width(ui, word) + gap;
    }

    if animating {
        ui.ctx().request_repaint();
    }
    clicked
}
