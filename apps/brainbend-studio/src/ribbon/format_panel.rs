//! The formatting accordion of the Properties tab, laid out like a game-engine inspector: a bar for each group that opens to
//! rows, each with its name on the left and its control on the right. The controls edit the same data as the ribbon's.
use super::*;
use crate::panel;

const BAR_H: f32 = 24.0;
const ROW_H: f32 = 22.0;

/// A group's bar. Click it to open the rows below; clicking the open one closes it. By default opening one closes the one that
/// was open (the "Open one section at a time" option). Until something has been chosen, the first bar that asks to start open is the open one.
pub(crate) fn section(ui: &mut egui::Ui, id: &str, title: &str, default_open: bool, body: impl FnOnce(&mut egui::Ui)) {
    // Which list of bars this is (the slide's or an object's): each keeps its own open bar.
    let scope: u8 = ui.ctx().data(|d| d.get_temp(egui::Id::new("format-bar-scope"))).unwrap_or(0);
    let key = egui::Id::new(("format-bar-open", scope));
    let mut current: Option<Vec<String>> = ui.ctx().data(|d| d.get_temp(key));
    // Expand all / Collapse all: asked for in one pass, answered by every bar drawn in it or the next.
    let ask: Option<(u64, bool)> = ui.ctx().data(|d| d.get_temp(egui::Id::new("format-bar-all")));
    if let Some((pass, expand)) = ask {
        let now = ui.ctx().cumulative_pass_nr();
        if now >= pass && now <= pass + 1 {
            let mut ids = current.take().unwrap_or_default();
            ids.retain(|o| o != id);
            if expand { ids.push(id.to_string()); }
            ui.ctx().data_mut(|d| d.insert_temp(key, ids.clone()));
            current = Some(ids);
        }
    }
    if current.is_none() && default_open {
        current = Some(vec![id.to_string()]);
        ui.ctx().data_mut(|d| d.insert_temp(key, current.clone().unwrap()));
    }
    let open = current.as_ref().is_some_and(|o| o.iter().any(|x| x == id));
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), BAR_H), egui::Sense::click());
    let dark = ui.visuals().dark_mode;
    let base = if dark { egui::Color32::from_gray(40) } else { egui::Color32::from_gray(228) };
    let fill = if resp.hovered() { if dark { egui::Color32::from_gray(50) } else { egui::Color32::from_gray(218) } } else { base };
    ui.painter().rect_filled(rect, 0.0, fill);
    let line = ui.visuals().text_color().gamma_multiply(0.20);
    ui.painter().line_segment([rect.left_top(), rect.right_top()], egui::Stroke::new(1.0, line));
    ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], egui::Stroke::new(1.0, line));
    // How far open this bar is, 0 to 1: it eases over, so one bar closes while the next opens.
    let t = ui.ctx().animate_bool_with_time_and_easing(egui::Id::new(("format-bar-anim", id)), open, 0.16, egui::emath::easing::cubic_out);
    // The arrow turns from pointing right to pointing down.
    let c = rect.left_center() + egui::vec2(11.0, 0.0);
    let col = ui.visuals().text_color().gamma_multiply(0.7);
    let turn = egui::emath::Rot2::from_angle(t * std::f32::consts::FRAC_PI_2);
    let pts: Vec<egui::Pos2> = [egui::vec2(-2.5, -4.0), egui::vec2(-2.5, 4.0), egui::vec2(3.0, 0.0)].iter().map(|v| c + turn * *v).collect();
    ui.painter().add(egui::Shape::convex_polygon(pts, col, egui::Stroke::NONE));
    ui.painter().text(egui::pos2(rect.left() + 24.0, rect.center().y), egui::Align2::LEFT_CENTER, title, egui::FontId::proportional(13.0), ui.visuals().strong_text_color());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
    if resp.clicked() {
        let one_at_a_time = ui.ctx().data(|d| d.get_temp(egui::Id::new("format-one-open"))).unwrap_or(true);
        let mut ids = current.unwrap_or_default();
        if open { ids.retain(|o| o != id); } else { if one_at_a_time { ids.clear(); } ids.push(id.to_string()); }
        ui.ctx().data_mut(|d| d.insert_temp(key, ids));
    }
    let height_key = egui::Id::new(("format-bar-height", id));
    let frame = || egui::Frame::new().inner_margin(egui::Margin { left: 10, right: 8, top: 6, bottom: 8 });
    if t >= 1.0 {
        let shown = frame().show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 5.0);
            body(ui);
        });
        ui.ctx().data_mut(|d| d.insert_temp(height_key, shown.response.rect.height()));
    } else if t > 0.0 {
        // Opening or closing: the rows are drawn at their full size, but only the part that has slid into view shows.
        let top = ui.cursor().min;
        let width = ui.available_width();
        let known: f32 = ui.ctx().data(|d| d.get_temp(height_key)).unwrap_or(0.0);
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(top, egui::vec2(width, 4000.0))));
        let visible = if known > 0.0 { known * t } else { 400.0 * t };
        inner.set_clip_rect(egui::Rect::from_min_size(top, egui::vec2(width, visible)).intersect(ui.clip_rect()));
        frame().show(&mut inner, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 5.0);
            body(ui);
        });
        let full = inner.min_rect().height();
        ui.ctx().data_mut(|d| d.insert_temp(height_key, full));
        ui.allocate_space(egui::vec2(width, full * t));
    }
}

/// Copy Style and Paste Style for the heading row (in a right-to-left layout, after the expand buttons). Returns (copy, paste).
pub(crate) fn style_buttons(ui: &mut egui::Ui, can_paste: bool) -> (bool, bool) {
    // Right-to-left: Paste is added first, so Copy ends up on its left.
    let paste = ui.add_enabled_ui(can_paste, |ui| icon_button(ui, '\u{e196}', false, "Paste Style")).inner.clicked();
    let copy = icon_button(ui, PAINTER, false, "Copy Style").clicked();
    (copy, paste)
}

/// A small square button holding a solid triangle, pointing down or up.
fn triangle_button(ui: &mut egui::Ui, down: bool, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::click());
    if resp.hovered() { ui.painter().rect_filled(rect, 4.0, ui.visuals().widgets.hovered.weak_bg_fill); }
    let c = rect.center();
    let d = if down { 1.0 } else { -1.0 };
    let pts = vec![c + egui::vec2(-4.5, -2.5 * d), c + egui::vec2(4.5, -2.5 * d), c + egui::vec2(0.0, 3.0 * d)];
    ui.painter().add(egui::Shape::convex_polygon(pts, ui.visuals().text_color().gamma_multiply(0.8), egui::Stroke::NONE));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    resp.on_hover_text(tip)
}

/// Two small triangle buttons, Expand all (down) and Collapse all (up), for the right end of a panel's heading row (put them in a
/// right-to-left layout, before anything else, so they stay at the far right).
pub(crate) fn expand_buttons(ui: &mut egui::Ui) {
    let mut ask = None;
    // Right-to-left, so Collapse all is added first and ends up on the right.
    if triangle_button(ui, false, "Collapse All").clicked() { ask = Some(false); }
    if triangle_button(ui, true, "Expand All").clicked() { ask = Some(true); }
    if let Some(expand) = ask {
        let pass = ui.ctx().cumulative_pass_nr();
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("format-bar-all"), (pass, expand)));
        ui.ctx().request_repaint();
    }
}

/// One setting: its name on the left (or above, in a narrow panel), its control filling the rest of the row. The same row as every other panel's
/// (`crate::panel::row`), so the Properties panels of slides, layers and objects line up with Project Settings and a web lesson's panels.
pub(crate) fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui, f32)) {
    crate::panel::row(ui, label, "", |ui, w| add(ui, w));
}

/// A row whose control returns whether it changed, for callers that need the answer back.
pub(crate) fn row_value(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui, f32) -> bool) -> bool {
    crate::panel::row(ui, label, "", |ui, w| add(ui, w))
}

/// A bar of the color, as wide as the row; it opens the same color choices as the ribbon.
pub(crate) fn color_field(ui: &mut egui::Ui, w: f32, cur: &mut Option<Rgba>, none_label: Option<&str>) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, ROW_H), egui::Sense::click());
    match cur {
        Some(c) => {
            ui.painter().rect_filled(rect, 3.0, color(*c));
            // The color's code, in black or white, whichever reads on it, so even a near-black color can be told from the panel.
            let lum = 0.299 * c.0 as f32 + 0.587 * c.1 as f32 + 0.114 * c.2 as f32;
            let ink = if lum > 140.0 { egui::Color32::from_gray(20) } else { egui::Color32::WHITE };
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, format!("#{:02X}{:02X}{:02X}", c.0, c.1, c.2), egui::FontId::proportional(11.5), ink);
        }
        None => {
            ui.painter().rect_filled(rect, 3.0, ui.visuals().extreme_bg_color);
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, none_label.unwrap_or("None"), egui::FontId::proportional(12.0), ui.visuals().weak_text_color());
        }
    }
    ui.painter().rect_stroke(rect, 3.0, egui::Stroke::new(1.0, ui.visuals().text_color().gamma_multiply(0.6)), egui::StrokeKind::Inside);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Color"));
    let mut changed = false;
    egui::Popup::from_toggle_button_response(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        changed = color_popup(ui, cur, none_label);
    });
    changed
}

/// A drop-down exactly as wide as the row, its list filled by `content`. It is drawn here, not by egui's ComboBox (whose width varies by a few
/// pixels with the layout it is in), so every drop-down of every panel starts and ends exactly where the fields beside it do. A long choice is
/// cut short at the box.
pub(crate) fn fit_combo(ui: &mut egui::Ui, id: &str, w: f32, shown: &str, content: impl FnOnce(&mut egui::Ui)) {
    fit_combo_closing(ui, id, w, shown, egui::PopupCloseBehavior::CloseOnClick, content);
}

/// `fit_combo` with a choice of when its list closes (a list with a search box stays open until the click is outside it).
pub(crate) fn fit_combo_closing(ui: &mut egui::Ui, id: &str, w: f32, shown: &str, close: egui::PopupCloseBehavior, content: impl FnOnce(&mut egui::Ui)) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, ROW_H), egui::Sense::click());
    resp.widget_info(|| {
        let mut info = egui::WidgetInfo::new(egui::WidgetType::ComboBox);
        info.enabled = true;
        info.current_text_value = Some(shown.to_string());
        info
    });
    if ui.is_rect_visible(rect) {
        let v = *ui.style().interact(&resp);
        ui.painter().rect(rect, v.corner_radius, v.weak_bg_fill, v.bg_stroke, egui::StrokeKind::Inside);
        let text_rect = egui::Rect::from_min_max(rect.min + egui::vec2(8.0, 0.0), egui::pos2(rect.right() - 22.0, rect.bottom()));
        let galley = ui.painter().layout_no_wrap(shown.to_string(), egui::TextStyle::Button.resolve(ui.style()), v.fg_stroke.color);
        let at = egui::pos2(text_rect.left(), rect.center().y - galley.size().y / 2.0);
        ui.painter().with_clip_rect(text_rect).galley(at, galley, v.fg_stroke.color);
        chevron(ui.painter(), egui::pos2(rect.right() - 12.0, rect.center().y), 3.5, v.fg_stroke.color);
    }
    egui::Popup::from_toggle_button_response(&resp).id(egui::Id::new(("fit-combo", id))).close_behavior(close).show(|ui| {
        ui.set_min_width((w - 8.0).max(60.0));
        content(ui);
    });
}

/// A drop-down of plain choices: returns the choice made, if any.
pub(crate) fn pick<T: PartialEq + Copy>(ui: &mut egui::Ui, id: &str, w: f32, shown: &str, options: &[(T, &str)], cur: Option<T>) -> Option<T> {
    let mut picked = None;
    fit_combo(ui, id, w, shown, |ui| {
        for (v, l) in options {
            if ui.selectable_label(cur == Some(*v), *l).clicked() { picked = Some(*v); }
        }
    });
    picked
}

fn number(ui: &mut egui::Ui, w: f32, v: &mut f32, range: std::ops::RangeInclusive<f32>, suffix: &str) -> bool {
    ui.add_sized([w, ROW_H], egui::DragValue::new(v).range(range).suffix(suffix)).changed()
}

impl App {
    /// The formatting bars for the selected object (the panel's heading and Copy Style button are above them).
    pub(crate) fn format_accordion(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.ctx().data_mut(|d| { d.insert_temp(egui::Id::new("format-bar-scope"), 0u8); d.insert_temp(egui::Id::new("panel-compact"), true); });
        let primary = self.ribbon_target();
        let Some(_) = primary else { ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("panel-compact"), false)); return };
        let mut edited = primary.clone();
        let obj = edited.as_mut().unwrap();
        let mut changed = false;
        let is_media = matches!(obj.kind, Kind::Image | Kind::Video | Kind::Audio | Kind::Web(_) | Kind::Pano(_) | Kind::Unsupported(_));
        let is_line = matches!(obj.kind, Kind::Line | Kind::LineUp);
        let has_text = !is_media && !is_line && !matches!(obj.kind, Kind::Path(_) | Kind::Hotspot);
        let draws = !matches!(obj.kind, Kind::Video | Kind::Audio | Kind::Web(_) | Kind::Pano(_) | Kind::Unsupported(_) | Kind::Hotspot);
        // What belongs to this kind of object comes first (a picture's crop, a table's rows, a button's styles).
        if self.format_title().is_some() {
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("panel-groups"), true));
            self.format_groups(ui, obj, &mut changed);
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("panel-groups"), false));
        }
        if has_text {
            self.panel_text(ui, obj, &mut changed);
            self.panel_paragraph(ui, obj, &mut changed);
        }
        if draws { panel_fill_and_line(ui, obj, &mut changed); }
        if draws && !is_line { panel_effects(ui, obj, &mut changed); }
        if !matches!(obj.kind, Kind::Hotspot) { panel_animation(ui, obj, &mut changed); }
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("panel-compact"), false));
        if let (true, Some(before), Some(after)) = (changed, primary.as_ref(), edited.as_ref()) {
            self.apply_object_edit(ctx, before, after);
        }
    }

    fn panel_text(&mut self, ui: &mut egui::Ui, obj: &mut Object, changed: &mut bool) {
        let open = matches!(obj.kind, Kind::Text);
        section(ui, "text", "Text Formatting", open, |ui| {
            row(ui, "Style", |ui, w| self.text_styles_menu(ui, w));
            row(ui, "Font", |ui, w| { *changed |= crate::font_store::font_menu(ui, "pf-font", &mut obj.style.font_family, w); });
            row(ui, "Size", |ui, w| {
                *changed |= number(ui, w, &mut obj.style.size, 4.0..=400.0, " pt");
            });
            // While text is selected on the slide these format just the selection.
            let part = self.view.text_sel;
            let (ra, rb) = part.unwrap_or((0, usize::MAX));
            let span: Vec<Fmt> = obj.char_fmts().into_iter().enumerate().filter(|(i, _)| *i >= ra && *i < rb).map(|(_, (_, f))| f).collect();
            let all_strike = !span.is_empty() && span.iter().all(|f| f.strike.unwrap_or(false));
            let mut hl = span.first().and_then(|f| f.highlight);
            let mut hl_changed = false;
            panel::pair(ui, ("Color", ""), ("Highlight", ""), |ui, w, i| {
                if i == 0 {
                    let mut c = Some(obj.style.color);
                    if color_field(ui, w, &mut c, None) { if let Some(c) = c { obj.style.color = c; *changed = true; } }
                } else { hl_changed = color_field(ui, w, &mut hl, Some("None")); }
            });
            if hl_changed { self.edit_text_range(move |o, a, b, _| o.format_range(a, b, &Attr::Highlight(hl))); }
            row(ui, "Emphasis", |ui, _| {
                if icon_button(ui, BOLD, obj.style.bold, "Bold (⌘B)").clicked() {
                    if part.is_some() { self.format_selection(Attr::ToggleBold); } else { obj.style.bold = !obj.style.bold; *changed = true; }
                }
                if icon_button(ui, ITALIC, obj.style.italic, "Italic (⌘I)").clicked() {
                    if part.is_some() { self.format_selection(Attr::ToggleItalic); } else { obj.style.italic = !obj.style.italic; *changed = true; }
                }
                if icon_button(ui, UNDERLINE, obj.style.underline, "Underline (⌘U)").clicked() {
                    if part.is_some() { self.format_selection(Attr::ToggleUnderline); } else { obj.style.underline = !obj.style.underline; *changed = true; }
                }
                if icon_button(ui, STRIKE, all_strike, "Strikethrough").clicked() { self.edit_text_range(|o, a, b, _| o.format_range(a, b, &Attr::ToggleStrike)); }
            });
            row(ui, "Link", |ui, w| {
                let can = !obj.text.is_empty() && !matches!(obj.kind, Kind::Input(_) | Kind::Slider(_));
                // The address of the chosen words, or of the first linked words when none are chosen.
                let cur: String = span.iter().find_map(|f| f.link.clone()).unwrap_or_default();
                let key = egui::Id::new(("pf-link", obj.id.clone()));
                let (seen, mut text): (String, String) = ui.ctx().data(|d| d.get_temp(key)).unwrap_or((String::from("\u{0}"), String::new()));
                if seen != cur { text = cur.clone(); }
                let mut apply = false;
                ui.add_enabled_ui(can, |ui| {
                    let clear_w = if cur.is_empty() { 0.0 } else { 26.0 };
                    let r = ui.add_sized([(w - clear_w - if cur.is_empty() { 0.0 } else { 4.0 }).max(40.0), ROW_H], egui::TextEdit::singleline(&mut text).hint_text("https://example.com")).on_hover_text("Where the chosen words (or all the text) link to. Press Enter to apply.");
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { apply = true; }
                    if !cur.is_empty() && icon_button(ui, '\u{e4f6}', false, "Remove Link").clicked() { text.clear(); apply = true; }
                }).response.on_disabled_hover_text("This object has no text to link");
                if apply {
                    let t = text.trim().to_string();
                    if t.is_empty() { self.link_selected(None); }
                    else if t.starts_with("https://") || t.starts_with("http://") || t.starts_with("mailto:") { self.link_selected(Some(t)); }
                    else { self.status = "A link starts with https://, http:// or mailto:".into(); }
                }
                ui.ctx().data_mut(|d| d.insert_temp(key, (cur, text)));
            });
            let cur_sp = span.first().and_then(|f| f.spacing).unwrap_or(0.0);
            let sp_opts = [(-2.0f32, "Very tight"), (-1.0, "Tight"), (0.0, "Normal"), (2.0, "Loose"), (4.0, "Very loose")];
            let sp_shown = sp_opts.iter().find(|(v, _)| (cur_sp - v).abs() < 0.01).map(|o| o.1).unwrap_or("Custom");
            let sp_hit = sp_opts.iter().find(|(v, _)| (cur_sp - v).abs() < 0.01).map(|o| o.0);
            let case_opts = [(0u8, "Sentence case."), (1, "lowercase"), (2, "UPPERCASE"), (3, "Capitalize Each Word"), (4, "tOGGLE cASE")];
            let (mut sp_pick, mut case_pick) = (None, None);
            panel::pair(ui, ("Letter Spacing", ""), ("Case", ""), |ui, w, i| {
                if i == 0 { sp_pick = pick(ui, "pf-spacing", w, sp_shown, &sp_opts, sp_hit); }
                else { case_pick = pick(ui, "pf-case", w, "Change", &case_opts, None); }
            });
            if let Some(v) = sp_pick { self.edit_text_range(move |o, a, b, _| o.format_range(a, b, &Attr::Spacing(v))); }
            if let Some(v) = case_pick {
                use brainbend_doc::richtext::Case;
                let c = [Case::Sentence, Case::Lower, Case::Upper, Case::Capitalize, Case::Toggle][v as usize];
                self.edit_text_range(move |o, a, b, _| o.change_case(a, b, c));
            }
            if ui.add_sized([ui.available_width(), ROW_H], egui::Button::new("Clear Formatting")).on_hover_text("Back to the object's plain text style").clicked() {
                self.edit_text_range(|o, a, b, whole| {
                    o.format_range(a, b, &Attr::Clear);
                    if whole { o.style.bold = false; o.style.italic = false; o.style.underline = false; }
                });
            }
        });
    }

    fn panel_paragraph(&mut self, ui: &mut egui::Ui, obj: &mut Object, changed: &mut bool) {
        let mut list_click: Option<ListStyle> = None;
        section(ui, "paragraph", "Paragraph", false, |ui| {
            panel::pair(ui, ("Align", ""), ("List", ""), |ui, _, i| {
                ui.horizontal(|ui| {
                    if i == 0 {
                        for (a, icon, tip) in [(Align::Left, ALIGN_L, "Align left"), (Align::Center, ALIGN_C, "Center"), (Align::Right, ALIGN_R, "Align right"), (Align::Justify, JUSTIFY, "Justify")] {
                            if icon_button(ui, icon, obj.style.align == a, tip).clicked() { obj.style.align = a; *changed = true; }
                        }
                    } else {
                        let ls = obj.list_style();
                        if icon_button(ui, LIST_BULLETS, ls == ListStyle::Bullet, "Bullets").clicked() { list_click = Some(if ls == ListStyle::Bullet { ListStyle::None } else { ListStyle::Bullet }); }
                        if icon_button(ui, LIST_NUM, ls == ListStyle::Number, "Numbering").clicked() { list_click = Some(if ls == ListStyle::Number { ListStyle::None } else { ListStyle::Number }); }
                        if icon_button(ui, INDENT_OUT, false, "Decrease indent").clicked() { self.edit_text_range(|o, a, b, _| o.format_range(a, b, &Attr::Indent(-1))); }
                        if icon_button(ui, INDENT_IN, false, "Increase indent").clicked() { self.edit_text_range(|o, a, b, _| o.format_range(a, b, &Attr::Indent(1))); }
                    }
                });
            });
            let ls_opts = [(0.0f32, "Default"), (1.2, "1.0"), (1.38, "1.15"), (1.8, "1.5"), (2.4, "2.0"), (3.0, "2.5")];
            let ls_hit = ls_opts.iter().find(|(v, _)| (obj.line_spacing - v).abs() < 0.01);
            let va_opts = [(VAlign::Top, "Top"), (VAlign::Middle, "Middle"), (VAlign::Bottom, "Bottom")];
            let va_shown = va_opts.iter().find(|o| o.0 == obj.style.valign).map(|o| o.1).unwrap_or("Top");
            let (mut ls_pick, mut va_pick) = (None, None);
            let va_cur = obj.style.valign;
            panel::pair(ui, ("Line Spacing", ""), ("Vertical", "Where the text sits in its box"), |ui, w, i| {
                if i == 0 { ls_pick = pick(ui, "pf-linespace", w, ls_hit.map(|o| o.1).unwrap_or("Custom"), &ls_opts, ls_hit.map(|o| o.0)); }
                else { va_pick = pick(ui, "pf-valign", w, va_shown, &va_opts, Some(va_cur)); }
            });
            if let Some(v) = ls_pick { obj.line_spacing = v; *changed = true; }
            if let Some(v) = va_pick { obj.style.valign = v; *changed = true; }
            let ov_opts = [(false, "Show all"), (true, "Scroll")];
            let ov_cur = obj.scroll;
            let mut ov_pick = None;
            panel::pair(ui, ("Direction", ""), ("Overflow", "Text longer than its box: shown running past it, or kept inside with a scroll bar"), |ui, w, i| {
                if i == 0 {
                    let opts = [(0i16, "Horizontal"), (90, "Rotated 90°"), (270, "Rotated 270°")];
                    let shown = opts.iter().find(|o| o.0 == obj.text_rotation).map(|o| o.1).unwrap_or("Horizontal");
                    if let Some(v) = pick(ui, "pf-direction", w, shown, &opts, Some(obj.text_rotation)) { obj.text_rotation = v; *changed = true; }
                } else {
                    ov_pick = pick(ui, "pf-overflow", w, if ov_cur { "Scroll" } else { "Show all" }, &ov_opts, Some(ov_cur));
                }
            });
            if let Some(v) = ov_pick { obj.scroll = v; if v { obj.text_rotation = 0; } *changed = true; }
        });
        if let Some(st) = list_click { self.set_list_selected(st); }
    }
}

fn panel_fill_and_line(ui: &mut egui::Ui, obj: &mut Object, changed: &mut bool) {
    let is_pic = matches!(obj.kind, Kind::Image);
    let is_line = matches!(obj.kind, Kind::Line | Kind::LineUp);
    section(ui, "fill-line", "Fill and Line", true, |ui| {
        // The width the rows have; the gradient's controls are as wide as this and no wider.
        let body_w = ui.available_width();
        if !is_line && !is_pic { row(ui, "Style", |ui, _| quick_styles(ui, obj, changed)); }
        if !is_line && !is_pic {
            // A solid color or a gradient: the same two choices as a slide's background.
            let has_gradient = obj.gradient.as_ref().is_some_and(|g| !g.stops.is_empty());
            row(ui, "Fill Type", |ui, _| {
                if let Some(k) = panel::choice(ui, &["Solid", "Gradient"], has_gradient as usize) {
                    if k == 1 && !has_gradient {
                        let from = obj.fill.unwrap_or(Rgba(79, 129, 189, 255));
                        let to = Rgba((from.0 as f32 * 0.55) as u8, (from.1 as f32 * 0.55) as u8, (from.2 as f32 * 0.55) as u8, from.3);
                        obj.gradient = Some(brainbend_doc::Gradient { angle: 180.0, stops: vec![(0.0, from), (1.0, to)] });
                        obj.fill = Some(from);
                        *changed = true;
                    } else if k == 0 && has_gradient {
                        obj.fill = obj.gradient.as_ref().and_then(|g| g.stops.first().map(|s| s.1)).or(obj.fill);
                        obj.gradient = None;
                        *changed = true;
                    }
                }
            });
            if has_gradient {
                if let Some(g) = obj.gradient.as_mut() {
                    // In a scope of its own, so the width it pins for its picker does not narrow or widen the rows below.
                    if ui.scope(|ui| shape_gradient_editor(ui, g, body_w)).inner { obj.fill = g.stops.first().map(|s| s.1); *changed = true; }
                }
            } else {
                row(ui, "Fill", |ui, w| { *changed |= color_field(ui, w, &mut obj.fill, Some("No fill")); });
            }
        }
        row(ui, if is_line { "Line" } else { "Outline" }, |ui, w| {
            let mut c = obj.stroke.map(|s| s.color);
            if color_field(ui, w, &mut c, Some("No outline")) {
                obj.stroke = c.map(|c| Stroke { color: c, width: obj.stroke.map(|s| s.width).unwrap_or(2.0) });
                *changed = true;
            }
        });
        if let Some(st) = obj.stroke.as_mut() {
            row(ui, "Thickness", |ui, w| { *changed |= number(ui, w, &mut st.width, 0.5..=40.0, " px"); });
            let opts = [(LineDash::Solid, "Solid", "An unbroken line", &panel::art::line_solid as panel::Art), (LineDash::Dotted, "Dotted", "A line of dots", &panel::art::line_dotted), (LineDash::Dashed, "Dashed", "A line of dashes", &panel::art::line_dashed)];
            let tiles: Vec<panel::Tile> = opts.iter().map(|(_, l, tip, art)| panel::Tile { label: l, tip, art: *art }).collect();
            let cur = opts.iter().position(|o| o.0 == obj.dash).unwrap_or(0);
            panel::stack(ui, "Pattern", "", |ui| { if let Some(i) = panel::picker(ui, &tiles, cur) { obj.dash = opts[i].0; *changed = true; } });
        }
    });
}

fn panel_effects(ui: &mut egui::Ui, obj: &mut Object, changed: &mut bool) {
    let is_pic = matches!(obj.kind, Kind::Image);
    section(ui, "effects", "Effects", false, |ui| {
        ui.label(egui::RichText::new("Presets").strong());
        *changed |= effect_pane_in(ui, obj, EffectPane::Presets, true);
        for pane in [EffectPane::Shadow, EffectPane::Glow, EffectPane::Reflection, EffectPane::Soft, EffectPane::Corners] {
            if pane == EffectPane::Corners && is_pic { continue; }
            if pane == EffectPane::Corners { ui.label(egui::RichText::new("Corners").strong()); }
            *changed |= effect_pane_in(ui, obj, pane, true);
        }
    });
}

/// When an object starts its effect: by itself, or when the learner clicks (and which click).
fn starts_row(ui: &mut egui::Ui, id: &str, step: &mut u32) -> bool {
    let mut changed = false;
    row(ui, "Starts", |ui, w| {
        let opts = [(false, "automatically"), (true, "on click")];
        if let Some(on_click) = pick(ui, id, w, if *step == 0 { "automatically" } else { "on click" }, &opts, Some(*step > 0)) {
            if on_click && *step == 0 { *step = 1; changed = true; }
            if !on_click && *step > 0 { *step = 0; changed = true; }
        }
    });
    if *step > 0 { row(ui, "Click Number", |ui, w| { changed |= ui.add_sized([w, ROW_H], egui::DragValue::new(step).range(1..=99)).changed(); }); }
    changed
}

/// An entrance or exit: the effect, how it starts and how long it takes.
fn effect_rows(ui: &mut egui::Ui, id: &str, title: &str, effect: &mut Option<Entrance>, step: &mut u32, entering: bool) -> bool {
    let mut changed = false;
    let mut opts: Vec<(Option<EffectKind>, &str)> = vec![(None, "None")];
    opts.extend(EFFECT_KINDS.iter().map(|k| (Some(*k), effect_label(*k))));
    let cur = effect.map(|e| e.kind);
    let shown = cur.map(effect_label).unwrap_or("None");
    row(ui, title, |ui, w| {
        if let Some(v) = pick(ui, id, w, shown, &opts, Some(cur)) {
            match v {
                None => *effect = None,
                Some(k) => { let prev = *effect; *effect = Some(Entrance { kind: k, delay_ms: prev.map(|e| e.delay_ms).unwrap_or(0), duration_ms: prev.map(|e| e.duration_ms).unwrap_or(500) }); }
            }
            changed = true;
        }
    });
    if let Some(en) = effect.as_mut() {
        changed |= starts_row(ui, &format!("{id}-starts"), step);
        row(ui, "Duration", |ui, w| { changed |= number_u32(ui, w, &mut en.duration_ms, 50..=10000, " ms"); });
        if entering { changed |= delay_leftover(ui, &mut en.delay_ms); }
    }
    changed
}

fn number_u32(ui: &mut egui::Ui, w: f32, v: &mut u32, range: std::ops::RangeInclusive<u32>, suffix: &str) -> bool {
    ui.add_sized([w, ROW_H], egui::DragValue::new(v).range(range).speed(10.0).suffix(suffix.to_string())).changed()
}

/// The Animation bar of the Properties panel: how the selected object comes in, leaves, draws attention and moves.
fn panel_animation(ui: &mut egui::Ui, obj: &mut Object, changed: &mut bool) {
    section(ui, "animation", "Animation", false, |ui| {
        *changed |= effect_rows(ui, "pa-entrance", "Entrance", &mut obj.entrance, &mut obj.click_steps.entrance, true);
        ui.separator();
        let had_exit = obj.exit.is_some();
        let exit_changed = effect_rows(ui, "pa-exit", "Exit", &mut obj.exit, &mut obj.click_steps.exit, false);
        // An exit plays when the object leaves, so an object that stays to the end of the timeline is given an end to leave at.
        if exit_changed && !had_exit && obj.exit.is_some() && obj.click_steps.exit == 0 && obj.timing.is_none_or(|t| t.dur_ms.is_none()) {
            let start = obj.timing.map_or(0, |t| t.start_ms);
            obj.timing = Some(Timing { start_ms: start, dur_ms: Some(2000) });
        }
        if obj.exit.is_some() { ui.weak("Leaves when its bar ends on the timeline."); }
        *changed |= exit_changed;

        ui.separator();
        // Emphasis.
        let mut eopts: Vec<(Option<EmphasisKind>, &str)> = vec![(None, "None")];
        eopts.extend(EmphasisKind::ALL.iter().map(|k| (Some(*k), k.label())));
        let ecur = obj.emphasis.map(|e| e.kind);
        row(ui, "Emphasis", |ui, w| {
            if let Some(v) = pick(ui, "pa-emphasis", w, ecur.map(|k| k.label()).unwrap_or("None"), &eopts, Some(ecur)) {
                obj.emphasis = v.map(|k| { let old = obj.emphasis; Emphasis { kind: k, delay_ms: old.map(|e| e.delay_ms).unwrap_or(0), duration_ms: old.map(|e| e.duration_ms).unwrap_or(800), repeat: old.map(|e| e.repeat).unwrap_or(1) } });
                *changed = true;
            }
        });
        if let Some(e) = obj.emphasis.as_mut() {
            *changed |= starts_row(ui, "pa-emphasis-starts", &mut obj.click_steps.emphasis);
            row(ui, "Lasts", |ui, w| { *changed |= number_u32(ui, w, &mut e.duration_ms, 100..=60_000, " ms"); });
            row(ui, "Plays", |ui, w| { *changed |= ui.add_sized([w, ROW_H], egui::DragValue::new(&mut e.repeat).range(0..=99).suffix("×")).on_hover_text("Times it plays; 0 = until the slide ends").changed(); });
            *changed |= delay_leftover(ui, &mut e.delay_ms);
        }

        ui.separator();
        // Motion path.
        let mut mopts: Vec<(Option<PathPreset>, &str)> = vec![(None, "None")];
        mopts.extend(PathPreset::ALL.iter().map(|k| (Some(*k), k.label())));
        row(ui, "Motion", |ui, w| {
            let shown = if obj.motion.is_some() { "Path (pick to change)" } else { "None" };
            if let Some(v) = pick(ui, "pa-motion", w, shown, &mopts, if obj.motion.is_none() { Some(None) } else { None }) {
                match v {
                    None => obj.motion = None,
                    Some(k) => {
                        let (delay, dur) = obj.motion.as_ref().map(|m| (m.delay_ms, m.duration_ms)).unwrap_or((0, 2000));
                        let mut m = MotionPath::preset(k);
                        m.delay_ms = delay;
                        m.duration_ms = dur;
                        obj.motion = Some(m);
                    }
                }
                *changed = true;
            }
        });
        if let Some(m) = obj.motion.as_mut() {
            *changed |= starts_row(ui, "pa-motion-starts", &mut obj.click_steps.motion);
            row(ui, "Takes", |ui, w| { *changed |= number_u32(ui, w, &mut m.duration_ms, 100..=120_000, " ms"); });
            *changed |= crate::panel::toggle(ui, &mut m.smooth, "Smooth Curve", "Smooth curve through the points");
            row(ui, "Points", |ui, _| {
                if ui.small_button("+ Point").on_hover_text("Add a point after the last one. Drag the points on the slide to shape the path").clicked() {
                    let (lx, ly) = m.points.last().copied().unwrap_or((0.0, 0.0));
                    m.points.push((lx + 120.0, ly));
                    *changed = true;
                }
                if m.points.len() > 2 && ui.small_button("- Point").clicked() { m.points.pop(); *changed = true; }
            });
            *changed |= delay_leftover(ui, &mut m.delay_ms);
        }
        ui.separator();
        *changed |= crate::panel::toggle(ui, &mut obj.hidden, "Hidden When the Slide Starts", "");
    });
}
