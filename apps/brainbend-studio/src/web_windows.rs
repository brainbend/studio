//! A web lesson's tab (a section, the cover or the Overview) as a window of its own, the way a slide tab of a media lesson can be.
//!
//! Such a window has its own tab at the top (drag it back onto the strip, or press the button beside it, to put it back), its own insert
//! bar and its own page. It works on the same lesson as everything else, with the one undo history. The Outline and Properties act on the
//! window that was last clicked: the main window's, or one of these.
//!
//! The rest of the editor reads `App::sec`, `App::blk` and `App::toc_pick`, so a window is drawn, and the panels are drawn for it, with its
//! choice swapped in and swapped back out afterwards (`with_web_window`), the way `editor_windows` does it with a slide's view.
use super::*;
use crate::editor_windows::TearTarget;
use crate::web_tabs::{TocPick, WebTab};

/// A web lesson tab that is a window of its own.
pub(crate) struct WebWindow {
    pub(crate) id: u32,
    pub(crate) tab: WebTab,
    /// The section and block the window has chosen, and what is chosen on its Overview.
    pub(crate) sec: usize,
    pub(crate) blk: Option<usize>,
    pub(crate) pick: TocPick,
    /// Where the window is and how big: x, y, width, height. Known once it has been on screen, or from a saved layout.
    pub(crate) rect: Option<[f32; 4]>,
    /// Whether the window has been put where `rect` says (a window restored from a saved layout is, the first time it is drawn).
    pub(crate) placed: bool,
}

impl App {
    /// The key of the operating-system window of a web window.
    pub(crate) fn web_window_key(id: u32) -> String { format!("web-window-{id}") }

    /// The window that holds section `id` as its tab, if one does.
    pub(crate) fn web_window_holding(&self, section_id: &str) -> Option<u32> {
        self.web_windows.iter().find(|w| matches!(&w.tab, WebTab::Section(s) if s == section_id)).map(|w| w.id)
    }

    /// The words on a tab: what the strip and a window's title say.
    pub(crate) fn web_tab_label(&self, tab: &WebTab) -> String {
        let l = self.lesson_ref();
        match tab {
            WebTab::Toc => "OVERVIEW".to_string(),
            WebTab::Cover => "COVER".to_string(),
            WebTab::Section(id) => l.sections.iter().position(|s| s.id == *id)
                .map(|i| format!("{}.  {}", i + 1, if l.sections[i].title.trim().is_empty() { "(untitled)" } else { l.sections[i].title.trim() }))
                .unwrap_or_default(),
        }
    }

    /// Pop tab `k` out of the strip into a window of its own. Returns the window's number. The strip keeps at least one tab.
    pub(crate) fn pop_out_web_tab(&mut self, k: usize) -> Option<u32> {
        if self.web_tabs.len() < 2 || k >= self.web_tabs.len() { return None; }
        let tab = self.web_tabs[k].clone();
        let ids = self.web_section_ids();
        let shown = k == self.web_active;
        // What the window starts with: its section, and what was chosen if it was the tab showing.
        let sec = match &tab { WebTab::Section(id) => ids.iter().position(|s| s == id).unwrap_or(0), _ => self.sec };
        let (blk, pick) = if shown { (self.blk, self.toc_pick) } else { (None, TocPick::Nothing) };
        self.web_close_tab(k);
        self.web_window_next += 1;
        let id = self.web_window_next;
        self.web_windows.push(WebWindow { id, tab, sec, blk, pick, rect: None, placed: true });
        self.focus_web = Some(id);
        Some(id)
    }

    /// Put a window's tab back in the strip, showing.
    pub(crate) fn web_window_to_tab(&mut self, id: u32) {
        let Some(n) = self.web_windows.iter().position(|w| w.id == id) else { return };
        let w = self.web_windows.remove(n);
        if self.focus_web == Some(id) { self.focus_web = None; }
        let ids = self.web_section_ids();
        if let WebTab::Section(s) = &w.tab { if !ids.contains(s) { return; } }
        match self.web_tabs.iter().position(|t| *t == w.tab).filter(|_| w.tab != WebTab::Toc) {
            Some(k) => self.web_active = k,
            None => { self.web_tabs.push(w.tab.clone()); self.web_active = self.web_tabs.len() - 1; }
        }
        if let WebTab::Section(s) = &w.tab { if let Some(i) = ids.iter().position(|x| x == s) { self.sec = i; } }
        self.blk = w.blk;
        self.toc_pick = w.pick;
    }

    /// Close a window: its tab is gone (the section is still in the Overview and the Outline to open again).
    pub(crate) fn close_web_window(&mut self, id: u32) {
        self.web_windows.retain(|w| w.id != id);
        if self.focus_web == Some(id) { self.focus_web = None; }
    }

    /// Give window `id` another tab (a choice made in the Outline while it is the one the panels act on).
    pub(crate) fn web_window_set_tab(&mut self, id: u32, tab: WebTab) {
        if let Some(w) = self.web_windows.iter_mut().find(|w| w.id == id) { w.tab = tab; }
    }

    /// Keep a window's tab in step with the choice made while it was current: the section chosen in the Outline is the one it shows.
    pub(crate) fn web_window_sync(&mut self, id: u32) {
        let ids = self.web_section_ids();
        if ids.is_empty() { return; }
        let sec = self.sec.min(ids.len() - 1);
        let Some(w) = self.web_windows.iter_mut().find(|w| w.id == id) else { return };
        if matches!(w.tab, WebTab::Section(_)) && w.tab != WebTab::Section(ids[sec].clone()) { w.tab = WebTab::Section(ids[sec].clone()); }
    }

    /// Run `f` with window `id`'s choice as the current one, then put the main window's back. What `f` chose stays in the window.
    pub(crate) fn with_web_window<R>(&mut self, id: u32, f: impl FnOnce(&mut App) -> R) -> Option<R> {
        let ids = self.web_section_ids();
        let w = self.web_windows.iter().find(|w| w.id == id)?;
        let sec = match &w.tab { WebTab::Section(s) => ids.iter().position(|x| x == s)?, _ => w.sec.min(ids.len().saturating_sub(1)) };
        let (blk, pick) = (w.blk, w.pick);
        let main = (std::mem::replace(&mut self.sec, sec), std::mem::replace(&mut self.blk, blk), std::mem::replace(&mut self.toc_pick, pick));
        let outer = self.web_ctx.replace(id);
        self.clamp_lesson_selection();
        let r = f(self);
        // The section the Outline chose while this was the window the panels act on is the one the window shows now.
        self.web_window_sync(id);
        self.web_ctx = outer;
        let (sec, blk, pick) = (std::mem::replace(&mut self.sec, main.0), std::mem::replace(&mut self.blk, main.1), std::mem::replace(&mut self.toc_pick, main.2));
        if let Some(w) = self.web_windows.iter_mut().find(|w| w.id == id) { w.sec = sec; w.blk = blk; w.pick = pick; }
        Some(r)
    }

    /// Run `f` for the choice the panels act on: the web window that was clicked last, or the main window's.
    pub(crate) fn with_focused_web(&mut self, f: impl FnOnce(&mut App)) {
        match self.focus_web.filter(|id| self.web_windows.iter().any(|w| w.id == *id)) {
            Some(id) => { self.with_web_window(id, f); }
            None => f(self),
        }
    }

    /// What Properties says while a web window is the one it acts on: the window's tab, so it is clear where a change goes.
    #[allow(dead_code)]
    pub(crate) fn active_web_window_note(&self) -> Option<String> {
        let w = self.web_windows.iter().find(|w| Some(w.id) == self.focus_web)?;
        Some(self.web_tab_label(&w.tab))
    }

    /// Draw every web window: its tab, its insert bar and its page.
    pub(crate) fn web_windows_ui(&mut self, ctx: &egui::Context) {
        if self.file_view || !self.is_web_lesson() { return; }
        // A window whose section has gone (deleted, or undone) goes with it.
        let ids = self.web_section_ids();
        let gone: Vec<u32> = self.web_windows.iter().filter(|w| matches!(&w.tab, WebTab::Section(s) if !ids.contains(s))).map(|w| w.id).collect();
        for id in gone { self.close_web_window(id); }
        let window_ids: Vec<u32> = self.web_windows.iter().map(|w| w.id).collect();
        for id in window_ids {
            let Some(tab) = self.web_windows.iter().find(|w| w.id == id).map(|w| w.tab.clone()) else { continue };
            let title = self.web_tab_label(&tab);
            let (mut open, mut closed_here, mut dropped, mut pop_in) = (true, false, None::<egui::Pos2>, false);
            // A window brought back from a saved layout opens where it was and as big as it was.
            let saved = self.web_windows.iter_mut().find(|w| w.id == id).and_then(|w| { if w.placed { None } else { w.placed = true; w.rect } });
            if let Some([x, y, _, _]) = saved { ctx.data_mut(|d| d.insert_temp(egui::Id::new(("pop-out-start", Self::web_window_key(id))), egui::pos2(x, y))); }
            let size = self.web_windows.iter().find(|w| w.id == id).and_then(|w| w.rect).map(|r| [r[2].max(400.0), r[3].max(300.0)]).unwrap_or([1000.0, 760.0]);
            crate::os_window_inner(ctx, &Self::web_window_key(id), &title, size, &mut open, false, |ui| {
                if let (Some(outer), Some(inner)) = ui.ctx().input(|i| (i.viewport().outer_rect, i.viewport().inner_rect)) {
                    if let Some(w) = self.web_windows.iter_mut().find(|w| w.id == id) { w.rect = Some([outer.min.x, outer.min.y, inner.width(), inner.height()]); }
                }
                // A window's tab is blue while it is the one the panels act on, and gray while another editor is.
                let dim = self.focus_web != Some(id);
                ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("doc-tab-dim"), dim));
                let (tab_chip, closed) = doc_tabs::slide_window_tab(ui, &title, if cfg!(target_os = "macos") { 76.0 } else { 0.0 });
                ui.ctx().data_mut(|d| d.remove_temp::<bool>(egui::Id::new("doc-tab-dim")));
                if closed { closed_here = true; }
                // At the right end of the tab row: a button that puts the tab back in the main window's strip.
                let at = egui::pos2(ui.max_rect().right() - 18.0, tab_chip.rect.center().y);
                if crate::editor_windows::pop_in_button(ui, at).clicked() { pop_in = true; }
                dropped = crate::drag_window(ui.ctx(), &tab_chip, "web-drag-pos");
                // A press in the window makes it the one the panels and the keys act on, and so does the window coming to the front.
                if ui.input(|i| i.pointer.any_pressed()) && ui.rect_contains_pointer(ui.max_rect()) { self.focus_web = Some(id); self.focus_window = None; }
                let key = egui::Id::new(("web-window-focused", id));
                let now = ui.ctx().input(|i| i.viewport().focused);
                let was: Option<bool> = ui.ctx().data(|d| d.get_temp(key));
                if let Some(now) = now { ui.ctx().data_mut(|d| d.insert_temp(key, now)); }
                if was == Some(false) && now == Some(true) { self.focus_web = Some(id); self.focus_window = None; }
                let ctx = ui.ctx().clone();
                self.with_web_window(id, |a| {
                    // What the window shows follows its tab, which the Outline can change while it is the one the panels act on.
                    match a.web_windows.iter().find(|w| w.id == id).map(|w| w.tab.clone()) {
                        Some(WebTab::Toc) => { egui::CentralPanel::default().show(ui, |ui| a.lesson_toc(ui, &ctx)); }
                        Some(WebTab::Cover) => { egui::CentralPanel::default().show(ui, |ui| a.lesson_cover_tab(ui, &ctx)); }
                        _ => {
                            a.lesson_toolbar(ui, &ctx);
                            egui::CentralPanel::default().show(ui, |ui| a.lesson_preview(ui, &ctx));
                        }
                    }
                });
            });
            if pop_in { self.web_window_to_tab(id); continue; }
            if let Some(p) = dropped {
                // Let go over the main window's tab strip, the tab goes back to it.
                let strip: Option<egui::Rect> = ctx.data(|d| d.get_temp(egui::Id::new("doc-strip-rect")));
                if strip.is_some_and(|r| r.expand(4.0).contains(p)) { self.web_window_to_tab(id); continue; }
            }
            if closed_here || !open { self.close_web_window(id); }
        }
    }

    /// While a pulled-out tab is carried: see `App::drive_tear`.
    pub(crate) fn drive_web_window_tear(&mut self, ctx: &egui::Context, id: u32, grab: egui::Vec2) {
        let (down, local, inner) = ctx.input_for(egui::ViewportId::ROOT, |i| (i.pointer.primary_down(), i.pointer.latest_pos(), i.viewport().inner_rect));
        let inside = local.filter(|p| ctx.content_rect().contains(*p));
        let pos_id = egui::Id::new("web-drag-pos");
        if let (Some(p), Some(inner)) = (local, inner) {
            ctx.send_viewport_cmd_to(egui::ViewportId::from_hash_of(("pop-out", Self::web_window_key(id))), egui::ViewportCommand::OuterPosition(inner.min + p.to_vec2() - grab));
        }
        if down {
            ctx.data_mut(|d| match inside { Some(p) => { d.insert_temp(pos_id, p); } None => { d.remove_temp::<egui::Pos2>(pos_id); } });
            ctx.request_repaint();
            return;
        }
        self.tear = None;
        ctx.data_mut(|d| d.remove_temp::<egui::Pos2>(pos_id));
        let strip: Option<egui::Rect> = ctx.data(|d| d.get_temp(egui::Id::new("doc-strip-rect")));
        if inside.is_some_and(|p| strip.is_some_and(|r| r.expand(4.0).contains(p))) { self.web_window_to_tab(id); }
    }

    /// A tab was pulled out of the strip: it is a window under the pointer now, carried until the button is let go.
    pub(crate) fn begin_web_window_tear(&mut self, ctx: &egui::Context, k: usize) {
        let (local, inner) = ctx.input_for(egui::ViewportId::ROOT, |i| (i.pointer.latest_pos(), i.viewport().inner_rect));
        let grab = egui::vec2(if cfg!(target_os = "macos") { 76.0 + 50.0 } else { 58.0 }, 16.0);
        let Some(id) = self.pop_out_web_tab(k) else { return };
        if let (Some(p), Some(inner)) = (local, inner) {
            ctx.data_mut(|d| d.insert_temp(egui::Id::new(("pop-out-start", Self::web_window_key(id))), inner.min + p.to_vec2() - grab));
        }
        self.tear = Some((TearTarget::Web(id), grab));
    }

    /// The open web windows as saved text: each one's tab and place.
    pub(crate) fn web_windows_json(&self) -> String {
        use serde_json::json;
        let list: Vec<serde_json::Value> = self.web_windows.iter().map(|w| {
            let mut o = match &w.tab {
                WebTab::Section(id) => json!({ "kind": "section", "section": id }),
                WebTab::Cover => json!({ "kind": "cover" }),
                WebTab::Toc => json!({ "kind": "overview" }),
            };
            if let Some(r) = w.rect { o["rect"] = json!(r); }
            o
        }).collect();
        serde_json::Value::Array(list).to_string()
    }

    fn web_windows_key(&self) -> Option<String> { self.path.as_ref().map(|p| format!("web_windows:{}", p.display())) }

    /// Remember which windows are open for this lesson (it needs a file: an unsaved lesson is not remembered). Runs every frame and writes
    /// only when something changed, and not in the middle of a drag.
    pub(crate) fn save_web_windows(&mut self, ctx: &egui::Context) {
        if !self.is_web_lesson() { return; }
        let Some(key) = self.web_windows_key() else { return };
        if ctx.input_for(egui::ViewportId::ROOT, |i| i.pointer.any_down()) { return; }
        let now = self.web_windows_json();
        let stamp = format!("{key}\n{now}");
        if stamp == self.web_windows_saved { return; }
        crate::prefs::set_str(&key, &now);
        self.web_windows_saved = stamp;
    }

    /// Open the windows this lesson had open the last time (after it has been opened).
    pub(crate) fn restore_web_windows(&mut self) {
        if !self.is_web_lesson() { return; }
        let Some(key) = self.web_windows_key() else { return };
        let Some(text) = crate::prefs::get_str(&key) else { return };
        self.restore_web_windows_from(&text);
        self.web_windows_saved = format!("{key}\n{}", self.web_windows_json());
    }

    /// Open the windows described by `text` (see `web_windows_json`), leaving out those whose section is gone.
    pub(crate) fn restore_web_windows_from(&mut self, text: &str) {
        let Ok(serde_json::Value::Array(list)) = serde_json::from_str::<serde_json::Value>(text) else { return };
        let ids = self.web_section_ids();
        for o in list {
            let tab = match o.get("kind").and_then(|k| k.as_str()) {
                Some("section") => match o.get("section").and_then(|s| s.as_str()) { Some(s) if ids.iter().any(|x| x == s) => WebTab::Section(s.to_string()), _ => continue },
                Some("cover") => WebTab::Cover,
                Some("overview") => WebTab::Toc,
                _ => continue,
            };
            if self.web_windows.iter().any(|w| w.tab == tab && tab != WebTab::Toc) { continue; }
            let rect = o.get("rect").and_then(|r| r.as_array()).filter(|r| r.len() == 4).map(|r| { let v: Vec<f32> = r.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect(); [v[0], v[1], v[2], v[3]] });
            // A place that is plainly nowhere (a monitor that was unplugged) is not used: the window opens where the system puts it.
            let rect = rect.filter(|r| r[0] > -3000.0 && r[0] < 8000.0 && r[1] > -500.0 && r[1] < 5000.0 && r[2] >= 200.0 && r[3] >= 150.0);
            // The window's tab must not also be a tab of the strip.
            self.web_tabs.retain(|t| *t != tab || *t == WebTab::Toc);
            if self.web_tabs.is_empty() { self.web_tabs.push(WebTab::Toc); }
            self.web_active = self.web_active.min(self.web_tabs.len() - 1);
            self.web_window_next += 1;
            let id = self.web_window_next;
            let sec = match &tab { WebTab::Section(s) => ids.iter().position(|x| x == s).unwrap_or(0), _ => 0 };
            self.web_windows.push(WebWindow { id, tab, sec, blk: None, pick: TocPick::Nothing, rect, placed: rect.is_none() });
        }
    }
}
