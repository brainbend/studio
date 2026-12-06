//! Command search (⌘K, or Ctrl+K): a box at the top of the window that finds any command by a few of its words and runs it.
//!
//! It lists what the menus list (File, Edit, View, Tools, Window, Help) and the objects that one click adds (Text Box, Picture, Button…), each with the
//! menu it is in and its keys, so it also teaches where things are. A command that cannot run now is shown dimmed, below the ones that can.
//! Up and Down move, Enter runs, Escape (or a click outside) closes it.
use crate::commands::{self, Cmd, Item};
use crate::App;
use eframe::egui;

/// What running an entry does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Act { Cmd(Cmd), Insert(usize) }

#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub label: String,
    /// The menu it is in ("Tools", "Window > Slide Size"…).
    pub group: String,
    pub keys: Option<String>,
    pub act: Act,
    pub enabled: bool,
}

#[derive(Default)]
pub(crate) struct State {
    pub query: String,
    pub selected: usize,
    /// Set the frame it opens, so the box takes the keyboard.
    pub fresh: bool,
}

impl State { pub fn open() -> State { State { fresh: true, ..Default::default() } } }

impl App {
    /// Every command that can be searched for, as the menus would show it now.
    pub(crate) fn palette_entries(&self) -> Vec<Entry> {
        let mut out = vec![];
        let mut add = |app: &App, group: &str, c: Cmd| {
            // A switch says what it will do; a setting says where it stands.
            let base = match c {
                Cmd::TogglePanel(g) => format!("{} {}", if app.panel_shown(g) { "Hide" } else { "Show" }, if app.is_web_lesson() && g == crate::P_SLIDES { "Outline".to_string() } else { App::panel_title(g).to_string() }),
                Cmd::Preset(_) => format!("Layout: {}", c.label()),
                Cmd::SlideSize(..) => format!("Slide size {}", c.label()),
                other => other.label(),
            };
            let label = match (c, app.cmd_checked(c)) { (Cmd::TogglePanel(_), _) | (_, None) => base, (_, Some(on)) => format!("{base} ({})", if on { "on" } else { "off" }) };
            out.push(Entry { label, group: group.to_string(), keys: c.shortcut(), act: Act::Cmd(c), enabled: app.cmd_enabled(c) });
        };
        for (menu, items) in commands::menus() {
            for item in items {
                match item {
                    Item::Do(Cmd::CommandSearch) => {}
                    Item::Do(Cmd::Tool(t)) if self.tool_hidden(t) => {}
                    Item::Do(c) => add(self, menu, c),
                    Item::Sub(name, cmds) => { for c in cmds { add(self, &format!("{menu} > {name}"), c); } }
                    Item::Gap | Item::Gallery => {}
                }
            }
        }
        // The objects one click adds.
        let can_insert = self.project.as_ref().is_some_and(|p| !p.is_web()) && !self.scene_view && !self.file_view;
        for (n, label) in App::insert_leaf_labels().into_iter().enumerate() {
            out.push(Entry { label: format!("Insert {label}"), group: "Insert".into(), keys: None, act: Act::Insert(n), enabled: can_insert });
        }
        out
    }

    /// The entries that match `query` (all its words, anywhere in the name or the menu's), best first: the ones that can run now, then names that
    /// start with a word typed, then shorter names.
    pub(crate) fn palette_matches(&self, query: &str) -> Vec<Entry> {
        let words: Vec<String> = query.to_lowercase().split_whitespace().map(String::from).collect();
        let mut found: Vec<(u8, usize, Entry)> = self.palette_entries().into_iter().filter_map(|e| {
            let label = e.label.to_lowercase();
            // A panel's switch says what it will do now, but is found by either word.
            let either = if label.starts_with("hide ") || label.starts_with("show ") { "show hide" } else { "" };
            let hay = format!("{label} {} {either}", e.group.to_lowercase());
            if !words.iter().all(|w| hay.contains(w.as_str())) { return None; }
            let starts = words.first().is_some_and(|w| label.starts_with(w.as_str()) || label.split_whitespace().any(|x| x.starts_with(w.as_str())));
            let rank = (if e.enabled { 0 } else { 4 }) + (if starts { 0 } else { 1 }) + if words.iter().all(|w| label.contains(w.as_str())) { 0 } else { 1 };
            Some((rank, e.label.len(), e))
        }).collect();
        found.sort_by_key(|(r, len, _)| (*r, *len));
        found.into_iter().map(|(_, _, e)| e).collect()
    }

    /// Runs what an entry says.
    pub(crate) fn palette_run(&mut self, act: Act) {
        match act { Act::Cmd(c) => self.run_cmd(c), Act::Insert(n) => self.insert_leaf_act(n) }
    }

    /// The command search box, while it is open.
    pub(crate) fn command_palette(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.palette.take() else { return };
        let results = self.palette_matches(&st.query);
        let runnable: Vec<usize> = results.iter().enumerate().filter(|(_, e)| e.enabled).map(|(i, _)| i).collect();
        st.selected = st.selected.min(results.len().saturating_sub(1));
        // The keys: they belong to the box while it is open.
        let (down, up, enter, esc) = ctx.input(|i| (i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
        let step = |from: usize, forward: bool| -> usize {
            if runnable.is_empty() { return from; }
            let pos = runnable.iter().position(|&i| i == from);
            match (pos, forward) {
                (Some(p), true) => runnable[(p + 1) % runnable.len()],
                (Some(p), false) => runnable[(p + runnable.len() - 1) % runnable.len()],
                (None, _) => runnable[0],
            }
        };
        if down { st.selected = step(st.selected, true); }
        if up { st.selected = step(st.selected, false); }
        let mut run: Option<Act> = None;
        let mut close = esc;
        let mut query_changed = false;
        let width = 520.0_f32.min(ctx.content_rect().width() - 32.0);
        let area = egui::Area::new(egui::Id::new("command-palette")).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 80.0)).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(10).show(ui, |ui| {
                ui.set_width(width);
                let field = ui.add(egui::TextEdit::singleline(&mut st.query).hint_text("Search commands: save, dark, layout, text box…").desired_width(f32::INFINITY).font(egui::FontId::proportional(16.0)));
                field.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "Search commands"));
                if st.fresh { field.request_focus(); st.fresh = false; }
                if field.changed() { query_changed = true; }
                ui.add_space(6.0);
                let shown = results.len().min(40);
                egui::ScrollArea::vertical().max_height(340.0).auto_shrink([false, true]).show(ui, |ui| {
                    for (i, e) in results.iter().take(shown).enumerate() {
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), if e.enabled { egui::Sense::click() } else { egui::Sense::hover() });
                        let on = i == st.selected && e.enabled;
                        if on { ui.painter().rect_filled(rect, 4.0, crate::ribbon::ACCENT); }
                        else if resp.hovered() && e.enabled { ui.painter().rect_filled(rect, 4.0, ui.visuals().text_color().gamma_multiply(0.1)); }
                        let strong = if on { egui::Color32::WHITE } else if e.enabled { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
                        let weak = if on { egui::Color32::from_white_alpha(200) } else { ui.visuals().weak_text_color() };
                        ui.painter().text(egui::pos2(rect.left() + 8.0, rect.center().y), egui::Align2::LEFT_CENTER, &e.label, egui::FontId::proportional(14.0), strong);
                        let right = e.keys.clone().map(|k| format!("{}   {k}", e.group)).unwrap_or_else(|| e.group.clone());
                        ui.painter().text(egui::pos2(rect.right() - 8.0, rect.center().y), egui::Align2::RIGHT_CENTER, right, egui::FontId::proportional(12.0), weak);
                        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, e.enabled, e.label.clone()));
                        if resp.clicked() && e.enabled { run = Some(e.act); }
                        if on && (down || up) { resp.scroll_to_me(None); }
                    }
                    if results.is_empty() { ui.weak("No command matches"); }
                });
            });
        });
        if enter && run.is_none() { run = results.get(st.selected).filter(|e| e.enabled).map(|e| e.act).or_else(|| runnable.first().map(|&i| results[i].act)); }
        // A click anywhere outside closes it.
        if ctx.input(|i| i.pointer.any_pressed()) && ctx.pointer_interact_pos().is_some_and(|p| !area.response.rect.contains(p)) { close = true; }
        if query_changed { st.selected = 0; }
        if let Some(act) = run { self.palette_run(act); }
        if !close && run.is_none() { self.palette = Some(st); }
    }
}
