//! The shared rows of the panels, so every panel is built from the same pieces (see docs/panel-style.md).
//!
//! - `row`: a label and one control. The label goes beside the control when the panel is wide enough and above it when it is not;
//!   the control fills one column of one width and one height, so a drop-down, a text field and a row of buttons line up.
//! - `check`, `note`, `button`, `number`: the other kinds of row.
//! - `swatches`: the theme colors as a grid of labelled swatches.
//! - `picker`: a visual picker, a tile with a small drawing for each option.
use super::*;
use brainbend_doc::Rgba;

/// The height of a row and of the control in it.
pub(crate) const ROW_H: f32 = 24.0;
/// The space between rows.
pub(crate) const GAP: f32 = 6.0;
/// A panel narrower than this puts each label above its control.
const BESIDE_MIN: f32 = 260.0;

/// How wide the label column is in a panel `w` wide.
fn label_width(w: f32) -> f32 { (w * 0.36).clamp(84.0, 132.0) }

/// The top line of a panel that has collapsible groups: what the panel is about on the left, and Expand all and Collapse all at the far right,
/// the same in every panel.
pub(crate) fn heading(ui: &mut egui::Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.set_min_height(ROW_H);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ribbon::format_panel::expand_buttons(ui);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(egui::RichText::new(text).strong()).truncate());
            });
        });
    });
    ui.add_space(2.0);
}

/// `text` in Title Case: the larger words start with a capital and the small ones (a, an, the, and, or, of, in, on, to, for, with, as, at, by) do not,
/// except as the first or the last word. Used for the names of what is selected, which the code keeps in capitals.
pub(crate) fn title_case(text: &str) -> String {
    const SMALL: [&str; 14] = ["a", "an", "the", "and", "or", "of", "in", "on", "to", "for", "with", "as", "at", "by"];
    let words: Vec<&str> = text.split_whitespace().collect();
    let last = words.len().saturating_sub(1);
    words.iter().enumerate().map(|(i, w)| {
        let lower = w.to_lowercase();
        if i != 0 && i != last && SMALL.contains(&lower.as_str()) { lower } else {
            let mut c = lower.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }).collect::<Vec<_>>().join(" ")
}

/// The same top line as `heading`, with a grey note after the title and extra buttons before Expand all and Collapse all (the Copy and Paste
/// Style buttons of an object, say).
pub(crate) fn heading_with(ui: &mut egui::Ui, text: &str, note: Option<&str>, extra: impl FnOnce(&mut egui::Ui)) {
    heading_row(ui, text, note, true, extra);
}

/// The top line of a panel that has no collapsible groups (so no Expand all): the title, a grey note, and what is given at the right.
pub(crate) fn heading_plain(ui: &mut egui::Ui, text: &str, note: Option<&str>, extra: impl FnOnce(&mut egui::Ui)) {
    heading_row(ui, text, note, false, extra);
}

fn heading_row(ui: &mut egui::Ui, text: &str, note: Option<&str>, expand: bool, extra: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.set_min_height(ROW_H);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if expand { ribbon::format_panel::expand_buttons(ui); }
            extra(ui);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(egui::RichText::new(text).strong()).truncate());
                if let Some(n) = note { ui.add(egui::Label::new(egui::RichText::new(format!("· {n}")).weak().size(12.0)).truncate()); }
            });
        });
    });
    ui.add_space(2.0);
}

/// A choice of one among a few short options, as buttons of equal width across the row. Returns the one chosen.
pub(crate) fn choice(ui: &mut egui::Ui, labels: &[&str], current: usize) -> Option<usize> {
    let mut chosen = None;
    let n = labels.len().max(1) as f32;
    ui.horizontal(|ui| {
        let gap = ui.spacing().item_spacing.x;
        let w = ((ui.available_width() - gap * (n - 1.0)) / n).max(30.0);
        for (i, l) in labels.iter().enumerate() {
            let r = ui.add(egui::Button::new(*l).selected(i == current).min_size(egui::vec2(w, ROW_H)));
            r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, i == current, l));
            if r.clicked() { chosen = Some(i); }
        }
    });
    // Space below, but only in a column: in a row it would push the row past its edge.
    if !ui.layout().main_dir().is_horizontal() { ui.add_space(GAP - 2.0); }
    chosen
}

/// An icon button of a panel's footer or toolbar: the same size and look in every panel. It needs a tip, since it has no words.
pub(crate) fn tool_button(ui: &mut egui::Ui, icon: char, tip: &str, enabled: bool) -> egui::Response {
    let r = ui.add_enabled(enabled, egui::Button::new(egui::RichText::new(icon.to_string()).family(ribbon::icons()).size(17.0)).min_size(egui::vec2(30.0, 28.0)));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, tip));
    r.on_hover_text(tip)
}

/// A label and a control. `control` is given the width of the control column to fill.
pub(crate) fn row<R>(ui: &mut egui::Ui, label: &str, tip: &str, control: impl FnOnce(&mut egui::Ui, f32) -> R) -> R {
    let w = ui.available_width();
    let r = if w >= BESIDE_MIN {
        let lw = label_width(w);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.set_min_height(ROW_H);
            ui.allocate_ui_with_layout(egui::vec2(lw, ROW_H), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_width(lw);
                let l = ui.add(egui::Label::new(label).wrap());
                if !tip.is_empty() { l.on_hover_text(tip); }
            });
            // The gap after the label comes out of the control's width, so the control ends where the panel does.
            let cw = (ui.max_rect().right() - ui.next_widget_position().x).max(0.0);
            ui.allocate_ui_with_layout(egui::vec2(cw, ROW_H), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_width(cw);
                control(ui, cw)
            }).inner
        }).inner
    } else {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let l = ui.add(egui::Label::new(label).wrap());
            if !tip.is_empty() { l.on_hover_text(tip); }
            let cw = ui.available_width();
            control(ui, cw)
        }).inner
    };
    ui.add_space(GAP - ui.spacing().item_spacing.y.min(GAP));
    r
}

/// A label above its control, whatever the width: for a picker or a list, which need the whole panel.
pub(crate) fn stack<R>(ui: &mut egui::Ui, label: &str, tip: &str, control: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let l = ui.add(egui::Label::new(label).wrap());
    if !tip.is_empty() { l.on_hover_text(tip); }
    ui.add_space(2.0);
    let r = control(ui);
    ui.add_space(GAP);
    r
}

/// Two short controls side by side, each under its own caption (X and Y, Width and Height). The control is drawn by one closure that is told
/// which of the two it is drawing (0 or 1) and its width. In a narrow panel they stack as two ordinary rows.
pub(crate) fn pair(ui: &mut egui::Ui, a: (&str, &str), b: (&str, &str), mut f: impl FnMut(&mut egui::Ui, f32, usize)) {
    let w = ui.available_width();
    if w < 220.0 {
        row(ui, a.0, a.1, |ui, cw| f(ui, cw, 0));
        if !b.0.is_empty() { row(ui, b.0, b.1, |ui, cw| f(ui, cw, 1)); }
        return;
    }
    let half = ((w - 8.0) / 2.0).floor();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 2.0);
        for (i, cap) in [a, b].into_iter().enumerate() {
            ui.vertical(|ui| {
                ui.set_width(half);
                ui.spacing_mut().item_spacing.y = 2.0;
                if cap.0.is_empty() { return; }
                let l = ui.add(egui::Label::new(egui::RichText::new(cap.0).weak().size(11.5)).truncate());
                if !cap.1.is_empty() { l.on_hover_text(cap.1); }
                f(ui, half, i);
            });
        }
    });
    ui.add_space(GAP);
}

/// A small heading inside a group, over a run of rows that belong together (the group's colors, say).
pub(crate) fn subhead(ui: &mut egui::Ui, text: &str) {
    ui.add_space(4.0);
    ui.add(egui::Label::new(egui::RichText::new(text).strong()).wrap());
    ui.add_space(2.0);
}

/// An on/off switch with its words: a pill at the right of the row whose knob slides left (off) or right (on).
/// Returns whether it was changed.
pub(crate) fn toggle(ui: &mut egui::Ui, value: &mut bool, text: &str, tip: &str) -> bool {
    let enabled = ui.is_enabled();
    // In a row of its own the switch fills the row, its pill at the right edge. Among other controls in a line it is only as wide as it needs.
    let inline = ui.layout().main_dir().is_horizontal();
    let pill = egui::vec2(34.0, 18.0);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let color = if enabled { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
    let galley = ui.painter().layout(text.to_string(), font, color, if inline { f32::INFINITY } else { (ui.available_width() - pill.x - 10.0).max(40.0) });
    let w = if inline { galley.size().x + 10.0 + pill.x + 2.0 } else { ui.available_width() };
    let h = galley.size().y.max(ROW_H);
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
    if !tip.is_empty() { resp = resp.on_hover_text(tip); }
    let mut changed = false;
    if resp.clicked() { *value = !*value; resp.mark_changed(); changed = true; }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, *value, text));
    let t = ui.ctx().animate_bool_with_time(resp.id, *value, 0.12);
    let dark = ui.visuals().dark_mode;
    let p = ui.painter();
    p.galley(egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0), galley, color);
    let track = egui::Rect::from_center_size(egui::pos2(rect.right() - pill.x / 2.0 - 1.0, rect.center().y), pill);
    let off_fill = if dark { egui::Color32::from_gray(70) } else { egui::Color32::from_gray(185) };
    let mut on_fill = ribbon::ACCENT;
    let mut off = off_fill;
    if resp.hovered() && enabled { on_fill = ribbon::ACCENT_HOVER; off = if dark { egui::Color32::from_gray(85) } else { egui::Color32::from_gray(170) }; }
    let fill = off.lerp_to_gamma(on_fill, t);
    let fill = if enabled { fill } else { fill.gamma_multiply(0.5) };
    p.rect_filled(track, pill.y / 2.0, fill);
    p.rect_stroke(track, pill.y / 2.0, egui::Stroke::new(1.0, ui.visuals().text_color().gamma_multiply(if *value { 0.0 } else { 0.35 })), egui::StrokeKind::Inside);
    let r = pill.y / 2.0 - 3.0;
    let x = track.left() + pill.y / 2.0 + t * (pill.x - pill.y);
    p.circle_filled(egui::pos2(x, track.center().y), r, egui::Color32::WHITE);
    if resp.has_focus() { p.rect_stroke(track.expand(2.0), pill.y / 2.0 + 2.0, egui::Stroke::new(2.0, ribbon::ACCENT), egui::StrokeKind::Outside); }
    changed
}

/// A line of grey help under a row: for the one thing a person would otherwise get wrong.
pub(crate) fn note(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(egui::RichText::new(text).size(12.0).weak()).wrap());
}

/// A button that fills the control column in a row of its own. Buttons that open a dialog end in "…".
pub(crate) fn button(ui: &mut egui::Ui, text: &str, tip: &str) -> egui::Response {
    let w = ui.available_width();
    let r = ui.add(egui::Button::new(text).truncate().min_size(egui::vec2(w, ROW_H)));
    if tip.is_empty() { r } else { r.on_hover_text(tip) }
}

/// A number with its unit, in a field of one width, at the left edge of the control column.
pub(crate) fn number<N: egui::emath::Numeric>(ui: &mut egui::Ui, label: &str, tip: &str, value: &mut N, range: std::ops::RangeInclusive<N>, suffix: &str) -> bool {
    row(ui, label, tip, |ui, cw| ui.add_sized([cw.min(96.0), ROW_H], egui::DragValue::new(value).range(range).suffix(suffix)).changed())
}

/// The width and height of a swatch tile, and the caption under it.
const SW_W: f32 = 62.0;

/// The theme's colors, a grid of swatches each with its name under it. Returns the index of one that was changed.
pub(crate) fn swatches(ui: &mut egui::Ui, items: &mut [(String, String, Rgba)]) -> Option<usize> {
    let mut changed = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 8.0);
        for (i, (name, tip, c)) in items.iter_mut().enumerate() {
            ui.allocate_ui_with_layout(egui::vec2(SW_W, 60.0), egui::Layout::top_down(egui::Align::Center), |ui| {
                ui.set_min_height(60.0);
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.set_width(SW_W);
                let r = ribbon::color_swatch_sized(ui, c, egui::vec2(SW_W, 26.0));
                if r.0 { changed = Some(i); }
                let tip = if tip.is_empty() { format!("{name}\n{}", c.hex()) } else { format!("{name}: {tip}\n{}", c.hex()) };
                r.1.on_hover_text(tip);
                ui.add(egui::Label::new(egui::RichText::new(name.as_str()).size(11.0).weak()).wrap());
            });
        }
    });
    changed
}

/// What a picker tile draws: the painter, the area for the drawing, and the color to draw in.
pub(crate) type Art<'a> = &'a dyn Fn(&egui::Painter, egui::Rect, egui::Color32);

/// One tile of a picker.
pub(crate) struct Tile<'a> { pub label: &'a str, pub tip: &'a str, pub art: Art<'a> }

const TILE_W: f32 = 64.0;
const TILE_ART_H: f32 = 40.0;
/// The room under a drawing for its name, which may run to two lines.
const TILE_LABEL_H: f32 = 28.0;

/// A visual picker: a tile with a small drawing for each option, wrapping to the width of the panel. Returns the one chosen.
pub(crate) fn picker(ui: &mut egui::Ui, tiles: &[Tile<'_>], current: usize) -> Option<usize> {
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        for (i, t) in tiles.iter().enumerate() {
            let on = i == current;
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(TILE_W, TILE_ART_H + TILE_LABEL_H), egui::Sense::click());
            let v = ui.visuals();
            let ink = if on { ribbon::ACCENT } else { v.widgets.inactive.fg_stroke.color.gamma_multiply(0.9) };
            let fill = if resp.hovered() { v.widgets.hovered.bg_fill } else { v.widgets.inactive.bg_fill };
            let p = ui.painter();
            p.rect_filled(rect, 4.0, fill);
            (t.art)(p, egui::Rect::from_min_size(rect.min + egui::vec2(6.0, 5.0), egui::vec2(TILE_W - 12.0, TILE_ART_H - 4.0)), ink);
            let name_color = if on { v.strong_text_color() } else { v.text_color() };
            let mut job = egui::text::LayoutJob::simple(t.label.to_string(), egui::FontId::proportional(10.5), name_color, TILE_W - 6.0);
            job.halign = egui::Align::Center;
            job.wrap.max_rows = 2;
            let galley = p.layout_job(job);
            p.galley(egui::pos2(rect.center().x, rect.top() + TILE_ART_H + 1.0 + (TILE_LABEL_H - 2.0 - galley.size().y) / 2.0), galley, name_color);
            let stroke = if on { egui::Stroke::new(2.0, ribbon::ACCENT) } else if resp.hovered() { egui::Stroke::new(1.0, ribbon::ACCENT_HOVER) } else { egui::Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color) };
            p.rect_stroke(rect, 4.0, stroke, egui::StrokeKind::Inside);
            resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, t.label));
            let resp = if t.tip.is_empty() { resp } else { resp.on_hover_text(t.tip) };
            if resp.clicked() { chosen = Some(i); }
        }
    });
    chosen
}

/// The small drawings of the pickers, painted from the tile's own color so they follow the theme.
pub(crate) mod art {
    use super::*;

    fn frame(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) { p.rect_stroke(r, 2.0, egui::Stroke::new(1.0, ink), egui::StrokeKind::Inside); }
    fn lines(p: &egui::Painter, r: egui::Rect, ink: egui::Color32, n: usize) {
        for i in 0..n {
            let y = r.top() + 4.0 + i as f32 * 4.0;
            p.line_segment([egui::pos2(r.left() + 3.0, y), egui::pos2(r.right() - 3.0 - (i % 2) as f32 * 4.0, y)], egui::Stroke::new(1.0, ink.gamma_multiply(0.7)));
        }
    }

    fn dashed_line(p: &egui::Painter, r: egui::Rect, ink: egui::Color32, on: f32, off: f32, w: f32) {
        let y = r.center().y;
        let mut x = r.left() + 3.0;
        while x < r.right() - 3.0 {
            let x1 = (x + on).min(r.right() - 3.0);
            p.line_segment([egui::pos2(x, y), egui::pos2(x1, y)], egui::Stroke::new(w, ink));
            x += on + off;
        }
    }
    /// An unbroken line.
    pub fn line_solid(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) { dashed_line(p, r, ink, 1000.0, 0.0, 2.5); }
    /// A line of dots.
    pub fn line_dotted(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) { dashed_line(p, r, ink, 2.5, 3.5, 2.5); }
    /// A line of dashes.
    pub fn line_dashed(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) { dashed_line(p, r, ink, 8.0, 4.0, 2.5); }

    /// No transition: a slide with a stroke through it.
    pub fn tr_none(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) {
        frame(p, r, ink.gamma_multiply(0.6));
        p.line_segment([r.left_bottom() + egui::vec2(3.0, -3.0), r.right_top() + egui::vec2(-3.0, 3.0)], egui::Stroke::new(1.5, ink));
    }
    /// One slide dissolving into the next: a frame with a fading fill.
    pub fn tr_fade(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) {
        frame(p, r, ink);
        let n = 6;
        for i in 0..n {
            let x0 = r.left() + 2.0 + (r.width() - 4.0) * i as f32 / n as f32;
            let x1 = r.left() + 2.0 + (r.width() - 4.0) * (i + 1) as f32 / n as f32;
            p.rect_filled(egui::Rect::from_min_max(egui::pos2(x0, r.top() + 2.0), egui::pos2(x1, r.bottom() - 2.0)), 0.0, ink.gamma_multiply(0.12 + 0.6 * i as f32 / n as f32));
        }
    }
    /// The new slide pushes the old one along.
    pub fn tr_push(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) {
        // The old slide at the left, the new one at the right, and a plain arrow across both showing which way they move.
        frame(p, r, ink.gamma_multiply(0.7));
        let mid = r.center().x;
        p.rect_filled(egui::Rect::from_min_max(r.min + egui::vec2(2.0, 2.0), egui::pos2(mid, r.bottom() - 2.0)), 0.0, ink.gamma_multiply(0.16));
        p.rect_filled(egui::Rect::from_min_max(egui::pos2(mid, r.top() + 2.0), r.max - egui::vec2(2.0, 2.0)), 0.0, ink.gamma_multiply(0.34));
        p.line_segment([egui::pos2(mid, r.top() + 2.0), egui::pos2(mid, r.bottom() - 2.0)], egui::Stroke::new(1.0, ink.gamma_multiply(0.7)));
        let (y, tail, tip) = (r.center().y, mid + r.width() * 0.26, mid - r.width() * 0.26);
        let stroke = egui::Stroke::new(2.0, ink);
        p.line_segment([egui::pos2(tail, y), egui::pos2(tip, y)], stroke);
        p.line_segment([egui::pos2(tip, y), egui::pos2(tip + 4.5, y - 4.0)], stroke);
        p.line_segment([egui::pos2(tip, y), egui::pos2(tip + 4.5, y + 4.0)], stroke);
    }
    /// An edge moving across and uncovering the new slide.
    pub fn tr_wipe(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) {
        frame(p, r, ink);
        let x = r.left() + r.width() * 0.55;
        p.rect_filled(egui::Rect::from_min_max(r.min + egui::vec2(2.0, 2.0), egui::pos2(x, r.bottom() - 2.0)), 0.0, ink.gamma_multiply(0.5));
        p.line_segment([egui::pos2(x, r.top() + 1.0), egui::pos2(x, r.bottom() - 1.0)], egui::Stroke::new(1.5, ink));
    }
    /// Opening from the middle.
    pub fn tr_split(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) {
        frame(p, r, ink);
        let mid = r.center().x;
        p.rect_filled(egui::Rect::from_min_max(egui::pos2(mid - r.width() * 0.18, r.top() + 2.0), egui::pos2(mid + r.width() * 0.18, r.bottom() - 2.0)), 0.0, ink.gamma_multiply(0.5));
        for d in [-1.0f32, 1.0] {
            let x = mid + d * r.width() * 0.3;
            p.line_segment([egui::pos2(x, r.center().y), egui::pos2(x + d * 5.0, r.center().y)], egui::Stroke::new(1.5, ink));
        }
    }
    /// A slide sliding over another.
    pub fn tr_cover(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) {
        frame(p, r, ink.gamma_multiply(0.6));
        let top = egui::Rect::from_min_max(egui::pos2(r.left() + r.width() * 0.3, r.top() + 3.0), egui::pos2(r.right() - 1.0, r.bottom() - 3.0));
        p.rect_filled(top, 2.0, ink.gamma_multiply(0.45));
        p.rect_stroke(top, 2.0, egui::Stroke::new(1.0, ink), egui::StrokeKind::Inside);
    }
    /// A slide sliding away to show another.
    pub fn tr_uncover(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) {
        p.rect_filled(r.shrink(1.0), 2.0, ink.gamma_multiply(0.2));
        let top = egui::Rect::from_min_max(egui::pos2(r.left() - 0.0, r.top() + 3.0), egui::pos2(r.right() - r.width() * 0.35, r.bottom() - 3.0));
        p.rect_filled(top, 2.0, ink.gamma_multiply(0.45));
        p.rect_stroke(top, 2.0, egui::Stroke::new(1.0, ink), egui::StrokeKind::Inside);
        frame(p, r, ink.gamma_multiply(0.6));
    }
    /// Growing from the middle.
    pub fn tr_zoom(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) {
        frame(p, r, ink.gamma_multiply(0.6));
        p.rect_stroke(r.shrink2(egui::vec2(r.width() * 0.2, r.height() * 0.2)), 1.0, egui::Stroke::new(1.0, ink.gamma_multiply(0.8)), egui::StrokeKind::Inside);
        p.rect_filled(r.shrink2(egui::vec2(r.width() * 0.34, r.height() * 0.32)), 1.0, ink.gamma_multiply(0.55));
    }
    /// Scattered pieces.
    pub fn tr_dissolve(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) {
        frame(p, r, ink.gamma_multiply(0.6));
        let mut k: u32 = 7;
        for gx in 0..8 {
            for gy in 0..4 {
                k = k.wrapping_mul(1103515245).wrapping_add(12345);
                if !(k >> 16).is_multiple_of(3) {
                    let c = egui::pos2(r.left() + 4.0 + gx as f32 * (r.width() - 8.0) / 7.0, r.top() + 4.0 + gy as f32 * (r.height() - 8.0) / 3.0);
                    p.rect_filled(egui::Rect::from_center_size(c, egui::vec2(2.5, 2.5)), 0.0, ink.gamma_multiply(0.75));
                }
            }
        }
    }

    /// A column of entries at the left of the page.
    pub fn nav_sidebar(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) {
        frame(p, r, ink);
        let side = egui::Rect::from_min_max(r.min, egui::pos2(r.left() + r.width() * 0.32, r.bottom()));
        p.rect_filled(side, 2.0, ink.gamma_multiply(0.35));
        lines(p, egui::Rect::from_min_max(side.min + egui::vec2(0.0, 2.0), side.max), ink, 4);
    }
    /// A column of entries at the right of the page.
    pub fn nav_sidebar_right(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) {
        frame(p, r, ink);
        let side = egui::Rect::from_min_max(egui::pos2(r.right() - r.width() * 0.32, r.top()), r.max);
        p.rect_filled(side, 2.0, ink.gamma_multiply(0.35));
        lines(p, egui::Rect::from_min_max(side.min + egui::vec2(0.0, 2.0), side.max), ink, 4);
    }
    /// A page with nothing beside it.
    pub fn nav_none(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) {
        frame(p, r, ink);
        lines(p, egui::Rect::from_min_max(r.min + egui::vec2(6.0, 2.0), r.max - egui::vec2(6.0, 0.0)), ink, 4);
    }
    /// A bubble at the bottom left.
    pub fn nav_compact(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) {
        frame(p, r, ink);
        p.circle_filled(egui::pos2(r.left() + 9.0, r.bottom() - 8.0), 5.0, ink);
        lines(p, egui::Rect::from_min_max(egui::pos2(r.left() + 16.0, r.top()), r.max), ink, 3);
    }
    /// A list that slides down from the top bar.
    pub fn nav_overlay(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) {
        frame(p, r, ink);
        p.rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(r.width(), 5.0)), 2.0, ink.gamma_multiply(0.5));
        let list = egui::Rect::from_min_size(r.min + egui::vec2(6.0, 7.0), egui::vec2(r.width() * 0.55, r.height() * 0.62));
        p.rect_filled(list, 2.0, ink.gamma_multiply(0.3));
        lines(p, list, ink, 3);
    }
    /// The page's shape: a rectangle with the proportions given (width over height).
    pub fn page(p: &egui::Painter, r: egui::Rect, ink: egui::Color32, aspect: f32) {
        let h = r.height().min(r.width() / aspect).min(r.height());
        let size = if r.width() / aspect <= r.height() { egui::vec2(r.width(), r.width() / aspect) } else { egui::vec2(h * aspect, h) };
        let page = egui::Rect::from_center_size(r.center(), size);
        p.rect_filled(page, 2.0, ink.gamma_multiply(0.25));
        p.rect_stroke(page, 2.0, egui::Stroke::new(1.0, ink), egui::StrokeKind::Inside);
    }
    fn rule(p: &egui::Painter, a: egui::Pos2, w: f32, ink: egui::Color32, strong: bool) {
        p.line_segment([a, a + egui::vec2(w, 0.0)], egui::Stroke::new(if strong { 2.0 } else { 1.0 }, ink.gamma_multiply(if strong { 1.0 } else { 0.7 })));
    }
    /// The cover styles: where the title and the picture sit on the title page.
    pub fn cover(p: &egui::Painter, r: egui::Rect, ink: egui::Color32, style: &str) {
        frame(p, r, ink);
        let pic = |p: &egui::Painter, rr: egui::Rect| p.rect_filled(rr, 1.0, ink.gamma_multiply(0.4));
        let (l, t, w, h) = (r.left(), r.top(), r.width(), r.height());
        match style {
            "centered" => { rule(p, egui::pos2(l + w * 0.25, t + 6.0), w * 0.5, ink, true); rule(p, egui::pos2(l + w * 0.32, t + 11.0), w * 0.36, ink, false); pic(p, egui::Rect::from_min_size(egui::pos2(l + w * 0.2, t + 16.0), egui::vec2(w * 0.6, h - 20.0))); }
            "centered_overlay" => { pic(p, r.shrink(1.0)); rule(p, egui::pos2(l + w * 0.25, t + h * 0.4), w * 0.5, ink, true); rule(p, egui::pos2(l + w * 0.32, t + h * 0.4 + 6.0), w * 0.36, ink, false); }
            "left" => { rule(p, egui::pos2(l + 5.0, t + 6.0), w * 0.5, ink, true); rule(p, egui::pos2(l + 5.0, t + 11.0), w * 0.36, ink, false); pic(p, egui::Rect::from_min_size(egui::pos2(l + 5.0, t + 16.0), egui::vec2(w * 0.6, h - 20.0))); }
            "left_overlay" => { pic(p, r.shrink(1.0)); rule(p, egui::pos2(l + 5.0, t + h * 0.4), w * 0.5, ink, true); rule(p, egui::pos2(l + 5.0, t + h * 0.4 + 6.0), w * 0.36, ink, false); }
            "split_left" => { pic(p, egui::Rect::from_min_size(egui::pos2(l + 4.0, t + 4.0), egui::vec2(w * 0.4, h - 8.0))); rule(p, egui::pos2(l + w * 0.5, t + h * 0.35), w * 0.4, ink, true); rule(p, egui::pos2(l + w * 0.5, t + h * 0.35 + 6.0), w * 0.3, ink, false); }
            "split_right" => { pic(p, egui::Rect::from_min_size(egui::pos2(l + w * 0.56, t + 4.0), egui::vec2(w * 0.4, h - 8.0))); rule(p, egui::pos2(l + 5.0, t + h * 0.35), w * 0.4, ink, true); rule(p, egui::pos2(l + 5.0, t + h * 0.35 + 6.0), w * 0.3, ink, false); }
            "split_image_left" => { pic(p, egui::Rect::from_min_size(r.min + egui::vec2(1.0, 1.0), egui::vec2(w * 0.45, h - 2.0))); rule(p, egui::pos2(l + w * 0.52, t + h * 0.35), w * 0.4, ink, true); rule(p, egui::pos2(l + w * 0.52, t + h * 0.35 + 6.0), w * 0.3, ink, false); }
            _ => { pic(p, egui::Rect::from_min_size(egui::pos2(l + w * 0.55, t + 1.0), egui::vec2(w * 0.45 - 1.0, h - 2.0))); rule(p, egui::pos2(l + 5.0, t + h * 0.35), w * 0.4, ink, true); rule(p, egui::pos2(l + 5.0, t + h * 0.35 + 6.0), w * 0.3, ink, false); }
        }
    }
    /// The section header styles.
    pub fn header(p: &egui::Painter, r: egui::Rect, ink: egui::Color32, style: &str) {
        frame(p, r, ink);
        let (l, t, w) = (r.left(), r.top(), r.width());
        let body = |p: &egui::Painter, from: f32| { for i in 0..3 { rule(p, egui::pos2(l + 5.0, from + 4.0 + i as f32 * 5.0), w * if i == 2 { 0.4 } else { 0.7 }, ink, false); } };
        match style {
            "band" => { p.rect_filled(egui::Rect::from_min_size(r.min + egui::vec2(1.0, 1.0), egui::vec2(w - 2.0, 14.0)), 1.0, ink.gamma_multiply(0.3)); rule(p, egui::pos2(l + 5.0, t + 8.0), w * 0.45, ink, true); body(p, t + 15.0); }
            "centered" => { p.rect_filled(egui::Rect::from_min_size(r.min + egui::vec2(1.0, 1.0), egui::vec2(w - 2.0, 14.0)), 1.0, ink.gamma_multiply(0.3)); rule(p, egui::pos2(l + w * 0.28, t + 8.0), w * 0.44, ink, true); body(p, t + 15.0); }
            "bold" => { p.rect_filled(egui::Rect::from_min_size(r.min + egui::vec2(1.0, 1.0), egui::vec2(w - 2.0, 14.0)), 1.0, ink.gamma_multiply(0.85)); rule(p, egui::pos2(l + 5.0, t + 8.0), w * 0.45, egui::Color32::WHITE, true); body(p, t + 15.0); }
            "picture" => {
                let band = egui::Rect::from_min_size(r.min + egui::vec2(1.0, 1.0), egui::vec2(w - 2.0, 15.0));
                p.rect_filled(band, 1.0, ink.gamma_multiply(0.6));
                p.add(egui::Shape::convex_polygon(vec![band.left_bottom(), band.left_bottom() + egui::vec2(w * 0.22, -8.0), band.left_bottom() + egui::vec2(w * 0.4, 0.0)], ink.gamma_multiply(0.9), egui::Stroke::NONE));
                rule(p, egui::pos2(l + 5.0, t + 6.0), w * 0.4, egui::Color32::WHITE, true);
                body(p, t + 16.0);
            }
            _ => { rule(p, egui::pos2(l + 5.0, t + 7.0), w * 0.45, ink, true); rule(p, egui::pos2(l + 5.0, t + 11.0), w - 10.0, ink, false); body(p, t + 12.0); }
        }
    }
    /// A heading of the level given (1 to 3 for H2 to H4), in a sketch of an outline: three bars, each indented a step further, with the one
    /// for this level drawn bold and the others faint. The bolder the bar, the bigger the heading.
    pub fn heading_level(p: &egui::Painter, r: egui::Rect, ink: egui::Color32, level: u8) {
        frame(p, r, ink);
        let on = (level.clamp(1, 3) - 1) as usize;
        let thick = [5.0f32, 4.0, 3.0][on];
        for i in 0..3 {
            let y = r.top() + 9.0 + i as f32 * 9.0;
            let x = r.left() + 5.0 + i as f32 * 7.0;
            let len = (r.width() - 12.0 - i as f32 * 7.0).max(8.0) * 0.8;
            let (w, c) = if i == on { (thick, ink) } else { (2.0, ink.gamma_multiply(0.35)) };
            p.line_segment([egui::pos2(x, y), egui::pos2(x + len, y)], egui::Stroke::new(w, c));
        }
    }
    /// A picture block at a fraction of the page's width, with its caption.
    pub fn image_width(p: &egui::Painter, r: egui::Rect, ink: egui::Color32, frac: f32) {
        frame(p, r, ink);
        let w = (r.width() - 10.0) * frac;
        let pic = egui::Rect::from_center_size(egui::pos2(r.center().x, r.top() + 4.0 + 12.0), egui::vec2(w, 20.0));
        p.rect_filled(pic, 1.0, ink.gamma_multiply(0.4));
        rule(p, egui::pos2(r.center().x - w * 0.3, pic.bottom() + 4.0), w * 0.6, ink, false);
    }
    /// A picture beside text.
    pub fn picture_side(p: &egui::Painter, r: egui::Rect, ink: egui::Color32, right: bool) {
        frame(p, r, ink);
        let pw = r.width() * 0.4;
        let pic_x = if right { r.right() - pw - 4.0 } else { r.left() + 4.0 };
        p.rect_filled(egui::Rect::from_min_size(egui::pos2(pic_x, r.top() + 5.0), egui::vec2(pw, r.height() - 10.0)), 1.0, ink.gamma_multiply(0.4));
        let tx = if right { r.left() + 5.0 } else { r.left() + pw + 9.0 };
        for i in 0..4 { rule(p, egui::pos2(tx, r.top() + 8.0 + i as f32 * 5.0), r.width() * 0.45 - if i == 3 { 6.0 } else { 0.0 }, ink, i == 0); }
    }
    /// The layouts of a list of items.
    pub fn items(p: &egui::Painter, r: egui::Rect, ink: egui::Color32, kind: &str) {
        frame(p, r, ink);
        let (l, t, w, h) = (r.left(), r.top(), r.width(), r.height());
        match kind {
            "Accordion" => { for i in 0..3 { let y = t + 4.0 + i as f32 * 8.0 + if i > 0 { 6.0 } else { 0.0 }; p.rect_filled(egui::Rect::from_min_size(egui::pos2(l + 4.0, y), egui::vec2(w - 8.0, 5.0)), 1.0, ink.gamma_multiply(0.45)); if i == 0 { rule(p, egui::pos2(l + 6.0, y + 9.0), w * 0.6, ink, false); } } }
            "Tabs" => { for i in 0..3 { p.rect_filled(egui::Rect::from_min_size(egui::pos2(l + 4.0 + i as f32 * (w - 8.0) / 3.0, t + 4.0), egui::vec2((w - 8.0) / 3.0 - 2.0, 6.0)), 1.0, ink.gamma_multiply(if i == 0 { 0.8 } else { 0.35 })); } for i in 0..2 { rule(p, egui::pos2(l + 6.0, t + 16.0 + i as f32 * 5.0), w * 0.7, ink, false); } }
            "Process" => { for i in 0..3 { let y = t + 6.0 + i as f32 * 9.0; p.circle_filled(egui::pos2(l + 8.0, y), 3.0, ink); rule(p, egui::pos2(l + 15.0, y), w * 0.5, ink, false); } }
            "Timeline" => { p.line_segment([egui::pos2(l + 8.0, t + 4.0), egui::pos2(l + 8.0, t + h - 4.0)], egui::Stroke::new(1.0, ink)); for i in 0..3 { let y = t + 6.0 + i as f32 * 9.0; p.circle_filled(egui::pos2(l + 8.0, y), 2.5, ink); rule(p, egui::pos2(l + 15.0, y), w * 0.5, ink, false); } }
            _ => { p.rect_filled(egui::Rect::from_min_size(egui::pos2(l + 10.0, t + 8.0), egui::vec2(w * 0.5, h * 0.5)), 2.0, ink.gamma_multiply(0.3)); p.rect_stroke(egui::Rect::from_min_size(egui::pos2(l + 10.0, t + 8.0), egui::vec2(w * 0.5, h * 0.5)), 2.0, egui::Stroke::new(1.0, ink), egui::StrokeKind::Inside); p.rect_filled(egui::Rect::from_min_size(egui::pos2(l + 5.0, t + 3.0), egui::vec2(w * 0.5, h * 0.5)), 2.0, ink.gamma_multiply(0.55)); }
        }
    }
    /// A bar that fills.
    pub fn progress_bar(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) {
        let track = egui::Rect::from_center_size(r.center(), egui::vec2(r.width() - 6.0, 6.0));
        p.rect_filled(track, 3.0, ink.gamma_multiply(0.3));
        p.rect_filled(egui::Rect::from_min_size(track.min, egui::vec2(track.width() * 0.6, track.height())), 3.0, ink);
    }
    /// A ring that fills.
    pub fn progress_circle(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) {
        let c = r.center();
        p.circle_stroke(c, 12.0, egui::Stroke::new(3.0, ink.gamma_multiply(0.3)));
        let pts: Vec<egui::Pos2> = (0..=18).map(|i| { let a = -std::f32::consts::FRAC_PI_2 + i as f32 / 18.0 * std::f32::consts::TAU * 0.65; c + egui::vec2(a.cos(), a.sin()) * 12.0 }).collect();
        p.add(egui::Shape::line(pts, egui::Stroke::new(3.0, ink)));
    }
    /// Complete or not, and nothing more.
    /// A card and a button drawn with the given corner radius (the corner-style tiles).
    fn corners(p: &egui::Painter, r: egui::Rect, ink: egui::Color32, radius: f32, pill: f32) {
        let card = egui::Rect::from_min_size(r.min + egui::vec2(4.0, 4.0), egui::vec2(r.width() - 8.0, r.height() * 0.58));
        p.rect_stroke(card, radius, egui::Stroke::new(1.5, ink), egui::StrokeKind::Inside);
        let btn = egui::Rect::from_min_size(egui::pos2(card.min.x, card.max.y + 5.0), egui::vec2(r.width() * 0.42, 9.0));
        p.rect_filled(btn, pill.min(4.5), ink.gamma_multiply(0.6));
    }
    pub fn corners_square(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) { corners(p, r, ink, 0.0, 0.0); }
    pub fn corners_subtle(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) { corners(p, r, ink, 3.0, 1.5); }
    pub fn corners_rounded(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) { corners(p, r, ink, 6.0, 3.0); }
    pub fn corners_pill(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) { corners(p, r, ink, 9.0, 4.5); }
    pub fn progress_status(p: &egui::Painter, r: egui::Rect, ink: egui::Color32) {
        let c = r.center();
        p.circle_stroke(c, 11.0, egui::Stroke::new(2.0, ink));
        p.line_segment([c + egui::vec2(-5.0, 0.0), c + egui::vec2(-1.5, 4.0)], egui::Stroke::new(2.0, ink));
        p.line_segment([c + egui::vec2(-1.5, 4.0), c + egui::vec2(5.5, -4.5)], egui::Stroke::new(2.0, ink));
    }
}
