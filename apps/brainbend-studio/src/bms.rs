//! BrainBend BMS: the author's account, and publishing a project to BMS as a course (see `brainbend-bms-client`).
//!
//! Signing in opens the browser (or shows a code to enter in BMS when no browser can be used); the sign-in is kept in
//! the system's keychain and the name and workspace it is for are shown as "Signed in as … · workspace". Publishing makes
//! the SCORM 2004 package in memory, makes the course the first time (with the project's title and id), uploads it and
//! follows BMS while it checks and unpacks it. The course is saved in the project as `{ bmsCourseId, workspaceId }`, so
//! later publishes update it. An AI tool can publish too (`bms_publish`), but only once the author has said yes here.
use super::*;
use brainbend_bms_client as bms;
use brainbend_mcp as mcp;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

/// What the author chose, kept in `~/.brainbend-studio/bms.json`: the BMS address, and who is signed in to each BMS (the
/// sign-in itself is in the keychain). Nothing here is secret.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub base_url: String,
    pub accounts: BTreeMap<String, bms::Account>,
}

impl Default for Settings {
    fn default() -> Self {
        let base_url = std::env::var("BRAINBEND_BMS_URL").ok().filter(|u| bms::valid_base(u)).map(|u| bms::normalize_base(&u)).unwrap_or_else(|| bms::DEFAULT_BASE_URL.into());
        Self { base_url, accounts: BTreeMap::new() }
    }
}

impl Settings {
    fn path() -> Option<std::path::PathBuf> {
        let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
        Some(std::path::PathBuf::from(home).join(".brainbend-studio").join("bms.json"))
    }

    pub fn parse(text: &str) -> Self {
        let d = Settings::default();
        let v: serde_json::Value = serde_json::from_str(text).unwrap_or(serde_json::Value::Null);
        // The environment wins over the saved address, so a development run can point at a local BMS.
        let base_url = if std::env::var("BRAINBEND_BMS_URL").is_ok() { d.base_url.clone() } else { v["base_url"].as_str().filter(|u| bms::valid_base(u)).map(bms::normalize_base).unwrap_or(d.base_url) };
        let accounts = serde_json::from_value(v["accounts"].clone()).unwrap_or_default();
        Settings { base_url, accounts }
    }

    pub fn to_json(&self) -> String { serde_json::json!({ "base_url": self.base_url, "accounts": self.accounts }).to_string() }

    pub fn load() -> Self { Self::path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| Self::parse(&t)).unwrap_or_default() }

    pub fn save(&self) {
        if cfg!(test) { return; }
        let Some(path) = Self::path() else { return };
        if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
        let _ = std::fs::write(path, self.to_json());
    }

    /// Who is signed in to the BMS in use.
    pub fn account(&self) -> Option<&bms::Account> { self.accounts.get(&self.base_url) }
}

/// What a thread tells the app.
enum Event {
    /// The browser could not be used: the author enters this code in BMS instead.
    Device(bms::DeviceStart),
    SignedIn(String, Result<bms::Account, bms::Error>),
    SignedOut(Result<(), bms::Error>),
    Progress(u64, bms::Progress),
    Done(u64, Result<bms::Published, bms::Error>),
}

/// A sign-in in progress.
pub struct SignIn {
    cancel: Arc<AtomicBool>,
    pub device: Option<bms::DeviceStart>,
}

/// A publish, in progress or finished.
pub struct Run {
    id: u64,
    /// The project it is for (its lasting id).
    project_id: String,
    pub stage: String,
    /// Unpacked files so far, of all of them.
    pub files: Option<(u64, u64)>,
    pub course: Option<bms::Course>,
    pub outcome: Option<Result<bms::Published, bms::Error>>,
    /// It went to a course saved in the project (so a missing course means that course is gone).
    to_existing: bool,
    cancel: Arc<AtomicBool>,
    /// The AI tool that asked for it, waiting for the answer.
    call: Option<mcp::ToolCall>,
}

impl Run {
    pub fn busy(&self) -> bool { self.outcome.is_none() }
}

/// What the author did in the account or publish controls.
pub enum Action {
    SignIn,
    /// Sign in with a code entered in BMS.
    SignInWithCode,
    CancelSignIn,
    SignOut,
    /// Stop following a publish (what was uploaded stays in BMS).
    StopPublish,
    /// The saved course is gone: publish to a new one.
    PublishAsNew,
    Open(String),
}

pub struct Bms {
    pub settings: Settings,
    client: Option<Arc<bms::Client>>,
    pub signin: Option<SignIn>,
    pub run: Option<Run>,
    /// The last thing to tell the author about their account: (good news, text).
    pub note: Option<(bool, String)>,
    /// An AI tool's `bms_publish`, waiting for the author to say yes or no.
    pub confirm: Option<mcp::ToolCall>,
    /// The address being typed on the Account page.
    server_draft: Option<String>,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    runs: u64,
}

impl Default for Bms {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self { settings: Settings::default(), client: None, signin: None, run: None, note: None, confirm: None, server_draft: None, tx, rx, runs: 0 }
    }
}

impl Bms {
    pub fn load() -> Self { Self { settings: Settings::load(), ..Self::default() } }

    /// The client for the BMS in use (made when first needed: reading the keychain can ask the author to allow it).
    fn client(&mut self) -> Arc<bms::Client> {
        match &self.client {
            Some(c) if c.base_url() == self.settings.base_url => c.clone(),
            _ => { let c = Arc::new(bms::Client::with_keychain(&self.settings.base_url)); self.client = Some(c.clone()); c }
        }
    }

    pub fn account(&self) -> Option<&bms::Account> { self.settings.account() }

    pub fn publishing(&self) -> bool { self.run.as_ref().is_some_and(Run::busy) }

    /// Signed in, and nothing else going on.
    pub fn can_publish(&self) -> bool { self.account().is_some() && self.signin.is_none() && !self.publishing() }

    fn forget_account(&mut self) {
        if self.settings.accounts.remove(&self.settings.base_url).is_some() { self.settings.save(); }
    }

    /// The account line and its buttons: "Signed in as … · workspace" with Sign out, or Sign in (and the code to enter
    /// while a code sign-in waits).
    pub fn account_ui(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        let mut act = None;
        if let Some(s) = &self.signin {
            match &s.device {
                Some(d) => {
                    crate::panel::subhead(ui, "Sign in with a code");
                    ui.label("Open this page, check that it shows the same code, choose a workspace and click Allow:");
                    ui.horizontal(|ui| {
                        ui.hyperlink_to(d.link(), d.link());
                        if ui.small_button("Copy Link").clicked() { ui.ctx().copy_text(d.link().to_string()); }
                    });
                    ui.label(egui::RichText::new(&d.user_code).monospace().size(24.0).strong());
                }
                None => {
                    ui.horizontal(|ui| { ui.spinner(); ui.label("Finish signing in in your browser: choose a workspace and click Allow."); });
                    if ui.link("Use a code instead").on_hover_text("For when the browser cannot come back to Studio").clicked() { act = Some(Action::SignInWithCode); }
                }
            }
            if crate::panel::button(ui, "Cancel", "Stop signing in").clicked() { act = Some(Action::CancelSignIn); }
        } else if let Some(a) = self.account() {
            ui.horizontal_wrapped(|ui| {
                ui.label("Signed in as");
                ui.label(egui::RichText::new(a.label()).strong());
            });
            crate::panel::note(ui, &a.user.email);
            if crate::panel::button(ui, "Sign Out", "Ends this sign-in in BrainBend BMS and forgets it here").clicked() { act = Some(Action::SignOut); }
        } else {
            ui.label("Not signed in.");
            let sign_in = egui::Button::new(egui::RichText::new("Sign In to BrainBend BMS").strong().color(crate::ribbon::on_primary(ui))).fill(crate::ribbon::primary(ui)).min_size(egui::vec2(200.0, 30.0));
            if ui.add(sign_in).on_hover_text("Opens your browser to sign in").clicked() { act = Some(Action::SignIn); }
        }
        if let Some((good, text)) = &self.note {
            ui.add_space(4.0);
            if *good { crate::panel::note(ui, text); } else { crate::mcp::error_card(ui, text); }
        }
        act
    }

    /// The BrainBend BMS destination of the Publish page: the account, where it publishes, and how the publish is going.
    pub fn publish_ui(&mut self, ui: &mut egui::Ui, link: Option<&brainbend_doc::BmsLink>, project_id: &str) -> Option<Action> {
        crate::panel::subhead(ui, "Account");
        let mut act = self.account_ui(ui);
        ui.add_space(12.0);
        let account = self.account().cloned();
        crate::panel::subhead(ui, "Course");
        match (link, &account) {
            (Some(l), Some(a)) if l.workspace_id == a.workspace.id => crate::panel::note(ui, "Publishes a new version of the course this project was published to before. Learners already in it stay on the version they started."),
            (Some(_), Some(a)) => crate::panel::note(ui, &format!("This project was published to another workspace. Publishing makes a new private course in {}.", a.workspace.name)),
            (_, Some(a)) => crate::panel::note(ui, &format!("The first publish makes a private course in {}, named after the project. You share it from its page in BrainBend BMS.", a.workspace.name)),
            _ => crate::panel::note(ui, "Sign in to choose the workspace to publish to."),
        }
        crate::panel::note(ui, "The course is published as SCORM 2004 4th Edition.");
        let Some(run) = &self.run else { return act };
        if run.project_id != project_id { return act; }
        ui.add_space(12.0);
        crate::panel::subhead(ui, "Publishing");
        match &run.outcome {
            None => {
                ui.horizontal(|ui| { ui.spinner(); ui.label(&run.stage); });
                if let Some((done, all)) = run.files.filter(|(_, all)| *all > 0) {
                    ui.add(egui::ProgressBar::new(done as f32 / all as f32).desired_width(320.0));
                }
                if crate::panel::button(ui, "Stop Watching", "Studio stops following it; what was already uploaded carries on in BrainBend BMS").clicked() { act = Some(Action::StopPublish); }
            }
            Some(Ok(p)) => {
                ui.label(egui::RichText::new(format!("Published \"{}\", version {}.", p.course.title, p.version.version)).strong());
                ui.horizontal(|ui| {
                    if ui.button("Open in BMS").clicked() { act = Some(Action::Open(p.course.urls.course.clone())); }
                });
                match &p.course.urls.share {
                    Some(share) => {
                        ui.label("Share link:");
                        ui.horizontal(|ui| {
                            ui.hyperlink_to(share, share);
                            if ui.small_button("Copy").clicked() { ui.ctx().copy_text(share.clone()); }
                        });
                    }
                    None => crate::panel::note(ui, "The course is private. To give learners a link, share it from its page in BrainBend BMS."),
                }
            }
            Some(Err(bms::Error::NotFound(_))) if run.to_existing => {
                crate::mcp::error_card(ui, "The course this project published to is no longer in BrainBend BMS (it was deleted, or moved out of this workspace).");
                if crate::panel::button(ui, "Publish as a New Course", "Makes a new private course and publishes to it from now on").clicked() { act = Some(Action::PublishAsNew); }
            }
            Some(Err(e)) => {
                let text = match e { bms::Error::ProcessingFailed(m) => format!("BrainBend BMS could not process the course: {m}"), e => e.to_string() };
                crate::mcp::error_card(ui, &text);
                if let Some(c) = &run.course {
                    if ui.button("Open in BMS").clicked() { act = Some(Action::Open(c.urls.course.clone())); }
                }
            }
        }
        act
    }
}

/// Opens `url` in the system browser; `Err` when it could not be opened.
fn open_browser(url: &str) -> Result<(), String> {
    let opener = if cfg!(target_os = "macos") { "open" } else if cfg!(target_os = "windows") { "explorer" } else { "xdg-open" };
    match std::process::Command::new(opener).arg(url).status() {
        // Explorer answers 1 even when it opened the page.
        Ok(s) if s.success() || cfg!(target_os = "windows") => Ok(()),
        Ok(s) => Err(format!("{opener} answered {s}")),
        Err(e) => Err(format!("{opener}: {e}")),
    }
}

impl App {
    /// Once a frame: what the threads have to say, and the question an AI tool's publish puts to the author.
    pub(super) fn bms_frame(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.bms.rx.try_recv() { self.bms_event(ev); }
        self.bms_confirm_window(ctx);
        if self.bms.signin.is_some() || self.bms.publishing() { ctx.request_repaint_after(Duration::from_millis(400)); }
    }

    fn bms_event(&mut self, ev: Event) {
        match ev {
            Event::Device(d) => { if let Some(s) = &mut self.bms.signin { s.device = Some(d); } }
            Event::SignedIn(base, r) => {
                self.bms.signin = None;
                match r {
                    Ok(a) => {
                        self.bms.note = self.bms.client.as_ref().and_then(|c| c.keychain_problem()).map(|p| (false, format!("Signed in, but the sign-in could not be kept in the keychain ({p}), so it lasts until Studio closes.")));
                        self.status = format!("Signed in to BrainBend BMS as {}", a.label());
                        self.bms.settings.accounts.insert(base, a);
                        self.bms.settings.save();
                    }
                    Err(bms::Error::Cancelled) => self.bms.note = None,
                    Err(e) => self.bms.note = Some((false, e.to_string())),
                }
            }
            Event::SignedOut(r) => {
                self.bms.note = match r {
                    Ok(()) => Some((true, "Signed out.".into())),
                    Err(e) => Some((false, format!("Signed out here, but BrainBend BMS could not be told ({e}). To end the sign-in there too, disconnect BrainBend Studio under Settings > Connected apps in BMS."))),
                };
            }
            Event::Progress(id, p) => {
                let Some(run) = self.bms.run.as_mut().filter(|r| r.id == id) else { return };
                match p {
                    bms::Progress::CreatingCourse => run.stage = "Making the course".into(),
                    bms::Progress::Course(c) => {
                        // Saved in the project now, so a publish that is stopped or fails still updates this course next time.
                        let link = brainbend_doc::BmsLink { bms_course_id: c.id.clone(), workspace_id: self.bms.settings.account().map(|a| a.workspace.id.clone()).unwrap_or_default() };
                        if let Some(p) = self.project.as_mut().filter(|p| p.id == run.project_id) {
                            if p.bms.as_ref() != Some(&link) { p.bms = Some(link); self.dirty = true; }
                        }
                        run.course = Some(c);
                    }
                    bms::Progress::Uploading(n) => run.stage = format!("Uploading ({:.1} MB)", n as f64 / 1_048_576.0),
                    bms::Progress::Processing(v) => {
                        run.stage = v.stage_text();
                        run.files = v.processed_files.zip(v.file_count);
                    }
                }
            }
            Event::Done(id, r) => {
                if !self.bms.run.as_ref().is_some_and(|r| r.id == id) { return; }
                if matches!(r, Err(bms::Error::SignedOut)) { self.bms.forget_account(); }
                let run = self.bms.run.as_mut().unwrap();
                self.status = match &r {
                    Ok(p) => format!("Published to BrainBend BMS: \"{}\", version {}", p.course.title, p.version.version),
                    Err(e) => format!("Publishing to BrainBend BMS did not finish: {e}"),
                };
                if let Some(call) = run.call.take() {
                    let answer = match &r {
                        Ok(p) => Ok(serde_json::json!({
                            "published": true, "course": p.course.title, "version": p.version.version, "open_in_bms": p.course.urls.course,
                            "share_link": p.course.urls.share, "visibility": p.course.visibility,
                            "note": if p.course.urls.share.is_none() { "The course is private: the author shares it from its page in BrainBend BMS." } else { "Learners can use the share link." },
                        }).to_string()),
                        Err(bms::Error::ProcessingFailed(m)) => Err(format!("The package was uploaded, and BrainBend BMS could not process it: {m}")),
                        Err(e) => Err(e.to_string()),
                    };
                    self.mcp.note("bms_publish", &answer);
                    let _ = call.reply.send(answer);
                }
                run.outcome = Some(r);
            }
        }
    }

    /// Does what the author chose in the account or publish controls.
    pub(super) fn bms_act(&mut self, ctx: &egui::Context, act: Action) {
        match act {
            Action::SignIn | Action::SignInWithCode => {
                if let Some(s) = self.bms.signin.take() { s.cancel.store(true, Ordering::Relaxed); }
                let client = self.bms.client();
                let base = client.base_url().to_string();
                let cancel = Arc::new(AtomicBool::new(false));
                let with_code = matches!(act, Action::SignInWithCode);
                self.bms.signin = Some(SignIn { cancel: cancel.clone(), device: None });
                self.bms.note = None;
                let (tx, ctx) = (self.bms.tx.clone(), ctx.clone());
                std::thread::spawn(move || {
                    let browser = if with_code { Err(bms::Error::NoBrowser("a code was asked for".into())) } else { client.sign_in_browser(&open_browser, &cancel) };
                    let r = match browser {
                        Err(bms::Error::NoBrowser(_)) => client.device_start().and_then(|d| {
                            // The page opens by itself where it can; the code is shown either way.
                            if !with_code { let _ = open_browser(d.link()); }
                            let _ = tx.send(Event::Device(d.clone()));
                            ctx.request_repaint();
                            client.device_finish(&d, &cancel)
                        }),
                        r => r,
                    };
                    let _ = tx.send(Event::SignedIn(base, r));
                    ctx.request_repaint();
                });
            }
            Action::CancelSignIn => { if let Some(s) = self.bms.signin.take() { s.cancel.store(true, Ordering::Relaxed); } }
            Action::SignOut => {
                let client = self.bms.client();
                self.bms.forget_account();
                self.bms.note = None;
                let (tx, ctx) = (self.bms.tx.clone(), ctx.clone());
                std::thread::spawn(move || { let _ = tx.send(Event::SignedOut(client.sign_out())); ctx.request_repaint(); });
            }
            Action::StopPublish => {
                if let Some(run) = self.bms.run.as_mut().filter(|r| r.busy()) {
                    run.cancel.store(true, Ordering::Relaxed);
                }
            }
            Action::PublishAsNew => {
                if let Some(p) = self.project.as_mut() { if p.bms.take().is_some() { self.dirty = true; } }
                if let Err(e) = self.bms_publish(ctx, None) { self.status = e; }
            }
            Action::Open(url) => { let _ = open_browser(&url); }
        }
    }

    /// Publishes the open project to BrainBend BMS on a thread of its own. `call` is the AI tool waiting to hear how it went.
    pub(super) fn bms_publish(&mut self, ctx: &egui::Context, call: Option<mcp::ToolCall>) -> Result<(), String> {
        let Some(account) = self.bms.account().cloned() else { return Err("Not signed in to BrainBend BMS. Sign in under File > BrainBend Account.".into()) };
        if self.bms.publishing() { return Err("A publish to BrainBend BMS is already going on.".into()); }
        let Some(p) = self.project.as_mut() else { return Err("No project is open.".into()) };
        if p.id.is_empty() {
            p.id = bms::new_project_id().map_err(|e| e.to_string())?;
            self.dirty = true;
        }
        let target = match &p.bms {
            Some(l) if l.workspace_id == account.workspace.id && !l.bms_course_id.is_empty() => bms::Target::Existing(l.bms_course_id.clone()),
            _ => bms::Target::New { title: if p.name.trim().is_empty() { "Untitled course".into() } else { p.name.clone() }, studio_project_id: Some(p.id.clone()) },
        };
        let project = p.clone();
        self.bms.runs += 1;
        let id = self.bms.runs;
        let cancel = Arc::new(AtomicBool::new(false));
        let to_existing = matches!(target, bms::Target::Existing(_));
        self.bms.run = Some(Run { id, project_id: project.id.clone(), stage: "Making the package".into(), files: None, course: None, outcome: None, to_existing, cancel: cancel.clone(), call });
        let client = self.bms.client();
        let (tx, ctx) = (self.bms.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = brainbend_publish_html::scorm_zip(&project, brainbend_publish_html::Lms::Scorm2004)
                .map_err(|e| bms::Error::Protocol(format!("the package could not be made: {e}")))
                .and_then(|zip| {
                    let progress = |p: bms::Progress| { let _ = tx.send(Event::Progress(id, p)); ctx.request_repaint(); };
                    client.publish(&target, &zip, &progress, &cancel)
                });
            let _ = tx.send(Event::Done(id, r));
            ctx.request_repaint();
        });
        self.status = "Publishing to BrainBend BMS…".into();
        Ok(())
    }

    /// An AI tool asked to publish: the author is asked first, in a window of its own.
    pub(super) fn mcp_bms_publish(&mut self, call: mcp::ToolCall) {
        let fail = |this: &mut App, call: mcp::ToolCall, why: String| { let r = Err(why); this.mcp.note(&call.name, &r); let _ = call.reply.send(r); };
        // It records the course in the project, so it is allowed when changing the project is.
        if !self.mcp.settings.allow_edit { return fail(self, call, "The author has not allowed AI tools to change the project, which publishing does (it records the course in it). They can turn on \"Change the open project\" in BrainBend Studio, under Help > Set up AI.".into()); }
        if self.project.is_none() { return fail(self, call, "No project is open.".into()); }
        if self.bms.account().is_none() { return fail(self, call, "The author is not signed in to BrainBend BMS. Ask them to sign in in BrainBend Studio, under File > BrainBend Account, and try again.".into()); }
        if self.bms.publishing() { return fail(self, call, "A publish to BrainBend BMS is already going on. Wait for it to finish.".into()); }
        if self.bms.confirm.is_some() { return fail(self, call, "BrainBend Studio is already asking the author about a publish.".into()); }
        self.mcp.note("bms_publish (asking the author)", &Ok(String::new()));
        self.bms.confirm = Some(call);
    }

    fn bms_confirm_window(&mut self, ctx: &egui::Context) {
        if self.bms.confirm.is_none() { return; }
        let (Some(p), Some(a)) = (self.project.as_ref(), self.bms.account().cloned()) else {
            let call = self.bms.confirm.take().unwrap();
            let r = Err("The project was closed, or the author signed out, before they answered.".to_string());
            self.mcp.note(&call.name, &r);
            let _ = call.reply.send(r);
            return;
        };
        let updating = p.bms.as_ref().is_some_and(|l| l.workspace_id == a.workspace.id);
        let mut answer: Option<bool> = None;
        egui::Window::new("Publish to BrainBend BMS?").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).default_width(420.0).show(ctx, |ui| {
            ui.label(format!("An AI tool wants to publish \"{}\" to BrainBend BMS, in the workspace {}.", p.name, a.workspace.name));
            ui.add_space(4.0);
            ui.label(if updating { "It will be a new version of the course this project was published to before. New learners get it; learners already in the course stay on their version." } else { "It will make a new private course, named after the project." });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let publish = egui::Button::new(egui::RichText::new("Publish").strong().color(crate::ribbon::on_primary(ui))).fill(crate::ribbon::primary(ui));
                if ui.add(publish).clicked() { answer = Some(true); }
                if ui.button("Don't Publish").clicked() { answer = Some(false); }
            });
        });
        let Some(yes) = answer else { return };
        let call = self.bms.confirm.take().unwrap();
        if !yes {
            let r = Err("The author chose not to publish. Nothing was uploaded.".to_string());
            self.mcp.note(&call.name, &r);
            let _ = call.reply.send(r);
            return;
        }
        // The answer comes when the publish has finished (bms_event); if it cannot start, now.
        let reply = call.reply.clone();
        if let Err(e) = self.bms_publish(ctx, Some(call)) {
            let r = Err(e);
            self.mcp.note("bms_publish", &r);
            let _ = reply.send(r);
        }
    }

    /// The BrainBend Account page of the File view: who is signed in, and the BMS address.
    pub(super) fn account_page(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.heading("BrainBend Account");
        ui.add_space(6.0);
        ui.weak("Sign in to BrainBend BMS to publish courses to it straight from Studio.");
        ui.add_space(12.0);
        let act = ui.scope(|ui| { ui.set_max_width(560.0); self.bms.account_ui(ui) }).inner;
        if let Some(a) = act { self.bms_act(&ctx, a); }
        ui.add_space(20.0);
        ui.label(egui::RichText::new("Server").strong());
        ui.weak("The address of BrainBend BMS. Each server keeps its own sign-in.");
        ui.add_space(4.0);
        let mut draft = self.bms.server_draft.clone().unwrap_or_else(|| self.bms.settings.base_url.clone());
        let mut apply = false;
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut draft).desired_width(320.0).hint_text(bms::DEFAULT_BASE_URL));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { apply = true; }
            if ui.button("Use").clicked() { apply = true; }
        });
        ui.horizontal(|ui| {
            if ui.small_button("BrainBend BMS").on_hover_text(bms::DEFAULT_BASE_URL).clicked() { draft = bms::DEFAULT_BASE_URL.into(); apply = true; }
            if ui.small_button("This computer (development)").on_hover_text(bms::DEV_BASE_URL).clicked() { draft = bms::DEV_BASE_URL.into(); apply = true; }
        });
        let valid = bms::valid_base(&draft);
        if !valid { crate::mcp::error_card(ui, "Give the whole address, starting with https:// (or http:// for a server on this computer)."); }
        if apply && valid && !self.bms.publishing() {
            let base = bms::normalize_base(&draft);
            if base != self.bms.settings.base_url {
                if let Some(s) = self.bms.signin.take() { s.cancel.store(true, Ordering::Relaxed); }
                self.bms.settings.base_url = base;
                self.bms.settings.save();
                self.bms.note = None;
                self.bms.run = None;
            }
            self.bms.server_draft = None;
        } else {
            self.bms.server_draft = Some(draft).filter(|d| *d != self.bms.settings.base_url);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_keep_an_account_per_server() {
        let mut s = Settings { base_url: "http://localhost:3000".into(), accounts: BTreeMap::new() };
        let a = bms::Account { user: bms::User { email: "ada@example.com".into(), name: Some("Ada".into()) }, workspace: bms::Workspace { id: "w1".into(), name: "Acme".into() } };
        s.accounts.insert(s.base_url.clone(), a.clone());
        let back = Settings::parse(&s.to_json());
        if std::env::var("BRAINBEND_BMS_URL").is_err() { assert_eq!(back, s); }
        assert_eq!(back.accounts.get("http://localhost:3000"), Some(&a));
        let other = Settings { base_url: "https://bms.brainbend.net".into(), ..back };
        assert_eq!(other.account(), None);
        // Damaged or missing settings take the usual values.
        assert_eq!(Settings::parse("not json").accounts.len(), 0);
        assert!(bms::valid_base(&Settings::parse("{\"base_url\": \"nonsense\"}").base_url));
    }
}
