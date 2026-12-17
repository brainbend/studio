//! The Web Lesson editor: an outline of sections and blocks, a preview of the lesson, and
//! properties for the selected block. Publishing and the player live in `crates/publish-html`.
use super::*;
use brainbend_doc::lesson::*;

/// Which file a block's properties are asking the app to pick.
#[derive(Clone, Copy, PartialEq)]
enum LessonAsset {
    Image,
    Video,
    Captions,
    Audio,
    CoverImage,
    CoverLogo,
    SectionImage,
    QuestionImage,
    QuestionAudio,
}

/// Words the lesson's spelling marks accept without comment: the project's own and the ignored ones, set by the app each frame.
fn spell_known(ctx: &egui::Context) -> std::sync::Arc<std::collections::HashSet<String>> {
    ctx.data(|d| d.get_temp::<std::sync::Arc<std::collections::HashSet<String>>>(egui::Id::new("lesson-spell-known"))).unwrap_or_default()
}

/// Red wavy underlines under the misspelled words of a laid-out text, whose top-left is at `pos`. The words' boxes are
/// remembered for the frame so a right-click on one can offer its suggestions.
fn spell_marks(ui: &egui::Ui, galley: &egui::Galley, pos: egui::Pos2) {
    let ctx = ui.ctx();
    let known = spell_known(ctx);
    let text = &galley.job.text;
    let rects = egui::Id::new("lesson-spell-rects");
    for (a, b) in brainbend_spell::words(text) {
        let w = &text[a..b];
        if brainbend_spell::is_correct(w, &known) { continue; }
        let (ca, cb) = (text[..a].chars().count(), text[..b].chars().count());
        let (ra, rb) = (galley.pos_from_cursor(egui::text::CCursor::new(ca)), galley.pos_from_cursor(egui::text::CCursor::new(cb)));
        if (ra.min.y - rb.min.y).abs() > 1.0 { continue; }
        let (x0, x1, y) = (pos.x + ra.min.x, pos.x + rb.min.x, pos.y + ra.max.y - 1.0);
        let mut pts = vec![];
        let mut x = x0;
        let mut up = false;
        while x < x1 { pts.push(egui::pos2(x, if up { y - 2.0 } else { y })); x += 2.5; up = !up; }
        pts.push(egui::pos2(x1, y));
        if pts.len() > 1 { ui.painter().add(egui::Shape::line(pts, egui::Stroke::new(1.2, egui::Color32::from_rgb(230, 60, 50)))); }
        let hit = egui::Rect::from_min_max(egui::pos2(x0, pos.y + ra.min.y), egui::pos2(x1, pos.y + ra.max.y));
        ctx.data_mut(|d| d.get_temp_mut_or_default::<Vec<(egui::Rect, String)>>(rects).push((hit, w.to_string())));
    }
}

/// The right-click menu of a piece of text: the suggestions for the misspelled word under the pointer (changing it in
/// `text`), Ignore and Add to Dictionary (done by the app after the frame). Returns whether `text` changed.
fn spell_menu(resp: &egui::Response, text: &mut String) -> bool {
    let ctx = resp.ctx.clone();
    let pick = resp.id.with("spell-pick");
    if resp.secondary_clicked() {
        let word = resp.interact_pointer_pos().and_then(|pos| ctx.data(|d| d.get_temp::<Vec<(egui::Rect, String)>>(egui::Id::new("lesson-spell-rects"))).unwrap_or_default().into_iter().find(|(r, _)| r.contains(pos)).map(|(_, w)| w));
        ctx.data_mut(|d| d.insert_temp(pick, word));
    }
    let mut changed = false;
    resp.context_menu(|ui| {
        let Some(w) = ui.data(|d| d.get_temp::<Option<String>>(pick)).flatten() else { ui.close(); return };
        let sugg = brainbend_spell::suggest(&w);
        for s in &sugg {
            if ui.button(s).clicked() {
                if let Some((a, b)) = brainbend_spell::words(text).into_iter().find(|&(a, b)| text[a..b] == w) { text.replace_range(a..b, s); changed = true; }
                ui.close();
            }
        }
        if sugg.is_empty() { ui.weak("No suggestions"); }
        ui.separator();
        if ui.button("Ignore").clicked() { ui.data_mut(|d| d.insert_temp(egui::Id::new("lesson-spell-action"), (false, w.to_lowercase()))); ui.close(); }
        if ui.button("Add to Dictionary").clicked() { ui.data_mut(|d| d.insert_temp(egui::Id::new("lesson-spell-action"), (true, w.to_lowercase()))); ui.close(); }
    });
    changed
}

/// What a block's row says about it: its layout, if it has one, and then the first of its words.
fn block_detail(kind: &BlockKind, first: &str) -> String {
    match (kind.variant(), first.trim().is_empty()) {
        (Some(v), false) => format!("{v}  ·  {first}"),
        (Some(v), true) => v.to_string(),
        (None, _) => first.to_string(),
    }
}

/// One row of a card on the Overview: an icon, what it is, the first of its words, and a small picture at the right when there is one.
fn overview_row(ui: &mut egui::Ui, width: f32, icon: char, kind: &str, words: &str, tex: Option<&egui::TextureHandle>, on: bool, dim: bool, accent: egui::Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 28.0), egui::Sense::click());
    let weak = ui.visuals().weak_text_color();
    let text_color = if dim { weak } else { ui.visuals().text_color() };
    let accent_icon = if dim { accent.gamma_multiply(0.45) } else { accent };
    let p = ui.painter().with_clip_rect(rect);
    if on { p.rect_filled(rect, 3.0, accent.gamma_multiply(0.25)); } else if resp.hovered() { p.rect_filled(rect, 3.0, ui.visuals().widgets.hovered.weak_bg_fill); }
    p.text(egui::pos2(rect.left() + 14.0, rect.center().y), egui::Align2::CENTER_CENTER, ribbon::icon_str(icon), ribbon::icon_font(icon, 14.0), accent_icon);
    p.text(egui::pos2(rect.left() + 34.0, rect.center().y), egui::Align2::LEFT_CENTER, kind, egui::FontId::proportional(13.0), text_color);
    let words_x = rect.left() + 34.0 + 130.0;
    let right_edge = rect.right() - if tex.is_some() { 46.0 } else { 6.0 };
    if !words.is_empty() {
        let mut job = egui::text::LayoutJob::simple_singleline(words.replace('\n', " "), egui::FontId::proportional(13.0), weak);
        job.wrap.max_width = (right_edge - words_x).max(10.0);
        job.wrap.max_rows = 1;
        let g = p.layout_job(job);
        p.with_clip_rect(egui::Rect::from_min_max(egui::pos2(words_x, rect.top()), egui::pos2(right_edge, rect.bottom()))).galley(egui::pos2(words_x, rect.center().y - g.size().y / 2.0), g, weak);
    }
    if let Some(t) = tex {
        let pic = egui::Rect::from_center_size(egui::pos2(rect.right() - 26.0, rect.center().y), egui::vec2(36.0, 22.0));
        let [tw, th] = t.size().map(|v| v as f32);
        let k = (pic.width() / tw).max(pic.height() / th);
        let uv = egui::Rect::from_center_size(egui::pos2(0.5, 0.5), egui::vec2(pic.width() / (tw * k), pic.height() / (th * k)));
        p.image(t.id(), pic, uv, egui::Color32::WHITE);
    }
    if words.is_empty() { resp } else { resp.on_hover_text(short(words, 200)) }
}

/// The line of what a card holds, in a bar across the card, with room under it before the rows.
fn overview_stats(ui: &mut egui::Ui, width: f32, text: &str, accent: egui::Color32) {
    egui::Frame::new().fill(accent.gamma_multiply(0.14)).corner_radius(4).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
        ui.set_width(width - 16.0);
        // The text is the panel's own text color, so it reads on the tinted bar in a light or a dark theme.
        ui.label(egui::RichText::new(text).size(12.0).color(ui.visuals().text_color()));
    });
    ui.add_space(6.0);
}

/// The icon of a kind of block, in the lists. A heading shows the tag it is published as; the T is for paragraphs of text.
fn block_icon(kind: &BlockKind) -> char {
    match kind {
        BlockKind::Heading { level, .. } => match *level { 1 => ribbon::TEXT_H_TWO, 2 => ribbon::TEXT_H_THREE, _ => ribbon::TEXT_H_FOUR },
        BlockKind::Text { .. } => ribbon::TEXT_T,
        BlockKind::Image { .. } => ribbon::IMAGE,
        BlockKind::ImageText { .. } => ribbon::FRAME,
        BlockKind::Video { .. } => ribbon::VIDEO,
        BlockKind::Audio { .. } => ribbon::SPEAKER,
        BlockKind::Button { .. } => ribbon::CLICK,
        BlockKind::Divider => ribbon::LINE,
        BlockKind::Spacer => ribbon::DIST_V,
        BlockKind::Quote { .. } => ribbon::CHAT,
        BlockKind::Statement { .. } => ribbon::STAR,
        BlockKind::Items { style, .. } => match style {
            brainbend_doc::lesson::ItemsStyle::Process => ribbon::LIST_NUM,
            brainbend_doc::lesson::ItemsStyle::Timeline => ribbon::TIMER,
            brainbend_doc::lesson::ItemsStyle::Flashcards => ribbon::STACK,
            brainbend_doc::lesson::ItemsStyle::Tabs => ribbon::TABLE,
            _ => ribbon::LIST_BULLETS,
        },
        BlockKind::KnowledgeCheck(_) => ribbon::QUESTION,
        BlockKind::Continue { .. } => ribbon::ARROW_DOWN,
    }
}

/// The columns (picture, text) of an Image and Text block drawn left to right: the picture is in the second column when it is on the right.
pub(crate) fn picture_text_columns(image_right: bool) -> (usize, usize) { if image_right { (1, 0) } else { (0, 1) } }

fn short(text: &str, n: usize) -> String {
    let one: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > n { format!("{}…", one.chars().take(n).collect::<String>()) } else { one }
}

impl App {
    pub(super) fn lesson_ref(&self) -> &WebLesson {
        self.project.as_ref().and_then(|p| p.lesson.as_ref()).expect("a Web Lesson project has lesson content")
    }

    pub(super) fn lesson_mut(&mut self) -> &mut WebLesson {
        self.project.as_mut().and_then(|p| p.lesson.as_mut()).expect("a Web Lesson project has lesson content")
    }

    /// Keep the selection pointing at something that exists.
    pub(super) fn clamp_lesson_selection(&mut self) {
        let (n, blocks) = { let l = self.lesson_ref(); (l.sections.len(), l.sections.get(self.sec.min(l.sections.len().saturating_sub(1))).map(|s| s.blocks.len()).unwrap_or(0)) };
        self.sec = self.sec.min(n.saturating_sub(1));
        if self.blk.is_some_and(|b| b >= blocks) { self.blk = None; }
    }

    /// Insert a block after the selected one (or at the end of the section) and select it.
    pub(super) fn add_block(&mut self, kind: BlockKind) {
        self.snapshot();
        let id = self.new_id("block");
        let sec = self.sec;
        let blk = self.blk;
        let l = self.lesson_mut();
        let Some(s) = l.sections.get_mut(sec) else { return };
        let at = blk.map(|b| (b + 1).min(s.blocks.len())).unwrap_or(s.blocks.len());
        s.blocks.insert(at, Block { id, kind });
        self.blk = Some(at);
    }

    fn move_block(&mut self, delta: i32) {
        let (sec, Some(b)) = (self.sec, self.blk) else { return };
        let len = self.lesson_ref().sections[sec].blocks.len();
        let to = b as i32 + delta;
        if to < 0 || to as usize >= len { return; }
        self.snapshot();
        self.lesson_mut().sections[sec].blocks.swap(b, to as usize);
        self.blk = Some(to as usize);
    }

    fn duplicate_block(&mut self) {
        let (sec, Some(b)) = (self.sec, self.blk) else { return };
        self.snapshot();
        let id = self.new_id("block");
        let l = self.lesson_mut();
        let mut copy = l.sections[sec].blocks[b].clone();
        copy.id = id;
        l.sections[sec].blocks.insert(b + 1, copy);
        self.blk = Some(b + 1);
    }

    pub(super) fn delete_block(&mut self) {
        let (sec, Some(b)) = (self.sec, self.blk) else { return };
        self.snapshot();
        self.lesson_mut().sections[sec].blocks.remove(b);
        self.blk = None;
    }

    pub(super) fn add_section(&mut self) {
        self.snapshot();
        let id = self.new_id("section");
        let sec = self.sec;
        let l = self.lesson_mut();
        let n = l.sections.len() + 1;
        let at = (sec + 1).min(l.sections.len());
        // A new section looks like the one before it, so a lesson stays consistent unless its author changes a header.
        let header_style = l.sections.get(sec).map(|s| s.header(l)).or(Some(l.header_style));
        l.sections.insert(at, Section { id, title: format!("Section {n}"), summary: String::new(), blocks: vec![], image: None, header_style });
        self.sec = at;
        self.blk = None;
    }

    pub(super) fn move_section(&mut self, delta: i32) {
        let len = self.lesson_ref().sections.len();
        let to = self.sec as i32 + delta;
        if to < 0 || to as usize >= len { return; }
        self.snapshot();
        let sec = self.sec;
        self.lesson_mut().sections.swap(sec, to as usize);
        self.sec = to as usize;
    }

    pub(super) fn delete_section(&mut self) {
        if self.lesson_ref().sections.len() < 2 { return; }
        self.snapshot();
        let sec = self.sec;
        self.lesson_mut().sections.remove(sec);
        self.sec = sec.saturating_sub(1);
        self.blk = None;
    }

    /// The insert bar of a Web Lesson, the same slim band as a media lesson's and in the same place, between the panels: a button for each
    /// kind of block, grouped as in the Add block menu, then the buttons that arrange blocks, then the tools. What does not fit goes in the "…"
    /// menu at its end. Preview and Publish are in the title bar with the other buttons there.
    pub(super) fn lesson_toolbar(&mut self, root: &mut egui::Ui, _ctx: &egui::Context) {
        if !self.show_insert_bar { return; }
        let band = if root.visuals().dark_mode { egui::Color32::from_gray(40) } else { egui::Color32::from_gray(246) };
        // What the author left off stays in the Add block menu and command search; a group with nothing left has no divider.
        let mut items: Vec<Option<BarItem>> = vec![];
        let mut first = true;
        for (_, group) in lesson_bar_groups() {
            let shown: Vec<BarItem> = group.into_iter().filter(|b| !self.lesson_hidden.iter().any(|h| h == b.label)).collect();
            if shown.is_empty() { continue; }
            if !first { items.push(None); }
            first = false;
            items.extend(shown.into_iter().map(Some));
        }
        let dividers: Vec<bool> = items.iter().map(|e| e.is_none()).collect();
        let mut chosen: Option<usize> = None;
        // Right-click the bar, or any button on it, to choose what it shows.
        let mut menu_hidden = self.lesson_hidden.clone();
        egui::Panel::top("lessonbar").frame(egui::Frame::new().fill(band).inner_margin(egui::Margin::symmetric(8, 3))).show_separator_line(false).show(root, |ui| {
            let bg = ui.interact(egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), ribbon::BAR_H)), ui.id().with("lesson-bar-bg"), egui::Sense::click());
            bg.context_menu(|ui| ribbon::bar_menu(ui, &lesson_bar_choices, &mut menu_hidden));
            ribbon::overflow_row(ui, &dividers, &mut |ui, i, in_menu| {
                let Some(BarItem { icon, label, tip, .. }) = items[i].as_ref() else { return };
                if in_menu {
                    let r = ribbon::menu_item(ui, *icon, label);
                    if r.on_hover_text(tip).clicked() { chosen = Some(i); ui.close(); }
                    return;
                }
                let b = egui::Button::new(egui::RichText::new(ribbon::icon_str(*icon)).font(ribbon::icon_font(*icon, 18.0)).color(ui.visuals().text_color())).frame(false);
                let r = ui.add(b.min_size(egui::vec2(ribbon::BAR_BTN, ribbon::BAR_H)));
                r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, *label));
                let r = r.on_hover_ui(|ui| { ui.strong(*label); if !tip.is_empty() { ui.weak(tip); } });
                if r.clicked() { chosen = Some(i); }
                ribbon::bar_context(&r, &lesson_bar_choices, &mut menu_hidden);
            });
        });
        if menu_hidden != self.lesson_hidden { self.set_lesson_hidden(menu_hidden); }
        let Some(i) = chosen else { return };
        if let Some(BarItem { kind, .. }) = items.swap_remove(i) { self.add_block(kind); }
    }

    /// Chooses the buttons left off a web lesson's bar, and remembers it (the person's choice, like the slide bar's).
    pub(crate) fn set_lesson_hidden(&mut self, hidden: Vec<String>) {
        self.lesson_hidden = hidden;
        if !cfg!(test) { crate::prefs::set_str("lesson_bar_hidden", &self.lesson_hidden.join("|")); }
    }

    /// Move a block to a place in the lesson: before or after another block, or to the start of a section.
    pub(super) fn move_block_to(&mut self, from: (usize, usize), to_sec: usize, to_at: usize) {
        let l = self.lesson_ref();
        if from.0 >= l.sections.len() || from.1 >= l.sections[from.0].blocks.len() || to_sec >= l.sections.len() { return; }
        self.snapshot();
        let l = self.lesson_mut();
        let b = l.sections[from.0].blocks.remove(from.1);
        // Taking it out shifted what came after it in its own section.
        let at = if to_sec == from.0 && to_at > from.1 { to_at - 1 } else { to_at }.min(l.sections[to_sec].blocks.len());
        l.sections[to_sec].blocks.insert(at, b);
        self.sec = to_sec;
        self.blk = Some(at);
    }

    /// Send a block to the end of another section and stay where you were, on the block that took its place.
    pub(super) fn send_block_to_section(&mut self, from: (usize, usize), to_sec: usize) {
        if to_sec == from.0 { return; }
        let end = self.lesson_ref().sections.get(to_sec).map_or(0, |s| s.blocks.len());
        self.move_block_to(from, to_sec, end);
        let left = self.lesson_ref().sections.get(from.0).map_or(0, |s| s.blocks.len());
        self.sec = from.0;
        self.blk = if left == 0 { None } else { Some(from.1.min(left - 1)) };
    }

    /// Move a section so that it sits at place `to` (counted before it is taken out).
    pub(super) fn move_section_to(&mut self, from: usize, to: usize) {
        let n = self.lesson_ref().sections.len();
        if from >= n || to > n { return; }
        self.snapshot();
        let l = self.lesson_mut();
        let s = l.sections.remove(from);
        let at = if to > from { to - 1 } else { to }.min(l.sections.len());
        l.sections.insert(at, s);
        self.sec = at;
        self.blk = None;
    }

    /// The Outline: the sections and their blocks in the order of the page, in the mode the panel was left in. A section opens and closes;
    /// double-click renames it; drag moves a block or a section; right-click has the rest.
    pub(super) fn lesson_outline(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use list_view::{drop_line, mode_bar, row, RowSpec};
        ui.add_space(6.0);
        let mode = self.outline_list;
        let lesson = self.lesson_ref().clone();
        let mut pick: Option<(usize, Option<usize>)> = None;
        let mut pick_cover = false;
        // What was asked of a row by its menu or a double-click.
        enum Do { Rename(usize), MoveSec(i32), DeleteSec, MoveBlk(i32), ToSection(usize), Duplicate, DeleteBlk }
        let mut act: Option<((usize, Option<usize>), Do)> = None;
        let rename_id = egui::Id::new("outline-rename");
        let mut renaming: Option<usize> = ui.data(|d| d.get_temp(rename_id));
        let drag_id = egui::Id::new("outline-drag");
        let mut dragging: Option<(usize, Option<usize>)> = ui.data(|d| d.get_temp(drag_id));
        let mut rects: Vec<(egui::Rect, (usize, Option<usize>))> = vec![];
        let mut row_ids: Vec<egui::Id> = vec![];
        let over_panel = ui.ui_contains_pointer();
        let accent = { let c = self.project.as_ref().map(|p| p.theme.color(4)).unwrap_or(Rgba(3, 83, 158, 255)); egui::Color32::from_rgb(c.0, c.1, c.2) };
        // The section picker: the cover and each section in a drop-down, as a media lesson picks its scene, and a menu for the chosen section.
        let on_cover = self.cover_showing();
        let mut add_new = false;
        let here = self.sec.min(lesson.sections.len().saturating_sub(1));
        ui.horizontal(|ui| {
            let name = |si: usize| { let s = &lesson.sections[si]; format!("{}. {}", si + 1, if s.title.trim().is_empty() { "(untitled section)" } else { s.title.as_str() }) };
            if renaming == Some(here) && !on_cover {
                let mut text = lesson.sections[here].title.clone();
                let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(ui.available_width() - 4.0));
                if !r.has_focus() && !r.lost_focus() { r.request_focus(); }
                if r.changed() { self.lesson_mut().sections[here].title = text; self.dirty = true; }
                if r.lost_focus() { renaming = None; }
                return;
            }
            let shown = if on_cover { "Cover".to_string() } else { lesson.sections.get(here).map(|_| name(here)).unwrap_or_default() };
            combo("section-picker").width(ui.available_width() - 44.0).selected_text(shown).show_ui(ui, |ui| {
                if ui.selectable_label(on_cover, if lesson.cover.is_some() { "Cover" } else { "Cover (off)" }).clicked() { pick_cover = true; }
                for si in 0..lesson.sections.len() {
                    if ui.selectable_label(!on_cover && si == here, name(si)).clicked() { pick = Some((si, None)); }
                }
                ui.separator();
                if ui.button("+ New Section").clicked() { add_new = true; ui.close(); }
            }).response.on_hover_text("Choose the cover or a section");
            ui.add_enabled_ui(!on_cover, |ui| {
                ui.menu_button(crate::ribbon::icon_text(crate::ribbon::GEAR, 15.0), |ui| {
                    if ui.add(egui::Button::new("Rename").shortcut_text("F2")).clicked() { act = Some(((here, None), Do::Rename(here))); ui.close(); }
                    if ui.add_enabled(here > 0, egui::Button::new("Move Up")).clicked() { act = Some(((here, None), Do::MoveSec(-1))); ui.close(); }
                    if ui.add_enabled(here + 1 < lesson.sections.len(), egui::Button::new("Move Down")).clicked() { act = Some(((here, None), Do::MoveSec(1))); ui.close(); }
                    ui.separator();
                    if ui.add_enabled(lesson.sections.len() > 1, egui::Button::new("Delete Section")).clicked() { act = Some(((here, None), Do::DeleteSec)); ui.close(); }
                }).response.on_hover_text("Section Options: rename, move or delete this section");
            });
        });
        ui.add_space(4.0);
        mode_bar(ui, &mut self.outline_list, "outline");
        ui.add_space(4.0);
        // The footer under the list always fits; the list takes what is left and scrolls.
        let list_h = (ui.available_height() - 44.0).max(60.0);
        egui::ScrollArea::vertical().id_salt("outline-scroll").max_height(list_h).auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            if on_cover {
                ui.weak("The cover is the title page. Its layout and picture are in Properties.");
                return;
            }
            for (si, s) in lesson.sections.iter().enumerate().filter(|(si, _)| *si == here) {
                if s.blocks.is_empty() { ui.weak("No blocks yet. Use + Add block."); }
                for (bi, b) in s.blocks.iter().enumerate() {
                    let first = b.kind.texts().into_iter().find(|t| !t.trim().is_empty()).unwrap_or_default();
                    let name = b.kind.label();
                    let picture = match &b.kind {
                        BlockKind::Image { asset, .. } | BlockKind::ImageText { asset, .. } => asset.clone(),
                        _ => None,
                    };
                    let tex = if mode == list_view::ListMode::Large { picture.as_deref().and_then(|k| self.texture(ctx, k)) } else { None };
                    let (icon, detail) = (block_icon(&b.kind), short(&block_detail(&b.kind, &first), 60));
                    let title = if mode == list_view::ListMode::Text && !first.is_empty() { format!("{name}: {}", short(&first, 26)) } else { name.to_string() };
                    let spec = RowSpec { icon, title: &title, detail: &detail, number: None, depth: 0, selected: self.sec == si && self.blk == Some(bi), bold: false, caret: None };
                    let fill = ui.visuals().extreme_bg_color;
                    let weak = ui.visuals().weak_text_color();
                    let out = row(ui, mode, &spec, &mut |p, r| {
                        if let Some(t) = &tex {
                            let [w, h] = t.size().map(|v| v as f32);
                            // Fill the thumbnail, cropping what does not fit.
                            let k = (r.width() / w).max(r.height() / h);
                            let (sw, sh) = (r.width() / (w * k), r.height() / (h * k));
                            let uv = egui::Rect::from_center_size(egui::pos2(0.5, 0.5), egui::vec2(sw, sh));
                            p.image(t.id(), r, uv, egui::Color32::WHITE);
                        } else {
                            p.rect_filled(r, 3.0, fill);
                            p.text(egui::pos2(r.center().x, r.top() + 12.0), egui::Align2::CENTER_CENTER, icon.to_string(), egui::FontId::new(14.0, ribbon::icons()), accent);
                            if !first.is_empty() {
                                let mut job = egui::text::LayoutJob::simple(first.clone(), egui::FontId::proportional(8.0), weak, r.width() - 8.0);
                                job.wrap.max_rows = 2;
                                let g = p.layout_job(job);
                                p.with_clip_rect(r.shrink(1.0)).galley(egui::pos2(r.left() + 4.0, r.top() + 24.0), g, weak);
                            }
                        }
                    });
                    rects.push((out.resp.rect, (si, Some(bi))));
                    row_ids.push(out.resp.id);
                    if out.resp.clicked() { pick = Some((si, Some(bi))); }
                    if out.resp.drag_started() { dragging = Some((si, Some(bi))); }
                    out.resp.context_menu(|ui| {
                        if ui.add_enabled(bi > 0, egui::Button::new("Move Up")).clicked() { act = Some(((si, Some(bi)), Do::MoveBlk(-1))); ui.close(); }
                        if ui.add_enabled(bi + 1 < s.blocks.len(), egui::Button::new("Move Down")).clicked() { act = Some(((si, Some(bi)), Do::MoveBlk(1))); ui.close(); }
                        if ui.button("Duplicate").clicked() { act = Some(((si, Some(bi)), Do::Duplicate)); ui.close(); }
                        if lesson.sections.len() > 1 {
                            ui.menu_button("Move to Section", |ui| {
                                for (ti, t) in lesson.sections.iter().enumerate().filter(|(ti, _)| *ti != si) {
                                    if ui.button(format!("{}. {}", ti + 1, short(&t.title, 28))).clicked() { act = Some(((si, Some(bi)), Do::ToSection(ti))); ui.close(); }
                                }
                            });
                        }
                        ui.separator();
                        if ui.add(egui::Button::new("Delete").shortcut_text("Del")).clicked() { act = Some(((si, Some(bi)), Do::DeleteBlk)); ui.close(); }
                    });
                }
            }
        });
        // Footer: what can be added, and what can be done to the chosen block, as in the Slide List.
        let mut add_kind: Option<BlockKind> = None;
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!on_cover, |ui| {
                ui.menu_button("+ Add Block", |ui| {
                    for (group, kinds) in BlockKind::catalog() {
                        ui.weak(group);
                        for k in kinds { if ui.button(k.label()).clicked() { add_kind = Some(k.clone()); ui.close(); } }
                    }
                });
            });
            let chosen = if on_cover { None } else { self.blk.filter(|b| lesson.sections.get(here).is_some_and(|s| *b < s.blocks.len())) };
            ui.add_enabled_ui(chosen.is_some(), |ui| {
                ui.menu_button("Block", |ui| {
                    let Some(bi) = chosen else { return };
                    let count = lesson.sections.get(here).map_or(0, |s| s.blocks.len());
                    if ui.button("Duplicate").clicked() { act = Some(((here, Some(bi)), Do::Duplicate)); ui.close(); }
                    if ui.add_enabled(bi > 0, egui::Button::new("Move Up")).clicked() { act = Some(((here, Some(bi)), Do::MoveBlk(-1))); ui.close(); }
                    if ui.add_enabled(bi + 1 < count, egui::Button::new("Move Down")).clicked() { act = Some(((here, Some(bi)), Do::MoveBlk(1))); ui.close(); }
                    if lesson.sections.len() > 1 {
                        ui.menu_button("Move to Section", |ui| {
                            for (ti, t) in lesson.sections.iter().enumerate().filter(|(ti, _)| *ti != here) {
                                if ui.button(format!("{}. {}", ti + 1, short(&t.title, 28))).clicked() { act = Some(((here, Some(bi)), Do::ToSection(ti))); ui.close(); }
                            }
                        });
                    }
                    ui.separator();
                    if ui.button("Delete").clicked() { act = Some(((here, Some(bi)), Do::DeleteBlk)); ui.close(); }
                });
            });
        });
        // F2 and Delete work on the chosen row while the list has the keyboard: one of its rows is in focus, or no field is and the pointer is over it.
        let has_keys = row_ids.iter().any(|id| ctx.memory(|m| m.has_focus(*id))) || (over_panel && ctx.memory(|m| m.focused().is_none()));
        if has_keys && act.is_none() && renaming.is_none() {
            let (f2, del) = ctx.input(|i| (i.key_pressed(egui::Key::F2), i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace)));
            let here = (self.sec, self.blk);
            if f2 && here.1.is_none() { act = Some((here, Do::Rename(here.0))); }
            else if del && here.1.is_some() { act = Some((here, Do::DeleteBlk)); }
        }
        // A drag in progress: the line where it would land, and the move when the pointer is let go.
        if let Some(d) = dragging {
            let pos = ctx.input(|i| i.pointer.interact_pos());
            let over = pos.and_then(|p| rects.iter().find(|(r, _)| r.contains(p)).map(|(r, it)| (*r, *it, p.y > r.center().y)));
            if let Some((r, _, below)) = over { drop_line(ui, r, below); }
            if ctx.input(|i| i.pointer.any_released()) {
                if let Some((_, target, below)) = over {
                    match (d, target) {
                        ((fs, None), (ts, _)) => { let to = if below { ts + 1 } else { ts }; if to != fs && to != fs + 1 { self.move_section_to(fs, to); } }
                        // On a section's heading: just under it is the start of that section, just over it the end of the one before.
                        ((fs, Some(fb)), (ts, None)) => {
                            if !below && ts > 0 { let end = self.lesson_ref().sections[ts - 1].blocks.len(); self.move_block_to((fs, fb), ts - 1, end); }
                            else { self.move_block_to((fs, fb), ts, 0); }
                        }
                        ((fs, Some(fb)), (ts, Some(tb))) => { let at = if below { tb + 1 } else { tb }; if (ts, at) != (fs, fb) && (ts, at) != (fs, fb + 1) { self.move_block_to((fs, fb), ts, at); } }
                    }
                }
                dragging = None;
            }
        }
        ui.data_mut(|d| { match dragging { Some(v) => { d.insert_temp(drag_id, v); } None => d.remove::<(usize, Option<usize>)>(drag_id) }; match renaming { Some(v) => { d.insert_temp(rename_id, v); } None => d.remove::<usize>(rename_id) } });
        if let Some((s, b)) = pick { self.sec = s; self.blk = b; self.toc_pick = web_tabs::TocPick::Nothing; self.web_show_section(s); }
        if pick_cover { self.web_show_cover(); }
        if add_new { self.add_section(); }
        if let Some(k) = add_kind { self.add_block(k); }
        if let Some(((s, b), what)) = act {
            self.sec = s; self.blk = b;
            match what {
                Do::Rename(i) => ui.data_mut(|d| { d.insert_temp(rename_id, i); }),
                Do::MoveSec(d) => self.move_section(d),
                Do::DeleteSec => self.delete_section(),
                Do::MoveBlk(d) => self.move_block(d),
                Do::ToSection(t) => if let Some(bi) = b { self.send_block_to_section((s, bi), t); },
                Do::Duplicate => self.duplicate_block(),
                Do::DeleteBlk => self.delete_block(),
            }
        }
    }

    /// The whole Web Lesson editor: outline, preview and properties.
    pub(super) fn lesson_ui(&mut self, root: &mut egui::Ui, ctx: &egui::Context) {
        self.clamp_lesson_selection();
        self.web_sync_tabs();
        // What the spelling marks on the page accept, and the Ignore / Add to Dictionary chosen on a menu last frame.
        let mut known: std::collections::HashSet<String> = self.project.as_ref().map(|p| p.custom_words.iter().map(|w| w.to_lowercase()).collect()).unwrap_or_default();
        if let Some(sp) = &self.spell { known.extend(sp.ignore.iter().cloned()); }
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::new("lesson-spell-known"), std::sync::Arc::new(known));
            d.insert_temp(egui::Id::new("lesson-spell-rects"), Vec::<(egui::Rect, String)>::new());
        });
        if let Some((add, w)) = ctx.data_mut(|d| d.remove_temp::<(bool, String)>(egui::Id::new("lesson-spell-action"))) {
            if add {
                self.snapshot();
                if let Some(p) = self.project.as_mut() { if !p.custom_words.contains(&w) { p.custom_words.push(w); } }
            } else {
                self.spell.get_or_insert_with(Default::default).ignore.insert(w);
            }
        }

        // The Outline and Properties are tabs of the same dock as in a media lesson: pinned to any side, or windows of their own.
        // They act on the window that was clicked last: the main window's section, or a web window's.
        self.with_focused_web(|a| a.dock_panels(root, ctx, 0));
        // The insert bar sits at the top of what is left, between the panels, as it does for a slide.
        if !self.toc_showing() && !self.cover_showing() { self.lesson_toolbar(root, ctx); }
        // The preview is the working area: the drop strips for the left and top edges run along it, as they do along a slide.
        egui::CentralPanel::default().show(root, |ui| {
            let area = ui.max_rect();
            ctx.data_mut(|d| d.insert_temp(egui::Id::new("canvas-rect"), area));
            if self.toc_showing() { self.lesson_toc(ui, ctx); } else if self.cover_showing() { self.lesson_cover_tab(ui, ctx); } else { self.lesson_preview(ui, ctx); }
        });
        self.lesson_settings_window(ctx);
    }

    /// The dock's edges and the panels that are windows, drawn around the working area (a section's preview, the Overview, the Scene View).
    pub(crate) fn dock_panels(&mut self, root: &mut egui::Ui, ctx: &egui::Context, slide_idx: usize) {
        let mut wants = SideWants::default();
        // Arriving on the Overview, the Project Settings are what shows first, with AI beside them.
        if self.project_view() && !self.tab_visible(self.right_tab) { self.right_tab = P_PROJECT; }
        self.sync_current_in();
        let window = ctx.content_rect();
        ctx.data_mut(|d| { d.insert_temp(egui::Id::new("root-rect"), window); d.remove_temp::<Vec<GroupRect>>(egui::Id::new("group-rects-next")); });
        for edge in [dock::Edge::Left, dock::Edge::Right] { self.dock_edge(root, ctx, edge, slide_idx, &mut wants); }
        self.panel_windows(ctx, slide_idx, &mut wants);
        for edge in [dock::Edge::Top, dock::Edge::Bottom] { self.dock_edge(root, ctx, edge, slide_idx, &mut wants); }
        ctx.data_mut(|d| { let next: Vec<GroupRect> = d.get_temp(egui::Id::new("group-rects-next")).unwrap_or_default(); d.insert_temp(egui::Id::new("group-rects"), next); });
        dock_drag_overlay(ctx);
        self.sync_current_out();
    }

    /// The Overview: the whole lesson at a glance, as the Scene View is for a media lesson. The cover is its first card and each section a card of its
    /// blocks. A click chooses a card or a block and a double-click opens it in a tab; the words are written in the tabs, not here.
    pub(super) fn lesson_toc(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let lesson = self.lesson_ref().clone();
        let (name, theme) = { let p = self.project.as_ref().unwrap(); (p.name.clone(), p.theme.clone()) };
        let accent = { let c = theme.color(4); egui::Color32::from_rgb(c.0, c.1, c.2) };
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("lesson-fonts"), (theme.heading_font.clone(), theme.body_font.clone())));
        let mut open: Option<usize> = None;
        let mut pick: Option<usize> = None;
        let mut open_cover = false;
        let mut pick_cover = false;
        let mut toggle_cover = false;
        // A section renamed on its card (section, title, summary), what was asked of a card's menu (section, 0 earlier, 1 later, 2 delete) and the + Add section button.
        let mut edits: Vec<(usize, String, String)> = vec![];
        let mut act: Option<(usize, u8)> = None;
        let mut add = false;
        let mut new_block: Option<(usize, BlockKind)> = None;
        let mut pick_block: Option<(usize, usize)> = None;
        let mut open_block: Option<(usize, usize)> = None;
        let mut rename_req: Option<usize> = None;
        let mut rename_dbl: Option<usize> = None;
        // A section's own rows (its title and summary) chose or opened it.
        let mut open_row: Option<usize> = None;
        let mut pick_row: Option<usize> = None;
        let rename_id = egui::Id::new("overview-rename");
        let mut renaming: Option<usize> = ctx.data(|d| d.get_temp(rename_id));
        let before = Snap::of(self.project.as_ref().unwrap());
        let mut turn_on = false;
        let bg = ui.interact(ui.available_rect_before_wrap(), ui.id().with("toc-bg"), egui::Sense::click());
        bg.context_menu(|ui| { if ui.button("+ Add Section").clicked() { add = true; ui.close(); } });
        egui::ScrollArea::vertical().id_salt("lesson-toc").auto_shrink([false, false]).show(ui, |ui| {
            let w = ui.available_width();
            ui.add_space(12.0);
            if !lesson.show_toc {
                egui::Frame::new().stroke(egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color)).corner_radius(4).inner_margin(10).show(ui, |ui| {
                    ui.label("The table of contents is off, so learners start in the first section. It stays here so you can turn it back on.");
                    if ui.button("Turn It On").clicked() { turn_on = true; }
                });
                ui.add_space(12.0);
            }
            // One card to a row, like the page: the sections read from the top down in the order learners meet them.
            let card_w = (w - 8.0).clamp(340.0, 760.0);
            let per_row = 1;
            let catalog = BlockKind::catalog();
            let n_sections = lesson.sections.len();
            // The cover first, then the sections, in rows that fit the page and are centered, as the Scene View packs its scenes.
            let items: Vec<Option<usize>> = std::iter::once(None).chain((0..n_sections).map(Some)).collect();
            ui.spacing_mut().item_spacing.y = 16.0;
            for row in items.chunks(per_row) {
                let total = row.len() as f32 * card_w + 16.0 * (row.len() as f32 - 1.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    ui.add_space(((w - total) / 2.0).max(0.0));
                    for &item in row {
                        let selected = match item { None => self.toc_pick == web_tabs::TocPick::Cover, Some(si) => self.toc_pick == web_tabs::TocPick::Card && self.sec == si };
                        let stroke = if selected { egui::Stroke::new(2.0, accent) } else { egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color) };
                        let fill = ui.visuals().extreme_bg_color.gamma_multiply(0.5);
                        let mut keep_out: Vec<egui::Rect> = vec![];
                        let card = match item {
                            None => egui::Frame::new().fill(fill).stroke(stroke).corner_radius(4).inner_margin(12).show(ui, |ui| ui.vertical(|ui| {
                                ui.set_width(card_w - 26.0);
                                ui.horizontal(|ui| {
                                    ui.add(egui::Label::new(egui::RichText::new("Cover").strong().size(16.0)));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.menu_button(egui::RichText::new(ribbon::CARET.to_string()).family(ribbon::icons()), |ui| {
                                            if ui.button("Open Cover").clicked() { open_cover = true; ui.close(); }
                                            ui.separator();
                                            if ui.button(if lesson.cover.is_some() { "Turn the title banner off" } else { "Turn the title banner on" }).clicked() { toggle_cover = true; ui.close(); }
                                        }).response.on_hover_text("Open the cover or turn its banner on or off");
                                    });
                                });
                                let c = lesson.cover.clone();
                                // What the title page is made of, in a bar and then a row for each part it uses, as a section lists its blocks.
                                let bar = match &c {
                                    Some(c) => format!("Title banner on  ·  {} style", c.style.label()),
                                    None => "Title banner off".to_string(),
                                };
                                ui.add_space(2.0);
                                overview_stats(ui, card_w - 26.0, &bar, accent);
                                ui.spacing_mut().item_spacing.y = 2.0;
                                // Every part of the title page is listed; one with nothing in it is dimmed and says so.
                                let mut rows: Vec<(char, &str, String, Option<String>, bool)> = vec![];
                                if let Some(cv) = &c {
                                    // The banner is one block: its layout and title, and a note for what it has not been given.
                                    let mut words = format!("{}  ·  {}", cv.style.label(), if name.trim().is_empty() { "no title" } else { name.as_str() });
                                    if cv.subtitle.trim().is_empty() { words.push_str("  ·  no subtitle"); }
                                    if cv.description.trim().is_empty() { words.push_str("  ·  no description"); }
                                    if cv.image.is_none() { words.push_str("  ·  no picture"); }
                                    rows.push((ribbon::TEXT_H_ONE, "Title Banner", words, cv.image.clone(), false));
                                    rows.push((ribbon::CLICK, "Start Button", if cv.start_button { "Start or Continue".to_string() } else { "Off".to_string() }, None, !cv.start_button));
                                }
                                for (icon, kind, words, pic, dim) in &rows {
                                    let tex = pic.as_deref().and_then(|k| self.texture(ctx, k));
                                    let r = overview_row(ui, card_w - 26.0, *icon, kind, words, tex.as_ref(), false, *dim, accent);
                                    keep_out.push(r.rect);
                                    if r.double_clicked() { open_cover = true; } else if r.clicked() { pick_cover = true; }
                                }
                                if rows.is_empty() { ui.weak("Learners start on the first section."); }
                            })),
                            Some(si) => {
                                let s = &lesson.sections[si];
                                let title_text = if s.title.trim().is_empty() { "(untitled section)".to_string() } else { s.title.clone() };
                                let mut menu = |ui: &mut egui::Ui| {
                                    if ui.button("Open Section").clicked() { open = Some(si); ui.close(); }
                                    ui.menu_button("New Block Here", |ui| {
                                        for (group, kinds) in &catalog {
                                            ui.weak(group.to_string());
                                            for k in kinds { if ui.button(k.label()).clicked() { new_block = Some((si, k.clone())); ui.close(); } }
                                        }
                                    });
                                    ui.separator();
                                    if ui.button("Rename").clicked() { rename_req = Some(si); ui.close(); }
                                    if ui.add_enabled(si > 0, egui::Button::new("Move Earlier")).clicked() { act = Some((si, 0)); ui.close(); }
                                    if ui.add_enabled(si + 1 < n_sections, egui::Button::new("Move Later")).clicked() { act = Some((si, 1)); ui.close(); }
                                    ui.separator();
                                    if ui.add_enabled(n_sections > 1, egui::Button::new("Delete Section")).on_hover_text("Deletes the section and its blocks").clicked() { act = Some((si, 2)); ui.close(); }
                                };
                                egui::Frame::new().fill(fill).stroke(stroke).corner_radius(4).inner_margin(12).show(ui, |ui| ui.vertical(|ui| {
                                    ui.set_width(card_w - 26.0);
                                    ui.horizontal(|ui| {
                                        if renaming == Some(si) {
                                            let mut text = s.title.clone();
                                            let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(ui.available_width() - 34.0));
                                            if !r.has_focus() && !r.lost_focus() { r.request_focus(); }
                                            if r.changed() { edits.push((si, text, s.summary.clone())); }
                                            if r.lost_focus() { renaming = None; }
                                            keep_out.push(r.rect);
                                        } else {
                                            let l = ui.add(egui::Label::new(egui::RichText::new(format!("{}  {}", si + 1, title_text)).strong().size(16.0)).truncate().sense(egui::Sense::click()));
                                            if l.double_clicked() { rename_dbl = Some(si); }
                                            l.context_menu(|ui| menu(ui));
                                            keep_out.push(l.rect);
                                        }
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            ui.menu_button(egui::RichText::new(ribbon::CARET.to_string()).family(ribbon::icons()), |ui| menu(ui)).response.on_hover_text("Open, rename, move or delete this section");
                                        });
                                    });
                                    // What the section holds, in a line: its blocks and how many are questions, pictures and media.
                                    let count = |f: &dyn Fn(&BlockKind) -> bool| s.blocks.iter().filter(|b| f(&b.kind)).count();
                                    let mut parts = vec![format!("{} block{}", s.blocks.len(), if s.blocks.len() == 1 { "" } else { "s" })];
                                    for (n, one, many) in [
                                        (count(&|k| matches!(k, BlockKind::KnowledgeCheck(_))), "question", "questions"),
                                        (count(&|k| matches!(k, BlockKind::Image { .. } | BlockKind::ImageText { .. })), "picture", "pictures"),
                                        (count(&|k| matches!(k, BlockKind::Video { .. })), "video", "videos"),
                                        (count(&|k| matches!(k, BlockKind::Audio { .. })), "audio clip", "audio clips"),
                                    ] { if n > 0 { parts.push(format!("{n} {}", if n == 1 { one } else { many })); } }
                                    if !s.blocks.is_empty() { overview_stats(ui, card_w - 26.0, &parts.join("  ·  "), accent); }
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    // What every section starts with, as one block: its header (the title is the section's H1, with the summary under it), in the layout it has.
                                    {
                                        let style = s.header(&lesson).label();
                                        let title = if s.title.trim().is_empty() { "no title".to_string() } else { s.title.clone() };
                                        let note = if s.summary.trim().is_empty() { "  ·  no summary" } else { "" };
                                        let header_pic = if s.header(&lesson) == HeaderStyle::Picture { s.image.clone() } else { None };
                                        let tex = header_pic.as_deref().and_then(|k| self.texture(ctx, k));
                                        let r = overview_row(ui, card_w - 26.0, ribbon::TEXT_H_ONE, "Section Header", &format!("{style}  ·  {title}{note}"), tex.as_ref(), false, false, accent);
                                        keep_out.push(r.rect);
                                        if r.double_clicked() { open_row = Some(si); } else if r.clicked() { pick_row = Some(si); }
                                    }
                                    // The blocks in order, one to a row: its kind and the first of its words, and a small picture for a picture block.
                                    let more_id = egui::Id::new(("toc-more", &s.id));
                                    let expanded: bool = ctx.data(|d| d.get_temp(more_id)).unwrap_or(false);
                                    const SHOWN: usize = 6;
                                    let limit = if expanded { s.blocks.len() } else { SHOWN.min(s.blocks.len()) };
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    for (bi, b) in s.blocks.iter().enumerate().take(limit) {
                                        let picture = match &b.kind { BlockKind::Image { asset, .. } | BlockKind::ImageText { asset, .. } => asset.clone(), _ => None };
                                        let tex = picture.as_deref().and_then(|k| self.texture(ctx, k));
                                        let first = b.kind.texts().into_iter().find(|t| !t.trim().is_empty()).unwrap_or_default();
                                        let detail = block_detail(&b.kind, &first);
                                        let resp = overview_row(ui, card_w - 26.0, block_icon(&b.kind), b.kind.label(), &detail, tex.as_ref(), selected && self.blk == Some(bi), false, accent);
                                        keep_out.push(resp.rect);
                                        if resp.double_clicked() { open_block = Some((si, bi)); }
                                        else if resp.clicked() { pick_block = Some((si, bi)); }
                                    }
                                    if s.blocks.len() > SHOWN {
                                        let label = if expanded { "Show fewer".to_string() } else { format!("+ {} more", s.blocks.len() - SHOWN) };
                                        let l = ui.add(egui::Label::new(egui::RichText::new(label).size(12.0).color(ui.visuals().hyperlink_color)).sense(egui::Sense::click()));
                                        keep_out.push(l.rect);
                                        if l.clicked() { ctx.data_mut(|d| d.insert_temp(more_id, !expanded)); }
                                    } else if s.blocks.is_empty() {
                                        ui.weak("No blocks yet.");
                                    }
                                }))
                            }
                        };
                        // Pressing anywhere on a card chooses it; double-clicking its free space opens it.
                        let r = card.response.rect;
                        if ui.input(|i| i.pointer.primary_pressed() && i.pointer.interact_pos().is_some_and(|p| r.contains(p))) && ui.rect_contains_pointer(r) { match item { None => pick_cover = true, Some(si) => pick = Some(si) } }
                        if ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary)) {
                            if let Some(p) = ui.input(|i| i.pointer.interact_pos()) {
                                if r.contains(p) && !keep_out.iter().any(|k| k.contains(p)) || (item.is_none() && keep_out.iter().any(|k| k.contains(p)) && r.contains(p)) {
                                    match item { None => open_cover = true, Some(si) => open = Some(si) }
                                }
                            }
                        }
                    }
                });
            }
            ui.horizontal(|ui| { ui.add_space(((w - card_w) / 2.0).max(0.0)); if ui.button("+ Add Section").clicked() { add = true; } });
            ui.add_space(24.0);
        });
        let (open, pick) = (open.or(open_row), pick.or(pick_row));
        if let Some(i) = rename_req.or(rename_dbl) { renaming = Some(i); self.snapshot(); }
        ctx.data_mut(|d| match renaming { Some(v) => { d.insert_temp(rename_id, v); } None => d.remove::<usize>(rename_id) });
        if !edits.is_empty() {
            let editing = ctx.input(|i| i.pointer.any_down()) || ctx.memory(|m| m.focused().is_some());
            if !(self.edit_open && editing) { self.undo.push(before); self.redo.clear(); }
            self.edit_open = true;
            self.dirty = true;
            for (si, t, u) in edits { if let Some(s) = self.lesson_mut().sections.get_mut(si) { s.title = t; s.summary = u; } }
        }
        if let Some((si, what)) = act {
            self.sec = si; self.blk = None; self.toc_pick = web_tabs::TocPick::Card;
            match what { 0 => self.move_section(-1), 1 => self.move_section(1), _ => self.delete_section() }
        }
        if add { self.add_section(); self.toc_pick = web_tabs::TocPick::Card; }
        if turn_on { self.snapshot(); self.lesson_mut().show_toc = true; }
        if toggle_cover { self.snapshot(); let l = self.lesson_mut(); l.cover = if l.cover.is_some() { None } else { Some(Default::default()) }; }
        if pick_cover { self.toc_pick = web_tabs::TocPick::Cover; self.blk = None; }
        if let Some(si) = pick { self.sec = si; self.blk = None; self.toc_pick = web_tabs::TocPick::Card; }
        if let Some((si, bi)) = pick_block { self.sec = si; self.blk = Some(bi); self.toc_pick = web_tabs::TocPick::Card; }
        if let Some((si, k)) = new_block { self.sec = si; self.blk = None; self.add_block(k); self.toc_pick = web_tabs::TocPick::Card; }
        if open_cover { self.web_show_cover(); }
        if let Some(si) = open { self.web_open_section(si); }
        if let Some((si, bi)) = open_block { self.web_open_section(si); self.blk = Some(bi); }
    }

    /// The cover's tab: the title page as learners see it first, with its words written where they stand. Its layout and picture are in Properties.
    pub(super) fn lesson_cover_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let lesson = self.lesson_ref().clone();
        let (name, theme) = { let p = self.project.as_ref().unwrap(); (p.name.clone(), p.theme.clone()) };
        let dark = { let d = theme.color(2); egui::Color32::from_rgb(d.0, d.1, d.2) };
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("lesson-fonts"), (theme.heading_font.clone(), theme.body_font.clone())));
        let mut cover_edit: Option<(String, String, String)> = None;
        let mut turn_on = false;
        egui::ScrollArea::vertical().id_salt("lesson-cover").auto_shrink([false, false]).show(ui, |ui| {
            let w = ui.available_width().min(760.0);
            let pad = ((ui.available_width() - w) / 2.0).max(0.0);
            ui.horizontal_top(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    ui.set_width(w);
                    ui.add_space(12.0);
                    match lesson.cover.clone() {
                        Some(c) => { if let Some(e) = self.cover_preview(ui, ctx, w, &c, lesson.logo.as_deref(), &name, dark) { cover_edit = Some(e); } }
                        None => {
                            egui::Frame::new().stroke(egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color)).corner_radius(4).inner_margin(10).show(ui, |ui| {
                                ui.set_width(w - 22.0);
                                ui.label("The title banner is off, so the lesson opens on its sections with no cover. It stays here so you can turn it back on.");
                                if ui.button("Turn It On").clicked() { turn_on = true; }
                            });
                        }
                    }
                });
            });
        });
        if let Some((n, sub, desc)) = cover_edit {
            let editing = ctx.input(|i| i.pointer.any_down()) || ctx.memory(|m| m.focused().is_some());
            if !(self.edit_open && editing) { self.undo.push(Snap::of(self.project.as_ref().unwrap())); self.redo.clear(); }
            self.edit_open = true;
            self.dirty = true;
            self.project.as_mut().unwrap().name = n;
            let l = self.lesson_mut();
            let c = l.cover.get_or_insert_with(Default::default);
            c.subtitle = sub;
            c.description = desc;
        }
        if turn_on { self.snapshot(); self.lesson_mut().cover = Some(Default::default()); }
    }

    /// The title page's cover in the layout it will have, its words edited where they stand. Returns the title, subtitle and description when one was typed in.
    fn cover_preview(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, w: f32, c: &Cover, logo_key: Option<&str>, name: &str, dark: egui::Color32) -> Option<(String, String, String)> {
        use CoverStyle::*;
        let img = c.image.as_deref().and_then(|k| self.texture(ctx, k));
        let logo = logo_key.and_then(|k| self.texture(ctx, k));
        let overlay = matches!(c.style, CenteredOverlay | LeftOverlay) && img.is_some();
        let stacked = matches!(c.style, Centered | Left) && img.is_some();
        let split = matches!(c.style, SplitLeft | SplitRight | SplitImageLeft | SplitImageRight) && img.is_some();
        let bleed = matches!(c.style, SplitImageLeft | SplitImageRight);
        let centered = matches!(c.style, Centered | CenteredOverlay);
        let pic_left = matches!(c.style, SplitLeft | SplitImageLeft);
        let text_h = 250.0 + if logo.is_some() { 52.0 } else { 0.0 } + if c.start_button { 52.0 } else { 0.0 };
        let h = if stacked { text_h + 190.0 } else { text_h };
        let rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(w, h));
        let mut cu = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        cu.painter().rect_filled(rect, 4.0, dark);
        // A picture fills a frame, the middle of it showing when it does not fit.
        let fill = |ui: &mut egui::Ui, tex: &egui::TextureHandle, r: egui::Rect, radius: u8| {
            let [tw, th] = tex.size().map(|v| v as f32);
            let k = (r.width() / tw).max(r.height() / th);
            let (fw, fh) = (r.width() / (tw * k), r.height() / (th * k));
            let uv = egui::Rect::from_min_max(egui::pos2((1.0 - fw) / 2.0, (1.0 - fh) / 2.0), egui::pos2((1.0 + fw) / 2.0, (1.0 + fh) / 2.0));
            ui.put(r, egui::Image::new(tex).uv(uv).maintain_aspect_ratio(false).fit_to_exact_size(r.size()).corner_radius(radius));
        };
        let mut text_rect = rect.shrink2(egui::vec2(36.0, 24.0));
        if let Some(t) = img.as_ref() {
            if overlay {
                fill(&mut cu, t, rect, 4);
                cu.painter().rect_filled(rect, 4.0, egui::Color32::from_black_alpha(140));
            } else if stacked {
                let pic = egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.bottom() - 100.0), egui::vec2((w * 0.6).min(520.0), 170.0));
                fill(&mut cu, t, pic, 14);
                text_rect = egui::Rect::from_min_max(text_rect.min, egui::pos2(text_rect.max.x, rect.top() + text_h));
            } else if split {
                let half = w / 2.0;
                let (left, right) = (egui::Rect::from_min_size(rect.min, egui::vec2(half, h)), egui::Rect::from_min_size(rect.min + egui::vec2(half, 0.0), egui::vec2(half, h)));
                let (pic, side) = if pic_left { (left, right) } else { (right, left) };
                if bleed { fill(&mut cu, t, pic, 0); } else { fill(&mut cu, t, pic.shrink(24.0), 14); }
                text_rect = side.shrink2(egui::vec2(28.0, 24.0));
            }
        }
        let on = egui::Color32::WHITE;
        let dim = on.gamma_multiply(0.6);
        let (mut n, mut sub, mut desc) = (name.to_string(), c.subtitle.clone(), c.description.clone());
        let mut edited = [false; 3];
        cu.scope_builder(egui::UiBuilder::new().max_rect(text_rect), |ui| {
            if let Some(l) = logo.as_ref() {
                let size = l.size_vec2() * (40.0 / l.size_vec2().y.max(1.0));
                let r = ui.allocate_space(egui::vec2(text_rect.width(), 48.0)).1;
                let at = if centered { egui::Rect::from_center_size(egui::pos2(r.center().x, r.top() + 20.0), size) } else { egui::Rect::from_min_size(r.min, size) };
                ui.put(at, egui::Image::new(l).fit_to_exact_size(size));
            }
            edited[0] = styled_edit(ui, egui::Id::new("toc-name"), &mut n, 32.0, on, true, false, "Lesson title", dim, centered, false).changed();
            edited[1] = styled_edit(ui, egui::Id::new("toc-sub"), &mut sub, 18.0, on, false, false, "Subtitle", dim, centered, false).changed();
            edited[2] = styled_edit(ui, egui::Id::new("toc-desc"), &mut desc, 15.0, on, false, false, "A short paragraph about the lesson", dim, centered, true).changed();
            if c.start_button {
                ui.add_space(14.0);
                let (r, _) = ui.allocate_exact_size(egui::vec2(text_rect.width(), 40.0), egui::Sense::hover());
                let pill = if centered { egui::Rect::from_center_size(r.center(), egui::vec2(170.0, 40.0)) } else { egui::Rect::from_min_size(r.min, egui::vec2(170.0, 40.0)) };
                ui.painter().rect_filled(pill, 20.0, egui::Color32::WHITE);
                ui.painter().text(pill.center(), egui::Align2::CENTER_CENTER, "Start the lesson", egui::FontId::proportional(15.0), egui::Color32::from_rgb(20, 24, 30));
            }
        });
        ui.allocate_rect(rect, egui::Sense::hover());
        edited.iter().any(|e| *e).then_some((n, sub, desc))
    }

    /// The section as it will look when published: the lesson's own colors and layout, and every piece of text edited where it stands.
    /// Pictures, links and settings are chosen in Properties; the words are written here.
    pub(super) fn lesson_preview(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let lesson = self.lesson_ref().clone();
        let theme = self.project.as_ref().unwrap().theme.clone();
        let lk = Look::of(&theme, &lesson);
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("lesson-fonts"), (theme.heading_font.clone(), theme.body_font.clone())));
        let shown = self.sec.min(lesson.sections.len().saturating_sub(1));
        let Some(original) = lesson.sections.get(shown).cloned() else { return };
        let mut s = original.clone();
        let header = original.header(&lesson);
        let header_tex = if header == HeaderStyle::Picture { s.image.as_deref().and_then(|k| self.texture(ctx, k)) } else { None };
        let before = Snap::of(self.project.as_ref().unwrap());
        let mut pick: Option<(usize, Option<usize>)> = None;
        let mut want_pic = false;
        // What a block's right-click menu asked for: (section, block, 0 move up, 1 move down, 2 duplicate, 3 delete).
        let mut act: Option<(usize, usize, usize)> = None;
        let menu_id = egui::Id::new("lesson-block-menu");
        ui.painter().rect_filled(ui.max_rect(), 0.0, lk.page);
        let mut menu_at: Option<(usize, egui::Pos2)> = None;
        egui::ScrollArea::vertical().id_salt("lesson-preview").auto_shrink([false, false]).show(ui, |ui| {
            ui.visuals_mut().override_text_color = Some(lk.text);
            ui.visuals_mut().hyperlink_color = lk.accent_text;
            ui.visuals_mut().selection.bg_fill = lk.accent.gamma_multiply(0.45);
            let avail = ui.available_width();
            // The header, in the style chosen for the lesson: the section's title and summary on a band, on the dark color, over a picture, or bare.
            let band = ui.painter().add(egui::Shape::Noop);
            let top = ui.cursor().top();
            let colw = (avail - 40.0).clamp(120.0, 800.0);
            let pad = ((avail - colw) / 2.0).max(0.0);
            let dark_header = matches!(header, HeaderStyle::Bold | HeaderStyle::Picture);
            let (title_c, summary_c) = if dark_header { (egui::Color32::WHITE, egui::Color32::WHITE.gamma_multiply(0.85)) } else { (lk.text, lk.muted) };
            let center = header == HeaderStyle::Centered;
            let tall = header == HeaderStyle::Picture;
            ui.horizontal_top(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    ui.set_width(colw);
                    ui.add_space(if tall { 84.0 } else { 36.0 });
                    styled_edit(ui, egui::Id::new(("lp-title", &s.id)), &mut s.title, 38.0, title_c, true, false, "Section title", summary_c, center, false);
                    if header == HeaderStyle::Minimal {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(64.0, 5.0), egui::Sense::hover());
                        ui.painter().rect_filled(r, 3.0, lk.accent);
                        ui.add_space(6.0);
                    }
                    styled_edit(ui, egui::Id::new(("lp-summary", &s.id)), &mut s.summary, 18.0, summary_c, false, false, "A sentence or two about this section", summary_c, center, true);
                    ui.add_space(if header == HeaderStyle::Minimal { 8.0 } else { 32.0 });
                });
            });
            let bottom = ui.cursor().top();
            let band_rect = egui::Rect::from_min_max(egui::pos2(ui.max_rect().left(), top), egui::pos2(ui.max_rect().left() + avail, bottom));
            let shapes = match header {
                HeaderStyle::Band | HeaderStyle::Centered => vec![egui::Shape::rect_filled(band_rect, 0.0, lk.soft), egui::Shape::line_segment([band_rect.left_bottom(), band_rect.right_bottom()], egui::Stroke::new(1.0, lk.line))],
                HeaderStyle::Minimal => vec![],
                HeaderStyle::Bold | HeaderStyle::Picture => {
                    let (a, b) = (lk.dark, mixc(lk.dark, lk.accent, 0.72));
                    let mut m = egui::epaint::Mesh::default();
                    m.colored_vertex(band_rect.left_top(), a); m.colored_vertex(band_rect.right_top(), mixc(a, b, 0.5)); m.colored_vertex(band_rect.right_bottom(), b); m.colored_vertex(band_rect.left_bottom(), mixc(a, b, 0.5));
                    m.add_triangle(0, 1, 2); m.add_triangle(0, 2, 3);
                    let mut v = vec![egui::Shape::mesh(m)];
                    if let Some(t) = header_tex.as_ref() {
                        let [tw, th] = t.size().map(|x| x as f32);
                        let k = (band_rect.width() / tw).max(band_rect.height() / th);
                        let (fw, fh) = (band_rect.width() / (tw * k), band_rect.height() / (th * k));
                        let uv = egui::Rect::from_min_max(egui::pos2((1.0 - fw) / 2.0, (1.0 - fh) / 2.0), egui::pos2((1.0 + fw) / 2.0, (1.0 + fh) / 2.0));
                        v.push(egui::Shape::image(t.id(), band_rect, uv, egui::Color32::WHITE));
                        v.push(egui::Shape::rect_filled(band_rect, 0.0, egui::Color32::from_black_alpha(130)));
                    }
                    v
                }
            };
            ui.painter().set(band, egui::Shape::Vec(shapes));
            // The header's own choices: its style and, for Picture, its picture. They show while the pointer is over the header, or the section itself is what is chosen.
            if ui.rect_contains_pointer(band_rect) || egui::Popup::is_any_open(ctx) || self.blk.is_none() {
                let strip = egui::Rect::from_min_size(egui::pos2(band_rect.right() - 12.0 - 440.0_f32.min(band_rect.width() - 24.0), band_rect.top() + 8.0), egui::vec2(440.0_f32.min(band_rect.width() - 24.0), 32.0));
                // A child of its own, so that placing it does not move where the page's blocks start.
                let mut cu = ui.new_child(egui::UiBuilder::new().max_rect(strip));
                {
                    let ui = &mut cu;
                    ui.visuals_mut().override_text_color = None;
                    egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(8, 3)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Header");
                            combo(("header-style", &s.id)).selected_text(header.label()).width(140.0).show_ui(ui, |ui| {
                                for st in HeaderStyle::ALL { if ui.selectable_label(header == st, st.label()).clicked() { s.header_style = Some(st); } }
                            });
                            if header == HeaderStyle::Picture {
                                if s.image.is_none() { ui.colored_label(egui::Color32::from_rgb(214, 140, 40), "No picture"); }
                                if ui.button(if s.image.is_some() { "Change picture…" } else { "Choose Picture…" }).clicked() { want_pic = true; }
                                if s.image.is_some() && ui.small_button("Remove").clicked() { s.image = None; }
                            }
                        });
                    });
                }
            }
            if ui.input(|i| i.pointer.primary_pressed()) && ui.rect_contains_pointer(band_rect) { pick = Some((shown, None)); }
            ui.add_space(32.0);
            let count = s.blocks.len();
            for bi in 0..count {
                let kind_tag = std::mem::discriminant(&s.blocks[bi].kind);
                let _ = kind_tag;
                let wide = matches!(s.blocks[bi].kind, BlockKind::Image { .. } | BlockKind::Video { .. } | BlockKind::ImageText { .. } | BlockKind::Items { .. });
                let full = matches!(s.blocks[bi].kind, BlockKind::Statement { .. });
                let w = if full { avail } else { (avail - 40.0).clamp(120.0, if wide { 1040.0 } else { 800.0 }) };
                let pad = ((avail - w) / 2.0).max(0.0);
                let selected = self.blk == Some(bi);
                let mut rect = egui::Rect::NOTHING;
                ui.horizontal_top(|ui| {
                    ui.add_space(pad);
                    let r = ui.vertical(|ui| {
                        ui.set_width(w);
                        let block = &mut s.blocks[bi];
                        self.block_preview(ui, ctx, block, &lk, w);
                    });
                    rect = r.response.rect;
                });
                // The choice of a block, and its menu, work anywhere on it, its text included.
                let hit = rect.expand2(egui::vec2(8.0, 6.0));
                let over = ui.rect_contains_pointer(hit);
                if over && ui.input(|i| i.pointer.primary_pressed()) { pick = Some((shown, Some(bi))); }
                if over && ui.input(|i| i.pointer.secondary_clicked()) { pick = Some((shown, Some(bi))); menu_at = ui.input(|i| i.pointer.interact_pos()).map(|p| (bi, p)); }
                if selected { ui.painter().rect_stroke(hit, 4.0, egui::Stroke::new(2.0, lk.accent), egui::StrokeKind::Outside); }
                else if over { ui.painter().rect_stroke(hit, 4.0, egui::Stroke::new(1.0, lk.line), egui::StrokeKind::Outside); }
                ui.add_space(28.0);
            }
            if count == 0 { ui.vertical_centered(|ui| { ui.label(egui::RichText::new("This section has no blocks yet. Use the bar above to add one.").color(lk.muted)); }); }
            ui.add_space(60.0);
        });
        if let Some(m) = menu_at { ctx.data_mut(|d| d.insert_temp(menu_id, m)); }
        let open: Option<(usize, egui::Pos2)> = ctx.data(|d| d.get_temp(menu_id));
        if let Some((bi, at)) = open {
            let count = s.blocks.len();
            let sections: Vec<String> = self.lesson_ref().sections.iter().map(|x| x.title.clone()).collect();
            let area = egui::Area::new(menu_id.with("area")).order(egui::Order::Foreground).fixed_pos(at).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(130.0);
                    if ui.add_enabled(bi > 0, egui::Button::new("Move Up")).clicked() { act = Some((shown, bi, 0)); }
                    if ui.add_enabled(bi + 1 < count, egui::Button::new("Move Down")).clicked() { act = Some((shown, bi, 1)); }
                    if ui.button("Duplicate").clicked() { act = Some((shown, bi, 2)); }
                    if sections.len() > 1 {
                        ui.separator();
                        ui.label(egui::RichText::new("Move to section").weak().size(11.0));
                        for (ti, title) in sections.iter().enumerate().filter(|(ti, _)| *ti != shown) {
                            if ui.button(format!("{}. {}", ti + 1, short(title, 28))).clicked() { act = Some((shown, bi, 10 + ti)); }
                        }
                    }
                    ui.separator();
                    if ui.add(egui::Button::new("Delete").shortcut_text("Del")).clicked() { act = Some((shown, bi, 3)); }
                });
            });
            let outside = ctx.input(|i| i.pointer.any_pressed()) && ctx.pointer_interact_pos().is_some_and(|p| !area.response.rect.contains(p));
            if act.is_some() || outside && menu_at.is_none() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) { ctx.data_mut(|d| d.remove_temp::<(usize, egui::Pos2)>(menu_id)); }
        }
        if s != original {
            let editing = ctx.input(|i| i.pointer.any_down()) || ctx.memory(|m| m.focused().is_some());
            if !(self.edit_open && editing) { self.undo.push(before); self.redo.clear(); }
            self.edit_open = true;
            self.dirty = true;
            if let Some(slot) = self.lesson_mut().sections.get_mut(shown) { *slot = s; }
        }
        if let Some((si, b)) = pick { self.sec = si; self.blk = b; }
        if want_pic { self.sec = shown; self.pick_lesson_asset(LessonAsset::SectionImage); }
        if let Some((si, b, what)) = act {
            self.sec = si;
            self.blk = Some(b);
            match what { 0 => self.move_block(-1), 1 => self.move_block(1), 2 => self.duplicate_block(), 3 => self.delete_block(), t => self.send_block_to_section((si, b), t - 10) }
        }
    }

    /// One block as the published page shows it, its words editable in place.
    fn block_preview(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, block: &mut Block, lk: &Look, w: f32) {
        let bid = block.id.clone();
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("lesson-cur-block"), bid.clone()));
        let fid = |part: &str, i: usize| egui::Id::new(("lp", &bid, part.to_string(), i));
        let note = |ui: &mut egui::Ui, s: &str| { ui.label(egui::RichText::new(s).color(lk.muted).italics().size(14.0)); };
        // A grey stand-in for a video or audio file, which only the player can show.
        let stand_in = |ui: &mut egui::Ui, h: f32, what: &str| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::hover());
            ui.painter().rect_filled(r, 14.0, lk.dark);
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, what, egui::FontId::proportional(16.0), lk.on_dark);
        };
        match &mut block.kind {
            BlockKind::Heading { text, level } => {
                let size = match *level { 1 => 36.0, 2 => 28.0, _ => 21.0 };
                rich_edit(ui, ctx, fid("t", 0), text, "Heading", lk, TextLook { size, color: lk.text, bold: true, ..TextLook::line(lk) });
            }
            BlockKind::Text { text } => { rich_edit(ui, ctx, fid("t", 0), text, "Write your text here", lk, TextLook::body(lk)); }
            BlockKind::Image { asset, caption, width, crop, .. } => {
                let max = match width { ImageWidth::Full => w, ImageWidth::Medium => 620.0_f32.min(w), ImageWidth::Small => 380.0_f32.min(w) };
                let crop = *crop;
                ui.vertical_centered(|ui| {
                    self.picture(ui, ctx, asset.as_deref(), crop, "No picture chosen. Choose one in Properties.", max, lk);
                });
                rich_edit(ui, ctx, fid("c", 0), caption, "Add a caption", lk, TextLook { size: 15.0, color: lk.muted, ..TextLook::line(lk) });
            }
            BlockKind::ImageText { asset, text, image_right, crop, .. } => {
                let (asset, image_right, crop) = (asset.clone(), *image_right, *crop);
                ui.columns(2, |cols| {
                    let (pic, txt) = picture_text_columns(image_right);
                    cols[pic].vertical(|ui| self.picture(ui, ctx, asset.as_deref(), crop, "No picture chosen. Choose one in Properties.", w / 2.0, lk));
                    rich_edit(&mut cols[txt], ctx, fid("t", 0), text, "Describe the picture here", lk, TextLook::body(lk));
                });
            }
            BlockKind::Video { asset, caption, .. } => {
                stand_in(ui, (w * 9.0 / 16.0).min(420.0), &format!("▶  Video: {}", self.asset_name(asset.as_deref())));
                rich_edit(ui, ctx, fid("c", 0), caption, "Add a caption", lk, TextLook { size: 15.0, color: lk.muted, ..TextLook::line(lk) });
            }
            BlockKind::Audio { asset, caption } => {
                stand_in(ui, 56.0, &format!("♪  Audio: {}", self.asset_name(asset.as_deref())));
                rich_edit(ui, ctx, fid("c", 0), caption, "Add a caption", lk, TextLook { size: 15.0, color: lk.muted, ..TextLook::line(lk) });
            }
            BlockKind::Button { label, .. } => { pill(ui, fid("t", 0), label, lk); }
            BlockKind::Continue { label } => {
                pill(ui, fid("t", 0), label, lk);
                ui.vertical_centered(|ui| note(ui, "Everything below stays hidden until the learner presses Continue."));
            }
            BlockKind::Divider => {
                let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 14.0), egui::Sense::hover());
                ui.painter().line_segment([r.left_center(), r.right_center()], egui::Stroke::new(2.0, lk.line));
            }
            BlockKind::Spacer => { ui.add_space(48.0); }
            BlockKind::Quote { text, by } => {
                let top = ui.cursor().top();
                ui.horizontal_top(|ui| {
                    ui.add_space(34.0);
                    ui.vertical(|ui| {
                        rich_edit(ui, ctx, fid("t", 0), text, "A quotation", lk, TextLook { size: 24.0, italic: true, single: false, ..TextLook::line(lk) });
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("—").color(lk.muted).size(16.0));
                            rich_edit(ui, ctx, fid("by", 0), by, "Said by", lk, TextLook { size: 16.0, color: lk.muted, ..TextLook::line(lk) });
                        });
                    });
                });
                let bottom = ui.min_rect().bottom();
                let x = ui.min_rect().left();
                ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(x, top), egui::pos2(x + 6.0, bottom)), 3.0, lk.accent2);
            }
            BlockKind::Statement { text } => {
                let band = ui.painter().add(egui::Shape::Noop);
                let top = ui.cursor().top();
                ui.add_space(48.0);
                ui.horizontal(|ui| {
                    ui.add_space(((w - 800.0) / 2.0).max(24.0));
                    ui.vertical(|ui| {
                        ui.set_width((w - 48.0).min(800.0));
                        rich_edit(ui, ctx, fid("t", 0), text, "The one thing to remember", lk, TextLook { size: 30.0, color: lk.on_accent, hint: lk.on_accent.gamma_multiply(0.6), bold: true, center: true, single: false, ..TextLook::line(lk) });
                    });
                });
                ui.add_space(48.0);
                let r = egui::Rect::from_min_max(egui::pos2(ui.max_rect().left(), top), egui::pos2(ui.max_rect().left() + w, ui.cursor().top()));
                ui.painter().set(band, egui::Shape::rect_filled(r, 0.0, lk.accent));
            }
            BlockKind::Items { style, items } => {
                let style = *style;
                let n = items.len();
                let active_id = fid("tab", 0);
                let mut active: usize = ctx.data(|d| d.get_temp(active_id)).unwrap_or(0);
                if active >= n { active = 0; }
                match style {
                    ItemsStyle::Tabs => {
                        ui.horizontal_wrapped(|ui| {
                            for (i, it) in items.iter_mut().enumerate() {
                                let on = i == active;
                                ui.vertical(|ui| {
                                    let width = (ui.fonts_mut(|f| f.layout_no_wrap(it.title.clone(), egui::FontId::proportional(17.0), lk.text).size().x) + 24.0).max(70.0);
                                    let out = egui::TextEdit::singleline(&mut it.title).id(fid("it", i)).frame(egui::Frame::NONE).font(egui::FontId::proportional(17.0)).text_color(if on { lk.accent_text } else { lk.text }).hint_text("Tab").desired_width(width).horizontal_align(egui::Align::Center).show(ui);
                                    spell_marks(ui, &out.galley, out.galley_pos);
                                    let r = out.response.response;
                                    spell_menu(&r, &mut it.title);
                                    if r.has_focus() || r.clicked() { active = i; }
                                    let (u, _) = ui.allocate_exact_size(egui::vec2(width + 8.0, 4.0), egui::Sense::hover());
                                    if on { ui.painter().rect_filled(u, 0.0, lk.accent); }
                                });
                            }
                        });
                        let line = ui.cursor().top();
                        ui.painter().line_segment([egui::pos2(ui.min_rect().left(), line), egui::pos2(ui.min_rect().left() + w, line)], egui::Stroke::new(2.0, lk.line));
                        ui.add_space(14.0);
                        if let Some(it) = items.get_mut(active) { rich_edit(ui, ctx, fid("ib", active), &mut it.body, "Add the details here", lk, TextLook::body(lk)); }
                    }
                    ItemsStyle::Flashcards => {
                        let cols = if w > 700.0 { 3 } else { 2 };
                        for row in 0..n.div_ceil(cols) {
                            ui.columns(cols, |cs| {
                                for c in 0..cols {
                                    let i = row * cols + c;
                                    let Some(it) = items.get_mut(i) else { continue };
                                    egui::Frame::new().fill(lk.soft).stroke(egui::Stroke::new(2.0, lk.accent)).corner_radius(14).inner_margin(16).show(&mut cs[c], |ui| {
                                        ui.set_min_height(110.0);
                                        ui.set_width(ui.available_width());
                                        styled_edit(ui, fid("it", i), &mut it.title, 18.0, lk.text, true, false, "Front of card", lk.muted, true, true);
                                        ui.add_space(6.0);
                                        rich_edit(ui, ctx, fid("ib", i), &mut it.body, "Back of card", lk, TextLook { size: 15.0, center: true, ..TextLook::body(lk) });
                                    });
                                }
                            });
                            ui.add_space(10.0);
                        }
                    }
                    _ => {
                        let timeline = style == ItemsStyle::Timeline;
                        let top = ui.cursor().top();
                        for (i, it) in items.iter_mut().enumerate() {
                            let card = matches!(style, ItemsStyle::Accordion);
                            let body = |ui: &mut egui::Ui, it: &mut Item| {
                                styled_edit(ui, fid("it", i), &mut it.title, 19.0, if timeline { lk.accent_text } else { lk.text }, true, false, if timeline { "Date or label" } else { "Title" }, lk.muted, false, false);
                                rich_edit(ui, ctx, fid("ib", i), &mut it.body, "Add the details here", lk, TextLook { size: 17.0, ..TextLook::body(lk) });
                            };
                            if card {
                                egui::Frame::new().fill(lk.soft).stroke(egui::Stroke::new(1.0, lk.line)).corner_radius(14).inner_margin(egui::Margin::symmetric(20, 14)).show(ui, |ui| { ui.set_width(ui.available_width()); body(ui, it); });
                                ui.add_space(10.0);
                            } else {
                                ui.horizontal_top(|ui| {
                                    if matches!(style, ItemsStyle::Process) {
                                        let (r, _) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::hover());
                                        ui.painter().circle_filled(r.center(), 22.0, lk.accent);
                                        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, format!("{}", i + 1), egui::FontId::proportional(18.0), lk.on_accent);
                                        ui.add_space(8.0);
                                    } else { ui.add_space(26.0); }
                                    ui.vertical(|ui| { ui.set_width(ui.available_width()); body(ui, it); });
                                });
                                ui.add_space(14.0);
                            }
                        }
                        if timeline {
                            let x = ui.min_rect().left() + 8.0;
                            ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(x, top), egui::pos2(x + 3.0, ui.cursor().top())), 0.0, lk.accent);
                        }
                    }
                }
                ctx.data_mut(|d| d.insert_temp(active_id, active));
            }
            BlockKind::KnowledgeCheck(q) => {
                egui::Frame::new().fill(lk.soft).stroke(egui::Stroke::new(1.0, lk.line)).corner_radius(14).inner_margin(24).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(egui::RichText::new("KNOWLEDGE CHECK").size(12.0).strong().color(lk.accent_text));
                    styled_edit(ui, fid("q", 0), &mut q.prompt, 20.0, lk.text, true, false, "Ask the question", lk.muted, false, true);
                    ui.add_space(6.0);
                    let mark = if q.multiple { "☐" } else { "○" };
                    for (i, c) in q.choices.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(mark).size(18.0).color(lk.muted));
                            styled_edit(ui, fid("ch", i), &mut c.text, 17.0, lk.text, false, false, "Choice", lk.muted, false, false);
                        });
                    }
                    if !matches!(q.style, QuestionStyle::Choice) { ui.add_space(4.0); note(ui, "This style is shown fully in the published lesson. Set it up in Properties."); }
                });
            }
        }
    }

    fn asset_name(&self, key: Option<&str>) -> String {
        key.and_then(|k| self.project.as_ref().and_then(|p| p.assets.get(k))).map(|a| a.name.clone()).unwrap_or_else(|| "none chosen".into())
    }

    #[allow(clippy::too_many_arguments)]
    fn picture(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, asset: Option<&str>, crop: Option<[f32; 4]>, empty: &str, max_w: f32, lk: &Look) {
        match asset.and_then(|k| self.texture(ctx, k)) {
            Some(tex) => match crop {
                // Only the kept part shows, at the size it would have if the picture were not cropped.
                Some(c) => {
                    let (cw, ch) = ((1.0 - c[0] - c[2]).max(0.01), (1.0 - c[1] - c[3]).max(0.01));
                    let [tw, th] = tex.size().map(|v| v as f32);
                    let (nw, nh) = (tw * cw, th * ch);
                    let k = (max_w.min(ui.available_width()) / nw.max(1.0)).min(1.0);
                    let uv = egui::Rect::from_min_max(egui::pos2(c[0], c[1]), egui::pos2(1.0 - c[2], 1.0 - c[3]));
                    ui.add(egui::Image::new(&tex).uv(uv).fit_to_exact_size(egui::vec2(nw * k, nh * k)).corner_radius(14));
                }
                None => { ui.add(egui::Image::new(&tex).max_width(max_w.min(ui.available_width())).corner_radius(14)); }
            },
            None => {
                let (r, _) = ui.allocate_exact_size(egui::vec2(max_w.min(ui.available_width()), 160.0), egui::Sense::hover());
                ui.painter().rect_filled(r, 14.0, lk.soft);
                ui.painter().rect_stroke(r, 14.0, egui::Stroke::new(1.0, lk.line), egui::StrokeKind::Inside);
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, empty, egui::FontId::proportional(15.0), lk.muted);
            }
        }
    }
}

/// The colors of the published page, worked out from the theme and the lesson's own primary and secondary colors.
pub(crate) struct Look {
    text: egui::Color32,
    page: egui::Color32,
    soft: egui::Color32,
    line: egui::Color32,
    muted: egui::Color32,
    dark: egui::Color32,
    on_dark: egui::Color32,
    accent: egui::Color32,
    accent2: egui::Color32,
    on_accent: egui::Color32,
    accent_text: egui::Color32,
}

fn c32(c: brainbend_doc::Rgba) -> egui::Color32 { egui::Color32::from_rgb(c.0, c.1, c.2) }

/// `a` by the share `t`, the rest `b`: the page's `color-mix(in srgb, a t%, b)`.
fn mixc(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let m = |x: u8, y: u8| (x as f32 * t + y as f32 * (1.0 - t)).round().clamp(0.0, 255.0) as u8;
    egui::Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

fn luma(c: egui::Color32) -> f32 { (0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32) / 255.0 }

impl Look {
    pub(crate) fn of(theme: &brainbend_doc::Theme, lesson: &WebLesson) -> Look {
        let text = c32(theme.color(0));
        let page = c32(theme.color(1));
        let dark = c32(theme.color(2));
        let accent = c32(lesson.primary.unwrap_or(theme.color(4)));
        let accent2 = c32(lesson.secondary.unwrap_or(theme.color(5)));
        let ink = |bg: egui::Color32| if luma(bg) > 0.6 { egui::Color32::from_rgb(20, 24, 30) } else { egui::Color32::WHITE };
        // Text in the accent color is darkened or lightened until it can be read on the page, as the published page does.
        let mut accent_text = accent;
        for step in 0..=10 {
            let toward = if luma(page) > 0.5 { egui::Color32::BLACK } else { egui::Color32::WHITE };
            accent_text = mixc(toward, accent, step as f32 / 10.0);
            if (luma(accent_text) - luma(page)).abs() > 0.4 { break; }
        }
        Look { text, page, soft: mixc(text, page, 0.05), line: mixc(text, page, 0.14), muted: mixc(text, page, 0.72), dark, on_dark: ink(dark), accent, accent2, on_accent: ink(accent), accent_text }
    }
}

/// The lesson's own fonts for the page being drawn (set at the start of the Overview and of a section): headings use the heading
/// font, everything else the content font, as the published page does. An empty name leaves egui's own font.
fn page_font(ctx: &egui::Context, heading: bool, bold: bool, size: f32) -> egui::FontId {
    let (h, b): (String, String) = ctx.data(|d| d.get_temp(egui::Id::new("lesson-fonts"))).unwrap_or_default();
    let name = if heading { h } else { b };
    if name.is_empty() { return egui::FontId::proportional(size); }
    egui::FontId::new(size, crate::font_store::family_styled(&name, bold))
}

/// A line or a few lines of text that are edited where they stand: no box, the page's own size and weight.
#[allow(clippy::too_many_arguments)]
fn styled_edit(ui: &mut egui::Ui, id: egui::Id, text: &mut String, size: f32, color: egui::Color32, bold: bool, italic: bool, hint: &str, hint_color: egui::Color32, center: bool, multiline: bool) -> egui::Response {
    let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
        let mut job = egui::text::LayoutJob::simple(buf.as_str().to_owned(), page_font(ui.ctx(), bold, bold, size), color, wrap);
        for s in &mut job.sections {
            s.format.italics = italic;
            if bold { s.format.coords = egui::epaint::text::VariationCoords::new([(b"wght", 700.0)]); }
        }
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let hint = egui::RichText::new(hint).size(size).color(hint_color);
    let edit = if multiline { egui::TextEdit::multiline(text).desired_rows(1) } else { egui::TextEdit::singleline(text) };
    let mut edit = edit.id(id).frame(egui::Frame::NONE).layouter(&mut layouter).hint_text(hint).desired_width(f32::INFINITY).text_color(color);
    if center { edit = edit.horizontal_align(egui::Align::Center); }
    let out = edit.show(ui);
    spell_marks(ui, &out.galley, out.galley_pos);
    let mut r = out.response.response;
    if spell_menu(&r, text) { r.mark_changed(); }
    r
}

/// What the Properties panel asks of the text being edited on the page.
#[derive(Clone)]
pub(crate) enum TextAction {
    Attr(brainbend_doc::Attr),
    List(brainbend_doc::ListStyle),
    Case(brainbend_doc::richtext::Case),
}

/// The formatting of the words last chosen on the page, for the panel to show: which block, and how the chosen characters (or all of them, when
/// none are chosen) differ from the page's style.
#[derive(Clone)]
pub(crate) struct TextState {
    pub block: String,
    pub fmts: Vec<brainbend_doc::Fmt>,
    pub list: brainbend_doc::ListStyle,
    /// The style of the text itself (a heading is bold, a quotation italic), which a word is unless the author says otherwise.
    pub bold: bool,
    pub italic: bool,
    pub size: f32,
    /// Whether the text can be a list (a heading or caption is one line).
    pub lists: bool,
}

/// How a piece of text on the page looks before the author formats any of it, and whether it is one line.
#[derive(Clone, Copy)]
struct TextLook { size: f32, color: egui::Color32, hint: egui::Color32, bold: bool, italic: bool, single: bool, center: bool, lists: bool }

impl TextLook {
    /// Paragraphs of the page's text.
    fn body(lk: &Look) -> Self { TextLook { size: 18.0, color: lk.text, hint: lk.muted, bold: false, italic: false, single: false, center: false, lists: true } }
    /// One line (a heading, a caption), which the caller sets the size and color of.
    fn line(lk: &Look) -> Self { TextLook { single: true, lists: false, ..Self::body(lk) } }
}

const TEXT_ACTION: &str = "lesson-text-action";
const TEXT_FOCUS: &str = "lesson-text-focus";
const TEXT_STATE: &str = "lesson-text-state";

/// Ask for a change to the text being edited (the panel's buttons call this).
pub(crate) fn post_text_action(ctx: &egui::Context, a: TextAction) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(TEXT_ACTION), Some(a)));
    ctx.request_repaint();
}

/// How the chosen words of this block are formatted, once any of its text has been clicked.
pub(crate) fn text_state(ctx: &egui::Context, block: &str) -> Option<TextState> {
    ctx.data(|d| d.get_temp::<TextState>(egui::Id::new(TEXT_STATE))).filter(|s| s.block == block)
}

fn color32(c: Rgba) -> egui::Color32 { egui::Color32::from_rgba_unmultiplied(c.0, c.1, c.2, c.3) }

/// The words laid out with each character's own formatting.
fn rich_job(ctx: &egui::Context, rich: &Rich, t: &TextLook, lk: &Look, wrap: f32) -> egui::text::LayoutJob {
    let size = t.size;
    let mut job = egui::text::LayoutJob::default();
    let fmts = rich.char_fmts();
    let mut i = 0;
    while i < fmts.len() {
        let mut j = i + 1;
        while j < fmts.len() && fmts[j].1 == fmts[i].1 { j += 1; }
        let f = &fmts[i].1;
        let text: String = fmts[i..j].iter().map(|c| c.0).collect();
        // A paragraph's indent is room before its first word (the page indents all of its lines).
        let lead = if i == 0 || fmts[i - 1].0 == '\n' { f.indent as f32 * 24.0 } else { 0.0 };
        let bold = f.bold.unwrap_or(t.bold);
        let col = f.color.map(color32).unwrap_or(if f.link.is_some() && t.color == lk.text { lk.accent_text } else { t.color });
        let underline = f.underline.unwrap_or(f.link.is_some());
        job.append(&text, lead, egui::text::TextFormat {
            font_id: page_font(ctx, false, bold, f.size.unwrap_or(size)),
            color: col,
            italics: f.italic.unwrap_or(t.italic),
            underline: if underline { egui::Stroke::new(1.0, col) } else { egui::Stroke::NONE },
            strikethrough: if f.strike.unwrap_or(false) { egui::Stroke::new(1.0, col) } else { egui::Stroke::NONE },
            background: f.highlight.map(color32).unwrap_or(egui::Color32::TRANSPARENT),
            extra_letter_spacing: f.spacing.unwrap_or(0.0),
            coords: egui::epaint::text::VariationCoords::new([(b"wght", if bold { 700.0 } else { 400.0 })]),
            ..Default::default()
        });
        i = j;
    }
    job.wrap.max_width = wrap;
    job
}

/// Text that is edited where it stands, with each word as formatted as the author made it. The Properties panel (and ⌘B, ⌘I, ⌘U) change
/// the chosen words alone, or all of it when none are chosen. It is the same text model, and the same editing code, as a slide's text box.
#[allow(clippy::too_many_arguments)]
fn rich_edit(ui: &mut egui::Ui, ctx: &egui::Context, id: egui::Id, rich: &mut Rich, hint: &str, lk: &Look, t: TextLook) {
    use brainbend_doc::Attr;
    let field = egui::Id::new(("lesson-rich", id));
    let block: String = ctx.data(|d| d.get_temp(egui::Id::new("lesson-cur-block"))).unwrap_or_default();
    let chars = |r: &Rich| r.text.chars().count();
    // The chosen words. egui drops a selection the moment the field loses focus (which is what clicking a panel button does), so the last
    // selection made while it had focus is kept, and used while it does not.
    let sel_key = egui::Id::new("lesson-text-sel");
    let chosen = |ctx: &egui::Context, n: usize| -> Option<(usize, usize)> {
        if ctx.memory(|m| m.has_focus(field)) {
            let r = egui::TextEdit::load_state(ctx, field).and_then(|s| s.cursor.char_range())?;
            let (a, b) = (r.primary.index.0.min(r.secondary.index.0).min(n), r.primary.index.0.max(r.secondary.index.0).min(n));
            (a < b).then_some((a, b))
        } else {
            ctx.data(|d| d.get_temp::<Option<(egui::Id, usize, usize)>>(sel_key)).flatten().filter(|k| k.0 == field).map(|k| (k.1.min(n), k.2.min(n))).filter(|(a, b)| a < b)
        }
    };
    let mine = ctx.data(|d| d.get_temp::<(egui::Id, String)>(egui::Id::new(TEXT_FOCUS))) == Some((field, block.clone()));
    // What the panel asked for, or a shortcut pressed here, goes to the chosen words (all of them when none are chosen).
    let mut action = if mine { ctx.data_mut(|d| d.remove_temp::<Option<TextAction>>(egui::Id::new(TEXT_ACTION))).flatten() } else { None };
    if mine && action.is_none() {
        let cmd = egui::Modifiers::COMMAND;
        let has_sel = chosen(ctx, chars(rich)).is_some();
        if has_sel {
            for (key, attr) in [(egui::Key::B, Attr::ToggleBold), (egui::Key::I, Attr::ToggleItalic), (egui::Key::U, Attr::ToggleUnderline)] {
                if ctx.input_mut(|i| i.consume_key(cmd, key)) { action = Some(TextAction::Attr(attr)); }
            }
        }
    }
    if let Some(a) = action {
        let n = chars(rich);
        let (x, y) = chosen(ctx, n).unwrap_or((0, n));
        match a {
            TextAction::Attr(attr) => rich.format_range_on(x, y, &attr, t.bold, t.italic),
            TextAction::List(l) => if t.lists { rich.set_list(l) },
            TextAction::Case(c) => rich.change_case(x, y, c),
        }
    }
    let mut buf = rich.text.clone();
    let before = rich.clone();
    let mut layouter = |ui: &egui::Ui, b: &dyn egui::TextBuffer, wrap: f32| {
        let job = if b.as_str() == before.text { rich_job(ui.ctx(), &before, &t, lk, wrap) } else { let mut r = before.clone(); r.edit_text(b.as_str()); rich_job(ui.ctx(), &r, &t, lk, wrap) };
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let hint = egui::RichText::new(hint).size(t.size).color(t.hint);
    let edit = if t.single { egui::TextEdit::singleline(&mut buf) } else { egui::TextEdit::multiline(&mut buf).desired_rows(1) };
    let mut edit = edit.id(field).frame(egui::Frame::NONE).layouter(&mut layouter).hint_text(hint).desired_width(f32::INFINITY).text_color(t.color);
    if t.center { edit = edit.horizontal_align(egui::Align::Center); }
    let out = edit.show(ui);
    spell_marks(ui, &out.galley, out.galley_pos);
    if buf != rich.text { rich.edit_text(&buf); }
    let r = out.response.response;
    let mut spelled = rich.text.clone();
    if spell_menu(&r, &mut spelled) { rich.edit_text(&spelled); }
    if r.has_focus() || r.clicked() { ctx.data_mut(|d| d.insert_temp(egui::Id::new(TEXT_FOCUS), (field, block.clone()))); }
    if r.has_focus() {
        match chosen(ctx, chars(rich)) {
            Some((a, b)) => ctx.data_mut(|d| d.insert_temp(sel_key, Some((field, a, b)))),
            None => ctx.data_mut(|d| d.insert_temp(sel_key, None::<(egui::Id, usize, usize)>)),
        };
    }
    // Tell the panel how the chosen words look (kept after the focus moves to the panel).
    let now = ctx.data(|d| d.get_temp::<(egui::Id, String)>(egui::Id::new(TEXT_FOCUS))) == Some((field, block.clone()));
    if now {
        let n = chars(rich);
        let sel = chosen(ctx, n);
        let (x, y) = sel.unwrap_or((0, n));
        let fmts: Vec<brainbend_doc::Fmt> = rich.char_fmts().into_iter().enumerate().filter(|(i, _)| *i >= x && *i < y).map(|(_, (_, f))| f).collect();
        ctx.data_mut(|d| d.insert_temp(egui::Id::new(TEXT_STATE), TextState { block: block.clone(), fmts, list: rich.list_style(), bold: t.bold, italic: t.italic, size: t.size, lists: t.lists }));
    }
}

/// A button of the page: a pill in the accent color whose label is edited on it.
fn pill(ui: &mut egui::Ui, id: egui::Id, label: &mut String, lk: &Look) {
    ui.vertical_centered(|ui| {
        let font = page_font(ui.ctx(), false, true, 17.0);
        let tw = ui.fonts_mut(|f| f.layout_no_wrap(if label.is_empty() { "Button".into() } else { label.clone() }, font, lk.on_accent).size().x);
        egui::Frame::new().fill(lk.accent).corner_radius(255).inner_margin(egui::Margin::symmetric(32, 12)).show(ui, |ui| {
            let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
                let mut job = egui::text::LayoutJob::simple(buf.as_str().to_owned(), page_font(ui.ctx(), false, true, 17.0), lk.on_accent, wrap);
                for s in &mut job.sections { s.format.coords = egui::epaint::text::VariationCoords::new([(b"wght", 700.0)]); }
                ui.fonts_mut(|f| f.layout_job(job))
            };
            let out = egui::TextEdit::singleline(label).id(id).frame(egui::Frame::NONE).layouter(&mut layouter).text_color(lk.on_accent).hint_text(egui::RichText::new("Button").color(lk.on_accent.gamma_multiply(0.6))).desired_width(tw.max(48.0) + 6.0).horizontal_align(egui::Align::Center).show(ui);
            spell_marks(ui, &out.galley, out.galley_pos);
            let r = out.response.response;
            spell_menu(&r, label);
        });
    });
}

/// Text Formatting in a block's properties: bold, italic, underline, strike, color, highlight, size, a link, lists, case, and clearing, for the words
/// chosen on the page (or all of the text last clicked when none are chosen). It only asks; the text being edited does the changing.
fn text_format_panel(ui: &mut egui::Ui, block: &str) {
    use brainbend_doc::richtext::Case;
    use brainbend_doc::{Attr, ListStyle};
    let ctx = ui.ctx().clone();
    let post = |a: TextAction| post_text_action(&ctx, a);
    crate::ribbon::format_panel::section(ui, "textfmt", "Text Formatting", true, |ui| {
        let st = text_state(&ctx, block);
        if st.is_none() { panel::note(ui, "Click in the text on the page and choose words to format just those. With none chosen, a change covers all of that text."); }
        let fmts = st.as_ref().map(|s| s.fmts.clone()).unwrap_or_default();
        let (base_bold, base_italic, lists, base_size) = st.as_ref().map(|s| (s.bold, s.italic, s.lists, s.size)).unwrap_or((false, false, true, 18.0));
        let all = |f: &dyn Fn(&brainbend_doc::Fmt) -> bool| !fmts.is_empty() && fmts.iter().all(f);
        ui.add_enabled_ui(st.is_some(), |ui| {
            panel::row(ui, "Emphasis", "", |ui, _| {
                if ribbon::icon_button(ui, ribbon::BOLD, all(&|f| f.bold.unwrap_or(base_bold)), "Bold (⌘B)").clicked() { post(TextAction::Attr(Attr::ToggleBold)); }
                if ribbon::icon_button(ui, ribbon::ITALIC, all(&|f| f.italic.unwrap_or(base_italic)), "Italic (⌘I)").clicked() { post(TextAction::Attr(Attr::ToggleItalic)); }
                if ribbon::icon_button(ui, ribbon::UNDERLINE, all(&|f| f.underline.unwrap_or(f.link.is_some())), "Underline (⌘U)").clicked() { post(TextAction::Attr(Attr::ToggleUnderline)); }
                if ribbon::icon_button(ui, ribbon::STRIKE, all(&|f| f.strike == Some(true)), "Strikethrough").clicked() { post(TextAction::Attr(Attr::ToggleStrike)); }
            });
            let (mut color, mut hl) = (fmts.first().and_then(|f| f.color), fmts.first().and_then(|f| f.highlight));
            let (mut color_set, mut hl_set) = (false, false);
            panel::pair(ui, ("Color", ""), ("Highlight", ""), |ui, w, i| {
                if i == 0 { color_set = crate::ribbon::format_panel::color_field(ui, w, &mut color, None); }
                else { hl_set = crate::ribbon::format_panel::color_field(ui, w, &mut hl, Some("None")); }
            });
            if color_set { if let Some(c) = color { post(TextAction::Attr(Attr::Color(c))); } }
            if hl_set { post(TextAction::Attr(Attr::Highlight(hl))); }
            let mut size = fmts.first().and_then(|f| f.size).unwrap_or(base_size);
            panel::row(ui, "Size", "", |ui, cw| {
                if ui.add_sized([cw.min(96.0), panel::ROW_H], egui::DragValue::new(&mut size).range(8.0..=96.0).suffix(" px")).changed() { post(TextAction::Attr(Attr::Size(size))); }
            });
            // The address of the chosen words, or of the first linked words.
            let cur: String = fmts.iter().find_map(|f| f.link.clone()).unwrap_or_default();
            let key = egui::Id::new(("lesson-link", block));
            let (seen, mut text): (String, String) = ctx.data(|d| d.get_temp(key)).unwrap_or((String::from("\u{0}"), String::new()));
            if seen != cur { text = cur.clone(); }
            panel::row(ui, "Link", "Where the chosen words link to. Press Enter to apply.", |ui, cw| {
                let clear_w = if cur.is_empty() { 0.0 } else { 30.0 };
                let r = ui.add_sized([(cw - clear_w).max(40.0), panel::ROW_H], egui::TextEdit::singleline(&mut text).hint_text("https://example.com"));
                let mut apply = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if !cur.is_empty() && panel::tool_button(ui, '\u{e4f6}', "Remove Link", true).clicked() { text.clear(); apply = true; }
                if apply {
                    let t = text.trim().to_string();
                    if t.is_empty() { post(TextAction::Attr(Attr::Link(None))); }
                    else if t.starts_with("https://") || t.starts_with("http://") || t.starts_with("mailto:") { post(TextAction::Attr(Attr::Link(Some(t)))); }
                }
            });
            ctx.data_mut(|d| d.insert_temp(key, (cur, text)));
            let list = st.as_ref().map(|s| s.list).unwrap_or(ListStyle::None);
            let case_opts = [(0u8, "Sentence case."), (1, "lowercase"), (2, "UPPERCASE"), (3, "Capitalize Each Word"), (4, "tOGGLE cASE")];
            let mut case_pick = None;
            panel::pair(ui, (if lists { "List" } else { "" }, ""), ("Case", ""), |ui, w, i| {
                if i == 0 && !lists { return; }
                if i == 0 {
                    ui.horizontal(|ui| {
                        if ribbon::icon_button(ui, ribbon::LIST_BULLETS, list == ListStyle::Bullet, "Bullets").clicked() { post(TextAction::List(if list == ListStyle::Bullet { ListStyle::None } else { ListStyle::Bullet })); }
                        if ribbon::icon_button(ui, ribbon::LIST_NUM, list == ListStyle::Number, "Numbering").clicked() { post(TextAction::List(if list == ListStyle::Number { ListStyle::None } else { ListStyle::Number })); }
                        if ribbon::icon_button(ui, ribbon::INDENT_OUT, false, "Indent Less").clicked() { post(TextAction::Attr(Attr::Indent(-1))); }
                        if ribbon::icon_button(ui, ribbon::INDENT_IN, false, "Indent More").clicked() { post(TextAction::Attr(Attr::Indent(1))); }
                    });
                } else { case_pick = crate::ribbon::format_panel::pick(ui, "lesson-case", w, "Change", &case_opts, None); }
            });
            if let Some(v) = case_pick { post(TextAction::Case([Case::Sentence, Case::Lower, Case::Upper, Case::Capitalize, Case::Toggle][v as usize])); }
            if panel::button(ui, "Clear Formatting", "Back to the page's plain text style; links stay").clicked() { post(TextAction::Attr(Attr::Clear)); }
        });
    });
}

/// The shapes a picture block can be cropped to, by name.
const CROP_SHAPES: [(&str, f32); 8] = [("1:1  square", 1.0), ("4:3", 4.0 / 3.0), ("3:2", 1.5), ("16:9", 16.0 / 9.0), ("21:9", 21.0 / 9.0), ("3:4  portrait", 0.75), ("2:3  portrait", 2.0 / 3.0), ("9:16  portrait", 9.0 / 16.0)];

/// Crop a picture block to a shape, and say which part of the picture stays. Returns whether anything changed.
fn crop_row(ui: &mut egui::Ui, asset: Option<&str>, crop: &mut Option<[f32; 4]>, dims: &dyn Fn(&str) -> Option<(u32, u32)>) -> bool {
    let Some((iw, ih)) = asset.and_then(dims).map(|(w, h)| (w as f32, h as f32)) else { return false };
    let (ratio, fx, fy) = crop.map(|c| crop_shape(iw, ih, c)).unwrap_or((iw / ih, 0.5, 0.5));
    let current = match crop {
        None => "Whole picture",
        Some(_) => CROP_SHAPES.iter().find(|(_, r)| (r - ratio).abs() / r < 0.01).map(|(n, _)| *n).unwrap_or("Custom"),
    };
    let mut changed = false;
    panel::row(ui, "Crop To", "", |ui, cw| {
        combo("block-crop").width(cw + 8.0).truncate().selected_text(current).show_ui(ui, |ui| {
            if ui.selectable_label(crop.is_none(), "Whole picture").clicked() { *crop = None; changed = true; }
            for (name, r) in CROP_SHAPES {
                if ui.selectable_label(current == name, name).clicked() { *crop = crop_for_ratio(iw, ih, r, fx, fy); changed = true; }
            }
        });
    });
    if let Some(c) = *crop {
        // Where the kept part sits along each side that has been cut.
        let (cut_x, cut_y) = (c[0] + c[2] > 1e-4, c[1] + c[3] > 1e-4);
        let (ratio, mut fx, mut fy) = crop_shape(iw, ih, c);
        let (mut px, mut py, mut moved) = (fx * 100.0, fy * 100.0, false);
        if cut_x {
            panel::row(ui, "Keep From Left", "", |ui, cw| { ui.spacing_mut().slider_width = (cw - 64.0).max(40.0); moved |= ui.add(egui::Slider::new(&mut px, 0.0..=100.0).suffix(" %")).changed(); });
            fx = px / 100.0;
        }
        if cut_y {
            panel::row(ui, "Keep From Top", "", |ui, cw| { ui.spacing_mut().slider_width = (cw - 64.0).max(40.0); moved |= ui.add(egui::Slider::new(&mut py, 0.0..=100.0).suffix(" %")).changed(); });
            fy = py / 100.0;
        }
        if moved {
            *crop = crop_for_ratio(iw, ih, ratio, fx, fy).or(*crop);
            changed = true;
        }
    }
    changed
}

/// A picture, video, audio clip or file of a block: its name on a button that chooses another, and a Remove button when it can be taken away.
/// Returns whether Remove was pressed.
#[allow(clippy::too_many_arguments)]
fn asset_row(ui: &mut egui::Ui, label: &str, key: Option<&str>, names: &std::collections::BTreeMap<String, String>, want: &mut Option<LessonAsset>, which: LessonAsset, button: &str, removable: bool) -> bool {
    let name = key.and_then(|k| names.get(k)).map(String::as_str);
    panel::row(ui, label, "", |ui, _| { if panel::button(ui, name.unwrap_or(button), if name.is_some() { "Choose another" } else { "" }).clicked() { *want = Some(which); } });
    let mut remove = false;
    if removable && key.is_some() { panel::row(ui, "", "", |ui, _| { remove = panel::button(ui, &format!("Remove {label}"), "").clicked(); }); }
    remove
}

/// A line of text in a row of its own: the label, and a field that fills the control column.
fn single(ui: &mut egui::Ui, label: &str, hint: &str, text: &mut String) -> bool {
    panel::row(ui, label, "", |ui, cw| ui.add_sized([cw, panel::ROW_H], egui::TextEdit::singleline(text).hint_text(hint)).changed())
}

/// One group of a block's properties: a bar that opens and closes, the same as the groups of a media lesson's Properties panel.
/// One button of a web lesson's bar: a kind of block to add.
pub(crate) struct BarItem { icon: char, label: &'static str, tip: String, kind: BlockKind }

/// A web lesson's bar in groups: each kind of block, in the groups of the Add block menu. It holds only what can be added. Moving, copying and
/// deleting a block are in the Outline's menu and the block's own right-click menu; Add section, Find, Spelling, the check and the lesson's settings
/// are in the Outline, the menus and Project Settings.
pub(crate) fn lesson_bar_groups() -> Vec<(String, Vec<BarItem>)> {
    BlockKind::catalog().into_iter().map(|(group, kinds)| (group.to_string(), kinds.into_iter().map(|k| BarItem { icon: if matches!(k, BlockKind::Heading { .. }) { ribbon::TEXT_H } else { block_icon(&k) }, label: k.label(), tip: group.to_string(), kind: k }).collect())).collect()
}

/// The same groups as names and hints, for the choices of what the bar shows (the right-click menu and Studio Settings).
pub(crate) fn lesson_bar_choices() -> ribbon::BarGroups {
    lesson_bar_groups().into_iter().map(|(g, items)| (g, items.into_iter().map(|b| (b.label.to_string(), b.tip)).collect())).collect()
}

fn sec(ui: &mut egui::Ui, id: &str, title: &str, open: bool, body: impl FnOnce(&mut egui::Ui)) {
    crate::ribbon::format_panel::section(ui, id, title, open, body);
}

#[allow(clippy::too_many_arguments)]
fn block_editor(ui: &mut egui::Ui, id: &str, kind: &mut BlockKind, names: &std::collections::BTreeMap<String, String>, dims: &dyn Fn(&str) -> Option<(u32, u32)>, number_vars: &[(String, String)], gen: &mut dyn FnMut() -> String, want: &mut Option<LessonAsset>) -> bool {
    let mut changed = false;
    // Each kind of block remembers which of its groups was open.
    let scope = 10 + (kind.label().bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) % 200) as u8;
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("format-bar-scope"), scope));
    match kind {
        BlockKind::Heading { text, level } => {
            let _ = &text;
            text_format_panel(ui, id);
            sec(ui, "appearance", "Appearance", true, |ui| {
                let (a1, a2, a3) = (
                    |p: &egui::Painter, r: egui::Rect, c: egui::Color32| panel::art::heading_level(p, r, c, 1),
                    |p: &egui::Painter, r: egui::Rect, c: egui::Color32| panel::art::heading_level(p, r, c, 2),
                    |p: &egui::Painter, r: egui::Rect, c: egui::Color32| panel::art::heading_level(p, r, c, 3),
                );
                let tiles = [
                    panel::Tile { label: "H2", tip: "Published as H2: a main heading in the section", art: &a1 },
                    panel::Tile { label: "H3", tip: "Published as H3: a heading under an H2", art: &a2 },
                    panel::Tile { label: "H4", tip: "Published as H4: a heading under an H3", art: &a3 },
                ];
                let cur = (*level).clamp(1, 3) as usize - 1;
                panel::stack(ui, "Level", "", |ui| { if let Some(i) = panel::picker(ui, &tiles, cur) { *level = i as u8 + 1; changed = true; } });
                panel::note(ui, "The section's title is the H1. Headings go down one level at a time: an H4 needs an H3 above it.");
            });
        }
        BlockKind::Text { text } => {
            let _ = &text;
            text_format_panel(ui, id);
        }
        BlockKind::Image { asset, alt, caption: _, width, decorative, crop } => {
            sec(ui, "picture", "Picture", true, |ui| {
                if asset_row(ui, "Picture", asset.as_deref(), names, want, LessonAsset::Image, "Choose Picture…", true) { *asset = None; changed = true; }
                changed |= crop_row(ui, asset.as_deref(), crop, dims);
            });
            text_format_panel(ui, id);
            sec(ui, "appearance", "Appearance", false, |ui| {
                let (a1, a2, a3) = (
                    |p: &egui::Painter, r: egui::Rect, c: egui::Color32| panel::art::image_width(p, r, c, 1.0),
                    |p: &egui::Painter, r: egui::Rect, c: egui::Color32| panel::art::image_width(p, r, c, 0.7),
                    |p: &egui::Painter, r: egui::Rect, c: egui::Color32| panel::art::image_width(p, r, c, 0.45),
                );
                let tiles = [
                    panel::Tile { label: "Full", tip: "As wide as the page", art: &a1 },
                    panel::Tile { label: "Medium", tip: "About two thirds of the page", art: &a2 },
                    panel::Tile { label: "Small", tip: "About half of the page", art: &a3 },
                ];
                let widths = [ImageWidth::Full, ImageWidth::Medium, ImageWidth::Small];
                let cur = widths.iter().position(|w| w == width).unwrap_or(0);
                panel::stack(ui, "Width", "", |ui| { if let Some(i) = panel::picker(ui, &tiles, cur) { *width = widths[i]; changed = true; } });
            });
            sec(ui, "access", "Accessibility", false, |ui| {
                changed |= panel::toggle(ui, decorative, "Decorative", "Screen readers skip it");
                if !*decorative { changed |= single(ui, "Alt Text", "Describe the picture", alt); }
            });
        }
        BlockKind::ImageText { asset, alt, text, image_right, crop } => {
            sec(ui, "picture", "Picture", true, |ui| {
                if asset_row(ui, "Picture", asset.as_deref(), names, want, LessonAsset::Image, "Choose Picture…", true) { *asset = None; changed = true; }
                changed |= crop_row(ui, asset.as_deref(), crop, dims);
            });
            let _ = &text;
            text_format_panel(ui, id);
            sec(ui, "appearance", "Layout", false, |ui| {
                let (a1, a2) = (
                    |p: &egui::Painter, r: egui::Rect, c: egui::Color32| panel::art::picture_side(p, r, c, false),
                    |p: &egui::Painter, r: egui::Rect, c: egui::Color32| panel::art::picture_side(p, r, c, true),
                );
                let tiles = [
                    panel::Tile { label: "Left", tip: "The picture at the left, the text beside it", art: &a1 },
                    panel::Tile { label: "Right", tip: "The picture at the right, the text beside it", art: &a2 },
                ];
                panel::stack(ui, "Picture Position", "", |ui| { if let Some(i) = panel::picker(ui, &tiles, *image_right as usize) { *image_right = i == 1; changed = true; } });
            });
            sec(ui, "access", "Accessibility", false, |ui| { changed |= single(ui, "Alt Text", "Describe the picture", alt); });
        }
        BlockKind::Video { asset, captions, caption: _ } => {
            sec(ui, "picture", "Video", true, |ui| { if asset_row(ui, "Video", asset.as_deref(), names, want, LessonAsset::Video, "Choose Video…", true) { *asset = None; changed = true; } });
            text_format_panel(ui, id);
            sec(ui, "access", "Accessibility", false, |ui| {
                if asset_row(ui, "Captions", captions.as_deref(), names, want, LessonAsset::Captions, "Choose Captions (.vtt)…", true) { *captions = None; changed = true; }
            });
        }
        BlockKind::Audio { asset, caption: _ } => {
            sec(ui, "picture", "Audio", true, |ui| { if asset_row(ui, "Audio", asset.as_deref(), names, want, LessonAsset::Audio, "Choose Audio…", true) { *asset = None; changed = true; } });
            text_format_panel(ui, id);
        }
        BlockKind::Button { label, url } => {
            let _ = &label;
            sec(ui, "link", "Link", true, |ui| {
                changed |= single(ui, "Address", "https:// or mailto:", url);
                if !(url.starts_with("https://") || url.starts_with("http://") || url.starts_with("mailto:")) { ui.colored_label(egui::Color32::from_rgb(200, 60, 40), "The address must start with https://, http:// or mailto:."); }
            });
        }
        BlockKind::Continue { label } => {
            let _ = &label;
            ui.weak("Hides everything below until the learner presses the button. Write its label on the button.");
        }
        BlockKind::Quote { text, by } => {
            let _ = (&text, &by);
            text_format_panel(ui, id);
            ui.weak("Write the quotation, and who said it, on the page.");
        }
        BlockKind::Statement { text } => {
            let _ = &text;
            text_format_panel(ui, id);
            ui.weak("Write the statement on the page.");
        }
        BlockKind::Items { style, items } => {
            sec(ui, "appearance", "Layout", false, |ui| {
                let arts: Vec<Box<dyn Fn(&egui::Painter, egui::Rect, egui::Color32)>> = ItemsStyle::ALL.iter().map(|st| { let k = st.label(); Box::new(move |p: &egui::Painter, r: egui::Rect, c: egui::Color32| panel::art::items(p, r, c, k)) as Box<dyn Fn(&egui::Painter, egui::Rect, egui::Color32)> }).collect();
                let tips = ["One item open at a time, the rest folded", "A tab for each item", "Numbered steps", "Items along a line", "Cards that flip from the title to the body"];
                let tiles: Vec<panel::Tile> = ItemsStyle::ALL.iter().enumerate().map(|(i, st)| panel::Tile { label: st.label(), tip: tips[i], art: arts[i].as_ref() }).collect();
                let cur = ItemsStyle::ALL.iter().position(|s| s == style).unwrap_or(0);
                let _ = id;
                panel::stack(ui, "Style", "", |ui| { if let Some(i) = panel::picker(ui, &tiles, cur) { *style = ItemsStyle::ALL[i]; changed = true; } });
            });
            text_format_panel(ui, id);
            sec(ui, "content", "Items", true, |ui| {
                let mut remove = None;
                let mut swap: Option<(usize, usize)> = None;
                let n = items.len();
                for (i, it) in items.iter_mut().enumerate() {
                    if i > 0 { ui.separator(); }
                    ui.horizontal(|ui| {
                        ui.strong(format!("Item {}", i + 1));
                        if ui.add_enabled(i > 0, egui::Button::new("↑").small()).clicked() { swap = Some((i, i - 1)); }
                        if ui.add_enabled(i + 1 < n, egui::Button::new("↓").small()).clicked() { swap = Some((i, i + 1)); }
                        if ui.small_button("Remove").clicked() { remove = Some(i); }
                    });
                    ui.weak(short(&it.title, 40));
                }
                if let Some(i) = remove { items.remove(i); changed = true; }
                if let Some((a, b)) = swap { items.swap(a, b); changed = true; }
                ui.add_space(panel::GAP);
                if panel::button(ui, "+ Add Item", "").clicked() { items.push(Item { title: format!("Item {}", items.len() + 1), body: Rich::default() }); changed = true; }
            });
        }
        BlockKind::KnowledgeCheck(q) => {
            let mut qwant: Option<AssetWant> = None;
            sec(ui, "content", "Question", true, |ui| { changed |= question_editor(ui, q, gen, &mut qwant, number_vars); });
            match qwant {
                Some(AssetWant::Image) => *want = Some(LessonAsset::QuestionImage),
                Some(AssetWant::Audio) => *want = Some(LessonAsset::QuestionAudio),
                None => {}
            }
        }
        BlockKind::Divider | BlockKind::Spacer => { ui.weak("This block has no settings."); }
    }
    changed
}

impl App {
    pub(super) fn lesson_properties(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.cover_showing() { self.cover_properties(ui); return; }
        let before = Snap::of(self.project.as_ref().unwrap());
        let mut ctr = self.id_counter;
        let t0 = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let mut gen = || { ctr += 1; format!("lq-{t0:x}-{ctr}") };
        let (sec, blk) = (self.sec, self.blk);
        let (names, number_vars): (std::collections::BTreeMap<String, String>, Vec<(String, String)>) = {
            let p = self.project.as_ref().unwrap();
            (p.assets.iter().map(|(k, a)| (k.clone(), a.name.clone())).collect(),
             p.variables.iter().filter(|v| !v.built_in && matches!(v.initial, Value::Num(_))).map(|v| (v.id.clone(), v.name.clone())).collect())
        };
        let sizes: std::collections::BTreeMap<String, (u32, u32)> = {
            // Only the pictures a block can show are measured, and only their headers are read.
            let p = self.project.as_ref().unwrap();
            p.assets.iter().filter(|(_, a)| a.mime.starts_with("image/")).filter_map(|(k, a)| {
                image::ImageReader::new(std::io::Cursor::new(&a.bytes)).with_guessed_format().ok()?.into_dimensions().ok().map(|d| (k.clone(), d))
            }).collect()
        };
        let dims = |k: &str| sizes.get(k).copied();
        let mut lesson = self.project.as_mut().unwrap().lesson.take().unwrap();
        let mut changed = false;
        let mut want: Option<LessonAsset> = None;
        let default_header = lesson.header_style;
        egui::ScrollArea::vertical().id_salt("lesson-props-scroll").show(ui, |ui| {
            let Some(s) = lesson.sections.get_mut(sec) else { return };
            match blk.and_then(|b| s.blocks.get_mut(b)) {
                None => {
                    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("format-bar-scope"), 9u8));
                    panel::heading(ui, &format!("Section {}", sec + 1));
                    ui.weak("Write the title and summary at the top of the page.");
                    ui.add_space(4.0);
                    self::sec(ui, "picture", "Picture", false, |ui| {
                        if asset_row(ui, "Picture", s.image.as_deref(), &names, &mut want, LessonAsset::SectionImage, "Choose Picture…", true) { s.image = None; changed = true; }
                        panel::note(ui, "The picture shows behind the title when the header style is Picture.");
                    });
                    self::sec(ui, "header", "Layout", false, |ui| {
                        let current = s.header_style.unwrap_or(default_header);
                        let keys = ["band", "centered", "bold", "picture", "minimal"];
                        let arts: Vec<Box<dyn Fn(&egui::Painter, egui::Rect, egui::Color32)>> = keys.iter().map(|&k| Box::new(move |p: &egui::Painter, r: egui::Rect, ink: egui::Color32| panel::art::header(p, r, ink, k)) as Box<dyn Fn(&egui::Painter, egui::Rect, egui::Color32)>).collect();
                        let tips = ["Left-aligned on a soft band", "Centered on a soft band", "White text on the lesson's dark color", "White text over the section's picture", "Just the title, with a rule under it"];
                        let tiles: Vec<panel::Tile> = HeaderStyle::ALL.iter().enumerate().map(|(i, st)| panel::Tile { label: st.label(), tip: tips[i], art: arts[i].as_ref() }).collect();
                        let cur = HeaderStyle::ALL.iter().position(|h| *h == current).unwrap_or(0);
                        panel::stack(ui, "Header Style", "", |ui| { if let Some(i) = panel::picker(ui, &tiles, cur) { s.header_style = Some(HeaderStyle::ALL[i]); changed = true; } });
                    });
                    ui.add_space(4.0);
                    ui.weak(format!("{} block{}. Select a block to edit it, or use + Add block.", s.blocks.len(), if s.blocks.len() == 1 { "" } else { "s" }));
                }
                Some(b) => {
                    panel::heading(ui, b.kind.label());
                    let id = b.id.clone();
                    changed |= block_editor(ui, &id, &mut b.kind, &names, &dims, &number_vars, &mut gen, &mut want);
                }
            }
        });
        self.project.as_mut().unwrap().lesson = Some(lesson);
        self.id_counter = ctr;
        if changed {
            let editing = ctx.input(|i| i.pointer.any_down()) || ctx.memory(|m| m.focused().is_some());
            if !(self.edit_open && editing) {
                self.undo.push(before);
                self.redo.clear();
            }
            self.edit_open = true;
            self.dirty = true;
        } else if !ctx.input(|i| i.pointer.any_down()) && ctx.memory(|m| m.focused().is_none()) {
            self.edit_open = false;
        }
        if let Some(w) = want { self.pick_lesson_asset(w); }
    }

    /// The cover's Properties: whether there is one, its layout, its picture and its Start button. Its words are written on the cover itself, and the
    /// logo is part of Brand in the Project Settings.
    fn cover_properties(&mut self, ui: &mut egui::Ui) {
        let before = Snap::of(self.project.as_ref().unwrap());
        let mut changed = false;
        let mut want = false;
        let names: std::collections::BTreeMap<String, String> = self.project.as_ref().unwrap().assets.iter().map(|(k, a)| (k.clone(), a.name.clone())).collect();
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("format-bar-scope"), 11u8));
        egui::ScrollArea::vertical().id_salt("cover-props-scroll").show(ui, |ui| {
            panel::heading(ui, "Cover");
            let Some(l) = self.project.as_mut().and_then(|p| p.lesson.as_mut()) else { return };
            let mut has_cover = l.cover.is_some();
            crate::ribbon::format_panel::section(ui, "cover-banner", "Title Banner", true, |ui| {
                if panel::toggle(ui, &mut has_cover, "Show a Title Banner", "") { l.cover = has_cover.then(Cover::default); changed = true; }
                panel::note(ui, if has_cover { "Write the title, subtitle and description on the cover." } else { "Off, the title page is only the section cards." });
            });
            let Some(c) = l.cover.as_mut() else { return };
            // The picture first, then how the title page is laid out, the same order as in every Properties panel.
            crate::ribbon::format_panel::section(ui, "cover-picture", if matches!(c.style, CoverStyle::CenteredOverlay | CoverStyle::LeftOverlay) { "Background picture" } else { "Picture" }, true, |ui| {
                let mut w = None;
                if asset_row(ui, "Picture", c.image.as_deref(), &names, &mut w, LessonAsset::CoverImage, "Choose Picture…", true) { c.image = None; changed = true; }
                want |= w.is_some();
            });
            crate::ribbon::format_panel::section(ui, "cover-layout", "Layout", true, |ui| {
                let keys = ["centered", "centered_overlay", "left", "left_overlay", "split_left", "split_right", "split_image_left", "split_image_right"];
                let arts: Vec<Box<dyn Fn(&egui::Painter, egui::Rect, egui::Color32)>> = keys.iter().map(|&k| Box::new(move |p: &egui::Painter, r: egui::Rect, ink: egui::Color32| panel::art::cover(p, r, ink, k)) as Box<dyn Fn(&egui::Painter, egui::Rect, egui::Color32)>).collect();
                let tips = ["The title in the middle, the picture under it", "The picture fills the page, the title in the middle over it", "The title at the left, the picture under it", "The picture fills the page, the title at the left over it",
                    "The picture, inset, at the left; the title beside it", "The picture, inset, at the right; the title beside it", "The picture runs edge to edge down the left; the title beside it", "The picture runs edge to edge down the right; the title beside it"];
                let tiles: Vec<panel::Tile> = CoverStyle::ALL.iter().enumerate().map(|(i, st)| panel::Tile { label: st.label(), tip: tips[i], art: arts[i].as_ref() }).collect();
                let cur = CoverStyle::ALL.iter().position(|s| *s == c.style).unwrap_or(0);
                panel::stack(ui, "Style", "", |ui| { if let Some(i) = panel::picker(ui, &tiles, cur) { c.style = CoverStyle::ALL[i]; changed = true; } });
                changed |= panel::toggle(ui, &mut c.start_button, "Show a Start Button", "");
                panel::note(ui, "Off, learners choose the section they want from its card.");
            });
        });
        if changed {
            let editing = ui.ctx().input(|i| i.pointer.any_down()) || ui.ctx().memory(|m| m.focused().is_some());
            if !(self.edit_open && editing) { self.undo.push(before); self.redo.clear(); }
            self.edit_open = true;
            self.dirty = true;
        }
        if want { self.pick_lesson_asset(LessonAsset::CoverImage); }
    }

    /// Ask for a file and store it in the selected block (or the cover).
    fn pick_lesson_asset(&mut self, w: LessonAsset) {
        let key = match w {
            LessonAsset::Image | LessonAsset::CoverImage | LessonAsset::CoverLogo | LessonAsset::SectionImage | LessonAsset::QuestionImage => self.load_image_asset().map(|(k, _, _, _)| k),
            LessonAsset::Video => self.load_media(&["mp4", "m4v", "webm"], "Video").map(|(k, _)| k),
            LessonAsset::Captions => self.load_media(&["vtt"], "Captions").map(|(k, _)| k),
            LessonAsset::Audio | LessonAsset::QuestionAudio => self.load_media(&["mp3", "wav", "ogg", "m4a"], "Audio").map(|(k, _)| k),
        };
        let Some(key) = key else { return };
        self.snapshot();
        let (sec, blk) = (self.sec, self.blk);
        let l = self.lesson_mut();
        if w == LessonAsset::SectionImage {
            if let Some(sec) = l.sections.get_mut(sec) { sec.image = Some(key); }
            return;
        }
        if matches!(w, LessonAsset::CoverImage | LessonAsset::CoverLogo) {
            if w == LessonAsset::CoverLogo { l.logo = Some(key); } else if let Some(c) = l.cover.as_mut() { c.image = Some(key); }
            return;
        }
        let Some(b) = blk.and_then(|b| l.sections.get_mut(sec).and_then(|s| s.blocks.get_mut(b))) else { return };
        match (&mut b.kind, w) {
            (BlockKind::Image { asset, .. } | BlockKind::ImageText { asset, .. }, LessonAsset::Image) => *asset = Some(key),
            (BlockKind::Video { asset, .. }, LessonAsset::Video) => *asset = Some(key),
            (BlockKind::Video { captions, .. }, LessonAsset::Captions) => *captions = Some(key),
            (BlockKind::Audio { asset, .. }, LessonAsset::Audio) => *asset = Some(key),
            (BlockKind::KnowledgeCheck(q), LessonAsset::QuestionImage | LessonAsset::QuestionAudio) => { q.style.set_asset(key); }
            _ => {}
        }
    }

    /// Lesson-wide settings: title, completion rule, menu, cover and theme.
    pub(super) fn lesson_settings_window(&mut self, ctx: &egui::Context) {
        if !self.lesson_settings { return; }
        let mut open = true;
        crate::dialog_window(ctx, "Lesson settings").open(&mut open).default_width(420.0).show(ctx, |ui| self.lesson_settings_ui(ui, ctx));
        if !open { self.lesson_settings = false; }
    }

    /// The settings of the whole lesson, in the Lesson settings window and the Project panel.
    pub(super) fn lesson_settings_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let _ = ctx;
        let before = Snap::of(self.project.as_ref().unwrap());
        let (mut want_logo, mut want_colors, mut changed) = (false, false, false);
        {
            let p = self.project.as_mut().unwrap();
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("format-bar-scope"), 10u8));
            // The groups both lesson types have come first, in the same order (docs/settings-map.md): Brand, Scoring, Completion, Navigation.
            crate::ribbon::format_panel::section(ui, "brand", "Brand", true, |ui| {
                // The fonts of headings and of the rest: the same choices as in a media lesson (bundled, Google Fonts or installed), sent out with the lesson.
                let mut next = p.theme.clone();
                let mut moved = false;
                for (label, id) in [("Headings", "web-heading-font"), ("Body", "web-body-font")] {
                    panel::row(ui, label, "", |ui, cw| {
                        let font = if id == "web-heading-font" { &mut next.heading_font } else { &mut next.body_font };
                        moved |= crate::font_store::font_menu(ui, id, font, cw);
                    });
                }
                if moved { p.set_theme(next.named()); changed = true; }
                if let Some(l) = p.lesson.as_mut() {
                    let has = l.logo.is_some();
                    panel::row(ui, "Logo", "", |ui, _| { if panel::button(ui, if has { "Change Logo…" } else { "Choose Logo…" }, "").clicked() { want_logo = true; } });
                    if has { panel::row(ui, "", "", |ui, _| { if panel::button(ui, "Remove Logo", "").clicked() { l.logo = None; changed = true; } }); }
                    panel::note(ui, "The logo shows on the cover and in the bar above each section.");
                }
                // The theme's ten colors, the same grid as in a media lesson. This page uses Text, Background, Dark accent, and Accent 1 and 2
                // (the lesson's primary and secondary colors, which an older file keeps as its own and which the grid shows first).
                panel::subhead(ui, "Colors");
                let (prim, sec) = p.lesson.as_ref().map(|l| (l.primary, l.secondary)).unwrap_or((None, None));
                let roles = ["The color of the text", "The color of the page", "Dark bands and the cover's dark side", "Not used on this page yet", "Primary: buttons and progress", "Secondary: highlights", "Not used on this page yet", "Not used on this page yet", "Not used on this page yet", "Not used on this page yet"];
                let mut items: Vec<(String, String, Rgba)> = brainbend_doc::master::THEME_COLOR_NAMES.iter().enumerate().map(|(i, n)| {
                    let c = match i { 4 => prim.unwrap_or(p.theme.color(4)), 5 => sec.unwrap_or(p.theme.color(5)), _ => p.theme.color(i) };
                    (n.to_string(), roles[i].to_string(), c)
                }).collect();
                if let Some(i) = panel::swatches(ui, &mut items) {
                    let mut next = p.theme.clone();
                    while next.colors.len() < 10 { next.colors.push(Rgba(0, 0, 0, 255)); }
                    next.colors[i] = items[i].2;
                    if let Some(l) = p.lesson.as_mut() { if i == 4 { l.primary = None; } else if i == 5 { l.secondary = None; } }
                    p.set_theme(next.named());
                    changed = true;
                }
                ui.add_space(panel::GAP);
                if panel::button(ui, "Brand Colors…", "Your project's colors, offered first in every color menu").clicked() { want_colors = true; }
            });
            crate::ribbon::format_panel::section(ui, "scoring", "Scoring", false, |ui| {
                changed |= panel::number(ui, "Pass Mark", "", &mut p.pass_mark, 0..=100, " %");
                panel::note(ui, "The score a learner needs to pass the lesson.");
            });
            crate::ribbon::format_panel::section(ui, "completion", "Completion", false, |ui| {
                crate::backstage::completion_group(ui, p, &mut changed);
            });
            crate::ribbon::format_panel::section(ui, "navigation", "Navigation", false, |ui| {
                if let Some(l) = p.lesson.as_mut() {
                    changed |= panel::toggle(ui, &mut l.show_menu, "Show Menu", "");
                    panel::note(ui, "Off, learners move with the Next module buttons only.");
                    ui.add_space(panel::GAP);
                    ui.add_enabled_ui(l.show_menu, |ui| {
                        let tiles = [
                            panel::Tile { label: "Sidebar", tip: "A column at the left (a drawer on a phone)", art: &panel::art::nav_sidebar },
                            panel::Tile { label: "Compact", tip: "A bubble at the bottom left that opens the list", art: &panel::art::nav_compact },
                            panel::Tile { label: "Overlay", tip: "A list that slides down from the top bar", art: &panel::art::nav_overlay },
                        ];
                        let cur = NavStyle::ALL.iter().position(|s| *s == l.nav.style).unwrap_or(0);
                        panel::stack(ui, "Menu Style", "", |ui| { if let Some(i) = panel::picker(ui, &tiles, cur) { l.nav.style = NavStyle::ALL[i]; changed = true; } });
                        changed |= panel::toggle(ui, &mut l.nav.search, "Search", "Adds a search box to the menu");
                    });
                    changed |= panel::toggle(ui, &mut l.nav.sequential, "Learners Complete Sections in Order", "");
                    changed |= panel::toggle(ui, &mut l.nav.mark_complete, "Learners Can Mark a Section Complete", "");
                    ui.add_space(panel::GAP);
                    let tiles = [
                        panel::Tile { label: "Bar", tip: "A horizontal bar that fills", art: &panel::art::progress_bar },
                        panel::Tile { label: "Circle", tip: "A ring that fills", art: &panel::art::progress_circle },
                        panel::Tile { label: "Status", tip: "Complete or incomplete, and nothing more", art: &panel::art::progress_status },
                    ];
                    let cur = ProgressStyle::ALL.iter().position(|s| *s == l.nav.progress).unwrap_or(0);
                    panel::stack(ui, "Progress", "", |ui| { if let Some(i) = panel::picker(ui, &tiles, cur) { l.nav.progress = ProgressStyle::ALL[i]; changed = true; } });
                }
            });
            // Then what belongs to a web lesson alone.
            crate::ribbon::format_panel::section(ui, "toc", "Table of Contents", false, |ui| {
                if let Some(l) = p.lesson.as_mut() {
                    changed |= panel::toggle(ui, &mut l.show_toc, "Open on the Table of Contents", "");
                    panel::note(ui, "Off, learners start in the first section.");
                }
            });
            crate::ribbon::format_panel::section(ui, "corners", "Corners", false, |ui| {
                if let Some(l) = p.lesson.as_mut() {
                    let arts: [&dyn Fn(&egui::Painter, egui::Rect, egui::Color32); 4] = [&panel::art::corners_square, &panel::art::corners_subtle, &panel::art::corners_rounded, &panel::art::corners_pill];
                    let tiles: Vec<panel::Tile> = CORNER_PRESETS.iter().zip(arts).map(|(p, art)| panel::Tile { label: p.1, tip: match p.0 { "square" => "0 px: boxy cards, images and buttons", "subtle" => "4 px: a very small rounding, like Studio's own screens", "rounded" => "12 px: clearly rounded cards, images and buttons", _ => "24 px: very round cards, and buttons that are pills" }, art }).collect();
                    let cur = CORNER_PRESETS.iter().position(|p| p.2 == l.corner_radius).unwrap_or(usize::MAX);
                    panel::stack(ui, "Corner Style", "", |ui| { if let Some(i) = panel::picker(ui, &tiles, cur) { l.corner_radius = CORNER_PRESETS[i].2; changed = true; } });
                    changed |= panel::number(ui, "Corner Radius", "How round cards, images, fields and menus are; buttons, chips and badges are rounder still", &mut l.corner_radius, 0..=CORNER_MAX, " px");
                    panel::note(ui, "Applies to the published lesson. At the top of the range, buttons are pills.");
                }
            });
            crate::ribbon::format_panel::section(ui, "sections", "Animation", false, |ui| {
                if let Some(l) = p.lesson.as_mut() {
                    changed |= panel::toggle(ui, &mut l.animate_blocks, "Blocks Fade In as Learners Scroll", "");
                    panel::note(ui, "Learners who ask their device for less motion see no animation.");
                }
            });
        }
        if changed { self.undo.push(before); self.redo.clear(); self.dirty = true; }
        if want_logo { self.pick_lesson_asset(LessonAsset::CoverLogo); }
        if want_colors { self.theme_colors_open = true; }
    }
}
