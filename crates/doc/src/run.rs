//! A run of a media lesson inside the editor ("Try It"): what the learner would do, and what the lesson would do in answer.
//!
//! It is the same rules as the published player's (`runtime.js`): triggers have an event, optional conditions and an action;
//! variables change; slides jump; layers show and hide; objects change state. The player is JavaScript and this is Rust, so each
//! rule exists twice and the two must be kept in step. What this does not run yet (timelines, animations, media, JavaScript,
//! the LMS) is not done silently: the run keeps a list of what was asked for and left out, for the editor to say.
use crate::*;
use std::collections::{HashMap, HashSet};

/// Triggers that start triggers (a variable changes, a state changes) go no deeper than this, as in the player.
const MAX_DEPTH: u8 = 20;

/// One video or audio clip while trying: where its clock is, and whether it is running. No sound or picture is made; the clock is what
/// triggers, cue points and "plays to the end" need.
#[derive(Clone, Debug, Default)]
pub struct Clip {
    /// How far along it is, in milliseconds.
    pub pos: f64,
    pub playing: bool,
    pub ended: bool,
    /// The cue points (by trigger id) that have been passed and not yet gone back behind.
    cues: HashSet<String>,
}

/// What running a script did: the variables it set (by name, in order), what it printed, and why it failed if it did.
#[derive(Clone, Debug, Default)]
pub struct ScriptOutcome {
    pub sets: Vec<(String, Value)>,
    pub log: Vec<String>,
    pub error: Option<String>,
}

/// Something that can run a lesson's JavaScript: given the code and every variable's name and value, it says what the script did. The
/// editor supplies one (this crate has no script engine), and a run without one leaves scripts out and says so.
pub type ScriptRunner = fn(&str, &[(String, Value)]) -> ScriptOutcome;

#[derive(Clone, Debug, Default)]
pub struct Run {
    /// Every variable's current value, by id.
    pub vars: HashMap<String, Value>,
    /// The slide being run (an index into `Project::slides`).
    pub slide: usize,
    /// The ids of the layers showing above the base layer.
    pub layers: Vec<String>,
    /// The state each object with states is in, when it is not in its starting one.
    pub states: HashMap<String, String>,
    /// Objects shown or hidden by a trigger, over what they started as.
    pub visible: HashMap<String, bool>,
    /// How long each running layer's timeline has played, in milliseconds (the base layer always runs; the others while they show).
    pub clock: HashMap<String, f64>,
    /// How far each layer's "timeline reaches" triggers have been looked at.
    reached: HashMap<String, f64>,
    /// How many of the base layer's click steps have been played, and when (base layer time).
    pub steps_done: u32,
    pub step_times: HashMap<u32, f64>,
    /// Whether the base layer's timeline has ended (its "timeline ends" triggers ran).
    ended: bool,
    /// Objects whose animations were played again by a trigger, and the time on their layer's clock when they were.
    pub replayed: HashMap<String, f64>,
    /// The clips that have been played, paused or sought.
    pub media: HashMap<String, Clip>,
    /// The order the slides play in, as slide numbers: question banks show only the questions drawn from them. Empty (a run built by
    /// hand) means every slide in order.
    pub seq: Vec<usize>,
    /// Where each slide is in `seq`, or -1 when it was left out of the draw.
    pub pos_of: Vec<i64>,
    /// Runs the lesson's scripts, when the editor gave this run one.
    pub scripts: Option<ScriptRunner>,
    /// What scripts have printed, most recent last.
    pub console: Vec<String>,
    script_errors: Vec<String>,
    /// How long each file lasts (by asset key), looked up once; `None` when its header does not say.
    lengths: HashMap<String, Option<f64>>,
    left_out: Vec<String>,
    depth: u8,
}

/// A value the way the player compares and prints it.
fn num(v: &Value) -> f64 {
    match v { Value::Num(n) => *n, Value::Bool(b) => *b as u8 as f64, Value::Text(t) => t.trim().parse().unwrap_or(0.0) }
}

/// A number as the player prints it: no ".0" on a whole number.
pub fn show_number(n: f64) -> String {
    if n.is_finite() && n == n.trunc() && n.abs() < 1e15 { format!("{}", n as i64) } else { format!("{n}") }
}

/// A value as text.
pub fn show_value(v: &Value) -> String {
    match v { Value::Bool(b) => b.to_string(), Value::Num(n) => show_number(*n), Value::Text(t) => t.clone() }
}

fn compare(a: &Value, op: Cmp, b: &Value) -> bool {
    use std::cmp::Ordering;
    let same_type = std::mem::discriminant(a) == std::mem::discriminant(b);
    let ord: Option<Ordering> = match (a, b) {
        (Value::Num(x), Value::Num(y)) => x.partial_cmp(y),
        (Value::Text(x), Value::Text(y)) => Some(x.cmp(y)),
        (Value::Bool(x), Value::Bool(y)) => Some(x.cmp(y)),
        _ => num(a).partial_cmp(&num(b)),
    };
    match op {
        Cmp::Eq => same_type && ord == Some(Ordering::Equal),
        Cmp::Ne => !(same_type && ord == Some(Ordering::Equal)),
        Cmp::Gt => ord == Some(Ordering::Greater),
        Cmp::Lt => ord == Some(Ordering::Less),
        Cmp::Ge => matches!(ord, Some(Ordering::Greater | Ordering::Equal)),
        Cmp::Le => matches!(ord, Some(Ordering::Less | Ordering::Equal)),
    }
}

/// How an object looks at one moment of its animations: see `Run::look`.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// 0 (not there) to 1 (fully there).
    pub alpha: f32,
    /// How far it has moved from where it sits, in slide units.
    pub dx: f32,
    pub dy: f32,
    /// How much bigger or smaller than its own size, about its center.
    pub scale: f32,
    /// How far it has turned clockwise from its own rotation, in degrees.
    pub rotate: f32,
    /// The parts of it that show, each as left, top, right and bottom in 0..1 of its box (more than one when it is cut in two).
    pub clip: Option<Vec<[f32; 4]>>,
}

impl Default for Look {
    fn default() -> Self { Look { alpha: 1.0, dx: 0.0, dy: 0.0, scale: 1.0, rotate: 0.0, clip: None } }
}

impl Look {
    /// Whether it looks as it does with no animation at all.
    pub fn is_plain(&self) -> bool { *self == Look::default() }

    fn then(&mut self, o: Look) {
        self.alpha *= o.alpha;
        self.dx += o.dx;
        self.dy += o.dy;
        self.scale *= o.scale;
        self.rotate += o.rotate;
        self.clip = match (self.clip.take(), o.clip) {
            // What shows through both is where each part of the one meets each part of the other.
            (Some(a), Some(b)) => Some(a.iter().flat_map(|x| b.iter().map(move |y| [x[0].max(y[0]), x[1].max(y[1]), x[2].min(y[2]), x[3].min(y[3])])).filter(|r| r[0] < r[2] && r[1] < r[3]).collect()),
            (a, None) => a,
            (None, b) => b,
        };
    }
}

fn ease_out(t: f32) -> f32 { 1.0 - (1.0 - t) * (1.0 - t) }
fn ease_in(t: f32) -> f32 { t * t }
fn ease_in_out(t: f32) -> f32 { t * t * (3.0 - 2.0 * t) }
fn unit(t: f64) -> f32 { t.clamp(0.0, 1.0) as f32 }

/// How an entrance effect looks `q` of the way in (0: not there, 1: there). An exit is the same run backwards. The wheel (a mask in the
/// player) is drawn as a fade.
fn effect(kind: EffectKind, q: f32) -> Look {
    let mut l = Look::default();
    match kind {
        EffectKind::Fade | EffectKind::Wheel => l.alpha = q,
        EffectKind::SlideLeft => { l.alpha = q; l.dx = -80.0 * (1.0 - q); }
        EffectKind::SlideRight => { l.alpha = q; l.dx = 80.0 * (1.0 - q); }
        EffectKind::SlideUp => { l.alpha = q; l.dy = -60.0 * (1.0 - q); }
        EffectKind::SlideDown => { l.alpha = q; l.dy = 60.0 * (1.0 - q); }
        EffectKind::Zoom => { l.alpha = q; l.scale = 0.6 + 0.4 * q; }
        EffectKind::Wipe => l.clip = Some(vec![[0.0, 0.0, q, 1.0]]),
        EffectKind::SpinQuarter | EffectKind::SpinHalf | EffectKind::SpinFull => {
            let deg = match kind { EffectKind::SpinQuarter => 90.0, EffectKind::SpinHalf => 180.0, _ => 360.0 };
            l.alpha = q; l.scale = 0.1 + 0.9 * q; l.rotate = -deg * (1.0 - q);
        }
        EffectKind::SplitVerticalOut => l.clip = Some(vec![[0.5 - 0.5 * q, 0.0, 0.5 + 0.5 * q, 1.0]]),
        EffectKind::SplitHorizontalOut => l.clip = Some(vec![[0.0, 0.5 - 0.5 * q, 1.0, 0.5 + 0.5 * q]]),
        // Closing in: the two edges grow toward the middle until none of it is left uncovered.
        EffectKind::SplitVerticalIn => l.clip = Some(vec![[0.0, 0.0, 0.5 * q, 1.0], [1.0 - 0.5 * q, 0.0, 1.0, 1.0]]),
        EffectKind::SplitHorizontalIn => l.clip = Some(vec![[0.0, 0.0, 1.0, 0.5 * q], [0.0, 1.0 - 0.5 * q, 1.0, 1.0]]),
    }
    l
}

/// The value `f` (0..1) of the way along a list of evenly spaced key values.
fn along(keys: &[f32], f: f32) -> f32 {
    let x = f.clamp(0.0, 1.0) * (keys.len() - 1) as f32;
    let i = (x.floor() as usize).min(keys.len() - 2);
    keys[i] + (keys[i + 1] - keys[i]) * (x - i as f32)
}

/// The points of a motion path, with a smooth curve through them when asked.
fn path_points(m: &MotionPath) -> Vec<(f32, f32)> {
    let p = &m.points;
    if !m.smooth || p.len() < 3 { return p.clone(); }
    let mut out = vec![p[0]];
    for i in 0..p.len() - 1 {
        let (p0, p1, p2, p3) = (p[i.saturating_sub(1)], p[i], p[i + 1], p[(i + 2).min(p.len() - 1)]);
        for k in 1..=12 {
            let t = k as f32 / 12.0;
            let (t2, t3) = (t * t, t * t * t);
            let f = |a: f32, b: f32, c: f32, d: f32| 0.5 * ((2.0 * b) + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (-a + 3.0 * b - 3.0 * c + d) * t3);
            out.push((f(p0.0, p1.0, p2.0, p3.0), f(p0.1, p1.1, p2.1, p3.1)));
        }
    }
    out
}

/// The order the slides play in: each question bank shows `draw` of its questions (all when 0), in their order or shuffled, in the places
/// its questions have among the slides. The same rules as the player's, with its own random draw.
fn play_order(p: &Project, seed: u64) -> (Vec<usize>, Vec<i64>) {
    let mut state = seed | 1;
    let mut next = move || { state ^= state << 13; state ^= state >> 7; state ^= state << 17; state };
    let is_question = |s: &Slide| matches!(s.kind, SlideKind::Question(_));
    let mut chosen: HashMap<&str, (Vec<usize>, usize)> = HashMap::new();
    for sc in p.scenes.iter().filter(|sc| sc.bank.is_some()) {
        let bank = sc.bank.as_ref().unwrap();
        let mut pool: Vec<usize> = p.slides.iter().enumerate().filter(|(_, s)| s.scene == sc.id && is_question(s)).map(|(i, _)| i).collect();
        let n = if bank.draw > 0 && (bank.draw as usize) < pool.len() { bank.draw as usize } else { pool.len() };
        for k in (1..pool.len()).rev() { let j = (next() % (k as u64 + 1)) as usize; pool.swap(k, j); }
        pool.truncate(n);
        if !bank.shuffle { pool.sort_unstable(); }
        chosen.insert(sc.id.as_str(), (pool, 0));
    }
    let mut seq = vec![];
    for (i, s) in p.slides.iter().enumerate() {
        if let Some((pick, k)) = chosen.get_mut(s.scene.as_str()) {
            if is_question(s) { if *k < pick.len() { seq.push(pick[*k]); *k += 1; } continue; }
        }
        seq.push(i);
    }
    let mut pos_of = vec![-1i64; p.slides.len()];
    for (pos, i) in seq.iter().enumerate() { pos_of[*i] = pos as i64; }
    (seq, pos_of)
}

impl Run {
    /// Starts a run at `slide`: every variable at its starting value, and the slide as it shows when the learner arrives.
    pub fn start(p: &Project, slide: usize) -> Run {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
        Run::start_with_seed(p, slide, seed)
    }

    /// The same, with the random draws of question banks fixed by `seed`.
    pub fn start_with_seed(p: &Project, slide: usize, seed: u64) -> Run {
        let mut r = Run { vars: p.variables.iter().map(|v| (v.id.clone(), v.initial.clone())).collect(), ..Run::default() };
        (r.seq, r.pos_of) = play_order(p, seed);
        r.enter(p, slide);
        r
    }

    /// The learner arrives at a slide: it is as it starts (no layers, objects in their starting states), then its start triggers run.
    pub fn enter(&mut self, p: &Project, slide: usize) {
        if slide >= p.slides.len() { return; }
        self.slide = slide;
        self.layers.clear();
        self.states.clear();
        self.visible.clear();
        self.clock.clear();
        self.reached.clear();
        self.step_times.clear();
        self.replayed.clear();
        self.media.clear();
        self.steps_done = 0;
        self.ended = false;
        if let Some(b) = p.slides[slide].layers.first() { self.start_layer(&b.id, 0.0); }
        self.run_where(p, |t| matches!(t.event, Event::SlideStart));
    }

    /// The scripts that failed since the last call, each as the message the engine gave.
    pub fn take_script_errors(&mut self) -> Vec<String> { std::mem::take(&mut self.script_errors) }

    /// What was asked for since the last call that this run does not do (each said once, in a few words).
    pub fn take_left_out(&mut self) -> Vec<String> { std::mem::take(&mut self.left_out) }

    /// What has been left out so far, without clearing it.
    pub fn take_left_out_peek(&self) -> &[String] { &self.left_out }

    fn slide<'a>(&self, p: &'a Project) -> Option<&'a Slide> { p.slides.get(self.slide) }

    fn skip(&mut self, what: &str) { if !self.left_out.iter().any(|s| s == what) { self.left_out.push(what.to_string()); } }

    /// Whether the trigger's conditions hold (none: yes). They are read left to right, each joined to what came before by "and" or "or".
    pub fn holds(&self, t: &Trigger) -> bool {
        let mut r = true;
        for (i, c) in t.conditions.iter().enumerate() {
            let v = self.vars.get(&c.variable).is_some_and(|cur| compare(cur, c.cmp, &c.value));
            r = if i == 0 { v } else if c.or_with_previous { r || v } else { r && v };
        }
        r
    }

    /// Runs the current slide's triggers that `pick` chooses, in order. Returns whether any of them ran (their conditions held).
    fn run_where(&mut self, p: &Project, pick: impl Fn(&Trigger) -> bool) -> bool {
        let Some(slide) = self.slide(p) else { return false };
        let list: Vec<Trigger> = slide.triggers.iter().filter(|t| pick(t)).cloned().collect();
        let mut ran = false;
        for t in &list {
            if self.holds(t) { self.run_one(p, t); ran = true; }
        }
        ran
    }

    /// Whether `layer` is showing (the base layer always is).
    fn layer_showing(&self, p: &Project, layer: &str) -> bool {
        self.slide(p).and_then(|s| s.layers.first()).is_some_and(|b| b.id == layer) || self.layers.iter().any(|l| l == layer)
    }

    /// Whether an object is on the screen: not hidden, and on a layer that is showing.
    fn on_screen(&self, p: &Project, id: &str) -> bool {
        let Some(s) = self.slide(p) else { return false };
        for l in &s.layers {
            if let Some(o) = l.objects.iter().find(|o| o.id == id) {
                return self.layer_showing(p, &l.id) && self.visible.get(id).copied().unwrap_or(!o.hidden);
            }
        }
        false
    }

    // ---- what the learner does -------------------------------------------------------------------------------

    /// A press on object `id`: a button changes state as it would (a tab in a set is selected, a visited one marked), then its click triggers run.
    pub fn click(&mut self, p: &Project, id: &str) {
        let owners = self.click_owners(p, id);
        if self.slide(p).into_iter().flat_map(|s| s.layers.iter().flat_map(|l| l.objects.iter())).any(|o| o.id == id && o.check.is_some()) { self.press_check(p, id); } else { self.press_state(p, id); }
        self.toggle_clip(p, id);
        self.run_where(p, |t| matches!(t.event, Event::Click) && matches!(&t.owner, Owner::Object(o) if owners.iter().any(|x| x == o)));
    }

    /// A double press on object `id`.
    pub fn double_click(&mut self, p: &Project, id: &str) {
        let owners = self.click_owners(p, id);
        self.run_where(p, |t| matches!(t.event, Event::DoubleClick) && matches!(&t.owner, Owner::Object(o) if owners.iter().any(|x| x == o)));
    }

    /// A press on one part of a group is a press on all of it: every member's click triggers run.
    fn click_owners(&self, p: &Project, id: &str) -> Vec<String> {
        let Some(s) = self.slide(p) else { return vec![id.to_string()] };
        let objects: Vec<&Object> = s.layers.iter().flat_map(|l| l.objects.iter()).collect();
        match objects.iter().find(|o| o.id == id).and_then(|o| o.group.clone()) {
            Some(g) => objects.iter().filter(|o| o.group.as_deref() == Some(g.as_str())).map(|o| o.id.clone()).collect(),
            None => vec![id.to_string()],
        }
    }

    /// The pointer enters or leaves an object (its Hover and Mouse Leave triggers).
    pub fn hover(&mut self, p: &Project, id: &str, enters: bool) {
        self.run_where(p, |t| (if enters { matches!(t.event, Event::Hover) } else { matches!(t.event, Event::MouseLeave) }) && matches!(&t.owner, Owner::Object(o) if o == id));
    }

    /// A key is pressed: triggers on it run when their owner is on the screen.
    pub fn key(&mut self, p: &Project, key: &str) {
        let Some(slide) = self.slide(p) else { return };
        let ids: Vec<Trigger> = slide.triggers.iter().filter(|t| matches!(&t.event, Event::KeyPress(k) if k.eq_ignore_ascii_case(key))).cloned().collect();
        for t in ids {
            let seen = match &t.owner { Owner::Slide => true, Owner::Layer(l) => self.layer_showing(p, l), Owner::Object(o) => self.on_screen(p, o) };
            if seen && self.holds(&t) { self.run_one(p, &t); }
        }
    }

    /// The player's Next button. A trigger on it replaces the move to the next slide; true when one ran, so nothing else should happen.
    pub fn next_button(&mut self, p: &Project) -> bool {
        // Waiting animation steps play before the player moves on.
        if self.run_step(p) { return true; }
        let ran = self.run_where(p, |t| matches!(t.event, Event::NextButton));
        if !ran { self.step(p, 1); }
        ran
    }

    /// The player's Previous button (see `next_button`).
    pub fn previous_button(&mut self, p: &Project) -> bool {
        let ran = self.run_where(p, |t| matches!(t.event, Event::PreviousButton));
        if !ran { self.step(p, -1); }
        ran
    }

    /// Whether there is a slide after (or before) this one.
    pub fn can_step(&self, p: &Project, by: i32) -> bool { self.step_to(p, by).is_some() }

    /// The slide `by` places on in the play order, if there is one.
    fn step_to(&self, p: &Project, by: i32) -> Option<usize> {
        if self.seq.is_empty() {
            let to = self.slide as i32 + by;
            return (to >= 0 && (to as usize) < p.slides.len()).then_some(to as usize);
        }
        let at = self.pos_of.get(self.slide).copied().unwrap_or(-1) + by as i64;
        (at >= 0 && (at as usize) < self.seq.len()).then(|| self.seq[at as usize])
    }

    /// Whether the player's Next (or Previous) button would do something here: a slide to move to, or a trigger on the button.
    pub fn can_press(&self, p: &Project, next: bool) -> bool {
        self.can_step(p, if next { 1 } else { -1 })
            || self.slide(p).is_some_and(|s| s.triggers.iter().any(|t| if next { matches!(t.event, Event::NextButton) } else { matches!(t.event, Event::PreviousButton) }))
    }

    fn step(&mut self, p: &Project, by: i32) {
        if let Some(to) = self.step_to(p, by) { self.enter(p, to); }
    }

    // ---- media: video and audio clocks (no sound or picture) ---------------------------------------------------

    fn is_media(&self, p: &Project, id: &str) -> bool {
        self.slide(p).into_iter().flat_map(|s| s.layers.iter().flat_map(|l| l.objects.iter())).any(|o| o.id == id && matches!(o.kind, Kind::Video | Kind::Audio))
    }

    /// How long the clip of a video or audio object lasts, when its file says.
    pub fn clip_len(&mut self, p: &Project, id: &str) -> Option<f64> {
        let key = self.slide(p)?.layers.iter().flat_map(|l| l.objects.iter()).find(|o| o.id == id && matches!(o.kind, Kind::Video | Kind::Audio))?.asset.clone()?;
        if let Some(l) = self.lengths.get(&key) { return *l; }
        let len = p.assets.get(&key).and_then(|a| crate::media::duration_ms(&a.bytes)).map(|n| n as f64);
        self.lengths.insert(key, len);
        len
    }

    /// Where a clip is, and whether it is running, when anything has played it.
    pub fn clip(&self, id: &str) -> Option<&Clip> { self.media.get(id) }

    fn play_clip(&mut self, p: &Project, id: &str) {
        if !self.is_media(p, id) { return; }
        let len = self.clip_len(p, id);
        let c = self.media.entry(id.to_string()).or_default();
        // Playing a clip that has finished plays it from the start.
        if c.ended || len.is_some_and(|l| c.pos >= l) { c.pos = 0.0; c.ended = false; c.cues.clear(); }
        c.playing = true;
    }

    fn pause_layer_media(&mut self, p: &Project, layer: &str) {
        let ids: Vec<String> = self.slide(p).and_then(|s| s.layers.iter().find(|l| l.id == layer)).map(|l| l.objects.iter().map(|o| o.id.clone()).collect()).unwrap_or_default();
        for id in ids { if let Some(c) = self.media.get_mut(&id) { c.playing = false; } }
    }

    /// Pressing a clip works its controls: audio with controls, and video when the player has a play button, play and pause it.
    fn toggle_clip(&mut self, p: &Project, id: &str) {
        let Some(o) = self.slide(p).into_iter().flat_map(|s| s.layers.iter().flat_map(|l| l.objects.iter())).find(|o| o.id == id) else { return };
        let controlled = match o.kind { Kind::Audio => o.media.controls, Kind::Video => p.player.controls.play_pause, _ => false };
        if !controlled { return; }
        if self.media.get(id).is_some_and(|c| c.playing) { if let Some(c) = self.media.get_mut(id) { c.playing = false; } } else { self.play_clip(p, id); }
    }

    /// Cue points: "media reaches" runs once each time playback passes the time, and again after going back behind it.
    fn cue_check(&mut self, p: &Project, id: &str) {
        let Some(c) = self.media.get(id) else { return };
        let pos = c.pos;
        let cues: Vec<Trigger> = self.slide(p).map(|s| s.triggers.iter().filter(|t| matches!(&t.owner, Owner::Object(o) if o == id) && matches!(t.event, Event::MediaReaches(_))).cloned().collect()).unwrap_or_default();
        for t in cues {
            let Event::MediaReaches(at) = t.event else { continue };
            let at = at as f64;
            let fired = self.media.get(id).is_some_and(|c| c.cues.contains(&t.id));
            if pos >= at && !fired {
                if let Some(c) = self.media.get_mut(id) { c.cues.insert(t.id.clone()); }
                if self.holds(&t) { self.run_one(p, &t); }
            } else if pos < at - 250.0 && fired {
                if let Some(c) = self.media.get_mut(id) { c.cues.remove(&t.id); }
            }
        }
    }

    /// The running clips move on by `ms`: cue points are passed, and a clip that gets to its end stops (or goes round again when it loops).
    fn advance_media(&mut self, p: &Project, ms: f64) {
        let playing: Vec<String> = self.media.iter().filter(|(_, c)| c.playing).map(|(id, _)| id.clone()).collect();
        for id in playing {
            let len = self.clip_len(p, &id);
            let looped = self.slide(p).into_iter().flat_map(|s| s.layers.iter().flat_map(|l| l.objects.iter())).find(|o| o.id == id).is_some_and(|o| o.media.looped);
            let Some(c) = self.media.get_mut(&id) else { continue };
            c.pos += ms;
            let mut ended = false;
            if let Some(l) = len {
                if c.pos >= l {
                    if looped && l > 0.0 { c.pos %= l; c.cues.retain(|_| false); } else { c.pos = l; c.playing = false; c.ended = true; ended = true; }
                }
            }
            self.cue_check(p, &id);
            if ended {
                if let Some(c) = self.media.get_mut(&id) { c.cues.clear(); }
                self.run_where(p, |t| matches!(t.event, Event::MediaEnded) && matches!(&t.owner, Owner::Object(o) if *o == id));
            }
        }
    }

    // ---- time: the layers' timelines, click steps and what hangs on them ---------------------------------

    fn start_layer(&mut self, id: &str, from: f64) {
        self.clock.insert(id.to_string(), from);
        // Triggers at a time already past are not run; one at exactly zero runs when the timeline starts.
        self.reached.insert(id.to_string(), if from == 0.0 { -1.0 } else { from });
    }

    /// The layer an object is on.
    fn layer_of(&self, p: &Project, object: &str) -> Option<String> {
        self.slide(p)?.layers.iter().find(|l| l.objects.iter().any(|o| o.id == object)).map(|l| l.id.clone())
    }

    /// Moves a layer's timeline to `ms` (an empty target is the layer the trigger sits on). A layer that is not showing is left as it is.
    fn seek(&mut self, p: &Project, target: &str, owner: &Owner, ms: u32) {
        let id = if !target.is_empty() { target.to_string() } else {
            match owner {
                Owner::Layer(l) => l.clone(),
                Owner::Object(o) => self.layer_of(p, o).unwrap_or_default(),
                Owner::Slide => self.slide(p).and_then(|s| s.layers.first()).map(|l| l.id.clone()).unwrap_or_default(),
            }
        };
        if self.clock.contains_key(&id) {
            self.start_layer(&id, ms as f64);
            if self.slide(p).and_then(|s| s.layers.first()).is_some_and(|b| b.id == id) { self.ended = false; }
        } else if self.is_media(p, &id) {
            let c = self.media.entry(id.clone()).or_default();
            c.pos = ms as f64;
            c.ended = false;
            self.cue_check(p, &id);
        }
    }

    /// The timeline moves on by `ms`: "timeline reaches" triggers run, and the end of the slide's timeline runs the slide's end
    /// triggers, or moves on to the next slide when the slide does that by itself.
    pub fn advance(&mut self, p: &Project, ms: f64) {
        let Some(slide) = self.slide(p) else { return };
        let here = slide.id.clone();
        let base = slide.layers.first().map(|l| l.id.clone()).unwrap_or_default();
        let total = slide.layers.first().and_then(|l| l.duration_ms).unwrap_or(0) as f64;
        let auto = slide.auto_advance;
        let order: Vec<String> = std::iter::once(base.clone()).chain(self.layers.iter().cloned()).collect();
        self.advance_media(p, ms);
        for id in order {
            if self.slide(p).map(|s| s.id.as_str()) != Some(here.as_str()) { return; }   // a trigger moved on to another slide
            let Some(now) = self.clock.get(&id).copied() else { continue };
            let (from, to) = (self.reached.get(&id).copied().unwrap_or(-1.0), now + ms);
            self.clock.insert(id.clone(), to);
            self.reached.insert(id.clone(), to);
            // Media set to start by itself starts when its turn on this layer's timeline comes.
            let autos: Vec<String> = self.slide(p).and_then(|s| s.layers.iter().find(|l| l.id == id)).map(|l| l.objects.iter()
                .filter(|o| matches!(o.kind, Kind::Video | Kind::Audio) && o.media.autoplay)
                .filter(|o| { let st = o.timing.map_or(0.0, |t| t.start_ms as f64); st > from && st <= to })
                .map(|o| o.id.clone()).collect()).unwrap_or_default();
            for o in autos { self.play_clip(p, &o); }
            let is_base = id == base;
            let due: Vec<Trigger> = self.slide(p).map(|s| s.triggers.iter().filter(|t| {
                matches!(&t.event, Event::TimelineReaches(at) if { let at = *at as f64; at > from && at <= to })
                    && if is_base { matches!(t.owner, Owner::Slide) } else { matches!(&t.owner, Owner::Layer(l) if *l == id) }
            }).cloned().collect()).unwrap_or_default();
            let mut due = due;
            due.sort_by_key(|t| if let Event::TimelineReaches(at) = t.event { at } else { 0 });
            for t in due {
                if self.slide(p).map(|s| s.id.as_str()) != Some(here.as_str()) { return; }
                if self.holds(&t) { self.run_one(p, &t); }
            }
            if is_base && total > 0.0 && !self.ended && self.clock.get(&id).copied().unwrap_or(0.0) >= total && self.slide(p).map(|s| s.id.as_str()) == Some(here.as_str()) {
                self.ended = true;
                let ran = self.run_where(p, |t| matches!(t.event, Event::SlideEnd));
                if !ran && auto && self.pending_steps(p) == 0 { self.step(p, 1); }
            }
        }
    }

    /// The base layer's click numbers, in order.
    fn step_order(&self, p: &Project) -> Vec<u32> {
        let mut v: Vec<u32> = self.slide(p).and_then(|s| s.layers.first()).into_iter().flat_map(|l| l.objects.iter())
            .flat_map(|o| [o.click_steps.entrance, o.click_steps.emphasis, o.click_steps.motion, o.click_steps.exit]).filter(|n| *n > 0).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// How many clicks are still waited for before the slide has shown everything.
    pub fn pending_steps(&self, p: &Project) -> usize { self.step_order(p).len().saturating_sub(self.steps_done as usize) }

    /// A click on the slide (or Space, the right arrow): plays the effects numbered for the next click. False when none waits.
    pub fn run_step(&mut self, p: &Project) -> bool {
        let order = self.step_order(p);
        let Some(&n) = order.get(self.steps_done as usize) else { return false };
        self.steps_done += 1;
        let base = self.slide(p).and_then(|s| s.layers.first()).map(|l| l.id.clone()).unwrap_or_default();
        let now = self.clock.get(&base).copied().unwrap_or(0.0);
        self.step_times.insert(n, now);
        let hit: Vec<String> = self.slide(p).and_then(|s| s.layers.first()).into_iter().flat_map(|l| l.objects.iter())
            .filter(|o| o.click_steps.emphasis == n || o.click_steps.motion == n).map(|o| o.id.clone()).collect();
        for o in hit { self.replayed.insert(o, now); }
        true
    }

    /// Whether an object is on the screen as far as its place on the timeline goes: it has come, and it has not gone.
    pub fn on_timeline(&self, p: &Project, o: &Object) -> bool {
        let Some(slide) = self.slide(p) else { return true };
        let Some(layer) = slide.layers.iter().find(|l| l.objects.iter().any(|x| x.id == o.id)) else { return true };
        let now = self.clock.get(&layer.id).copied().unwrap_or(0.0);
        let base = slide.layers.first().is_some_and(|b| b.id == layer.id);
        let total = layer.duration_ms.unwrap_or(0) as f64;
        let (start, dur) = o.timing.map_or((0.0, None), |t| (t.start_ms as f64, t.dur_ms.map(|d| d as f64)));
        let mut end = dur.map(|d| start + d);
        if end.is_none() && o.exit.is_some() && total > 0.0 { end = Some(total); }
        // An effect that waits for a click only exists on the base layer.
        let by_click_in = base && o.click_steps.entrance > 0;
        let by_click_out = base && o.click_steps.exit > 0;
        if by_click_in { if self.steps_done < o.click_steps.entrance { return false; } }
        else if now < start { return false; }
        if by_click_out {
            if self.steps_done >= o.click_steps.exit {
                let at = self.step_times.get(&o.click_steps.exit).copied().unwrap_or(0.0);
                let after = o.exit.map_or(0.0, |e| (e.delay_ms + e.duration_ms) as f64);
                if now >= at + after { return false; }
            }
        } else if let Some(e) = end { if now >= e { return false; } }
        true
    }

    /// How an object looks now: where its entrance, its exit, its emphasis and its motion path have got to.
    pub fn look(&self, p: &Project, o: &Object) -> Look {
        let mut look = Look::default();
        let Some(slide) = self.slide(p) else { return look };
        let Some(layer) = slide.layers.iter().find(|l| l.objects.iter().any(|x| x.id == o.id)) else { return look };
        let now = self.clock.get(&layer.id).copied().unwrap_or(0.0);
        let base = slide.layers.first().is_some_and(|b| b.id == layer.id);
        let total = layer.duration_ms.unwrap_or(0) as f64;
        let (start, dur) = o.timing.map_or((0.0, None), |t| (t.start_ms as f64, t.dur_ms.map(|d| d as f64)));
        let mut end = dur.map(|d| start + d);
        if end.is_none() && o.exit.is_some() && total > 0.0 { end = Some(total); }
        let click = |n: u32| -> Option<f64> { if base && n > 0 { Some(self.step_times.get(&n).copied().unwrap_or(f64::INFINITY)) } else { None } };
        // When it came in: its click, or its start on the timeline.
        let appear = click(o.click_steps.entrance).unwrap_or(start);
        if let Some(en) = o.entrance {
            let e = now - appear - en.delay_ms as f64;
            let q = if en.duration_ms == 0 { 1.0 } else { unit(e / en.duration_ms as f64) };
            let linear = matches!(en.kind, EffectKind::SpinQuarter | EffectKind::SpinHalf | EffectKind::SpinFull | EffectKind::Wheel | EffectKind::SplitVerticalOut | EffectKind::SplitVerticalIn | EffectKind::SplitHorizontalOut | EffectKind::SplitHorizontalIn);
            look.then(effect(en.kind, if linear { q } else { ease_out(q) }));
        }
        if let Some(ex) = o.exit {
            let from = match click(o.click_steps.exit) { Some(at) => at + ex.delay_ms as f64, None => end.map_or(f64::INFINITY, |e| e - ex.duration_ms as f64) };
            if now >= from {
                let q = if ex.duration_ms == 0 { 1.0 } else { unit((now - from) / ex.duration_ms as f64) };
                let linear = matches!(ex.kind, EffectKind::SpinQuarter | EffectKind::SpinHalf | EffectKind::SpinFull | EffectKind::Wheel | EffectKind::SplitVerticalOut | EffectKind::SplitVerticalIn | EffectKind::SplitHorizontalOut | EffectKind::SplitHorizontalIn);
                look.then(effect(ex.kind, 1.0 - if linear { q } else { ease_in(q) }));
            }
        }
        // Emphasis and motion start with the object (after their own delay), on their click, or now when a trigger plays them again.
        let begins = |delay: u32, n: u32| -> f64 {
            if let Some(at) = self.replayed.get(&o.id) { return *at; }
            match click(n) { Some(at) => at + delay as f64, None => appear + delay as f64 }
        };
        if let Some(em) = o.emphasis {
            let e = now - begins(em.delay_ms, o.click_steps.emphasis);
            if e >= 0.0 && em.duration_ms > 0 {
                let cycles = e / em.duration_ms as f64;
                let done = em.repeat > 0 && cycles >= em.repeat as f64;
                let f = if done { 1.0 } else { ease_in_out(cycles.fract() as f32) };
                let mut l = Look::default();
                match em.kind {
                    EmphasisKind::Pulse => l.scale = along(&[1.0, 1.12, 1.0], f),
                    EmphasisKind::Grow => l.scale = along(&[1.0, 1.3], f),
                    EmphasisKind::Shake => l.dx = along(&[0.0, -14.0, 14.0, -14.0, 14.0, 0.0], f),
                    EmphasisKind::Flash => l.alpha = along(&[1.0, 0.15, 1.0], f),
                    EmphasisKind::Bounce => l.dy = along(&[0.0, -40.0, 0.0], f),
                    EmphasisKind::Spin => l.rotate = 360.0 * f,
                    EmphasisKind::Swing => l.rotate = along(&[0.0, -14.0, 14.0, 0.0], f),
                }
                // Only the one that stays (Grow) holds its last frame; the rest go back to rest.
                if !(done && em.kind != EmphasisKind::Grow) { look.then(l); }
            }
        }
        if let Some(m) = &o.motion {
            let pts = path_points(m);
            let e = now - begins(m.delay_ms, o.click_steps.motion);
            if e >= 0.0 && pts.len() >= 2 && m.duration_ms > 0 {
                let mut cum = vec![0.0f32];
                for w in pts.windows(2) { cum.push(cum.last().unwrap() + ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt()); }
                let total_len = *cum.last().unwrap();
                if total_len > 0.0 {
                    let at = ease_in_out(unit(e / m.duration_ms as f64)) * total_len;
                    let i = cum.iter().rposition(|c| *c <= at).unwrap_or(0).min(pts.len() - 2);
                    let seg = (cum[i + 1] - cum[i]).max(1e-6);
                    let k = ((at - cum[i]) / seg).clamp(0.0, 1.0);
                    look.then(Look { dx: pts[i].0 + (pts[i + 1].0 - pts[i].0) * k, dy: pts[i].1 + (pts[i + 1].1 - pts[i].1) * k, ..Look::default() });
                }
            }
        }
        // A clip that shows all of it is no clip.
        if look.clip.as_ref().is_some_and(|c| c.iter().any(|c| c[0] <= 0.0 && c[1] <= 0.0 && c[2] >= 1.0 && c[3] >= 1.0)) { look.clip = None; }
        // Two strips that have met in the middle are all of it.
        if let Some(c) = &look.clip { if c.len() == 2 && c.iter().map(|r| (r[2] - r[0]) * (r[3] - r[1])).sum::<f32>() >= 0.999 { look.clip = None; } }
        look
    }

    /// Whether anything is still going to change by itself: a timeline running toward its end, or an object whose turn has not come.
    pub fn busy(&self, p: &Project) -> bool {
        let Some(slide) = self.slide(p) else { return false };
        if self.media.values().any(|c| c.playing) { return true; }
        for l in slide.layers.iter().filter(|l| self.clock.contains_key(&l.id)) {
            let now = self.clock.get(&l.id).copied().unwrap_or(0.0);
            if l.duration_ms.is_some_and(|d| (d as f64) > now) { return true; }
            for o in &l.objects {
                let start = o.timing.map_or(0.0, |t| t.start_ms as f64);
                let end = o.timing.and_then(|t| t.dur_ms.map(|d| (t.start_ms + d) as f64)).unwrap_or(0.0);
                let fx = o.entrance.map_or(0.0, |e| (e.delay_ms + e.duration_ms) as f64).max(o.exit.map_or(0.0, |e| (e.delay_ms + e.duration_ms) as f64)).max(o.emphasis.map_or(0.0, |e| (e.delay_ms + e.duration_ms) as f64)).max(o.motion.as_ref().map_or(0.0, |m| (m.delay_ms + m.duration_ms) as f64));
                if now < start.max(end) + fx { return true; }
                if o.emphasis.is_some_and(|e| e.repeat == 0) { return true; }
            }
            for t in &slide.triggers { if matches!(&t.event, Event::TimelineReaches(at) if (*at as f64) > now) { return true; } }
        }
        false
    }

    // ---- what the lesson does ------------------------------------------------------------------------------

    /// Changes a variable, and runs the triggers that are waiting for it to change.
    pub fn set_var(&mut self, p: &Project, id: &str, value: Value) {
        if self.vars.get(id) == Some(&value) { return; }
        self.vars.insert(id.to_string(), value);
        if self.depth > MAX_DEPTH { return; }
        self.depth += 1;
        self.run_where(p, |t| matches!(&t.event, Event::VariableChanged(v) if v == id));
        self.depth -= 1;
    }

    /// Puts an object in a state, and runs the triggers that are waiting for that.
    fn set_state(&mut self, p: &Project, id: &str, state: &str) {
        let Some(o) = self.slide(p).into_iter().flat_map(|s| s.layers.iter().flat_map(|l| l.objects.iter())).find(|o| o.id == id) else { return };
        let now = self.states.get(id).map(String::as_str).unwrap_or(o.initial_state.as_str());
        if now == state { return; }
        if state == o.initial_state { self.states.remove(id); } else { self.states.insert(id.to_string(), state.to_string()); }
        if self.depth > MAX_DEPTH { return; }
        self.depth += 1;
        let (id, state) = (id.to_string(), state.to_string());
        self.run_where(p, |t| matches!(&t.event, Event::StateChanged(o, s) if *o == id && (s.is_empty() || *s == state)));
        self.depth -= 1;
    }

    /// A button's own change when pressed: a tab of a set is selected and the rest of the set put back; one with a Visited state is marked.
    fn press_state(&mut self, p: &Project, id: &str) {
        let Some(slide) = self.slide(p) else { return };
        let all: Vec<&Object> = slide.layers.iter().flat_map(|l| l.objects.iter()).collect();
        let Some(o) = all.iter().find(|o| o.id == id) else { return };
        let has = |n: &str| o.states.iter().any(|s| s.name == n);
        let current = self.states.get(id).map(String::as_str).unwrap_or(o.initial_state.as_str()).to_string();
        if current == "Disabled" { return; }
        if let (Some(set), true) = (o.button_set.as_deref(), has("Selected")) {
            let others: Vec<(String, String)> = all.iter().filter(|x| x.id != id && x.button_set.as_deref() == Some(set)).filter(|x| self.states.get(&x.id).is_some_and(|s| s == "Selected")).map(|x| (x.id.clone(), x.initial_state.clone())).collect();
            for (other, back) in others { self.set_state(p, &other, &back); }
            self.set_state(p, id, "Selected");
        } else if has("Visited") && (current == "Normal" || current == o.initial_state) {
            self.set_state(p, id, "Visited");
        }
    }

    /// A check box is ticked and unticked by pressing it; a radio button is chosen (never unchosen) and clears the others of its group.
    fn press_check(&mut self, p: &Project, id: &str) {
        let Some(slide) = self.slide(p) else { return };
        let all: Vec<&Object> = slide.layers.iter().flat_map(|l| l.objects.iter()).collect();
        let Some(o) = all.iter().find(|o| o.id == id) else { return };
        let Some(ck) = &o.check else { return };
        let now = self.states.get(id).cloned().unwrap_or_else(|| if o.initial_state.is_empty() { "Normal".into() } else { o.initial_state.clone() });
        if now == "Disabled" { return; }
        let Some(group) = ck.radio.clone() else {
            self.set_state(p, id, if now == "Selected" { "Normal" } else { "Selected" });
            return;
        };
        let others: Vec<String> = all.iter().filter(|x| x.id != id && x.check.as_ref().is_some_and(|c| c.radio.as_deref() == Some(group.as_str()))).filter(|x| self.state_of(x) == "Selected").map(|x| x.id.clone()).collect();
        for other in others { self.set_state(p, &other, "Normal"); }
        self.set_state(p, id, "Selected");
    }

    /// The state an object is in: where a trigger or a press left it, else the one it starts in.
    pub fn state_of(&self, o: &Object) -> String {
        self.states.get(&o.id).cloned().unwrap_or_else(|| if o.initial_state.is_empty() { "Normal".into() } else { o.initial_state.clone() })
    }

    // ---- controls: sliders, dials and entry fields set variables ----------------------------------------------

    /// The variable, range and step of a slider or dial, or the variable of an entry field.
    fn control(&self, p: &Project, id: &str) -> Option<(String, f32, f32, f32)> {
        let o = self.slide(p)?.layers.iter().flat_map(|l| l.objects.iter()).find(|o| o.id == id)?;
        if let Kind::Slider(sl) = &o.kind { return Some((sl.variable.clone(), sl.min, sl.max, sl.step)); }
        if let Some(d) = &o.dial { return Some((d.variable.clone(), d.min, d.max, d.step)); }
        if let Kind::Input(f) = &o.kind { return Some((f.variable.clone(), f.min, f.max, f.step)); }
        None
    }

    /// The number a slider or a dial stands at: its variable's value, else its lowest.
    pub fn control_value(&self, p: &Project, id: &str) -> Option<f32> {
        let (var, min, ..) = self.control(p, id)?;
        match self.vars.get(&var) { Some(Value::Num(n)) if n.is_finite() => Some(*n as f32), Some(_) | None => Some(min) }
    }

    /// Sets a slider's or a dial's number, kept to its range and its step (it does nothing without a variable to set).
    pub fn set_control(&mut self, p: &Project, id: &str, value: f32) {
        let Some((var, min, max, step)) = self.control(p, id) else { return };
        if !self.vars.contains_key(&var) { return; }
        self.set_var(p, &var, Value::Num(snap_value(min, max, step, value) as f64));
    }

    /// What is typed into an entry field goes to its variable (a number field takes it once it reads as a number).
    pub fn type_text(&mut self, p: &Project, id: &str, text: &str) {
        let Some(o) = self.slide(p).and_then(|s| s.layers.iter().flat_map(|l| l.objects.iter()).find(|o| o.id == id)) else { return };
        let Kind::Input(f) = &o.kind else { return };
        if !self.vars.contains_key(&f.variable) { return; }
        let var = f.variable.clone();
        if f.numeric { if let Ok(n) = text.trim().parse::<f64>() { if n.is_finite() { self.set_var(p, &var, Value::Num(n)); } } }
        else { self.set_var(p, &var, Value::Text(text.to_string())); }
    }

    fn show_layer(&mut self, p: &Project, id: &str) {
        let Some(slide) = self.slide(p) else { return };
        let Some(l) = slide.layers.iter().skip(1).find(|l| l.id == id) else { return };
        if self.layers.iter().any(|x| x == id) { return; }
        if l.hide_others { let gone: Vec<String> = std::mem::take(&mut self.layers); for g in gone { self.clock.remove(&g); self.reached.remove(&g); self.pause_layer_media(p, &g); self.reset_layer(p, &g); } }
        self.layers.push(id.to_string());
        self.start_layer(id, 0.0);
        let id = id.to_string();
        self.run_where(p, |t| matches!(t.event, Event::LayerStart) && matches!(&t.owner, Owner::Layer(l) if *l == id));
    }

    fn hide_layer(&mut self, p: &Project, id: &str) {
        if !self.layers.iter().any(|x| x == id) { return; }
        self.layers.retain(|x| x != id);
        self.clock.remove(id);
        self.reached.remove(id);
        self.pause_layer_media(p, id);
        self.reset_layer(p, id);
    }

    /// Objects return to their starting state when their layer is hidden.
    fn reset_layer(&mut self, p: &Project, id: &str) {
        let Some(l) = self.slide(p).and_then(|s| s.layers.iter().find(|l| l.id == id)) else { return };
        for o in &l.objects { self.states.remove(&o.id); }
    }

    fn run_one(&mut self, p: &Project, t: &Trigger) {
        match &t.action {
            Action::ShowLayer(l) => self.show_layer(p, l),
            Action::HideLayer(l) => self.hide_layer(p, l),
            Action::SetVariable { variable, value } => self.set_var(p, variable, value.clone()),
            Action::AdjustVariable { variable, op, value } => {
                let cur = self.vars.get(variable).cloned();
                let next = if *op == AdjustOp::Append {
                    Value::Text(format!("{}{}", cur.as_ref().map(show_value).unwrap_or_default(), show_value(value)))
                } else {
                    let (x, y) = (cur.as_ref().map(num).unwrap_or(0.0), num(value));
                    Value::Num(match op { AdjustOp::Add => x + y, AdjustOp::Subtract => x - y, AdjustOp::Multiply => x * y, _ => if y == 0.0 { x } else { x / y } })
                };
                self.set_var(p, variable, next);
            }
            Action::SetObjectState { object, state } => self.set_state(p, object, state),
            Action::ShowObject(o) => { self.visible.insert(o.clone(), true); }
            Action::HideObject(o) => { self.visible.insert(o.clone(), false); }
            // A slide left out of a question bank's draw cannot be gone to (the player says the same).
            Action::JumpToSlide(id) => { if let Some(i) = p.slides.iter().position(|s| s.id == *id) { if i != self.slide && (self.seq.is_empty() || self.pos_of.get(i).is_some_and(|n| *n >= 0)) { self.enter(p, i); } } }
            Action::NextSlide => self.step(p, 1),
            Action::PreviousSlide => self.step(p, -1),
            Action::RestartCourse => { let scripts = self.scripts; *self = Run::start(p, 0); self.scripts = scripts; }
            Action::RunJavaScript(code) => match self.scripts {
                Some(run) => {
                    let vars: Vec<(String, Value)> = p.variables.iter().filter_map(|v| self.vars.get(&v.id).map(|x| (v.name.clone(), x.clone()))).collect();
                    let out = run(code, &vars);
                    // What it set goes in as it would from the player: through the variable, so what waits for the change runs.
                    for (name, value) in out.sets { if let Some(id) = p.variables.iter().find(|v| v.name == name).map(|v| v.id.clone()) { self.set_var(p, &id, value); } }
                    self.console.extend(out.log);
                    let over = self.console.len().saturating_sub(200);
                    self.console.drain(..over);
                    if let Some(e) = out.error { self.script_errors.push(e); }
                }
                None => self.skip("runs JavaScript"),
            },
            Action::SeekTimeline { target, ms } => self.seek(p, target, &t.owner, *ms),
            Action::PlayAnimation(o) => { if let Some(l) = self.layer_of(p, o) { let now = self.clock.get(&l).copied().unwrap_or(0.0); self.replayed.insert(o.clone(), now); } }
            Action::PlayMedia(o) => self.play_clip(p, o),
            Action::PauseMedia(o) => { if let Some(c) = self.media.get_mut(o) { c.playing = false; } }
            Action::StopMedia(o) => { if self.is_media(p, o) { let c = self.media.entry(o.clone()).or_default(); c.playing = false; c.pos = 0.0; c.ended = false; c.cues.clear(); } }
            Action::CompleteCourse => self.skip("completes the course in an LMS"),
            Action::ExitCourse => self.skip("exits the course"),
            Action::OpenUrl(_) => self.skip("opens a web page"),
            Action::Unsupported(_) => self.skip("does something this version cannot run yet"),
        }
    }

    // ---- what the author sees --------------------------------------------------------------------------------

    /// `text` with each `%Name%` replaced by that variable's value.
    pub fn fill(&self, p: &Project, text: &str) -> String {
        let chars: Vec<char> = text.chars().collect();
        let spans = variables::placeholder_spans(&chars);
        if spans.is_empty() { return text.to_string(); }
        let mut out = String::new();
        let mut at = 0;
        for (a, b) in spans {
            out.extend(&chars[at..a]);
            let name: String = chars[a + 1..b - 1].iter().collect();
            match p.variables.iter().find(|v| v.name == name).and_then(|v| self.vars.get(&v.id)) {
                Some(v) => out.push_str(&show_value(v)),
                None => out.extend(&chars[a..b]),
            }
            at = b;
        }
        out.extend(&chars[at..]);
        out
    }

    /// Base-layer objects that the showing layers hide ("hide objects on base layer").
    pub fn hidden_by_layers(&self, p: &Project) -> Vec<String> {
        self.slide(p).and_then(|s| s.layers.first()).map(|b| b.objects.iter().filter(|o| o.hide_on_layers.iter().any(|l| self.layers.contains(l))).map(|o| o.id.clone()).collect()).unwrap_or_default()
    }

    /// Whether an object is drawn: not hidden (by its own setting or a trigger) and not under a layer that hides it.
    pub fn is_visible(&self, p: &Project, o: &Object) -> bool {
        self.visible.get(&o.id).copied().unwrap_or(!o.hidden) && self.on_timeline(p, o)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(id: &str, name: &str, v: Value) -> Variable { Variable { id: id.into(), name: name.into(), initial: v, built_in: false } }
    fn trig(id: &str, owner: Owner, event: Event, action: Action) -> Trigger { Trigger { id: id.into(), owner, event, action, conditions: vec![] } }
    fn state(o: &Object, n: &str) -> ObjectState { ObjectState { extras: vec![], shine: None, gradient: None, name: n.into(), rich: None, fill: None, stroke: None, shadow: None, text: String::new(), style: o.style.clone(), asset: None, size: None } }
    fn cond(var: &str, cmp: Cmp, v: Value, or: bool) -> Condition { Condition { variable: var.into(), cmp, value: v, or_with_previous: or } }

    /// Two slides; slide 1 has a button "b" and a layer "pop"; variables score (0), name ("Ann"), done (false).
    fn lesson() -> Project {
        let mut p = Project::new("t");
        p.variables = vec![var("score", "Score", Value::Num(0.0)), var("name", "Name", Value::Text("Ann".into())), var("done", "Done", Value::Bool(false))];
        p.slides.clear();
        let mut a = Slide::new("s1", "One", 1920.0, 1080.0);
        a.layers[0].objects.push(Object::new("b", "Button", Kind::Rect, 0.0, 0.0, 100.0, 50.0));
        a.layers[0].objects.push(Object::new("c", "Other", Kind::Rect, 200.0, 0.0, 100.0, 50.0));
        let mut pop = a.layers[0].clone();
        pop.id = "pop".into();
        pop.objects.clear();
        a.layers.push(pop);
        let b = Slide::new("s2", "Two", 1920.0, 1080.0);
        let c = Slide::new("s3", "Three", 1920.0, 1080.0);
        p.slides = vec![a, b, c];
        p
    }

    #[test]
    fn variables_start_at_their_values_and_set_and_adjust() {
        let mut p = lesson();
        p.slides[0].triggers = vec![
            trig("1", Owner::Object("b".into()), Event::Click, Action::AdjustVariable { variable: "score".into(), op: AdjustOp::Add, value: Value::Num(5.0) }),
            trig("2", Owner::Object("b".into()), Event::Click, Action::AdjustVariable { variable: "name".into(), op: AdjustOp::Append, value: Value::Text("!".into()) }),
            trig("3", Owner::Object("c".into()), Event::Click, Action::SetVariable { variable: "done".into(), value: Value::Bool(true) }),
        ];
        let mut r = Run::start(&p, 0);
        assert_eq!((r.vars["score"].clone(), r.vars["done"].clone()), (Value::Num(0.0), Value::Bool(false)));
        r.click(&p, "b");
        r.click(&p, "b");
        assert_eq!(r.vars["score"], Value::Num(10.0));
        assert_eq!(r.vars["name"], Value::Text("Ann!!".into()));
        r.click(&p, "c");
        assert_eq!(r.vars["done"], Value::Bool(true));
        // Dividing by zero changes nothing, as in the player.
        p.slides[0].triggers = vec![trig("4", Owner::Object("b".into()), Event::Click, Action::AdjustVariable { variable: "score".into(), op: AdjustOp::Divide, value: Value::Num(0.0) })];
        r.click(&p, "b");
        assert_eq!(r.vars["score"], Value::Num(10.0));
    }

    #[test]
    fn conditions_are_read_left_to_right_with_and_and_or() {
        let mut p = lesson();
        let mut t = trig("1", Owner::Object("b".into()), Event::Click, Action::SetVariable { variable: "done".into(), value: Value::Bool(true) });
        // score >= 5 AND name == "Bob"  OR  done == false   (left to right: (a and b) or c)
        t.conditions = vec![cond("score", Cmp::Ge, Value::Num(5.0), false), cond("name", Cmp::Eq, Value::Text("Bob".into()), false), cond("done", Cmp::Eq, Value::Bool(false), true)];
        p.slides[0].triggers = vec![t];
        let mut r = Run::start(&p, 0);
        r.click(&p, "b");
        assert_eq!(r.vars["done"], Value::Bool(true), "(false and false) or true");
        r.vars.insert("done".into(), Value::Bool(false));
        r.vars.insert("score".into(), Value::Num(9.0));
        r.click(&p, "b");
        assert_eq!(r.vars["done"], Value::Bool(true), "the last term alone decides when it is or'd");
        // Make the or term false too: nothing runs.
        r.vars.insert("done".into(), Value::Bool(true));
        r.vars.insert("score".into(), Value::Num(1.0));
        p.slides[0].triggers[0].action = Action::SetVariable { variable: "score".into(), value: Value::Num(99.0) };
        r.click(&p, "b");
        assert_eq!(r.vars["score"], Value::Num(1.0), "(false and false) or false");
    }

    #[test]
    fn comparisons_follow_the_type_of_the_values() {
        assert!(compare(&Value::Num(3.0), Cmp::Lt, &Value::Num(10.0)));
        assert!(compare(&Value::Text("a".into()), Cmp::Lt, &Value::Text("b".into())));
        assert!(!compare(&Value::Num(1.0), Cmp::Eq, &Value::Text("1".into())), "a number is not the same as the text of it");
        assert!(compare(&Value::Num(1.0), Cmp::Ne, &Value::Text("1".into())));
        assert!(compare(&Value::Bool(true), Cmp::Eq, &Value::Bool(true)));
    }

    #[test]
    fn jumps_next_and_previous_move_between_slides_and_start_triggers_run_on_arrival() {
        let mut p = lesson();
        p.slides[0].triggers = vec![trig("j", Owner::Object("b".into()), Event::Click, Action::JumpToSlide("s3".into()))];
        p.slides[2].triggers = vec![trig("st", Owner::Slide, Event::SlideStart, Action::SetVariable { variable: "score".into(), value: Value::Num(7.0) })];
        let mut r = Run::start(&p, 0);
        r.click(&p, "b");
        assert_eq!(r.slide, 2);
        assert_eq!(r.vars["score"], Value::Num(7.0), "the slide's start trigger ran on arrival");
        assert!(!r.can_step(&p, 1) && r.can_step(&p, -1));
        r.previous_button(&p);
        assert_eq!(r.slide, 1);
        r.next_button(&p);
        assert_eq!(r.slide, 2);
        // The same trigger on Next, as the author wrote it, replaces the move; with a false condition the move happens.
        p.slides[1].triggers = vec![{ let mut t = trig("n", Owner::Slide, Event::NextButton, Action::SetVariable { variable: "done".into(), value: Value::Bool(true) }); t.conditions = vec![cond("score", Cmp::Gt, Value::Num(100.0), false)]; t }];
        let mut r = Run::start(&p, 1);
        assert!(!r.next_button(&p) && r.slide == 2, "its condition does not hold, so Next moves on");
        let mut r = Run::start(&p, 1);
        r.vars.insert("score".into(), Value::Num(500.0));
        assert!(r.next_button(&p) && r.slide == 1 && r.vars["done"] == Value::Bool(true), "it held: it ran and Next did not move");
    }

    #[test]
    fn a_variable_that_changes_runs_the_triggers_waiting_for_it_and_loops_stop() {
        let mut p = lesson();
        p.slides[0].triggers = vec![
            trig("1", Owner::Object("b".into()), Event::Click, Action::SetVariable { variable: "score".into(), value: Value::Num(1.0) }),
            trig("2", Owner::Slide, Event::VariableChanged("score".into()), Action::SetVariable { variable: "done".into(), value: Value::Bool(true) }),
        ];
        let mut r = Run::start(&p, 0);
        r.click(&p, "b");
        assert_eq!(r.vars["done"], Value::Bool(true));
        // A trigger that changes the variable it waits on goes round, and stops.
        p.slides[0].triggers = vec![
            trig("1", Owner::Object("b".into()), Event::Click, Action::AdjustVariable { variable: "score".into(), op: AdjustOp::Add, value: Value::Num(1.0) }),
            trig("2", Owner::Slide, Event::VariableChanged("score".into()), Action::AdjustVariable { variable: "score".into(), op: AdjustOp::Add, value: Value::Num(1.0) }),
        ];
        let mut r = Run::start(&p, 0);
        r.click(&p, "b");
        assert_eq!(r.vars["score"], Value::Num(22.0), "one press, then twenty more by the trigger before it gives up");
    }

    #[test]
    fn layers_show_and_hide_and_objects_change_state_and_visibility() {
        let mut p = lesson();
        { let o = &mut p.slides[0].layers[0].objects[1]; o.states = vec![state(o, "Normal"), state(o, "Lit")]; }
        p.slides[0].layers[0].objects[1].initial_state = "Normal".into();
        p.slides[0].triggers = vec![
            trig("1", Owner::Object("b".into()), Event::Click, Action::ShowLayer("pop".into())),
            trig("2", Owner::Object("b".into()), Event::Click, Action::SetObjectState { object: "c".into(), state: "Lit".into() }),
            trig("3", Owner::Object("b".into()), Event::Click, Action::HideObject("b".into())),
            trig("4", Owner::Slide, Event::StateChanged("c".into(), "Lit".into()), Action::SetVariable { variable: "done".into(), value: Value::Bool(true) }),
            trig("5", Owner::Object("c".into()), Event::Click, Action::HideLayer("pop".into())),
        ];
        let mut r = Run::start(&p, 0);
        assert!(r.layers.is_empty() && r.states.is_empty());
        r.click(&p, "b");
        assert_eq!(r.layers, ["pop"]);
        assert_eq!(r.states.get("c").map(String::as_str), Some("Lit"));
        assert_eq!(r.vars["done"], Value::Bool(true), "the state change ran the trigger waiting for it");
        assert!(!r.is_visible(&p, &p.slides[0].layers[0].objects[0]), "a trigger hid the button");
        r.click(&p, "c");
        assert!(r.layers.is_empty());
        // Arriving at a slide again puts everything back.
        r.enter(&p, 0);
        assert!(r.layers.is_empty() && r.states.is_empty() && r.visible.is_empty());
    }

    #[test]
    fn a_key_runs_its_triggers_only_while_the_owner_is_on_the_screen() {
        let mut p = lesson();
        p.slides[0].triggers = vec![
            trig("k", Owner::Slide, Event::KeyPress("a".into()), Action::AdjustVariable { variable: "score".into(), op: AdjustOp::Add, value: Value::Num(1.0) }),
            trig("l", Owner::Layer("pop".into()), Event::KeyPress("B".into()), Action::AdjustVariable { variable: "score".into(), op: AdjustOp::Add, value: Value::Num(10.0) }),
        ];
        let mut r = Run::start(&p, 0);
        r.key(&p, "A");
        r.key(&p, "b");
        assert_eq!(r.vars["score"], Value::Num(1.0), "the layer's key does nothing while the layer is hidden");
        r.layers.push("pop".into());
        r.key(&p, "b");
        assert_eq!(r.vars["score"], Value::Num(11.0));
    }

    #[test]
    fn what_cannot_be_run_is_listed_once_and_text_shows_the_variables() {
        let mut p = lesson();
        p.slides[0].triggers = vec![
            trig("1", Owner::Object("b".into()), Event::Click, Action::RunJavaScript("x".into())),
            trig("2", Owner::Object("b".into()), Event::Click, Action::OpenUrl("https://example.com".into())),
            trig("3", Owner::Object("c".into()), Event::Click, Action::RunJavaScript("y".into())),
        ];
        let mut r = Run::start(&p, 0);
        r.click(&p, "b");
        r.click(&p, "c");
        assert_eq!(r.take_left_out(), ["runs JavaScript", "opens a web page"]);
        assert!(r.take_left_out().is_empty());
        r.vars.insert("score".into(), Value::Num(12.0));
        assert_eq!(r.fill(&p, "Hi %Name%, you have %Score% points, 100% sure, %Nope%."), "Hi Ann, you have 12 points, 100% sure, %Nope%.");
    }

    #[test]
    fn pressing_a_tab_in_a_set_selects_it_and_puts_the_others_back() {
        let mut p = lesson();
        for id in ["b", "c"] {
            let o = p.slides[0].layers[0].objects.iter_mut().find(|o| o.id == id).unwrap();
            o.states = vec![state(o, "Normal"), state(o, "Selected")];
            o.initial_state = "Normal".into();
            o.button_set = Some("tabs".into());
        }
        let mut r = Run::start(&p, 0);
        r.click(&p, "b");
        assert_eq!(r.states.get("b").map(String::as_str), Some("Selected"));
        r.click(&p, "c");
        assert_eq!((r.states.get("b"), r.states.get("c").map(String::as_str)), (None, Some("Selected")));
    }

    #[test]
    fn a_tab_that_shows_a_layer_hides_the_others_and_replaces_base_objects_and_start_layers_stack() {
        let mut p = lesson();
        let layer = |id: &str, hide: bool| Layer { id: id.into(), name: id.into(), objects: vec![], duration_ms: None, modal: false, hide_others: hide, pause_base: false, group_names: Default::default(), focus_order: vec![] };
        p.slides[0].layers.push(layer("l1", true));
        p.slides[0].layers.push(layer("l2", true));
        p.slides[0].layers[0].objects[1].hide_on_layers = vec!["l1".into(), "l2".into()];
        p.slides[0].triggers = vec![
            trig("a", Owner::Object("b".into()), Event::Click, Action::ShowLayer("l1".into())),
            trig("b", Owner::Object("c".into()), Event::Click, Action::ShowLayer("l2".into())),
        ];
        let mut r = Run::start(&p, 0);
        assert!(r.layers.is_empty() && r.hidden_by_layers(&p).is_empty());
        r.click(&p, "b");
        assert_eq!(r.layers, ["l1"]);
        assert_eq!(r.hidden_by_layers(&p), ["c"], "the base object is replaced while l1 shows");
        r.click(&p, "c");
        assert_eq!(r.layers, ["l2"], "l2 hides l1");
        // Layers that do not hide the others stack, and a slide-start trigger shows them as it arrives.
        let mut q = lesson();
        q.slides[0].layers.push(layer("k1", false));
        q.slides[0].layers.push(layer("k2", false));
        q.slides[0].triggers = vec![trig("a", Owner::Slide, Event::SlideStart, Action::ShowLayer("k1".into())), trig("b", Owner::Slide, Event::SlideStart, Action::ShowLayer("k2".into()))];
        assert_eq!(Run::start(&q, 0).layers, ["k1", "k2"]);
    }

    #[test]
    fn a_button_outside_a_set_becomes_visited_and_a_group_press_runs_every_members_click() {
        let mut p = lesson();
        { let o = &mut p.slides[0].layers[0].objects[0]; o.states = vec![state(o, "Normal"), state(o, "Visited")]; o.initial_state = "Normal".into(); }
        for id in ["b", "c"] { p.slides[0].layers[0].objects.iter_mut().find(|o| o.id == id).unwrap().group = Some("g".into()); }
        p.slides[0].triggers = vec![trig("t", Owner::Object("c".into()), Event::Click, Action::AdjustVariable { variable: "score".into(), op: AdjustOp::Add, value: Value::Num(1.0) })];
        let mut r = Run::start(&p, 0);
        r.click(&p, "b");
        assert_eq!(r.states.get("b").map(String::as_str), Some("Visited"));
        assert_eq!(r.vars["score"], Value::Num(1.0), "pressing b, which is grouped with c, ran c's click");
    }

    fn timed(o: &mut Object, start: u32, dur: Option<u32>) { o.timing = Some(Timing { start_ms: start, dur_ms: dur }); }

    #[test]
    fn an_object_is_on_the_screen_only_between_its_start_and_its_end_on_the_timeline() {
        let mut p = lesson();
        timed(&mut p.slides[0].layers[0].objects[0], 1000, Some(2000));
        p.slides[0].layers[0].objects[1].exit = Some(Entrance { kind: EffectKind::Fade, delay_ms: 0, duration_ms: 200 });
        p.slides[0].layers[0].duration_ms = Some(5000);
        let mut r = Run::start(&p, 0);
        let (a, b) = (p.slides[0].layers[0].objects[0].clone(), p.slides[0].layers[0].objects[1].clone());
        assert!(!r.is_visible(&p, &a) && r.is_visible(&p, &b), "a has not come yet; b starts at once");
        r.advance(&p, 1000.0);
        assert!(r.is_visible(&p, &a));
        r.advance(&p, 2000.0);
        assert!(!r.is_visible(&p, &a), "its time is up");
        assert!(r.is_visible(&p, &b), "b has an exit effect and no end of its own, so it stays until the timeline ends");
        r.advance(&p, 2000.0);
        assert!(!r.is_visible(&p, &b));
        // Arriving at the slide again starts the timeline over.
        r.enter(&p, 0);
        assert!(!r.is_visible(&p, &a) && r.clock.values().all(|t| *t == 0.0));
    }

    #[test]
    fn timeline_reaches_triggers_run_once_when_their_time_comes_and_layers_have_their_own_clocks() {
        let mut p = lesson();
        p.slides[0].triggers = vec![
            trig("zero", Owner::Slide, Event::TimelineReaches(0), Action::AdjustVariable { variable: "score".into(), op: AdjustOp::Add, value: Value::Num(1.0) }),
            trig("two", Owner::Slide, Event::TimelineReaches(2000), Action::AdjustVariable { variable: "score".into(), op: AdjustOp::Add, value: Value::Num(10.0) }),
            trig("lay", Owner::Layer("pop".into()), Event::TimelineReaches(500), Action::AdjustVariable { variable: "score".into(), op: AdjustOp::Add, value: Value::Num(100.0) }),
        ];
        let mut r = Run::start(&p, 0);
        r.advance(&p, 16.0);
        assert_eq!(r.vars["score"], Value::Num(1.0), "a trigger at zero runs when the timeline starts");
        r.advance(&p, 1900.0);
        assert_eq!(r.vars["score"], Value::Num(1.0));
        r.advance(&p, 100.0);
        assert_eq!(r.vars["score"], Value::Num(11.0));
        r.advance(&p, 5000.0);
        assert_eq!(r.vars["score"], Value::Num(11.0), "once only");
        // The layer's trigger counts from when the layer was shown, not from the slide's start.
        r.layers.push("pop".into());
        r.clock.insert("pop".into(), 0.0);
        r.advance(&p, 400.0);
        assert_eq!(r.vars["score"], Value::Num(11.0));
        r.advance(&p, 200.0);
        assert_eq!(r.vars["score"], Value::Num(111.0));
    }

    #[test]
    fn the_end_of_the_timeline_runs_the_end_triggers_or_moves_on_by_itself() {
        let mut p = lesson();
        p.slides[0].layers[0].duration_ms = Some(2000);
        p.slides[0].auto_advance = true;
        let mut r = Run::start(&p, 0);
        r.advance(&p, 1999.0);
        assert_eq!(r.slide, 0);
        r.advance(&p, 2.0);
        assert_eq!(r.slide, 1, "nothing handled the end, and the slide moves on by itself");
        // A trigger that handles the end keeps it from moving on.
        p.slides[0].triggers = vec![trig("e", Owner::Slide, Event::SlideEnd, Action::SetVariable { variable: "done".into(), value: Value::Bool(true) })];
        let mut r = Run::start(&p, 0);
        r.advance(&p, 3000.0);
        assert_eq!((r.slide, r.vars["done"].clone()), (0, Value::Bool(true)));
        r.advance(&p, 3000.0);
        assert_eq!(r.vars["done"], Value::Bool(true));
        // No end time, no end.
        p.slides[0].layers[0].duration_ms = None;
        let mut r = Run::start(&p, 0);
        r.advance(&p, 60000.0);
        assert_eq!(r.slide, 0);
    }

    #[test]
    fn seeking_moves_a_layers_timeline_and_triggers_before_that_time_do_not_run() {
        let mut p = lesson();
        timed(&mut p.slides[0].layers[0].objects[0], 3000, None);
        p.slides[0].triggers = vec![
            trig("go", Owner::Object("c".into()), Event::Click, Action::SeekTimeline { target: String::new(), ms: 3500 }),
            trig("early", Owner::Slide, Event::TimelineReaches(1000), Action::AdjustVariable { variable: "score".into(), op: AdjustOp::Add, value: Value::Num(1.0) }),
            trig("late", Owner::Slide, Event::TimelineReaches(5000), Action::AdjustVariable { variable: "score".into(), op: AdjustOp::Add, value: Value::Num(10.0) }),
        ];
        let mut r = Run::start(&p, 0);
        let a = p.slides[0].layers[0].objects[0].clone();
        assert!(!r.is_visible(&p, &a));
        r.click(&p, "c");
        assert!(r.is_visible(&p, &a), "the timeline is at 3.5 s, past a's start");
        r.advance(&p, 100.0);
        assert_eq!(r.vars["score"], Value::Num(0.0), "the trigger at 1 s was passed over");
        r.advance(&p, 1500.0);
        assert_eq!(r.vars["score"], Value::Num(10.0), "the one at 5 s still comes");
    }

    #[test]
    fn click_steps_wait_for_clicks_and_the_next_button_plays_a_waiting_step_first() {
        let mut p = lesson();
        p.slides[0].layers[0].objects[0].click_steps.entrance = 1;
        p.slides[0].layers[0].objects[1].click_steps.exit = 2;
        p.slides[0].layers[0].objects[1].exit = Some(Entrance { kind: EffectKind::Fade, delay_ms: 0, duration_ms: 400 });
        let (a, b) = (p.slides[0].layers[0].objects[0].clone(), p.slides[0].layers[0].objects[1].clone());
        let mut r = Run::start(&p, 0);
        assert_eq!(r.pending_steps(&p), 2);
        assert!(!r.is_visible(&p, &a) && r.is_visible(&p, &b));
        assert!(r.run_step(&p));
        assert!(r.is_visible(&p, &a) && r.is_visible(&p, &b));
        // Next plays the second step instead of moving to the next slide.
        assert!(r.next_button(&p) && r.slide == 0 && r.pending_steps(&p) == 0);
        assert!(r.is_visible(&p, &b), "its exit is still playing");
        r.advance(&p, 500.0);
        assert!(!r.is_visible(&p, &b), "and then it is gone");
        assert!(!r.run_step(&p));
        r.next_button(&p);
        assert_eq!(r.slide, 1, "with no step waiting, Next moves on");
    }

    #[test]
    fn play_animation_marks_the_object_to_play_again_from_now() {
        let mut p = lesson();
        p.slides[0].triggers = vec![trig("pa", Owner::Object("c".into()), Event::Click, Action::PlayAnimation("b".into()))];
        let mut r = Run::start(&p, 0);
        r.advance(&p, 700.0);
        r.click(&p, "c");
        assert_eq!(r.replayed.get("b"), Some(&700.0));
        assert!(r.take_left_out().is_empty());
    }

    fn near(a: f32, b: f32) -> bool { (a - b).abs() < 0.02 }

    #[test]
    fn an_entrance_and_an_exit_fade_and_slide_an_object_as_the_player_does() {
        let mut p = lesson();
        { let o = &mut p.slides[0].layers[0].objects[0]; o.entrance = Some(Entrance { kind: EffectKind::SlideLeft, delay_ms: 100, duration_ms: 1000 }); o.exit = Some(Entrance { kind: EffectKind::Fade, delay_ms: 0, duration_ms: 500 }); timed(o, 0, Some(3000)); }
        let o = p.slides[0].layers[0].objects[0].clone();
        let mut r = Run::start(&p, 0);
        let l = r.look(&p, &o);
        assert!(near(l.alpha, 0.0) && near(l.dx, -80.0), "before its delay it is at the first frame: {l:?}");
        r.advance(&p, 1100.0);
        let l = r.look(&p, &o);
        assert!(near(l.alpha, 1.0) && near(l.dx, 0.0) && l.clip.is_none(), "{l:?}");
        r.advance(&p, 1000.0);
        assert!(r.look(&p, &o).is_plain(), "settled in the middle of its time");
        r.advance(&p, 750.0);   // 2850: 250 ms into a 500 ms exit, ending at 3000
        let l = r.look(&p, &o);
        assert!(l.alpha > 0.0 && l.alpha < 1.0, "half way out: {l:?}");
    }

    #[test]
    fn a_click_entrance_waits_at_nothing_until_its_click_and_a_wipe_clips() {
        let mut p = lesson();
        { let o = &mut p.slides[0].layers[0].objects[0]; o.entrance = Some(Entrance { kind: EffectKind::Wipe, delay_ms: 0, duration_ms: 1000 }); o.click_steps.entrance = 1; }
        let o = p.slides[0].layers[0].objects[0].clone();
        let mut r = Run::start(&p, 0);
        assert!(!r.is_visible(&p, &o), "not on the screen before its click");
        r.run_step(&p);
        r.advance(&p, 500.0);
        let l = r.look(&p, &o);
        assert!(r.is_visible(&p, &o) && l.clip.as_ref().is_some_and(|c| c[0][2] > 0.5 && c[0][2] < 1.0), "wiping in from the left: {l:?}");
        r.advance(&p, 600.0);
        assert!(r.look(&p, &o).is_plain());
    }

    #[test]
    fn emphasis_repeats_and_ends_and_only_grow_stays_and_a_trigger_plays_it_again() {
        let mut p = lesson();
        { let o = &mut p.slides[0].layers[0].objects[0]; o.emphasis = Some(Emphasis { kind: EmphasisKind::Pulse, delay_ms: 0, duration_ms: 1000, repeat: 2 }); }
        { let o = &mut p.slides[0].layers[0].objects[1]; o.emphasis = Some(Emphasis { kind: EmphasisKind::Grow, delay_ms: 0, duration_ms: 1000, repeat: 1 }); }
        let (a, b) = (p.slides[0].layers[0].objects[0].clone(), p.slides[0].layers[0].objects[1].clone());
        let mut r = Run::start(&p, 0);
        r.advance(&p, 500.0);
        assert!(r.look(&p, &a).scale > 1.05, "swelling at the middle of the first pulse");
        r.advance(&p, 1500.0);   // 2000: both pulses done
        assert!(r.look(&p, &a).is_plain(), "a finished pulse is back to rest");
        assert!(near(r.look(&p, &b).scale, 1.3), "a finished grow stays larger");
        // A trigger plays it again from now.
        p.slides[0].triggers = vec![trig("t", Owner::Slide, Event::TimelineReaches(2100), Action::PlayAnimation("c".into()))];
        r.advance(&p, 200.0);
        assert!(r.look(&p, &b).scale < 1.3, "it starts again from small: {:?}", r.look(&p, &b));
    }

    #[test]
    fn a_motion_path_carries_the_object_to_its_last_point_and_leaves_it_there() {
        let mut p = lesson();
        p.slides[0].layers[0].objects[0].motion = Some(MotionPath { points: vec![(0.0, 0.0), (100.0, 0.0), (100.0, 200.0)], delay_ms: 0, duration_ms: 1000, smooth: false });
        let o = p.slides[0].layers[0].objects[0].clone();
        let mut r = Run::start(&p, 0);
        assert!(r.look(&p, &o).is_plain());
        r.advance(&p, 500.0);
        let l = r.look(&p, &o);
        assert!(l.dx > 0.0 && l.dx <= 100.0 && near(l.dy, (l.dy).max(0.0)), "on its way: {l:?}");
        r.advance(&p, 5000.0);
        let l = r.look(&p, &o);
        assert!(near(l.dx, 100.0) && near(l.dy, 200.0), "it stays where the path ends: {l:?}");
    }

    #[test]
    fn sliders_and_dials_set_their_variable_within_range_and_step_and_entry_fields_keep_what_is_typed() {
        let mut p = lesson();
        let mut sl = Slider::new();
        sl.variable = "score".into(); sl.min = 0.0; sl.max = 10.0; sl.step = 2.0;
        p.slides[0].layers[0].objects[0].kind = Kind::Slider(sl);
        p.slides[0].layers[0].objects[1].dial = Some(Dial { variable: "score".into(), min: 0.0, max: 100.0, step: 5.0, sweep: 270.0, pivot: (0.0, 0.0) });
        let mut num = InputField::text("name");
        num.numeric = false;
        let mut p2 = p.clone();
        p2.slides[0].layers[0].objects[1].kind = Kind::Input(num);
        let mut r = Run::start(&p, 0);
        assert_eq!(r.control_value(&p, "b"), Some(0.0));
        r.set_control(&p, "b", 7.3);
        assert_eq!(r.vars["score"], Value::Num(8.0), "snapped to the step");
        r.set_control(&p, "b", 99.0);
        assert_eq!(r.vars["score"], Value::Num(10.0), "kept to the range");
        assert_eq!(r.control_value(&p, "b"), Some(10.0));
        r.set_control(&p, "c", 50.0);
        assert_eq!(r.vars["score"], Value::Num(50.0), "a dial has its own range");
        // A control fires the triggers waiting for its variable to change.
        p.slides[0].triggers = vec![trig("w", Owner::Slide, Event::VariableChanged("score".into()), Action::SetVariable { variable: "done".into(), value: Value::Bool(true) })];
        let mut r = Run::start(&p, 0);
        r.set_control(&p, "b", 4.0);
        assert_eq!(r.vars["done"], Value::Bool(true));
        // A text entry keeps what is typed; a number entry takes a number once it reads as one.
        let mut r = Run::start(&p2, 0);
        r.type_text(&p2, "c", "Bea");
        assert_eq!(r.vars["name"], Value::Text("Bea".into()));
        let mut p3 = p2.clone();
        if let Kind::Input(f) = &mut p3.slides[0].layers[0].objects[1].kind { f.variable = "score".into(); f.numeric = true; }
        let mut r = Run::start(&p3, 0);
        r.type_text(&p3, "c", "12");
        r.type_text(&p3, "c", "1x");
        assert_eq!(r.vars["score"], Value::Num(12.0), "text that is not a number leaves the last number");
    }

    #[test]
    fn a_check_box_ticks_and_unticks_and_a_radio_button_clears_the_others_of_its_group() {
        let mut p = lesson();
        p.slides[0].layers[0].objects[0].check = Some(Check::new());
        let mut radio = Check::new();
        radio.radio = Some("g".into());
        for id in ["b", "c"] { let o = p.slides[0].layers[0].objects.iter_mut().find(|o| o.id == id).unwrap(); o.initial_state = "Normal".into(); }
        p.slides[0].triggers = vec![trig("t", Owner::Slide, Event::StateChanged("b".into(), "Selected".into()), Action::SetVariable { variable: "done".into(), value: Value::Bool(true) })];
        let mut r = Run::start(&p, 0);
        r.click(&p, "b");
        assert_eq!(r.states.get("b").map(String::as_str), Some("Selected"));
        assert_eq!(r.vars["done"], Value::Bool(true), "ticking it ran the trigger waiting for that");
        r.click(&p, "b");
        assert_eq!(r.states.get("b"), None, "pressed again, it is back to Normal");
        // Radio buttons.
        let mut q = lesson();
        for id in ["b", "c"] { let o = q.slides[0].layers[0].objects.iter_mut().find(|o| o.id == id).unwrap(); o.check = Some(radio.clone()); o.initial_state = "Normal".into(); }
        let mut r = Run::start(&q, 0);
        r.click(&q, "b");
        r.click(&q, "c");
        assert_eq!((r.states.get("b"), r.states.get("c").map(String::as_str)), (None, Some("Selected")), "choosing c cleared b");
        r.click(&q, "c");
        assert_eq!(r.states.get("c").map(String::as_str), Some("Selected"), "a radio button cannot be unchosen by pressing it");
    }

    /// A WAV file that lasts `ms` (8000 bytes a second).
    fn wav(ms: u32) -> Vec<u8> {
        let n = 8 * ms;
        let mut w = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        w.extend(16u32.to_le_bytes());
        w.extend([1, 0, 1, 0]);
        w.extend(8000u32.to_le_bytes());
        w.extend(8000u32.to_le_bytes());
        w.extend([1, 0, 8, 0]);
        w.extend(b"data");
        w.extend(n.to_le_bytes());
        w.extend(vec![0u8; n as usize]);
        w
    }

    /// The lesson with object "c" an audio clip of `ms` (with controls), and a place to put triggers.
    fn with_clip(ms: u32) -> Project {
        let mut p = lesson();
        p.assets.insert("clip".into(), Asset { name: "clip.wav".into(), mime: "audio/wav".into(), bytes: wav(ms), file: None });
        let o = &mut p.slides[0].layers[0].objects[1];
        o.kind = Kind::Audio;
        o.asset = Some("clip".into());
        o.media.controls = true;
        p
    }

    #[test]
    fn a_clip_plays_pauses_stops_and_seeks_and_runs_to_its_end() {
        let mut p = with_clip(2000);
        p.slides[0].triggers = vec![
            trig("play", Owner::Object("b".into()), Event::Click, Action::PlayMedia("c".into())),
            trig("end", Owner::Object("c".into()), Event::MediaEnded, Action::SetVariable { variable: "done".into(), value: Value::Bool(true) }),
        ];
        let mut r = Run::start(&p, 0);
        assert_eq!(r.clip_len(&p, "c"), Some(2000.0));
        assert!(r.clip("c").is_none());
        r.click(&p, "b");
        assert!(r.clip("c").unwrap().playing);
        r.advance(&p, 700.0);
        assert_eq!(r.clip("c").unwrap().pos, 700.0);
        // Pausing holds it; playing goes on from there.
        p.slides[0].triggers[0].action = Action::PauseMedia("c".into());
        r.click(&p, "b");
        r.advance(&p, 500.0);
        assert_eq!(r.clip("c").unwrap().pos, 700.0);
        p.slides[0].triggers[0].action = Action::PlayMedia("c".into());
        r.click(&p, "b");
        r.advance(&p, 1000.0);
        assert_eq!(r.vars["done"], Value::Bool(false));
        r.advance(&p, 500.0);
        let c = r.clip("c").unwrap();
        assert!(!c.playing && c.ended && c.pos == 2000.0, "it reached the end and stopped");
        assert_eq!(r.vars["done"], Value::Bool(true), "the trigger waiting for the end ran");
        // Playing it again starts from the top; stopping winds it back.
        r.click(&p, "b");
        assert!(r.clip("c").unwrap().playing && r.clip("c").unwrap().pos == 0.0);
        p.slides[0].triggers[0].action = Action::StopMedia("c".into());
        r.advance(&p, 300.0);
        r.click(&p, "b");
        assert!(!r.clip("c").unwrap().playing && r.clip("c").unwrap().pos == 0.0);
        // Seek Timeline on a clip moves it.
        p.slides[0].triggers[0].action = Action::SeekTimeline { target: "c".into(), ms: 1500 };
        r.click(&p, "b");
        assert_eq!(r.clip("c").unwrap().pos, 1500.0);
    }

    #[test]
    fn cue_points_run_once_each_time_the_clip_passes_them_and_again_after_going_back() {
        let mut p = with_clip(5000);
        p.slides[0].triggers = vec![
            trig("cue", Owner::Object("c".into()), Event::MediaReaches(1000), Action::AdjustVariable { variable: "score".into(), op: AdjustOp::Add, value: Value::Num(1.0) }),
            trig("play", Owner::Object("b".into()), Event::Click, Action::PlayMedia("c".into())),
            trig("back", Owner::Slide, Event::KeyPress("r".into()), Action::SeekTimeline { target: "c".into(), ms: 0 }),
        ];
        let mut r = Run::start(&p, 0);
        r.click(&p, "b");
        r.advance(&p, 900.0);
        assert_eq!(r.vars["score"], Value::Num(0.0));
        r.advance(&p, 200.0);
        assert_eq!(r.vars["score"], Value::Num(1.0), "passed 1 s");
        r.advance(&p, 1000.0);
        assert_eq!(r.vars["score"], Value::Num(1.0), "once");
        r.key(&p, "r");
        r.advance(&p, 1200.0);
        assert_eq!(r.vars["score"], Value::Num(2.0), "after going back and passing it again");
    }

    #[test]
    fn a_looped_clip_goes_round_without_ending_and_autoplay_starts_with_the_timeline() {
        let mut p = with_clip(1000);
        p.slides[0].layers[0].objects[1].media.looped = true;
        p.slides[0].layers[0].objects[1].media.autoplay = true;
        timed(&mut p.slides[0].layers[0].objects[1], 500, None);
        p.slides[0].triggers = vec![trig("end", Owner::Object("c".into()), Event::MediaEnded, Action::SetVariable { variable: "done".into(), value: Value::Bool(true) })];
        let mut r = Run::start(&p, 0);
        r.advance(&p, 16.0);
        assert!(r.clip("c").is_none(), "its turn on the timeline has not come");
        r.advance(&p, 600.0);
        assert!(r.clip("c").unwrap().playing, "it started by itself at 0.5 s");
        r.advance(&p, 1400.0);
        let c = r.clip("c").unwrap();
        assert!(c.playing && c.pos < 1000.0, "it went round: {}", c.pos);
        assert_eq!(r.vars["done"], Value::Bool(false), "a looping clip never ends");
    }

    #[test]
    fn hiding_a_layer_pauses_its_clips_and_pressing_audio_with_controls_plays_it() {
        let mut p = with_clip(3000);
        let mut a = p.slides[0].layers[0].objects.remove(1);
        a.id = "audio".into();
        p.slides[0].layers[1].objects.push(a);
        p.slides[0].triggers = vec![trig("h", Owner::Object("b".into()), Event::Click, Action::HideLayer("pop".into()))];
        let mut r = Run::start(&p, 0);
        r.layers.push("pop".into());
        r.clock.insert("pop".into(), 0.0);
        r.click(&p, "audio");
        assert!(r.clip("audio").unwrap().playing, "pressing the audio's controls plays it");
        r.click(&p, "audio");
        assert!(!r.clip("audio").unwrap().playing, "and pauses it");
        r.click(&p, "audio");
        assert!(r.clip("audio").unwrap().playing, "playing again");
        r.click(&p, "b");
        assert!(!r.clip("audio").unwrap().playing, "hiding its layer paused it");
        // Without controls, pressing does nothing to it.
        p.slides[0].layers[1].objects[0].media.controls = false;
        let mut r = Run::start(&p, 0);
        r.layers.push("pop".into());
        r.click(&p, "audio");
        assert!(r.clip("audio").is_none());
    }

    #[test]
    fn a_script_runs_through_the_runner_it_was_given_and_what_it_sets_goes_through_the_variables() {
        // A stand-in runner: sets Score to the number of variables it was shown, prints, and fails when the code says "boom".
        fn runner(code: &str, vars: &[(String, Value)]) -> ScriptOutcome {
            if code == "boom" { return ScriptOutcome { error: Some("ReferenceError: boom".into()), ..Default::default() }; }
            ScriptOutcome { sets: vec![("Score".into(), Value::Num(vars.len() as f64))], log: vec![format!("saw {}", vars.iter().map(|v| v.0.as_str()).collect::<Vec<_>>().join(","))], error: None }
        }
        let mut p = lesson();
        p.slides[0].triggers = vec![
            trig("js", Owner::Object("b".into()), Event::Click, Action::RunJavaScript("go".into())),
            trig("w", Owner::Slide, Event::VariableChanged("score".into()), Action::SetVariable { variable: "done".into(), value: Value::Bool(true) }),
            trig("bad", Owner::Object("c".into()), Event::Click, Action::RunJavaScript("boom".into())),
        ];
        let mut r = Run::start(&p, 0);
        r.scripts = Some(runner);
        r.click(&p, "b");
        assert_eq!(r.vars["score"], Value::Num(3.0));
        assert_eq!(r.vars["done"], Value::Bool(true), "what waits for the variable ran");
        assert_eq!(r.console, ["saw Score,Name,Done"]);
        assert!(r.take_left_out().is_empty() && r.take_script_errors().is_empty());
        r.click(&p, "c");
        assert_eq!(r.take_script_errors(), ["ReferenceError: boom"]);
        // Without a runner, a script is left out and said so.
        let mut r = Run::start(&p, 0);
        r.click(&p, "b");
        assert_eq!(r.take_left_out(), ["runs JavaScript"]);
    }

    #[test]
    fn a_closing_split_shows_two_strips_that_grow_toward_each_other_until_they_meet() {
        let mut p = lesson();
        p.slides[0].layers[0].objects[0].entrance = Some(Entrance { kind: EffectKind::SplitVerticalIn, delay_ms: 0, duration_ms: 1000 });
        let o = p.slides[0].layers[0].objects[0].clone();
        let mut r = Run::start(&p, 0);
        r.advance(&p, 500.0);
        let c = r.look(&p, &o).clip.expect("cut in two part way through");
        assert_eq!(c.len(), 2);
        assert!(c[0][0] == 0.0 && c[0][2] > 0.1 && c[0][2] < 0.5, "the left strip grows from the left edge: {c:?}");
        assert!(c[1][2] == 1.0 && c[1][0] > 0.5 && c[1][0] < 0.9, "the right strip grows from the right edge: {c:?}");
        r.advance(&p, 600.0);
        assert!(r.look(&p, &o).is_plain(), "and when they meet there is no cut");
    }

    #[test]
    fn question_banks_show_only_the_questions_drawn_in_the_places_of_their_questions() {
        let mut p = Project::new("t");
        p.slides.clear();
        p.scenes = vec![Scene { id: "intro".into(), name: "Intro".into(), bank: None }, Scene { id: "bank".into(), name: "Bank".into(), bank: Some(Bank { draw: 2, shuffle: false }) }];
        let mut mk = |id: &str, scene: &str, q: bool| { let mut s = Slide::new(id, id, 1920.0, 1080.0); s.scene = scene.into(); if q { s.kind = SlideKind::Question(Question::new_single()); } p.slides.push(s); };
        mk("welcome", "intro", false);
        for q in ["q1", "q2", "q3", "q4"] { mk(q, "bank", true); }
        mk("end", "bank", false);
        for seed in [1u64, 2, 3, 7, 99] {
            let r = Run::start_with_seed(&p, 0, seed);
            assert_eq!(r.seq.len(), 4, "welcome, two questions of the four, and the end");
            let ids: Vec<&str> = r.seq.iter().map(|i| p.slides[*i].id.as_str()).collect();
            assert_eq!((ids[0], ids[3]), ("welcome", "end"));
            let (a, b) = (r.seq[1], r.seq[2]);
            assert!(a < b && (1..=4).contains(&a) && (1..=4).contains(&b), "two of the questions, in their own order: {ids:?}");
            // The questions left out cannot be stepped to or jumped to.
            let left_out: Vec<usize> = (1..=4).filter(|i| r.pos_of[*i] < 0).collect();
            assert_eq!(left_out.len(), 2);
        }
        // Stepping follows the draw, not the slide list.
        let mut r = Run::start_with_seed(&p, 0, 5);
        let want: Vec<usize> = r.seq.clone();
        for w in &want[1..] { r.next_button(&p); assert_eq!(r.slide, *w); }
        assert!(!r.can_step(&p, 1));
        r.previous_button(&p);
        assert_eq!(r.slide, want[want.len() - 2]);
        // A jump to a question that was not drawn goes nowhere.
        let gone = (1..=4).find(|i| r.pos_of[*i] < 0).unwrap();
        p.slides[0].triggers = vec![trig("j", Owner::Slide, Event::SlideStart, Action::JumpToSlide(p.slides[gone].id.clone()))];
        let r2 = Run::start_with_seed(&p, 0, 5);
        assert_eq!(r2.slide, 0, "it stays where it is");
        // Shuffled, all of them: every question once.
        p.scenes[1].bank = Some(Bank { draw: 0, shuffle: true });
        let r3 = Run::start_with_seed(&p, 0, 11);
        let mut qs: Vec<usize> = r3.seq.iter().copied().filter(|i| (1..=4).contains(i)).collect();
        qs.sort_unstable();
        assert_eq!(qs, [1, 2, 3, 4]);
    }
}
