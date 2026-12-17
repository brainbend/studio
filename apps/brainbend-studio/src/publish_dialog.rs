//! The Publish dialog: every way to publish a project in one place, in the style of Storyline's Publish window. A list of
//! destinations on the left, the chosen destination's options on the right, Publish and Cancel along the bottom.
//!
//! Destinations that do not exist yet (BrainBend Review) are listed and greyed with a Coming soon
//! tag, so they show up as features to come.
use super::*;
use super::ribbon::{icons, on_primary, primary, tint, RIBBON_RADIUS};
use brainbend_publish_html::{HandoutOrientation, Lms};

const PRINTER: char = '\u{e3dc}';
const FILE_PDF: char = '\u{e702}';

/// Which slides the PDF handout holds.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum HandoutRange {
    #[default]
    All,
    /// The scene the current slide is in.
    Scene,
    /// The slides selected in the slide list (the current one when none are).
    Selected,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum PublishPage {
    Review,
    /// BrainBend BMS, signed in from Studio (see `bms.rs`).
    BrainBendBms,
    OtherLms,
    Video,
    #[default]
    Web,
    Pdf,
    Print,
    Word,
    PowerPoint,
}

impl PublishPage {
    /// In the order the list shows them.
    pub const ALL: [PublishPage; 9] = [Self::Review, Self::BrainBendBms, Self::OtherLms, Self::Video, Self::Web, Self::Pdf, Self::Print, Self::Word, Self::PowerPoint];

    pub fn label(self) -> &'static str {
        match self {
            Self::Review => "BrainBend Review",
            Self::BrainBendBms => "BrainBend BMS",
            Self::OtherLms => "Other LMS",
            Self::Video => "Video",
            Self::Web => "Web",
            Self::Pdf => "PDF",
            Self::Print => "Print",
            Self::Word => "Word",
            Self::PowerPoint => "PowerPoint",
        }
    }

    fn icon(self) -> char {
        match self {
            Self::Review => ribbon::CHAT,
            Self::BrainBendBms => ribbon::BOOK_OPEN,
            Self::OtherLms => ribbon::STACK,
            Self::Video => ribbon::FILM,
            Self::Web => ribbon::GLOBE,
            Self::Pdf => FILE_PDF,
            Self::Print => PRINTER,
            Self::Word => ribbon::TEXT_AA,
            Self::PowerPoint => ribbon::FRAME,
        }
    }

    /// Whether this version of BrainBend Studio can publish there.
    pub fn available(self) -> bool {
        !matches!(self, Self::Review)
    }

    /// What the destination is for.
    fn blurb(self) -> &'static str {
        match self {
            Self::Review => "Share a link so customers can review a project in their browser and leave comments, without installing anything. Projects are kept in BrainBend cloud storage.",
            Self::BrainBendBms => "Publish straight to BrainBend BMS, where learners take the course and their results are tracked. The first publish makes the course; later ones add a new version of it.",
            Self::OtherLms => "Make a SCORM package for any learning management system. Upload the .zip file to your LMS.",
            Self::Video => "Turn the lesson into an MP4 video that plays anywhere. Each slide shows for the length of its timeline, or for as long as its sound plays, and the sound is mixed in. Slide transitions are blended in. Things appear and disappear at their times on the timeline; effects and motion paths are not played yet.",
            Self::Web => "Publish an HTML5 version of the project to a folder, ready to put on any web server or open from your computer.",
            Self::Pdf => "Save a PDF handout of the slides. Question slides look as they do in the lesson, with the correct answers marked only if you choose to include them. Video and audio show as a placeholder.",
            Self::Print => "Print the handout. It opens in your browser, which shows its print dialog: choose a printer, or \"Save as PDF\". It has the same choices as PDF. A Web Lesson prints from here too.",
            Self::Word => "Make a Word (.docx) handout for people who want to edit it or add to it. The page is portrait, with one slide and its notes, or two slides to a page. Question slides look as they do in the lesson, with the correct answers marked only if you choose to include them.",
            Self::PowerPoint => "Save the project as a PowerPoint (.pptx) file. Things PowerPoint cannot do, such as triggers and variables, are listed in a report afterwards.",
        }
    }

    /// What pressing Publish asks you for next.
    fn next_step(self) -> &'static str {
        match self {
            Self::Web => "You choose an empty folder when you press Publish.",
            Self::OtherLms => "You choose where to save the .zip file when you press Publish.",
            Self::Pdf => "You choose where to save the .pdf file when you press Publish.",
            Self::Print => "The handout opens in your browser when you press Publish.",
            Self::BrainBendBms => "Publish uploads the course to BrainBend BMS and follows it while BMS checks and unpacks it.",
            Self::PowerPoint | Self::Word => "You choose where to save the file when you press Publish.",
            Self::Video => "You choose where to save the .mp4 file when you press Publish. The window shows each slide as it is captured, so leave it alone until it finishes.",
            _ => "",
        }
    }
}

impl App {
    /// The indices of the slides the handout holds, for the range the author chose.
    pub(super) fn handout_slides(&self) -> Vec<usize> {
        let Some(p) = &self.project else { return vec![] };
        match self.handout_range {
            HandoutRange::All => (0..p.slides.len()).collect(),
            HandoutRange::Scene => p.scene_slides(self.current_scene()),
            HandoutRange::Selected => self.slide_selection(),
        }
    }

    /// Publish as a page of the File view: the same destinations and options, drawn into the page.
    pub(crate) fn publish_page_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let out = self.publish_ui(ui, ctx, true);
        self.publish_finish(ctx, out);
    }

    /// The destinations, the options of the chosen one and the Publish button. Returns what was decided.
    fn publish_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, page_mode: bool) -> PublishOutcome {
        let Some(p) = self.project.as_ref() else { return PublishOutcome::default() };
        let is_web = p.is_web();
        let facts: Vec<(&str, String)> = {
            let mut v = vec![("Project", p.name.clone()), ("Type", p.kind.label().to_string())];
            if !is_web { v.push(("Slides", p.slides.len().to_string())); }
            v.push(("Pass mark", format!("{}%", p.pass_mark)));
            v
        };
        // PowerPoint, PDF and Word are made from slides, so a Web Lesson does not offer them; it can still be printed.
        let pages: Vec<PublishPage> = PublishPage::ALL.into_iter().filter(|pg| !(is_web && matches!(pg, PublishPage::PowerPoint | PublishPage::Pdf | PublishPage::Word | PublishPage::Video))).collect();
        if !pages.contains(&self.publish_page) { self.publish_page = PublishPage::Web; }
        let mut page = self.publish_page;
        let mut lms = self.publish_lms;
        let mut handout = self.handout;
        let mut range = self.handout_range;
        let mut video = self.video_options;
        let counts = (p.slides.len(), p.scene_slides(self.current_scene()).len(), self.slide_selection().len());
        // Which fonts travel is worked out once per opening: it reads the font files.
        let fonts_id = egui::Id::new("publish-fonts-report");
        let fonts: brainbend_publish_html::FontsReport = match ctx.data(|d| d.get_temp::<brainbend_publish_html::FontsReport>(fonts_id)) {
            Some(r) => r,
            None => { let r = brainbend_publish_html::fonts_report(p); ctx.data_mut(|d| d.insert_temp(fonts_id, r.clone())); r }
        };
        let completion = crate::backstage::completion_summary(p);
        let mut go = false;
        let mut bms_action: Option<crate::bms::Action> = None;
        let bms_link = p.bms.clone();
        let project_id = p.id.clone();
        ui.heading("Publish");
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(4.0);
        // The dialog's columns are a fixed height; on the page they take what the page has, less the row of buttons under them.
        let col_h = if page_mode { (ui.available_height() - 255.0).clamp(300.0, 700.0) } else { 470.0 };
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(240.0, col_h), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for pg in &pages { destination_row(ui, *pg, &mut page); }
            });
            // A line of the columns' height (a separator would run to the bottom of the page).
            let (line, _) = ui.allocate_exact_size(egui::vec2(8.0, col_h), egui::Sense::hover());
            ui.painter().vline(line.center().x, line.y_range(), ui.visuals().widgets.noninteractive.bg_stroke);
            ui.allocate_ui_with_layout(egui::vec2(500.0, col_h), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(500.0);
                egui::ScrollArea::vertical().id_salt("publish-right").auto_shrink([false, false]).show(ui, |ui| {
                    ui.label(egui::RichText::new(page.label()).size(18.0).strong());
                    ui.add_space(8.0);
                    ui.label(page.blurb());
                    ui.add_space(12.0);
                    if !page.available() {
                        ui.label(egui::RichText::new("Coming soon").strong().color(primary(ui)));
                        ui.weak("This option is not available in this version of BrainBend Studio.");
                        return;
                    }
                    use crate::panel;
                    let range_options = |ui: &mut egui::Ui, range: &mut HandoutRange| {
                        let opts = [(HandoutRange::All, format!("All slides ({})", counts.0)), (HandoutRange::Scene, format!("The current scene ({})", counts.1)), (HandoutRange::Selected, format!("The selected slides ({})", counts.2))];
                        let shown = opts.iter().find(|o| o.0 == *range).map(|o| o.1.clone()).unwrap_or_default();
                        let refs: Vec<(HandoutRange, &str)> = opts.iter().map(|(r, l)| (*r, l.as_str())).collect();
                        panel::row(ui, "Slides to Include", "", |ui, w| { if let Some(r) = crate::ribbon::format_panel::pick(ui, "publish-range", w, &shown, &refs, Some(*range)) { *range = r; } });
                    };
                    if page == PublishPage::BrainBendBms {
                        bms_action = self.bms.publish_ui(ui, bms_link.as_ref(), &project_id);
                        ui.add_space(12.0);
                    }
                    if page == PublishPage::OtherLms {
                        panel::subhead(ui, "Standard");
                        let cur = if lms == Lms::Scorm12 { 0 } else { 1 };
                        if let Some(i) = panel::choice(ui, &["SCORM 1.2", "SCORM 2004"], cur) { lms = if i == 0 { Lms::Scorm12 } else { Lms::Scorm2004 }; }
                        panel::note(ui, "SCORM 1.2 works in most LMSs, including Canvas. SCORM 2004 is the 4th Edition.");
                        ui.add_space(12.0);
                        // The rules live in Project Settings; they are shown here because they are what the LMS is told.
                        panel::subhead(ui, "Completion");
                        panel::note(ui, &format!("The LMS marks the lesson complete when: {completion}."));
                        if panel::button(ui, "Edit Completion Rules…", "Opens Project Settings, where the rules are chosen").clicked() {
                            ctx.data_mut(|d| d.insert_temp(egui::Id::new("publish-edit-completion"), true));
                        }
                        ui.add_space(12.0);
                    }
                    if matches!(page, PublishPage::Pdf | PublishPage::Print | PublishPage::Word) {
                        panel::subhead(ui, "Page");
                        if page == PublishPage::Word {
                            // Word cannot fit content to a page the way PDF can, so it offers a page that is always portrait,
                            // with one slide and its notes, or two slides and nothing else.
                            handout.orientation = HandoutOrientation::Portrait;
                            handout.per_page = handout.per_page.clamp(1, 2);
                            panel::row(ui, "Slides per Page", "", |ui, _| {
                                let cur = (handout.per_page as usize).clamp(1, 2) - 1;
                                if let Some(i) = panel::choice(ui, &["1 slide", "2 slides"], cur) { handout.per_page = i as u8 + 1; }
                            });
                            panel::note(ui, "Portrait.");
                        } else {
                            let labels: Vec<&str> = HandoutOrientation::ALL.iter().map(|o| o.label()).collect();
                            let cur = HandoutOrientation::ALL.iter().position(|o| *o == handout.orientation).unwrap_or(0);
                            panel::row(ui, "Orientation", "", |ui, _| { if let Some(i) = panel::choice(ui, &labels, cur) { handout.orientation = HandoutOrientation::ALL[i]; } });
                            let per: Vec<String> = brainbend_publish_html::HandoutOptions::PER_PAGE.iter().map(|n| if *n == 1 { "1 slide".to_string() } else { format!("{n} slides") }).collect();
                            let per_refs: Vec<&str> = per.iter().map(|s| s.as_str()).collect();
                            let cur = brainbend_publish_html::HandoutOptions::PER_PAGE.iter().position(|n| *n == handout.per_page).unwrap_or(0);
                            panel::row(ui, "Slides per Page", "", |ui, _| { if let Some(i) = panel::choice(ui, &per_refs, cur) { handout.per_page = brainbend_publish_html::HandoutOptions::PER_PAGE[i]; } });
                        }
                        ui.add_space(8.0);
                        if !is_web { range_options(ui, &mut range); ui.add_space(8.0); }
                        panel::subhead(ui, "Include");
                        panel::toggle(ui, &mut handout.correct_answers, "Correct Answers", "Off prints question slides as a blank worksheet");
                        if page != PublishPage::Word {
                            panel::toggle(ui, &mut handout.note_lines, "Space for Notes", "Lined space beside or under each slide to write on");
                            panel::toggle(ui, &mut handout.slide_notes, "Slide Notes", "The notes written for each slide");
                            panel::toggle(ui, &mut handout.alt_text, "Alt Text", "The descriptions of each slide's pictures and shapes");
                            panel::note(ui, "Slide sizes, borders and spacing are chosen for you to fit the page.");
                        } else if handout.per_page == 2 {
                            handout.note_lines = false; handout.slide_notes = false; handout.alt_text = false;
                            panel::note(ui, "Two slides to a page leave no room for notes, alt text or lines to write on.");
                        } else {
                            // One slide to a page: with its notes and alt text under it, or just the slide. No lines to
                            // write on: in Word the reader can type their own notes.
                            handout.note_lines = false;
                            let mut with_notes = handout.slide_notes || handout.alt_text;
                            let before = with_notes;
                            panel::toggle(ui, &mut with_notes, "Notes and Alt Text Under Each Slide", "Off prints just the slides");
                            if with_notes != before { handout.slide_notes = with_notes; handout.alt_text = with_notes; }
                            if with_notes {
                                ui.indent("word-notes", |ui| {
                                    panel::toggle(ui, &mut handout.slide_notes, "Slide Notes", "The notes written for each slide");
                                    panel::toggle(ui, &mut handout.alt_text, "Alt Text", "The descriptions of each slide's pictures and shapes");
                                });
                            }
                            panel::note(ui, "Long notes run on to the next page. In Word the slides stay editable around the pictures.");
                        }
                        ui.add_space(12.0);
                    }
                    if page == PublishPage::Video {
                        panel::subhead(ui, "Quality");
                        let heights: Vec<(u32, String)> = video_export::Options::HEIGHTS.iter().map(|h| (*h, format!("{h}p"))).collect();
                        let h_refs: Vec<(u32, &str)> = heights.iter().map(|(h, l)| (*h, l.as_str())).collect();
                        panel::row(ui, "Height", "", |ui, w| { let shown = format!("{}p", video.height); if let Some(h) = crate::ribbon::format_panel::pick(ui, "video-height", w, &shown, &h_refs, Some(video.height)) { video.height = h; } });
                        let rates: Vec<(u32, String)> = video_export::Options::RATES.iter().map(|r| (*r, format!("{r} frames a second"))).collect();
                        let r_refs: Vec<(u32, &str)> = rates.iter().map(|(r, l)| (*r, l.as_str())).collect();
                        panel::row(ui, "Frame Rate", "", |ui, w| { let shown = format!("{} frames a second", video.fps); if let Some(r) = crate::ribbon::format_panel::pick(ui, "video-fps", w, &shown, &r_refs, Some(video.fps)) { video.fps = r; } });
                        panel::note(ui, "The video is as sharp as the Studio window lets each slide be drawn, so make the window large for the best result.");
                        ui.add_space(8.0);
                        range_options(ui, &mut range);
                        ui.add_space(8.0);
                        panel::subhead(ui, "Time and Sound");
                        panel::number(ui, "Silent Slide Time", "How long a slide with no timeline or sound shows for", &mut video.hold_secs, 1..=120, " s");
                        panel::toggle(ui, &mut video.audio, "Include Sound", "Audio and video that start by themselves, at their place on the timeline");
                        panel::note(ui, "Sound that waits to be clicked is left out, and so is anything a learner would choose. Question slides are shown as the lesson shows them.");
                        ui.add_space(12.0);
                    }
                    ui.weak(page.next_step());
                    ui.add_space(16.0);
                    ui.label(egui::RichText::new("Properties").strong());
                    ui.add_space(4.0);
                    egui::Grid::new("publish-properties").num_columns(2).spacing([24.0, 6.0]).show(ui, |ui| {
                        for (k, v) in &facts { ui.label(egui::RichText::new(*k).weak()); ui.label(v); ui.end_row(); }
                        if page == PublishPage::OtherLms {
                            ui.label(egui::RichText::new("Format").weak());
                            ui.label(if lms == Lms::Scorm12 { "SCORM 1.2" } else { "SCORM 2004 4th Edition" });
                            ui.end_row();
                        }
                    });
                    if matches!(page, PublishPage::Web | PublishPage::OtherLms | PublishPage::BrainBendBms | PublishPage::Pdf | PublishPage::Print) {
                        ui.add_space(14.0);
                        ui.label(egui::RichText::new("Fonts").strong());
                        ui.add_space(4.0);
                        if !fonts.embedded.is_empty() {
                            ui.label(format!("Included with the lesson: {}.", fonts.embedded.join(", ")));
                        }
                        if !fonts.fallback.is_empty() {
                            ui.colored_label(ui.visuals().warn_fg_color, format!("Not included: {}.", fonts.fallback.join(", ")));
                            ui.weak("These are not installed here, or their license does not allow embedding. Learners see them only if they have the font; otherwise a similar one. Choose another font, or add it from Google Fonts, to be sure.");
                        }
                    }
                });
            });
        });
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(6.0);
        let enabled = page.available() && (page != PublishPage::BrainBendBms || self.bms.can_publish());
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 38.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let publish = egui::Button::new(egui::RichText::new("Publish").strong().color(on_primary(ui))).fill(primary(ui)).corner_radius(RIBBON_RADIUS as u8).min_size(egui::vec2(120.0, 34.0));
            let why = if !page.available() { "Coming soon" } else if self.bms.publishing() { "Publishing to BrainBend BMS…" } else { "Sign in to BrainBend BMS first" };
            if ui.add_enabled(enabled, publish).on_disabled_hover_text(why).clicked() { go = true; }
        });
        self.publish_page = page;
        self.publish_lms = lms;
        self.handout = handout;
        self.handout_range = range;
        self.video_options = video;
        PublishOutcome { go: go && enabled, page, lms, fonts_id, bms: bms_action }
    }

    /// What the page decided: publish to the destination (when the button was pressed).
    fn publish_finish(&mut self, ctx: &egui::Context, out: PublishOutcome) {
        // "Edit Completion Rules…": back to the project, on the page that holds Project Settings.
        if ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::new("publish-edit-completion"))).unwrap_or(false) {
            self.file_view = false;
            self.set_panel_shown(P_PROJECT, true);
            // The Completion group of Project Settings is the one open when it arrives.
            ctx.data_mut(|d| d.insert_temp(egui::Id::new(("format-bar-open", 10u8)), vec!["completion".to_string()]));
            if self.is_web_lesson() {
                if let Some(i) = self.web_tabs.iter().position(|t| matches!(t, crate::web_tabs::WebTab::Toc)) { self.web_active = i; }
            } else {
                self.scene_view = true;
            }
            self.status = "Project Settings: the Completion group holds the rules".into();
        }
        if out.go { ctx.data_mut(|d| d.remove_temp::<brainbend_publish_html::FontsReport>(out.fonts_id)); }
        if let Some(a) = out.bms { self.bms_act(ctx, a); }
        if out.go { self.publish_run(ctx, out.page, out.lms); }
    }

    fn publish_run(&mut self, ctx: &egui::Context, page: PublishPage, lms: Lms) {
        match page {
            PublishPage::Web => self.export_html(),
            PublishPage::OtherLms => self.export_scorm(lms),
            PublishPage::Pdf => self.export_pdf(),
            PublishPage::Print => self.print(),
            PublishPage::PowerPoint => self.export_pptx(),
            PublishPage::Word => self.export_word(),
            PublishPage::Video => self.export_video(),
            PublishPage::BrainBendBms => { if let Err(e) = self.bms_publish(ctx, None) { self.status = e; } }
            PublishPage::Review => {}
        }
    }
}

struct PublishOutcome { go: bool, page: PublishPage, lms: Lms, fonts_id: egui::Id, bms: Option<crate::bms::Action> }

impl Default for PublishOutcome {
    fn default() -> Self { PublishOutcome { go: false, page: PublishPage::default(), lms: Lms::Scorm12, fonts_id: egui::Id::new("publish-fonts-report"), bms: None } }
}

/// One destination in the list: its icon and name, with a Coming soon tag when it cannot be used yet.
fn destination_row(ui: &mut egui::Ui, pg: PublishPage, selected: &mut PublishPage) {
    let on = *selected == pg;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 42.0), egui::Sense::click());
    let name = if pg.available() { pg.label().to_string() } else { format!("{} (coming soon)", pg.label()) };
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, &name));
    let text = ui.visuals().text_color();
    if on || resp.hovered() {
        ui.painter().rect_filled(rect, RIBBON_RADIUS, text.gamma_multiply(if on { 0.14 } else { 0.07 }));
    }
    if on { ui.painter().rect_filled(egui::Rect::from_min_size(rect.min + egui::vec2(0.0, 8.0), egui::vec2(3.0, 26.0)), 1.0, primary(ui)); }
    let icon_col = if pg.available() { tint(pg.icon()) } else { tint(pg.icon()).gamma_multiply(0.45) };
    let ink = if pg.available() { text } else { text.gamma_multiply(0.55) };
    ui.painter().text(egui::pos2(rect.left() + 18.0, rect.center().y), egui::Align2::LEFT_CENTER, pg.icon(), egui::FontId::new(20.0, icons()), icon_col);
    ui.painter().text(egui::pos2(rect.left() + 52.0, rect.center().y), egui::Align2::LEFT_CENTER, pg.label(), egui::FontId::proportional(15.0), ink);
    if !pg.available() {
        ui.painter().text(egui::pos2(rect.right() - 10.0, rect.center().y), egui::Align2::RIGHT_CENTER, "Soon", egui::FontId::proportional(11.5), text.gamma_multiply(0.5));
    }
    if resp.clicked() { *selected = pg; }
}
