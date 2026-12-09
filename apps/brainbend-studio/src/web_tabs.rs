//! The tab strip of a web lesson: the Overview (the title page with a card for each section) and a tab for each section
//! that is open, the way a media lesson has the Scene View and a tab for each slide.
//!
//! - A lesson opens on its Overview, the first tab. The "+" adds another one; opening a section from an extra one turns it into the
//!   section's tab. Opening a section from the only Overview tab leaves that tab where it is and opens the section beside it.
//! - A section's tab shows that section alone. The Outline, the cards and the insert bar all work on the chosen section (`App::sec`).
//! - The strip is kept for the session; the file does not remember which tabs were open.
use super::*;
use crate::doc_tabs::{drag_reorder, open_under_active_tab, tab_chip, tab_chip_sized};

/// What is chosen on the Overview: nothing, the cover, or a card (a section).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum TocPick { #[default] Nothing, Cover, Card }

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum WebTab {
    /// The Overview.
    Toc,
    /// The cover: the title page, written on in a tab of its own.
    Cover,
    /// A section, by its id (sections can be moved and renamed under it).
    Section(String),
}

impl App {
    pub(crate) fn web_section_ids(&self) -> Vec<String> {
        self.project.as_ref().and_then(|p| p.lesson.as_ref()).map(|l| l.sections.iter().map(|s| s.id.clone()).collect()).unwrap_or_default()
    }

    /// Whether the Overview is what the editor shows (a web lesson, with one of its tabs showing).
    pub(crate) fn toc_showing(&self) -> bool {
        self.is_web_lesson() && matches!(self.web_tabs.get(self.web_active), Some(WebTab::Toc))
    }

    /// Whether the cover is what the editor shows (its tab is showing).
    pub(crate) fn cover_showing(&self) -> bool {
        self.is_web_lesson() && matches!(self.web_tabs.get(self.web_active), Some(WebTab::Cover))
    }

    /// Keep the tabs in step with the lesson: a section that is gone loses its tab, and the section chosen (in the Outline, say) is the one
    /// the section tab that is showing shows. Runs at the start of every frame.
    pub(super) fn web_sync_tabs(&mut self) {
        if !self.is_web_lesson() { return; }
        // Inside a web window the tab is the window's own.
        if let Some(id) = self.web_ctx { return self.web_window_sync(id); }
        let ids = self.web_section_ids();
        if ids.is_empty() { return; }
        if self.web_tabs.is_empty() {
            // A lesson opens on its Overview: the author adds sections there and opens one to write in it.
            self.web_tabs = vec![WebTab::Toc];
            self.web_active = 0;
            self.toc_pick = TocPick::Nothing;
            self.sec = 0;
            self.blk = None;
        }
        let before = self.web_active.min(self.web_tabs.len() - 1);
        let mut kept: Vec<WebTab> = vec![];
        let mut active = 0;
        for (k, t) in std::mem::take(&mut self.web_tabs).into_iter().enumerate() {
            let alive = match &t { WebTab::Section(id) => ids.contains(id), WebTab::Toc | WebTab::Cover => true };
            if k == before { active = if alive { kept.len() } else { kept.len().saturating_sub(1) }; }
            if alive { kept.push(t); }
        }
        if kept.is_empty() { kept.push(WebTab::Toc); }
        self.web_active = active.min(kept.len() - 1);
        self.web_tabs = kept;
        let sec = self.sec.min(ids.len() - 1);
        // The section being shown follows the choice made elsewhere.
        if let Some(WebTab::Section(id)) = self.web_tabs.get(self.web_active).cloned() {
            if id != ids[sec] {
                // A section that is a window of its own is not shown here too: the choice goes to its window, and this tab keeps its section.
                if let Some(at) = self.web_window_holding(&ids[sec]) {
                    self.focus_web = Some(at);
                    if let Some(mine) = ids.iter().position(|s| *s == id) { self.sec = mine; }
                } else { self.web_show_section(sec); }
            }
        }
    }

    /// Show section `si` in a tab: its own if it has one, else the section tab that is showing gives way to it, else it opens beside the Overview.
    pub(super) fn web_show_section(&mut self, si: usize) {
        let ids = self.web_section_ids();
        let Some(id) = ids.get(si).cloned() else { return };
        if let Some(w) = self.web_ctx { self.sec = si; self.web_window_set_tab(w, WebTab::Section(id)); return; }
        // A section that is a window of its own is looked at there.
        if let Some(at) = self.web_window_holding(&id) { self.focus_web = Some(at); return; }
        self.sec = si;
        self.web_place(WebTab::Section(id));
    }

    /// Show section `si` in a tab of its own (the one it has, if it has one), leaving the tab that is showing as it was.
    pub(super) fn web_show_section_in_new_tab(&mut self, si: usize) {
        let ids = self.web_section_ids();
        let Some(id) = ids.get(si).cloned() else { return };
        if let Some(w) = self.web_ctx { self.sec = si; self.blk = None; self.web_window_set_tab(w, WebTab::Section(id)); return; }
        if let Some(at) = self.web_window_holding(&id) { self.focus_web = Some(at); return; }
        self.sec = si;
        self.blk = None;
        self.toc_pick = TocPick::Nothing;
        let tab = WebTab::Section(id);
        if self.web_tabs.is_empty() { self.web_tabs.push(WebTab::Toc); }
        match self.web_tabs.iter().position(|t| *t == tab) {
            Some(k) => self.web_active = k,
            None => { self.web_tabs.push(tab); self.web_active = self.web_tabs.len() - 1; }
        }
    }

    /// Show the cover in a tab, the same way.
    pub(super) fn web_show_cover(&mut self) {
        self.blk = None;
        self.toc_pick = TocPick::Nothing;
        if let Some(w) = self.web_ctx { self.web_window_set_tab(w, WebTab::Cover); return; }
        if let Some(at) = self.web_windows.iter().find(|w| w.tab == WebTab::Cover).map(|w| w.id) { self.focus_web = Some(at); return; }
        self.web_place(WebTab::Cover);
    }

    /// Put `tab` on show: its own tab if it has one, else the section or cover tab that is showing gives way to it, else it opens beside the Overview.
    fn web_place(&mut self, tab: WebTab) {
        if let Some(k) = self.web_tabs.iter().position(|t| *t == tab) { self.web_active = k; return; }
        if self.web_tabs.is_empty() { self.web_tabs.push(WebTab::Toc); }
        let a = self.web_active.min(self.web_tabs.len() - 1);
        let tocs = self.web_tabs.iter().filter(|t| **t == WebTab::Toc).count();
        match &self.web_tabs[a] {
            WebTab::Section(_) | WebTab::Cover => self.web_tabs[a] = tab,
            // An extra Overview turns into the section; the only one stays, and the section opens beside it.
            WebTab::Toc if tocs > 1 => self.web_tabs[a] = tab,
            WebTab::Toc => { self.web_tabs.insert(a + 1, tab); self.web_active = a + 1; }
        }
    }

    /// Open a section from a card of the Overview.
    pub(super) fn web_open_section(&mut self, si: usize) {
        self.blk = None;
        self.toc_pick = TocPick::Nothing;
        self.web_show_section(si);
    }

    /// Make tab `k` the one showing, and choose what it shows.
    fn web_go(&mut self, k: usize) {
        if k >= self.web_tabs.len() { return; }
        self.web_active = k;
        self.blk = None;
        match self.web_tabs[k].clone() {
            WebTab::Section(id) => { if let Some(i) = self.web_section_ids().iter().position(|s| *s == id) { self.sec = i; } }
            WebTab::Toc | WebTab::Cover => self.toc_pick = TocPick::Nothing,
        }
    }

    pub(super) fn web_new_toc_tab(&mut self) {
        self.web_tabs.push(WebTab::Toc);
        self.web_go(self.web_tabs.len() - 1);
    }

    pub(super) fn web_close_tab(&mut self, k: usize) {
        if k >= self.web_tabs.len() { return; }
        let was = k == self.web_active;
        self.web_tabs.remove(k);
        if self.web_tabs.is_empty() { self.web_tabs.push(WebTab::Toc); }
        if was { self.web_go(k.saturating_sub(1).min(self.web_tabs.len() - 1)); }
        else if k < self.web_active { self.web_active -= 1; }
    }

    pub(super) fn web_close_others(&mut self, k: usize) {
        let Some(keep) = self.web_tabs.get(k).cloned() else { return };
        self.web_tabs = vec![keep];
        self.web_go(0);
    }

    pub(super) fn web_move_tab(&mut self, from: usize, to: usize) {
        if from >= self.web_tabs.len() || to >= self.web_tabs.len() || from == to { return; }
        let t = self.web_tabs.remove(from);
        self.web_tabs.insert(to, t);
        self.web_active = if self.web_active == from { to } else if from < self.web_active && self.web_active <= to { self.web_active - 1 } else if to <= self.web_active && self.web_active < from { self.web_active + 1 } else { self.web_active };
    }

    /// The strip under the menu bar: the Overview, a tab for each section that is open, and a "+".
    pub(super) fn web_tab_strip(&mut self, root: &mut egui::Ui) {
        self.web_sync_tabs();
        if self.web_tabs.is_empty() { return; }
        let labels: Vec<String> = {
            let l = self.lesson_ref();
            self.web_tabs.iter().map(|t| match t {
                WebTab::Toc => "OVERVIEW".to_string(),
                WebTab::Cover => "COVER".to_string(),
                WebTab::Section(id) => l.sections.iter().position(|s| s.id == *id).map(|i| format!("{}.  {}", i + 1, if l.sections[i].title.trim().is_empty() { "(untitled)" } else { l.sections[i].title.trim() })).unwrap_or_default(),
            }).collect()
        };
        let n = self.web_tabs.len();
        let active = self.web_active.min(n - 1);
        let mut go: Option<usize> = None;
        let mut close: Option<usize> = None;
        let mut close_others: Option<usize> = None;
        let mut close_all = false;
        let mut plus = false;
        let mut moved: Option<(usize, usize)> = None;
        let mut pop_out: Option<usize> = None;
        let mut tear: Option<usize> = None;
        let dark = root.visuals().dark_mode;
        let band = if dark { egui::Color32::from_gray(46) } else { egui::Color32::WHITE };
        let line = root.visuals().selection.bg_fill;
        // The tab showing in the main window is gray while a window of a section is the one the panels act on.
        root.ctx().data_mut(|d| d.insert_temp(egui::Id::new("doc-tab-dim"), self.focus_web.is_some_and(|f| self.web_windows.iter().any(|w| w.id == f))));
        let strip = egui::Panel::top("doc-tabs").frame(egui::Frame::new().fill(band).inner_margin(egui::Margin { left: 8, right: 8, top: 0, bottom: 0 })).show_separator_line(false).show(root, |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let row = ui.horizontal(|ui| {
                let mut chips: Vec<egui::Response> = vec![];
                for (k, t) in self.web_tabs.iter().enumerate() {
                    let label = &labels[k];
                    let (r, closed) = match t {
                        WebTab::Toc => tab_chip(ui, Some(ribbon::LIST_BULLETS), label, k == active, n > 1, 218.0),
                        WebTab::Cover => tab_chip(ui, Some(ribbon::IMAGE), label, k == active, true, 130.0),
                        WebTab::Section(_) => {
                            let tw = ui.fonts_mut(|f| f.layout_no_wrap(label.clone(), egui::FontId::proportional(13.0), egui::Color32::WHITE).size().x);
                            tab_chip(ui, None, label, k == active, true, (tw + 58.0).clamp(96.0, 190.0))
                        }
                    };
                    if closed || r.middle_clicked() { close = Some(k); } else if r.clicked() { go = Some(k); }
                    r.context_menu(|ui| {
                        // The strip keeps at least one tab, so the last one cannot leave it.
                        if ui.add_enabled(n > 1, egui::Button::new("Open in New Window")).clicked() { pop_out = Some(k); ui.close(); }
                        if ui.add_enabled(n > 1 || matches!(t, WebTab::Section(_) | WebTab::Cover), egui::Button::new("Close")).clicked() { close = Some(k); ui.close(); }
                        if ui.add_enabled(n > 1, egui::Button::new("Close Other Tabs")).clicked() { close_others = Some(k); ui.close(); }
                        if ui.add_enabled(n > 1, egui::Button::new("Close All Tabs")).clicked() { close_all = true; ui.close(); }
                    });
                    chips.push(r);
                }
                moved = drag_reorder(ui, "web-strip", &chips);
                tear = ui.ctx().data_mut(|d| d.remove_temp::<usize>(egui::Id::new(("strip-tear", 0u8))));
                let (p, _) = tab_chip_sized(ui, None, "+", false, false, 34.0, 16.0);
                p.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "New tab"));
                if p.clicked() { plus = true; }
            });
            let full = egui::Rect::from_min_max(egui::pos2(row.response.rect.left() - 8.0, row.response.rect.bottom() - 2.0), egui::pos2(ui.clip_rect().right().max(row.response.rect.right() + 8.0), row.response.rect.bottom()));
            ui.painter().rect_filled(full, 0.0, line);
            open_under_active_tab(ui, full);
        });
        root.ctx().data_mut(|d| { d.remove_temp::<bool>(egui::Id::new("doc-tab-dim")); d.insert_temp(egui::Id::new("doc-strip-rect"), strip.response.rect); });
        if let Some((a, b)) = moved { self.web_move_tab(a, b); }
        if let Some(k) = pop_out { self.pop_out_web_tab(k); }
        else if let Some(k) = tear.filter(|_| n > 1) {
            // Pulled well away from the strip: it comes out as a window under the pointer, carried until the button is let go.
            root.ctx().data_mut(|d| d.remove_temp::<usize>(egui::Id::new(("tab-drag", "web-strip"))));
            self.begin_web_window_tear(&root.ctx().clone(), k);
        }
        else if plus { self.web_new_toc_tab(); }
        else if close_all { self.web_tabs = vec![WebTab::Toc]; self.web_go(0); }
        else if let Some(k) = close_others { self.web_close_others(k); }
        else if let Some(k) = close { self.web_close_tab(k); }
        else if let Some(k) = go { if k != self.web_active { self.web_go(k); } }
    }
}
