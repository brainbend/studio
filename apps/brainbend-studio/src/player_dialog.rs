//! Player Properties: how the published player looks (colors, font, buttons) and what it offers (title, sidebar, logo,
//! controls), with a small preview that follows the settings.
use super::*;
use brainbend_doc::{ButtonStyle, CaptionPosition, GlossaryTerm, PlayerSettings, PlayerTheme, Resource, SidebarSide};

fn c32(c: Rgba) -> egui::Color32 {
    egui::Color32::from_rgb(c.0, c.1, c.2)
}

fn color_row(ui: &mut egui::Ui, label: &str, c: &mut Rgba, enabled: bool) -> bool {
    ui.add_enabled_ui(enabled, |ui| {
        crate::ribbon::format_panel::row_value(ui, label, |ui, w| {
            let mut cur = Some(*c);
            let changed = crate::ribbon::format_panel::color_field(ui, w, &mut cur, None);
            if let (true, Some(n)) = (changed, cur) { *c = n; }
            changed
        })
    }).inner
}

impl App {
    /// The Player Settings page of the File view.
    pub(crate) fn player_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let Some(proj) = self.project.as_mut() else { return };
        let before = Snap::of(proj);
        let mut ask = PlayerAsk::default();
        let (logo_name, banner_name) = (proj.player.logo.as_ref().and_then(|k| proj.assets.get(k)).map(|a| a.name.clone()), proj.player.banner.as_ref().and_then(|k| proj.assets.get(k)).map(|a| a.name.clone()));
        let name = proj.name.clone();
        ui.heading("Player Settings");
        ui.add_space(6.0);
        ui.weak("The colors, font, sidebar, title, logo and controls of the published player.");
        ui.add_space(10.0);
        player_layout(ui, proj, &mut self.player_pane, &name, &logo_name, &banner_name, &mut ask);
        self.player_finish(ctx, before, ask);
    }

    /// What the settings asked for while they were drawn: the edit is recorded, and a file is picked for a logo, banner or resource.
    fn player_finish(&mut self, ctx: &egui::Context, before: Snap, ask: PlayerAsk) {
        let PlayerAsk { changed, pick_logo, pick_banner, pick_resource } = ask;
        if changed { self.commit_project_edit(ctx, before); }
        if pick_logo {
            if let Some((key, _, _, _)) = self.load_image_asset() {
                let before = self.project.as_ref().map(Snap::of);
                if let (Some(p), Some(before)) = (self.project.as_mut(), before) {
                    p.player.logo = Some(key);
                    self.commit_project_edit(ctx, before);
                }
            }
        }
        if pick_banner {
            if let Some((key, _, _, _)) = self.load_image_asset() {
                let before = self.project.as_ref().map(Snap::of);
                if let (Some(p), Some(before)) = (self.project.as_mut(), before) {
                    p.player.banner = Some(key);
                    self.commit_project_edit(ctx, before);
                }
            }
        }
        if let Some(i) = pick_resource {
            if let Some(path) = rfd::FileDialog::new().pick_file() {
                match std::fs::read(&path) {
                    Ok(bytes) => {
                        let key = self.new_id("asset");
                        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file").to_string();
                        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                        let mime = match ext.as_str() { "pdf" => "application/pdf", "png" => "image/png", "jpg" | "jpeg" => "image/jpeg", "txt" => "text/plain", "csv" => "text/csv", "zip" => "application/zip", "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document", "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation", _ => "application/octet-stream" };
                        let before = self.project.as_ref().map(Snap::of);
                        if let (Some(p), Some(before)) = (self.project.as_mut(), before) {
                            p.assets.insert(key.clone(), Asset { name: name.clone(), mime: mime.into(), bytes, file: None });
                            if let Some(r) = p.resources.get_mut(i) {
                                r.asset = Some(key);
                                r.url.clear();
                                if r.title.trim().is_empty() { r.title = name; }
                            }
                            self.commit_project_edit(ctx, before);
                        }
                    }
                    Err(e) => self.status = format!("Could not read {}: {e}", path.display()),
                }
            }
        }

    }
}

/// What the player settings ask the app to do once they have been drawn.
#[derive(Default)]
struct PlayerAsk { changed: bool, pick_logo: bool, pick_banner: bool, pick_resource: Option<usize> }

/// The tabs, the settings of the chosen tab and the preview, in a window or on the File page.
fn player_layout(ui: &mut egui::Ui, proj: &mut Project, pane: &mut usize, name: &str, logo_name: &Option<String>, banner_name: &Option<String>, ask: &mut PlayerAsk) {
    ui.horizontal(|ui| {
        ui.selectable_value(pane, 0, "Features");
        ui.selectable_value(pane, 1, "Colors & Effects");
        ui.selectable_value(pane, 2, "Resources & Glossary");
    });
    ui.separator();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(380.0);
            egui::ScrollArea::vertical().id_salt("player-left").show(ui, |ui| {
                if *pane == 0 {
                    features_pane(ui, proj, name, logo_name, banner_name, &mut ask.changed, &mut ask.pick_logo, &mut ask.pick_banner);
                } else if *pane == 1 {
                    colors_pane(ui, &mut proj.player, &mut ask.changed);
                } else {
                    resources_pane(ui, proj, &mut ask.changed, &mut ask.pick_resource);
                }
            });
        });
        ui.separator();
        preview(ui, proj, name);
    });
}

fn features_pane(ui: &mut egui::Ui, proj: &mut Project, project_name: &str, logo_name: &Option<String>, banner_name: &Option<String>, changed: &mut bool, pick_logo: &mut bool, pick_banner: &mut bool) {
    use crate::panel;
    use crate::ribbon::format_panel::section;
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("format-bar-scope"), 12u8));
    panel::heading(ui, "Player");
    section(ui, "player-tabs", "Player Tabs", true, |ui| {
        *changed |= panel::toggle(ui, &mut proj.show_menu, "Show Menu", "Scenes and slides, in the sidebar");
        *changed |= panel::toggle(ui, &mut proj.player.tab_glossary, "Glossary", "The project's terms, in the sidebar");
        *changed |= panel::toggle(ui, &mut proj.player.tab_notes, "Notes", "The current slide's notes, in the sidebar");
        *changed |= panel::toggle(ui, &mut proj.player.tab_resources, "Resources", "Links and files, at the right of the top bar");
        *changed |= panel::toggle(ui, &mut proj.player.search, "Search", "Filter the slide list by name");
        panel::note(ui, "Sidebar tabs always run Menu, Glossary, Notes. A tab with nothing in it is left out.");
    });
    section(ui, "player-features", "Player Features", true, |ui| {
        *changed |= panel::toggle(ui, &mut proj.player.show_title, "Show Title", "");
        ui.add_enabled_ui(proj.player.show_title, |ui| {
            panel::row(ui, "Title", "", |ui, cw| { *changed |= ui.add_sized([cw, panel::ROW_H], egui::TextEdit::singleline(&mut proj.player.title).hint_text(project_name)).changed(); });
        });
        let tiles = [
            panel::Tile { label: "Off", tip: "No sidebar", art: &panel::art::nav_none },
            panel::Tile { label: "Left", tip: "The sidebar is on the left", art: &panel::art::nav_sidebar },
            panel::Tile { label: "Right", tip: "The sidebar is on the right", art: &panel::art::nav_sidebar_right },
        ];
        let sides = [SidebarSide::Off, SidebarSide::Left, SidebarSide::Right];
        let cur = sides.iter().position(|s| *s == proj.player.sidebar).unwrap_or(0);
        panel::stack(ui, "Sidebar", "", |ui| { if let Some(i) = panel::picker(ui, &tiles, cur) { proj.player.sidebar = sides[i]; *changed = true; } });
        ui.add_enabled_ui(proj.player.sidebar != SidebarSide::Off, |ui| {
            *changed |= panel::toggle(ui, &mut proj.player.sidebar_collapsed, "Starts Collapsed", "");
        });
        // The logo, as in Project Settings.
        panel::row(ui, "Logo", "", |ui, _| { if panel::button(ui, logo_name.as_deref().unwrap_or("Choose Logo…"), if logo_name.is_some() { "Choose another" } else { "" }).clicked() { *pick_logo = true; } });
        if logo_name.is_some() { panel::row(ui, "", "", |ui, _| { if panel::button(ui, "Remove Logo", "").clicked() { proj.player.logo = None; *changed = true; } }); }
        panel::note(ui, "The logo appears small in the top bar, next to the title.");
        panel::row(ui, "Banner Photo", "", |ui, _| { if panel::button(ui, banner_name.as_deref().unwrap_or("Choose Photo…"), if banner_name.is_some() { "Choose another" } else { "" }).clicked() { *pick_banner = true; } });
        if banner_name.is_some() { panel::row(ui, "", "", |ui, _| { if panel::button(ui, "Remove Banner Photo", "").clicked() { proj.player.banner = None; *changed = true; } }); }
        panel::note(ui, "A picture across the top of the sidebar, above the navigation. It is cropped to fit (about 560 x 240 pixels works well). It shows only when there is a sidebar, and not while the sidebar is collapsed.");
        if proj.player.banner.is_some() && proj.player.sidebar == SidebarSide::Off {
            ui.colored_label(egui::Color32::from_rgb(230, 160, 60), "Choose a sidebar above to show the banner.");
        }
    });
    section(ui, "player-navigation", "Navigation", true, |ui| {
        *changed |= panel::toggle(ui, &mut proj.show_nav, "Previous and Next Buttons", "");
        *changed |= panel::toggle(ui, &mut proj.show_progress, "Progress", "The thin bar along the top of the player that fills as learners move through the slides. Turn it off for lessons that are not meant to be gone through in order");
        *changed |= panel::toggle(ui, &mut proj.menu_free, "Learners Can Skip Questions From the Menu", "");
    });
    section(ui, "player-controls", "Player Controls", true, |ui| {
        let c = &mut proj.player.controls;
        *changed |= panel::toggle(ui, &mut c.play_pause, "Play / Pause", "Pause and resume the slide: its timeline, or its video or audio when it has no timeline");
        *changed |= panel::toggle(ui, &mut c.seekbar, "Seekbar", "Shows how far along the slide is, and lets learners move through it with the mouse or the arrow keys");
        *changed |= panel::toggle(ui, &mut c.replay, "Replay", "Start the slide again from the beginning");
        *changed |= panel::toggle(ui, &mut c.volume, "Volume", "Mute and unmute the slide's video and audio");
        *changed |= panel::toggle(ui, &mut c.captions, "Captions", "Turn captions on and off, and choose where a sound's captions show");
        // Where a sound's captions show. It applies whether or not the Captions control is on; with it on, learners can change it.
        let positions = [CaptionPosition::Bottom, CaptionPosition::Top];
        let cur = positions.iter().position(|x| *x == proj.player.caption_position).unwrap_or(0);
        panel::stack(ui, "Sound Captions", "Where the captions of narration and other sounds show on the slide. Choose Top when slides keep their own buttons along the bottom", |ui| {
            if let Some(i) = panel::choice(ui, &["Bottom", "Top"], cur) { proj.player.caption_position = positions[i]; *changed = true; }
        });
        *changed |= panel::toggle(ui, &mut proj.player.controls.speed, "Playback Speed", "Step through speeds for video and audio");
        *changed |= panel::toggle(ui, &mut proj.player.controls.fullscreen, "Full-Screen", "");
    });
}

fn colors_pane(ui: &mut egui::Ui, p: &mut PlayerSettings, changed: &mut bool) {
    use crate::panel;
    use crate::ribbon::format_panel::section;
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("format-bar-scope"), 13u8));
    panel::heading(ui, "Player");
    section(ui, "player-theme", "Theme", true, |ui| {
        let themes = [(PlayerTheme::Dark, "Dark"), (PlayerTheme::Light, "Light"), (PlayerTheme::Custom, "Custom")];
        // Each tile is a small player in that theme's colors.
        let arts: Vec<Box<dyn Fn(&egui::Painter, egui::Rect, egui::Color32)>> = themes.iter().map(|&(t, _)| {
            let pal = PlayerSettings { theme: t, background: p.background, accent: p.accent, ..Default::default() }.palette();
            Box::new(move |painter: &egui::Painter, r: egui::Rect, _ink: egui::Color32| {
                painter.rect_filled(r, 3.0, c32(pal.body));
                painter.rect_filled(egui::Rect::from_min_max(r.min + egui::vec2(4.0, 4.0), egui::pos2(r.right() - 4.0, r.bottom() - 11.0)), 2.0, c32(pal.panel));
                let bar = egui::Rect::from_min_max(egui::pos2(r.left(), r.bottom() - 9.0), r.max);
                painter.rect_filled(bar, 0.0, c32(pal.panel));
                painter.rect_filled(egui::Rect::from_min_size(bar.left_top() + egui::vec2(4.0, 3.0), egui::vec2(14.0, 3.0)), 1.0, c32(pal.accent));
            }) as Box<dyn Fn(&egui::Painter, egui::Rect, egui::Color32)>
        }).collect();
        let tiles: Vec<panel::Tile> = themes.iter().enumerate().map(|(i, (_, l))| panel::Tile { label: l, tip: "", art: arts[i].as_ref() }).collect();
        let cur = themes.iter().position(|(t, _)| *t == p.theme).unwrap_or(0);
        panel::stack(ui, "Look", "", |ui| { if let Some(i) = panel::picker(ui, &tiles, cur) { p.theme = themes[i].0; *changed = true; } });
        *changed |= color_row(ui, "Custom Background", &mut p.background, p.theme == PlayerTheme::Custom);
        *changed |= color_row(ui, "Accent Color", &mut p.accent, true);
    });
    section(ui, "player-font", "Font", true, |ui| {
        panel::row(ui, "Font", "", |ui, cw| { *changed |= crate::font_store::font_menu(ui, "player-font", &mut p.font, cw); });
        *changed |= panel::number(ui, "Font Size", "", &mut p.font_scale, 70..=160, " %");
    });
    section(ui, "player-buttons", "Buttons", true, |ui| {
        panel::row(ui, "Navigation Buttons", "", |ui, w| {
            let opts = [(ButtonStyle::Icon, "Icons"), (ButtonStyle::IconText, "Icons and text"), (ButtonStyle::Text, "Text")];
            let shown = opts.iter().find(|o| o.0 == p.buttons).map(|o| o.1).unwrap_or("Icons");
            if let Some(b) = crate::ribbon::format_panel::pick(ui, "button-style", w, shown, &opts, Some(p.buttons)) { p.buttons = b; *changed = true; }
        });
    });
}

/// A small picture of the player with the current settings.
fn preview(ui: &mut egui::Ui, proj: &Project, project_name: &str) {
    let p = &proj.player;
    let pal = p.palette();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width().max(320.0), 380.0), egui::Sense::hover());
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 4.0, c32(pal.body));
    let text = |pos: egui::Pos2, align: egui::Align2, s: &str, size: f32, col: Rgba| painter.text(pos, align, s, egui::FontId::proportional(size), c32(col));
    let (top_h, bar_h, side_w) = (if p.show_title || p.tab_resources || p.logo.is_some() || p.sidebar != SidebarSide::Off { 30.0 } else { 0.0 }, 34.0, 120.0);
    let side = p.sidebar != SidebarSide::Off && !p.sidebar_collapsed;
    let mut main = rect;
    if side {
        let s = if p.sidebar == SidebarSide::Left { egui::Rect::from_min_size(rect.min, egui::vec2(side_w, rect.height())) } else { egui::Rect::from_min_size(egui::pos2(rect.right() - side_w, rect.top()), egui::vec2(side_w, rect.height())) };
        painter.rect_filled(s, 0.0, c32(pal.panel));
        // The banner photo tops the sidebar, edge to edge, above the tabs.
        let mut y = s.top() + 8.0;
        if p.banner.is_some() {
            painter.rect_filled(egui::Rect::from_min_size(s.min, egui::vec2(side_w, 38.0)), 0.0, c32(pal.line));
            text(egui::pos2(s.left() + side_w / 2.0, s.top() + 19.0), egui::Align2::CENTER_CENTER, "banner", 10.0, pal.muted);
            y = s.top() + 46.0;
        }
        let mut tx = s.left() + 8.0;
        for (on, label) in [(true, "Menu"), (p.tab_glossary, "Glossary"), (p.tab_notes, "Notes")] {
            if on { text(egui::pos2(tx, y + 6.0), egui::Align2::LEFT_CENTER, label, 9.0, pal.muted); tx += 38.0; }
        }
        y += 16.0;
        for (i, label) in ["Slide 1", "Slide 2", "Slide 3"].iter().enumerate() {
            let row = egui::Rect::from_min_size(egui::pos2(s.left() + 6.0, y + i as f32 * 24.0), egui::vec2(side_w - 12.0, 20.0));
            if i == 0 { painter.rect_filled(row, 4.0, c32(pal.accent)); }
            text(row.left_center() + egui::vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, label, 11.0, if i == 0 { pal.accent_ink } else { pal.fg });
        }
        main = if p.sidebar == SidebarSide::Left { egui::Rect::from_min_max(egui::pos2(rect.left() + side_w, rect.top()), rect.max) } else { egui::Rect::from_min_max(rect.min, egui::pos2(rect.right() - side_w, rect.bottom())) };
    }
    if top_h > 0.0 {
        let t = egui::Rect::from_min_size(main.min, egui::vec2(main.width(), top_h));
        painter.rect_filled(t, 0.0, c32(pal.panel));
        // A small logo, then the title.
        let mut tx = t.left() + 10.0;
        if p.logo.is_some() {
            painter.rect_filled(egui::Rect::from_min_size(egui::pos2(tx, t.top() + 6.0), egui::vec2(28.0, 18.0)), 3.0, c32(pal.line));
            text(egui::pos2(tx + 14.0, t.top() + 15.0), egui::Align2::CENTER_CENTER, "logo", 8.0, pal.muted);
            tx += 36.0;
        }
        text(egui::pos2(tx, t.center().y), egui::Align2::LEFT_CENTER, if p.show_title { p.shown_title(project_name) } else { "" }, 12.0 * p.font_scale as f32 / 100.0, pal.fg);
        if p.tab_resources { text(t.right_center() - egui::vec2(10.0, 0.0), egui::Align2::RIGHT_CENTER, "RESOURCES", 9.0, pal.fg); }
    }
    let area = egui::Rect::from_min_max(egui::pos2(main.left() + 10.0, main.top() + top_h + 10.0), egui::pos2(main.right() - 10.0, main.bottom() - bar_h - 10.0));
    painter.rect_filled(area, 2.0, egui::Color32::from_gray(210));
    text(area.center(), egui::Align2::CENTER_CENTER, "SLIDE", 22.0, Rgba(150, 150, 150, 255));
    let bar = egui::Rect::from_min_max(egui::pos2(main.left(), main.bottom() - bar_h), main.max);
    painter.rect_filled(bar, 0.0, c32(pal.panel));
    // Buttons, drawn as the chosen style.
    let glyph = |b: &str| match (p.buttons, b) { (ButtonStyle::Icon, "p") => "\u{25c0}".to_string(), (ButtonStyle::Icon, _) => "\u{25b6}".to_string(), (ButtonStyle::IconText, "p") => "\u{25c0} Previous".to_string(), (ButtonStyle::IconText, _) => "Next \u{25b6}".to_string(), (ButtonStyle::Text, "p") => "Previous".to_string(), (ButtonStyle::Text, _) => "Next".to_string() };
    // Previous, the count and Next sit together at the right of the bar; the controls take the left.
    if proj.show_nav {
        let w = if p.buttons == ButtonStyle::Icon { 28.0 } else { 74.0 };
        let total = 2.0 * w + 12.0 + 44.0;
        let mut x = bar.right() - 12.0 - total;
        for (k, b) in ["p", "c", "n"].iter().enumerate() {
            if *b == "c" {
                text(egui::pos2(x + 20.0, bar.center().y), egui::Align2::CENTER_CENTER, "1 / 3", 11.0, pal.fg);
                x += 44.0;
                continue;
            }
            let r = egui::Rect::from_min_size(egui::pos2(x, bar.top() + 6.0), egui::vec2(w, 22.0));
            painter.rect_filled(r, 6.0, c32(pal.accent));
            text(r.center(), egui::Align2::CENTER_CENTER, &glyph(b), 11.0 * p.font_scale as f32 / 100.0, pal.accent_ink);
            x += w + 6.0;
            let _ = k;
        }
    }
    let mut x = bar.left() + 14.0;
    for (on, label) in [(p.controls.play_pause, "\u{23ef}"), (p.controls.replay, "\u{21ba}"), (p.controls.seekbar, "\u{2014}\u{25cf}\u{2014}\u{2014}"), (p.controls.volume, "\u{1f50a}"), (p.controls.captions, "CC"), (p.controls.speed, "1x"), (p.controls.fullscreen, "\u{26f6}")] {
        if on { text(egui::pos2(x, bar.center().y), egui::Align2::LEFT_CENTER, label, 12.0, pal.fg); x += if label.chars().count() > 2 { 56.0 } else { 30.0 }; }
    }
    if proj.show_progress { painter.rect_filled(egui::Rect::from_min_size(bar.left_top(), egui::vec2(bar.width() * 0.4, 3.0)), 0.0, c32(pal.progress)); }
}

fn resources_pane(ui: &mut egui::Ui, proj: &mut Project, changed: &mut bool, pick: &mut Option<usize>) {
    use crate::panel;
    use crate::ribbon::format_panel::section;
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("format-bar-scope"), 14u8));
    panel::heading(ui, "Player");
    section(ui, "player-resources", "Resources", true, |ui| {
        panel::note(ui, "Links and files learners can open from the Resources link in the top bar.");
        ui.add_space(panel::GAP);
        let mut remove: Option<usize> = None;
        for i in 0..proj.resources.len() {
            let attached = proj.resources[i].asset.as_ref().and_then(|k| proj.assets.get(k)).map(|a| a.name.clone());
            let r = &mut proj.resources[i];
            ui.group(|ui| {
                panel::row(ui, "Title", "", |ui, cw| { *changed |= ui.add_sized([cw, panel::ROW_H], egui::TextEdit::singleline(&mut r.title)).changed(); });
                match &attached {
                    Some(n) => {
                        panel::row(ui, "File", "", |ui, _| { if panel::button(ui, n, "Choose another file").clicked() { *pick = Some(i); } });
                        panel::row(ui, "", "", |ui, _| { if panel::button(ui, "Use a Link Instead", "").clicked() { r.asset = None; *changed = true; } });
                    }
                    None => {
                        panel::row(ui, "Link", "", |ui, cw| { *changed |= ui.add_sized([cw, panel::ROW_H], egui::TextEdit::singleline(&mut r.url).hint_text("https://")).changed(); });
                        panel::row(ui, "", "", |ui, _| { if panel::button(ui, "Attach a File…", "").clicked() { *pick = Some(i); } });
                    }
                }
                panel::row(ui, "", "", |ui, _| { if panel::button(ui, "Delete Resource", "").clicked() { remove = Some(i); } });
            });
        }
        if let Some(i) = remove { proj.resources.remove(i); *changed = true; }
        if panel::button(ui, "+ Add Resource", "").clicked() { proj.resources.push(Resource::default()); *changed = true; }
    });
    section(ui, "player-glossary", "Glossary", true, |ui| {
        panel::note(ui, "Terms and what they mean, listed alphabetically.");
        ui.add_space(panel::GAP);
        let mut remove: Option<usize> = None;
        for i in 0..proj.glossary.len() {
            let g = &mut proj.glossary[i];
            ui.group(|ui| {
                panel::row(ui, "Term", "", |ui, cw| { *changed |= ui.add_sized([cw, panel::ROW_H], egui::TextEdit::singleline(&mut g.term)).changed(); });
                *changed |= ui.add(egui::TextEdit::multiline(&mut g.definition).hint_text("Definition").desired_rows(2).desired_width(f32::INFINITY)).changed();
                ui.add_space(panel::GAP);
                if panel::button(ui, "Delete Term", "").clicked() { remove = Some(i); }
            });
        }
        if let Some(i) = remove { proj.glossary.remove(i); *changed = true; }
        if panel::button(ui, "+ Add Term", "").clicked() { proj.glossary.push(GlossaryTerm::default()); *changed = true; }
    });
}
