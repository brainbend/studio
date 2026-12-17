//! The full-screen File view ("backstage"): Back to Project, Project Info, New, Open, Save, Save As, Publish.
//! Project Info, New and Open are pages, like tabs. With no project open it is the app's start page, showing New.
use super::*;
use super::ribbon::{icons, on_primary, primary, tint, RIBBON_RADIUS};

const BACK: char = '\u{e058}';
const INFO: char = '\u{e2ce}';
const SAVE_AS: char = '\u{eaf4}';
const NEW: char = '\u{e236}';
const OPEN: char = '\u{e256}';
const SAVE: char = '\u{e248}';
const WEB: char = '\u{e0f6}';
const CLOSE: char = '\u{e4f6}';
const IMPORT: char = '\u{e20c}';
const MEDIA: char = '\u{e656}';
const USER_CIRCLE: char = '\u{e4c4}';

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum FilePage {
    #[default]
    New,
    Open,
    Info,
    /// Slide size, pass mark, fonts and colors of the whole project.
    Player,
    Publish,
    /// The BrainBend BMS account.
    Account,
    /// The app's own settings.
    Settings,
    Help,
    About,
}

enum Choice {
    Back,
    Save,
    SaveAs,
    Page(FilePage),
}

/// The bottom of a tile: an orange button, or a plain tag for something that is not ready.
#[derive(Clone, Copy)]
enum Footer { Action(&'static str), Tag(&'static str) }

/// A tile of the New and Open pages: a big icon, a name, a few words about it and a footer. Returns true when clicked
/// (a tile that is not `available` cannot be).
fn card(ui: &mut egui::Ui, height: f32, icon: char, name: &str, blurb: &str, footer: Footer, available: bool) -> bool {
    let dark = ui.visuals().dark_mode;
    let card_fill = if dark { egui::Color32::from_gray(46) } else { egui::Color32::WHITE };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(232.0, height), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, available, name));
    let hot = available && resp.hovered();
    ui.painter().rect_filled(rect, RIBBON_RADIUS, card_fill);
    ui.painter().rect_stroke(rect, RIBBON_RADIUS, egui::Stroke::new(if hot { 2.0 } else { 1.0 }, if hot { primary(ui) } else { ui.visuals().text_color().gamma_multiply(0.18) }), egui::StrokeKind::Inside);
    let text = ui.visuals().text_color();
    let muted = if available { text } else { text.gamma_multiply(0.55) };
    let icon_col = if available { tint(icon) } else { tint(icon).gamma_multiply(0.45) };
    ui.painter().text(rect.left_top() + egui::vec2(20.0, 20.0), egui::Align2::LEFT_TOP, icon, egui::FontId::new(40.0, icons()), icon_col);
    ui.painter().text(rect.left_top() + egui::vec2(20.0, 76.0), egui::Align2::LEFT_TOP, name, egui::FontId::proportional(17.0), muted);
    let galley = ui.painter().layout(blurb.to_string(), egui::FontId::proportional(12.5), muted.gamma_multiply(0.8), rect.width() - 40.0);
    ui.painter().galley(rect.left_top() + egui::vec2(20.0, 106.0), galley, muted);
    let footer_rect = egui::Rect::from_min_size(rect.left_bottom() + egui::vec2(20.0, -44.0), egui::vec2(rect.width() - 40.0, 26.0));
    match footer {
        Footer::Action(label) => {
            ui.painter().rect_filled(footer_rect, RIBBON_RADIUS, primary(ui));
            ui.painter().text(footer_rect.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(13.5), on_primary(ui));
        }
        Footer::Tag(label) => {
            ui.painter().rect_stroke(footer_rect, RIBBON_RADIUS, egui::Stroke::new(1.0, text.gamma_multiply(0.3)), egui::StrokeKind::Inside);
            ui.painter().text(footer_rect.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(13.0), text.gamma_multiply(0.6));
        }
    }
    available && resp.clicked()
}

/// What the Open page asks for.
enum OpenAction {
    /// Pick a project file in a dialog.
    Browse,
    /// Pick a Storyline or PowerPoint file in a dialog.
    Import,
    /// Reopen a project from the Recent list.
    Recent(std::path::PathBuf),
    /// Take a project off the Recent list.
    Forget(std::path::PathBuf),
}

/// What the New page offers. A tile that is not `available` is marked Coming soon.
struct Template {
    kind: ProjectKind,
    icon: char,
    blurb: &'static str,
    available: bool,
}

const TEMPLATES: [Template; 2] = [
    Template { kind: ProjectKind::WebLesson, icon: WEB, blurb: "A scrolling, mobile-friendly lesson built from content blocks: text, images, lists and knowledge checks.", available: true },
    Template { kind: ProjectKind::MediaLesson, icon: MEDIA, blurb: "A deck-style lesson: slides with layers, triggers, variables, animation, video and graded quizzes. Publishes to the web and SCORM.", available: true },
];

impl App {
    /// Open the File view on a page: from the menus, the title bar and the ribbon.
    pub(crate) fn open_file_page(&mut self, page: FilePage) {
        self.leave_master_view();
        self.close_pano_edit();
        self.file_view = true;
        self.file_page = page;
    }

    /// Draws the File view instead of the editor. Returns true while it is open.
    pub(super) fn backstage(&mut self, root: &mut egui::Ui, ctx: &egui::Context) -> bool {
        if !self.file_view { return false; }
        // The test harness draws a first frame before fonts exist.
        if !ctx.fonts(|f| f.families().contains(&icons())) { return false; }
        let has_project = self.project.is_some();
        if has_project && ctx.input(|i| i.key_pressed(egui::Key::Escape)) { self.file_view = false; return false; }
        // With nothing open there is no Project Info to show.
        if !has_project && !matches!(self.file_page, FilePage::New | FilePage::Open | FilePage::About | FilePage::Settings | FilePage::Help | FilePage::Account) { self.file_page = FilePage::New; }
        let mut choice: Option<Choice> = None;
        let mut create: Option<ProjectKind> = None;
        let mut open_action: Option<OpenAction> = None;
        let nav_fill = ribbon::ACCENT;
        egui::Panel::left("backstage-nav")
            .exact_size(250.0)
            .frame(egui::Frame::new().fill(nav_fill).inner_margin(egui::Margin::symmetric(12, 14)))
            .show_separator_line(false)
            .show(root, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                let items: [(char, &str, Choice, bool); 8] = [
                    (BACK, "Back to Project", Choice::Back, has_project),
                    (INFO, "Project Info", Choice::Page(FilePage::Info), has_project),
                    (NEW, "New", Choice::Page(FilePage::New), true),
                    (OPEN, "Open", Choice::Page(FilePage::Open), true),
                    (SAVE, "Save", Choice::Save, has_project),
                    (SAVE_AS, "Save As", Choice::SaveAs, has_project),
                    (ribbon::EXPORT, "Publish", Choice::Page(FilePage::Publish), has_project),
                    (ribbon::PLAY, "Player Settings", Choice::Page(FilePage::Player), has_project),
                ];
                for (n, (icon, label, ch, enabled)) in items.into_iter().enumerate() {
                    // The first entry is the way out; keep it apart from the file commands.
                    if n == 1 || n == 7 { ui.add_space(8.0); }
                    let selected = matches!(&ch, Choice::Page(p) if *p == self.file_page);
                    if nav_row(ui, icon, label, enabled, selected) { choice = Some(ch); }
                }
                // About sits at the bottom, apart from the commands above.
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    if nav_row(ui, INFO, "About", true, self.file_page == FilePage::About) { choice = Some(Choice::Page(FilePage::About)); }
                    if nav_row(ui, ribbon::QUESTION, "Help", true, self.file_page == FilePage::Help) { choice = Some(Choice::Page(FilePage::Help)); }
                    if nav_row(ui, ribbon::GEAR, "Studio Settings", true, self.file_page == FilePage::Settings) { choice = Some(Choice::Page(FilePage::Settings)); }
                    if nav_row(ui, USER_CIRCLE, "BrainBend Account", true, self.file_page == FilePage::Account) { choice = Some(Choice::Page(FilePage::Account)); }
                });
            });
        // Every page shares one column: left-aligned, starting at the same place under its heading, up to 980px wide.
        egui::CentralPanel::default().frame(egui::Frame::new().fill(root.visuals().panel_fill).inner_margin(egui::Margin::symmetric(48, 36))).show(root, |ui| {
            let area = ui.max_rect();
            let w = 980.0_f32.min(ui.available_width());
            let used = ui.allocate_ui_with_layout(egui::vec2(w, ui.available_height()), egui::Layout::top_down(egui::Align::Min), |ui| {
                match self.file_page {
                    FilePage::Info if has_project => self.info_page(ui),
                    FilePage::Player if has_project => self.player_page(ui, ctx),
                    FilePage::Publish if has_project => self.publish_page_ui(ui, ctx),
                    FilePage::Settings => self.settings_page(ui),
                    FilePage::Account => self.account_page(ui),
                    FilePage::Help => self.help_page(ui),
                    FilePage::About => self.about_page(ui),
                    FilePage::Open => open_action = self.open_page(ui),
                    _ => create = self.new_page(ui),
                }
            }).response.rect;
            draw_watermark(ui, area, used);
        });
        match choice {
            Some(Choice::Back) => self.file_view = false,
            Some(Choice::Save) => { self.save(false); self.file_view = false; }
            Some(Choice::SaveAs) => { self.save(true); self.file_view = false; }
            Some(Choice::Page(p)) => self.file_page = p,
            None => {}
        }
        // The view closes once a file is actually opened, so cancelling the dialog leaves it up.
        match open_action {
            Some(OpenAction::Browse) => self.open_requested = true,
            Some(OpenAction::Import) => self.guard(Pending::Import),
            Some(OpenAction::Recent(path)) => { self.drop_path = Some(path); self.guard(Pending::OpenDropped); }
            Some(OpenAction::Forget(path)) => self.forget_recent(&path),
            None => {}
        }
        if let Some(kind) = create {
            match kind {
                ProjectKind::MediaLesson => self.guard(Pending::New),
                ProjectKind::WebLesson => self.guard(Pending::NewLesson(kind)),
            }
        }
        true
    }

    /// The New page: one card per kind of project. Returns the kind whose card was clicked.
    fn new_page(&mut self, ui: &mut egui::Ui) -> Option<ProjectKind> {
        let mut picked = None;
        ui.heading("New");
        ui.add_space(10.0);
        ui.label(egui::RichText::new("What would you like to create?").size(15.0));
        ui.add_space(14.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(16.0, 16.0);
            for t in &TEMPLATES {
                let footer = if t.available { Footer::Action("Create") } else { Footer::Tag("Coming soon") };
                if card(ui, 236.0, t.icon, t.kind.label(), t.blurb, footer, t.available) { picked = Some(t.kind); }
            }
        });
        ui.add_space(22.0);
        if self.project.is_some() {
            ui.weak("Or choose Open in the list on the left to open a recent project or an existing .brainbend, .story or .pptx file.");
        } else {
            ui.horizontal(|ui| {
                ui.weak("Or");
                if ui.link("open an existing project").clicked() { self.file_page = FilePage::Open; }
                ui.weak("(.brainbend, .story or .pptx). You can also drop a file on this window.");
            });
        }
        picked
    }

    /// The Open page: recent projects (one click to reopen), a way to find one that is not listed, and a way to import a
    /// Storyline or PowerPoint file.
    fn open_page(&mut self, ui: &mut egui::Ui) -> Option<OpenAction> {
        let mut action = None;
        ui.heading("Open");
        ui.add_space(10.0);
        ui.label(egui::RichText::new("What would you like to open?").size(15.0));
        ui.add_space(14.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(16.0, 16.0);
            if card(ui, 236.0, OPEN, "Browse", "Open a .brainbend project that is not in the list below.", Footer::Action("Browse…"), true) { action = Some(OpenAction::Browse); }
            if card(ui, 236.0, IMPORT, "Import", "Bring in a Storyline .story or PowerPoint .pptx file as a new project.", Footer::Action("Import…"), true) { action = Some(OpenAction::Import); }
        });
        ui.add_space(6.0);
        ui.weak("You can also drop a .brainbend, .story or .pptx file on this window.");
        ui.add_space(22.0);
        ui.label(egui::RichText::new("Recent").size(17.0));
        ui.add_space(6.0);
        if self.recent.is_empty() {
            ui.weak("Projects you open or save will be listed here.");
            return action;
        }
        let dark = ui.visuals().dark_mode;
        let card_fill = if dark { egui::Color32::from_gray(46) } else { egui::Color32::WHITE };
        let (text, now) = (ui.visuals().text_color(), recent::now());
        let width = ui.available_width().min(760.0);
        ui.spacing_mut().item_spacing.y = 8.0;
        for (i, r) in self.recent.iter().enumerate() {
            let found = r.path.exists();
            let name = r.path.file_stem().and_then(|s| s.to_str()).unwrap_or("Untitled");
            let folder = r.path.parent().map(|d| d.display().to_string()).unwrap_or_default();
            let when = if found { recent::ago(now, r.opened) } else { "Not found".to_string() };
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 56.0), if found { egui::Sense::click() } else { egui::Sense::hover() });
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, found, format!("{name}, {folder}, {when}")));
            let hot = found && resp.hovered();
            ui.painter().rect_filled(rect, RIBBON_RADIUS, card_fill);
            ui.painter().rect_stroke(rect, RIBBON_RADIUS, egui::Stroke::new(if hot { 2.0 } else { 1.0 }, if hot { primary(ui) } else { text.gamma_multiply(0.18) }), egui::StrokeKind::Inside);
            let ink = if found { text } else { text.gamma_multiply(0.55) };
            ui.painter().text(rect.left_top() + egui::vec2(16.0, 10.0), egui::Align2::LEFT_TOP, name, egui::FontId::proportional(15.0), ink);
            ui.painter().text(rect.left_top() + egui::vec2(16.0, 32.0), egui::Align2::LEFT_TOP, &folder, egui::FontId::proportional(12.0), ink.gamma_multiply(0.7));
            ui.painter().text(egui::pos2(rect.right() - 52.0, rect.center().y), egui::Align2::RIGHT_CENTER, &when, egui::FontId::proportional(12.5), if found { ink.gamma_multiply(0.7) } else { ui.visuals().warn_fg_color });
            // A button over the right end takes the project off the list (the file itself is not touched).
            let x_rect = egui::Rect::from_center_size(egui::pos2(rect.right() - 24.0, rect.center().y), egui::vec2(28.0, 28.0));
            let x = ui.interact(x_rect, ui.id().with(("recent-forget", i)), egui::Sense::click());
            x.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Remove {name} from the list")));
            if x.hovered() { ui.painter().rect_filled(x_rect, RIBBON_RADIUS, text.gamma_multiply(0.12)); }
            ui.painter().text(x_rect.center(), egui::Align2::CENTER_CENTER, CLOSE, egui::FontId::new(14.0, icons()), ink.gamma_multiply(0.8));
            x.clone().on_hover_text("Remove from the list. The file is not deleted.");
            if x.clicked() { action = Some(OpenAction::Forget(r.path.clone())); }
            else if found && resp.clicked() { action = Some(OpenAction::Recent(r.path.clone())); }
        }
        action
    }

    fn info_page(&mut self, ui: &mut egui::Ui) {
        ui.heading("Project Info");
        ui.add_space(10.0);
        let path = self.path.as_ref().map(|p| p.display().to_string());
        let dirty = self.dirty;
        let Some(p) = self.project.as_mut() else { return };
        ui.horizontal(|ui| {
            ui.label("Project name");
            if ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(320.0)).changed() { self.dirty = true; }
        });
        ui.add_space(8.0);
        let questions = p.slides.iter().filter(|s| matches!(s.kind, SlideKind::Question(_))).count();
        let objects: usize = p.slides.iter().flat_map(|s| s.layers.iter()).map(|l| l.objects.len()).sum();
        let media_bytes: usize = p.assets.values().map(|a| a.bytes.len()).sum();
        let (w, h) = p.slides.first().map(|s| (s.width as i32, s.height as i32)).unwrap_or((0, 0));
        egui::Grid::new("info-grid").num_columns(2).spacing([24.0, 8.0]).show(ui, |ui| {
            let mut row = |k: &str, v: String| { ui.label(egui::RichText::new(k).weak()); ui.label(v); ui.end_row(); };
            row("Type", p.kind.label().to_string());
            row("File", path.unwrap_or_else(|| "Not saved yet".into()));
            row("Status", if dirty { "Unsaved changes".into() } else { "All changes saved".into() });
            row("Slides", format!("{} ({} question slide{})", p.slides.len(), questions, if questions == 1 { "" } else { "s" }));
            row("Objects", objects.to_string());
            row("Media files", format!("{} ({:.1} MB)", p.assets.len(), media_bytes as f64 / 1_048_576.0));
            row("Slide size", format!("{w} x {h}"));
            row("Variables", p.variables.len().to_string());
            row("Pass Mark", format!("{}%", p.pass_mark));
        });
    }

    /// The project's settings, in groups: the Project panel beside the Scene View and the Overview.
    pub(super) fn project_settings_body(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        crate::panel::heading(ui, "Project");
        if self.is_web_lesson() { self.lesson_settings_ui(ui, ctx); return; }
        ui.weak("These apply to every slide of the project.");
        ui.add_space(8.0);
        let Some(first) = self.project.as_ref() else { return };
        let before = Snap::of(first);
        let current = first.slides.first().map(|s| (s.width as u32, s.height as u32)).unwrap_or((0, 0));
        let (mut size, mut changed, mut colors, mut builder, mut want_logo) = (None::<(u32, u32)>, false, false, false, false);
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("format-bar-scope"), 10u8));
        // The groups both lesson types have come first, in the same order (docs/settings-map.md): Brand, Scoring, Navigation; then what is for slides alone.
        ribbon::format_panel::section(ui, "brand", "Brand", true, |ui| {
            let proj = self.project.as_mut().unwrap();
            let mut next = proj.theme.clone();
            let mut moved = false;
            for (label, tip, id) in [("Headings", "The font of headings, in the master, layouts and slides that follow them", "theme-heading-font"), ("Body", "The font of body text, in the master, layouts and slides that follow them", "theme-body-font")] {
                crate::panel::row(ui, label, tip, |ui, cw| {
                    let font = if id == "theme-heading-font" { &mut next.heading_font } else { &mut next.body_font };
                    moved |= crate::font_store::font_menu(ui, id, font, cw);
                });
            }
            if moved { proj.set_theme(next.named()); changed = true; }
            let has = proj.player.logo.is_some();
            crate::panel::row(ui, "Logo", "", |ui, _| { if crate::panel::button(ui, if has { "Change Logo…" } else { "Choose Logo…" }, "").clicked() { want_logo = true; } });
            if has { crate::panel::row(ui, "", "", |ui, _| { if crate::panel::button(ui, "Remove Logo", "").clicked() { proj.player.logo = None; changed = true; } }); }
            crate::panel::note(ui, "The logo appears small in the top bar of the player, next to the title.");
            // The theme's ten colors, the same grid as in a web lesson.
            crate::panel::subhead(ui, "Colors");
            let mut items: Vec<(String, String, Rgba)> = brainbend_doc::master::THEME_COLOR_NAMES.iter().enumerate().map(|(i, n)| (n.to_string(), String::new(), proj.theme.color(i))).collect();
            if let Some(i) = crate::panel::swatches(ui, &mut items) {
                let mut next = proj.theme.clone();
                while next.colors.len() < 10 { next.colors.push(Rgba(0, 0, 0, 255)); }
                next.colors[i] = items[i].2;
                proj.set_theme(next.named());
                changed = true;
            }
            crate::panel::note(ui, "New content starts from these colors. A color on a slide that is one of these follows when you change it; colors you picked by hand stay.");
            ui.add_space(crate::panel::GAP);
            if crate::panel::button(ui, "Brand Colors…", "Your project's colors, offered first in every color menu").clicked() { colors = true; }
            ui.add_space(crate::panel::GAP);
            if crate::panel::button(ui, "Layout Builder…", "Build your own slide layouts").clicked() { builder = true; }
        });
        ribbon::format_panel::section(ui, "scoring", "Scoring", false, |ui| {
            let proj = self.project.as_mut().unwrap();
            changed |= crate::panel::number(ui, "Pass Mark", "", &mut proj.pass_mark, 0..=100, " %");
            crate::panel::note(ui, "The score a learner needs to pass the lesson.");
        });
        ribbon::format_panel::section(ui, "completion", "Completion", false, |ui| {
            let proj = self.project.as_mut().unwrap();
            completion_group(ui, proj, &mut changed);
        });
        ribbon::format_panel::section(ui, "navigation", "Navigation", false, |ui| {
            let proj = self.project.as_mut().unwrap();
            changed |= crate::panel::toggle(ui, &mut proj.show_menu, "Show Menu", "Scenes and slides, in the sidebar");
            ui.add_space(crate::panel::GAP);
            let tiles = [
                crate::panel::Tile { label: "Off", tip: "No sidebar", art: &crate::panel::art::nav_none },
                crate::panel::Tile { label: "Left", tip: "The sidebar is on the left", art: &crate::panel::art::nav_sidebar },
                crate::panel::Tile { label: "Right", tip: "The sidebar is on the right", art: &crate::panel::art::nav_sidebar_right },
            ];
            let sides = [brainbend_doc::SidebarSide::Off, brainbend_doc::SidebarSide::Left, brainbend_doc::SidebarSide::Right];
            let cur = sides.iter().position(|s| *s == proj.player.sidebar).unwrap_or(0);
            crate::panel::stack(ui, "Sidebar", "", |ui| { if let Some(i) = crate::panel::picker(ui, &tiles, cur) { proj.player.sidebar = sides[i]; changed = true; } });
            changed |= crate::panel::toggle(ui, &mut proj.player.search, "Search", "Filter the slide list by name");
            changed |= crate::panel::toggle(ui, &mut proj.show_progress, "Progress", "The thin bar along the top of the player that fills as learners go");
            changed |= crate::panel::toggle(ui, &mut proj.show_nav, "Previous and Next Buttons", "");
            changed |= crate::panel::toggle(ui, &mut proj.menu_free, "Learners Can Skip Questions From the Menu", "");
            crate::panel::note(ui, "The player's other tabs, controls, title and banner are in Player Settings.");
        });
        ribbon::format_panel::section(ui, "size", "Slide Size", false, |ui| {
            let sizes = crate::commands::SLIDE_SIZES;
            let labels: Vec<(String, String)> = sizes.iter().map(|&(w, h)| (format!("{w}×{h}"), format!("{w} × {h} ({})", if w * 9 == h * 16 { "16:9" } else { "4:3" }))).collect();
            let arts: Vec<Box<dyn Fn(&egui::Painter, egui::Rect, egui::Color32)>> = sizes.iter().map(|&(w, h)| { let a = w as f32 / h as f32; Box::new(move |p: &egui::Painter, r: egui::Rect, ink: egui::Color32| crate::panel::art::page(p, r, ink, a)) as Box<dyn Fn(&egui::Painter, egui::Rect, egui::Color32)> }).collect();
            let tiles: Vec<crate::panel::Tile> = labels.iter().zip(&arts).map(|((l, tip), art)| crate::panel::Tile { label: l, tip, art: art.as_ref() }).collect();
            let cur = sizes.iter().position(|&s| s == current).unwrap_or(usize::MAX);
            if let Some(i) = crate::panel::picker(ui, &tiles, cur) { size = Some(sizes[i]); }
        });
        if let Some((w, h)) = size { self.run_cmd(crate::commands::Cmd::SlideSize(w, h)); }
        if changed { self.commit_project_edit(ctx, before); }
        if colors { self.theme_colors_open = true; self.file_view = false; }
        if builder { self.file_view = false; self.enter_master_view(); }
        if want_logo {
            if let Some((key, _, _, _)) = self.load_image_asset() {
                let before = self.project.as_ref().map(Snap::of);
                if let (Some(p), Some(before)) = (self.project.as_mut(), before) { p.player.logo = Some(key); self.commit_project_edit(ctx, before); }
            }
        }
    }

    /// The Studio Settings page: the same settings as the window.
    fn settings_page(&mut self, ui: &mut egui::Ui) {
        ui.heading("Studio Settings");
        ui.add_space(6.0);
        ui.weak("How Studio looks and behaves for you. They follow you, not the project.");
        ui.add_space(10.0);
        let mut d = self.settings_draft();
        ui.scope(|ui| { ui.set_max_width(560.0); ribbon::settings_controls(ui, &mut d); });
        self.apply_settings(d);
    }

    /// The Help page: where to read, ask and report, how to set up AI, and updates.
    fn help_page(&mut self, ui: &mut egui::Ui) {
        ui.heading("Help");
        ui.add_space(10.0);
        ui.add_enabled(false, egui::Button::new("Documentation")).on_disabled_hover_text("Documentation is coming soon");
        ui.add_space(4.0);
        if ui.button("Submit an Issue or an Idea").on_hover_text("Report a problem or suggest a feature on GitHub").clicked() { update::open_in_browser(ribbon::ISSUES_URL); }
        ui.add_space(4.0);
        if ui.button("BrainBend Community").on_hover_text("Join the BrainBend community on Discord").clicked() { update::open_in_browser(ribbon::COMMUNITY_URL); }
        ui.add_space(14.0);
        ui.label(egui::RichText::new("AI").strong());
        ui.weak("Choose how to use AI to build your lesson: your own API key, or a tool that uses your subscription.");
        if ui.button("Set Up AI").clicked() {
            self.set_panel_shown(2, true);
            self.show_panel_tab(2);
            if self.project.is_some() { self.file_view = false; }
            // Once AI is set up, the tab opens on its settings; before, the tab is the setup.
            self.assistant.settings.ensure_keys();
            if self.assistant.settings.key().is_some() || self.mcp.running() || self.assistant.terminal.is_some() { self.assistant.setup_open = true; }
        }
        ui.add_space(14.0);
        ui.label(egui::RichText::new("Updates").strong());
        self.update_controls(ui);
    }

    /// The About page: the version, updates, and credits. It needs no project, so it is there from the start.
    fn about_page(&mut self, ui: &mut egui::Ui) {
        ui.heading("About BrainBend Studio");
        ui.add_space(10.0);
        ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
        ui.add_space(6.0);
        self.update_controls(ui);
        ui.add_space(6.0);
        ui.label("A free, lightweight authoring tool for interactive lessons that publish to the web and to LMSs (SCORM 1.2 and 2004).");
        ui.add_space(6.0);
        ui.weak("Fonts: the bundled families are under the SIL Open Font License 1.1 (see FONT-LICENSES.md); fonts added from Google Fonts keep their own license. Icons: Phosphor (MIT). Spelling: SCOWL en_US word list (permissive license, crates/spell/dict). Other open-source software: THIRD-PARTY-LICENSES.md.");
    }

    /// The update line of the About section: what the last check found, a button to check now, and the launch preference.
    fn update_controls(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        let checking = matches!(self.updater.state, update::State::Checking(_));
        let mut open: Option<String> = None;
        ui.horizontal(|ui| {
            match &self.updater.state {
                update::State::Checking(_) => { ui.add(egui::Spinner::new()); ui.label("Checking for updates…"); }
                update::State::UpToDate => { ui.label("You have the latest version."); }
                update::State::Failed(e) => { ui.weak(format!("Could not check for updates: {e}")); }
                update::State::Idle => {}
                _ => if let Some(r) = self.updater.available() {
                    ui.strong(format!("Version {} is available.", r.version));
                    if ui.link("Update").clicked() { open = Some(r.tag.clone()); }
                },
            }
        });
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(!checking, egui::Button::new("Check for Updates")).clicked() { self.updater.start(ui.ctx()); }
            if crate::panel::toggle(ui, &mut self.updater.on_launch, "Check When BrainBend Studio Starts", "") { self.updater.save(); }
        });
        ui.add_space(6.0);
        if open.is_some() { self.updater.dialog_open = true; }
    }

    pub(super) fn print(&mut self) {
        let Some(whole) = &self.project else { return };
        // A Web Lesson has no slides to pick from; a slide project prints the range the author chose.
        let part = if whole.is_web() { whole.clone() } else { whole.subset(&self.handout_slides()) };
        let p = &part;
        let dir = std::env::temp_dir().join("brainbend-print");
        if let Err(e) = std::fs::create_dir_all(&dir) { self.status = format!("Could not prepare the print view: {e}"); return; }
        let file = dir.join("handout.html");
        if let Err(e) = std::fs::write(&file, brainbend_publish_html::print_html_with(p, &self.handout)) { self.status = format!("Could not write the print view: {e}"); return; }
        let opener = if cfg!(target_os = "macos") { "open" } else if cfg!(target_os = "windows") { "explorer" } else { "xdg-open" };
        self.status = match std::process::Command::new(opener).arg(&file).spawn() {
            Ok(_) => "Print view opened in your browser".into(),
            Err(e) => format!("Wrote {} but could not open it: {e}", file.display()),
        };
    }
}

/// One row of the File menu's list: icon and label on the accent blue. Returns whether it was clicked.
fn nav_row(ui: &mut egui::Ui, icon: char, label: &str, enabled: bool, selected: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 42.0), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    if selected || (enabled && resp.hovered()) {
        ui.painter().rect_filled(rect, RIBBON_RADIUS, egui::Color32::from_white_alpha(if selected { 48 } else { 26 }));
    }
    if selected {
        ui.painter().rect_filled(egui::Rect::from_min_size(rect.min + egui::vec2(0.0, 8.0), egui::vec2(3.0, 26.0)), 1.0, egui::Color32::WHITE);
    }
    let alpha = if enabled { 255 } else { 130 };
    let ink = egui::Color32::from_white_alpha(alpha);
    ui.painter().text(egui::pos2(rect.left() + 20.0, rect.center().y), egui::Align2::LEFT_CENTER, icon, egui::FontId::new(20.0, icons()), ink);
    ui.painter().text(egui::pos2(rect.left() + 54.0, rect.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(15.0), ink);
    enabled && resp.clicked()
}

/// The BrainBend logo, faint, in the bottom-right corner of the page. It only appears where it fits without touching
/// the page's content: below it or beside it. It shrinks to the room there is, and is left out when there is little.
fn draw_watermark(ui: &egui::Ui, area: egui::Rect, content: egui::Rect) {
    const MARGIN: f32 = 16.0;
    let room_below = area.bottom() - content.bottom() - MARGIN;
    let room_beside = area.right() - content.right() - MARGIN;
    let size = room_below.max(room_beside).min(area.width().min(area.height()) * 0.6).min(480.0);
    if size < 90.0 { return; }
    let id = egui::Id::new("brainbend-logo-texture");
    let ctx = ui.ctx();
    let tex = match ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        Some(t) => t,
        None => {
            let Ok(img) = image::load_from_memory(include_bytes!("../../../assets/brainbend-logo.png")) else { return };
            let img = img.to_rgba8();
            let size = [img.width() as usize, img.height() as usize];
            let t = ctx.load_texture("brainbend-logo", egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR);
            ctx.data_mut(|d| d.insert_temp(id, t.clone()));
            t
        }
    };
    let rect = egui::Rect::from_min_size(area.right_bottom() - egui::vec2(size, size) - egui::vec2(8.0, 8.0), egui::vec2(size, size));
    ui.painter().image(tex.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::from_white_alpha(60));
}

/// What the lesson completes on, as a sentence: the author's rules, or the ones it uses when none were chosen.
pub(crate) fn completion_summary(p: &Project) -> String {
    use brainbend_doc::CompletionRules;
    let web = p.is_web();
    let has_questions = if web {
        p.lesson.as_ref().is_some_and(|l| l.sections.iter().any(|s| s.blocks.iter().any(|b| matches!(b.kind, brainbend_doc::lesson::BlockKind::KnowledgeCheck(_)))))
    } else {
        p.slides.iter().any(|s| matches!(s.kind, SlideKind::Question(_)))
    };
    let rules = p.completion.clone().unwrap_or_else(|| {
        if web { p.lesson.as_ref().map(|l| CompletionRules::from_web(l.completion)).unwrap_or_default() } else { CompletionRules::default_for(has_questions) }
    });
    rules.summary_with_trigger(if web { "Sections" } else { "Slides" }, !web && p.slides.iter().any(|s| s.triggers.iter().any(|t| matches!(t.action, brainbend_doc::Action::CompleteCourse))))
}

/// The Completion group of Project Settings, the same in a media lesson and a web lesson: what has to happen for the lesson to count as complete.
pub(crate) fn completion_group(ui: &mut egui::Ui, p: &mut Project, changed: &mut bool) {
    use brainbend_doc::CompletionRules;
    use crate::panel;
    let web = p.is_web();
    let (units, units_lower) = if web { ("Sections", "sections") } else { ("Slides", "slides") };
    let (has_questions, unit_count) = if web {
        let l = p.lesson.as_ref();
        (l.is_some_and(|l| l.sections.iter().any(|s| s.blocks.iter().any(|b| matches!(b.kind, brainbend_doc::lesson::BlockKind::KnowledgeCheck(_))))), l.map_or(1, |l| l.sections.len()))
    } else {
        (p.slides.iter().any(|s| matches!(s.kind, SlideKind::Question(_))), p.slides.len())
    };
    let custom = p.completion.is_some();
    let mut rules = p.completion.clone().unwrap_or_else(|| {
        if web { p.lesson.as_ref().map(|l| CompletionRules::from_web(l.completion)).unwrap_or_default() } else { CompletionRules::default_for(has_questions) }
    });
    let before = rules.clone();
    panel::toggle(ui, &mut rules.all_viewed, &format!("All {units} Viewed"), "");
    let mut at_least = rules.viewed_count.is_some();
    if panel::toggle(ui, &mut at_least, &format!("At Least Some {units} Viewed"), "") {
        rules.viewed_count = at_least.then(|| 3.min(unit_count.max(1)) as u32);
    }
    if let Some(n) = rules.viewed_count.as_mut() { panel::number(ui, &format!("{units} Viewed"), &format!("How many {units_lower} must have been viewed"), n, 1..=999, ""); }
    panel::toggle(ui, &mut rules.quiz_completed, "Quiz Completed", "Every question has been answered");
    panel::toggle(ui, &mut rules.quiz_passed, "Quiz Passed", "Every question has been answered and the score reaches the pass mark");
    if rules.count() >= 2 {
        panel::stack(ui, "Complete When", "", |ui| {
            if let Some(i) = panel::choice(ui, &["All of These", "Any of These"], rules.any as usize) { rules.any = i == 1; }
        });
    }
    panel::note(ui, if web { "Viewed means it has appeared on the learner's screen: a section is viewed when all of its blocks have." } else { "Viewed means the slide has appeared on the learner's screen." });
    if !web {
        let mut on = !rules.ignore_trigger;
        let used = p.slides.iter().any(|s| s.triggers.iter().any(|t| matches!(t.action, brainbend_doc::Action::CompleteCourse)));
        if panel::toggle(ui, &mut on, "A Trigger Completes It", "A Complete Course trigger completes the lesson at once, whatever the other conditions say. Turn it off to leave triggers out.") { rules.ignore_trigger = !on; }
        if !used { panel::note(ui, "No trigger uses the Complete Course action yet."); }
    }
    if (rules.quiz_completed || rules.quiz_passed) && !has_questions { panel::note(ui, "There are no questions yet, so the quiz conditions are left out."); }
    if rules.count() == 0 { panel::note(ui, "Nothing is ticked, so the lesson completes as it did before."); }
    if rules != before { p.completion = Some(rules); *changed = true; }
    if custom {
        ui.add_space(panel::GAP);
        if panel::button(ui, "Reset to Default", "Go back to the way the lesson completed before this was set").clicked() { p.completion = None; *changed = true; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_kinds_of_lesson_can_be_created() {
        for t in &TEMPLATES {
            assert!(t.available, "{} is on offer", t.kind.label());
        }
    }
}
