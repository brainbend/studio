//! More tools for AI: moving and copying slides, video and audio on slides, spelling, a map of where learners can go, and
//! triggers, variables and animations in plain words (so an AI tool need not write the model's JSON for the common cases).

use super::*;
use crate::mcp_tools::*;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashSet};

/// The entrance and exit effects by the names an AI tool gives them.
const EFFECTS: [(&str, EffectKind); 15] = [
    ("fade", EffectKind::Fade), ("slide_left", EffectKind::SlideLeft), ("slide_right", EffectKind::SlideRight), ("slide_up", EffectKind::SlideUp),
    ("slide_down", EffectKind::SlideDown), ("zoom", EffectKind::Zoom), ("wipe", EffectKind::Wipe), ("spin_quarter", EffectKind::SpinQuarter),
    ("spin_half", EffectKind::SpinHalf), ("spin_full", EffectKind::SpinFull), ("wheel", EffectKind::Wheel), ("split_vertical_out", EffectKind::SplitVerticalOut),
    ("split_vertical_in", EffectKind::SplitVerticalIn), ("split_horizontal_out", EffectKind::SplitHorizontalOut), ("split_horizontal_in", EffectKind::SplitHorizontalIn),
];

fn key(s: &str) -> String { s.trim().to_lowercase().replace([' ', '-'], "_") }

fn names<T>(list: &[(&str, T)]) -> String { list.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ") }

/// A value for a variable or a condition: true or false, a number, or text.
fn value_arg(v: &Value, what: &str) -> Result<brainbend_doc::Value, String> {
    match v {
        Value::Bool(b) => Ok(brainbend_doc::Value::Bool(*b)),
        Value::Number(n) => Ok(brainbend_doc::Value::Num(n.as_f64().unwrap_or(0.0))),
        Value::String(s) => Ok(brainbend_doc::Value::Text(s.clone())),
        _ => Err(format!("`{what}` must be true or false, a number or text.")),
    }
}

impl App {
    // ---- slides ----

    /// Moves a slide to a new place in the list (within its scene).
    pub(super) fn mcp_move_slide(&mut self, a: &Value, count: usize) -> Result<String, String> {
        let (from, to) = (slide_arg(a, "slide", count)?, slide_arg(a, "to", count).map_err(|e| format!("For `to`, {e}"))?);
        let p = self.project.as_ref().unwrap();
        if p.slide(from).scene != p.slide(to).scene { return Err(format!("Slides {} and {} are in different scenes, and a slide stays in its own scene.", from + 1, to + 1)); }
        if from != to {
            self.snapshot();
            let p = self.project.as_mut().unwrap();
            let s = p.slides.remove(from);
            p.slides.insert(to, s);
            self.view.slide = to;
            self.dirty = true;
        }
        self.status = format!("AI tool: moved slide {} to place {}", from + 1, to + 1);
        done(json!({ "moved": from + 1, "now_number": to + 1, "order": self.project.as_ref().unwrap().slides.iter().enumerate().map(|(i, s)| format!("{}. {}", i + 1, s.name)).collect::<Vec<_>>() }))
    }

    /// Copies a slide, right after it.
    pub(super) fn mcp_duplicate_slide(&mut self, a: &Value, count: usize) -> Result<String, String> {
        let i = slide_arg(a, "slide", count)?;
        self.duplicate_slide(i);
        self.status = format!("AI tool: copied slide {}", i + 1);
        let p = self.project.as_ref().unwrap();
        done(json!({ "copy_number": i + 2, "name": p.slides[i + 1].name, "note": "Its objects have new ids; use get_slide to see them." }))
    }

    /// A video or audio file on a slide, from a web address or a file on this computer.
    pub(super) fn mcp_add_slide_media(&mut self, a: &Value, count: usize, video: bool) -> Result<String, String> {
        let i = slide_arg(a, "slide", count)?;
        let (url, path) = (text_arg(a, "url")?, text_arg(a, "path")?);
        let file = match (url.as_deref(), path.as_deref()) {
            (Some(_), Some(_)) => return Err("Give `url` or `path`, not both.".into()),
            (None, None) => return Err("Give `url` (a web address) or `path` (the full path of a file on this computer).".into()),
            (None, Some(p)) => { let pb = std::path::PathBuf::from(p); if !pb.is_absolute() { return Err("`path` must be the full path of a file, starting from the root of the disk.".into()); } pb }
            (Some(u), None) => crate::mcp_lesson::download_media(u, video)?,
        };
        let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        let ok: &[&str] = if video { &["mp4", "m4v", "webm"] } else { &["mp3", "wav", "ogg", "oga", "m4a"] };
        if !ok.contains(&ext.as_str()) {
            if url.is_some() { let _ = std::fs::remove_file(&file); }
            return Err(format!("A {} file must be {}, not .{ext}.", if video { "video" } else { "audio" }, ok.join(", ")));
        }
        self.view.slide = i;
        self.view.layer = 0;
        let added = if video { self.insert_video_file(&file) } else { self.insert_audio_file(&file) };
        if url.is_some() { let _ = std::fs::remove_file(&file); }
        if !added { return Err(self.status.clone()); }
        let (li, oi) = self.view.selected.ok_or("The file was added but could not be found again.")?;
        let o = &mut self.project.as_mut().unwrap().slides[i].layers[li].objects[oi];
        if let Some(n) = text_arg(a, "name")?.filter(|n| !n.trim().is_empty()) { o.name = n.trim().to_string(); }
        if let Some(d) = text_arg(a, "alt")? { o.alt = d; }
        if let Some(v) = num_arg(a, "x", -20_000.0, 20_000.0)? { o.x = v.round(); }
        if let Some(v) = num_arg(a, "y", -20_000.0, 20_000.0)? { o.y = v.round(); }
        if let Some(v) = num_arg(a, "width", 20.0, 20_000.0)? { o.w = v.round(); }
        if let Some(v) = num_arg(a, "height", 20.0, 20_000.0)? { o.h = v.round(); }
        let described = describe_object(o);
        self.dirty = true;
        self.status = format!("AI tool: added {} to slide {}", if video { "a video" } else { "audio" }, i + 1);
        done(json!({ "added": described, "note": if video { "Videos need a description (alt) and captions for accessibility; check_accessibility lists what is missing." } else { "Audio needs a description (alt); check_accessibility lists what is missing." } }))
    }

    // ---- spelling ----

    /// Misspelled words in the project's text, with suggestions.
    pub(super) fn mcp_check_spelling(&mut self, a: &Value) -> Result<String, String> {
        let p = self.committed().ok_or("No project is open.")?;
        let only = match a.get("slide").filter(|v| !v.is_null()) { None => None, Some(_) => Some(slide_arg(a, "slide", p.slides.len().max(p.lesson.as_ref().map_or(0, |l| l.sections.len())))?) };
        let found: Vec<Value> = brainbend_spell::check_project(&p, &HashSet::new()).into_iter().filter(|m| only.is_none_or(|s| m.slide == s)).map(|m| {
            json!({ "number": m.slide + 1, "where": format!("{:?}", m.place), "word": m.word, "context": m.context, "suggestions": brainbend_spell::suggest(&m.word).into_iter().take(3).collect::<Vec<_>>() })
        }).collect();
        done(json!({
            "misspelled": found.len(), "words": found,
            "next": if found.is_empty() { "No misspellings found." } else { "Fix the real mistakes (update the text). For a name, product or term that is spelled right, add it with add_custom_words so it is not flagged again." },
        }))
    }

    /// Words the project spells its own way (names, products, terms), so the spell checker stops flagging them.
    pub(super) fn mcp_add_custom_words(&mut self, a: &Value) -> Result<String, String> {
        let words: Vec<String> = a.get("words").and_then(Value::as_array).map(|l| l.iter().filter_map(|w| w.as_str()).map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).collect()).filter(|l: &Vec<String>| !l.is_empty()).ok_or("`words` must be a list of words.")?;
        self.snapshot();
        let p = self.project.as_mut().ok_or("No project is open.")?;
        let mut added = vec![];
        for w in words { if !p.custom_words.contains(&w) { p.custom_words.push(w.clone()); added.push(w); } }
        self.dirty = true;
        done(json!({ "added": added, "dictionary_size": p.custom_words.len() }))
    }

    // ---- where learners can go ----

    /// Which slides a learner can reach from the first one, and which lead nowhere.
    pub(super) fn mcp_check_navigation(&mut self) -> Result<String, String> {
        let p = self.committed().ok_or("No project is open.")?;
        let n = p.slides.len();
        let index = |id: &str| p.slides.iter().position(|s| s.id == id);
        let mut exits: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];
        for (i, s) in p.slides.iter().enumerate() {
            let overrides_next = s.triggers.iter().any(|t| matches!(t.event, Event::NextButton));
            if i + 1 < n && !overrides_next { exits[i].insert(i + 1); }
            for t in &s.triggers {
                match &t.action {
                    Action::JumpToSlide(id) => { if let Some(j) = index(id) { exits[i].insert(j); } }
                    Action::NextSlide if i + 1 < n => { exits[i].insert(i + 1); }
                    Action::PreviousSlide if i > 0 => { exits[i].insert(i - 1); }
                    _ => {}
                }
            }
        }
        let mut seen = vec![false; n];
        let mut todo = vec![0usize];
        while let Some(i) = todo.pop() {
            if i >= n || seen[i] { continue; }
            seen[i] = true;
            todo.extend(exits[i].iter().copied());
        }
        let name = |i: usize| format!("{} ({})", i + 1, p.slides[i].name);
        let unreachable: Vec<String> = (0..n).filter(|i| !seen[*i]).map(name).collect();
        let dead_ends: Vec<String> = (0..n.saturating_sub(1)).filter(|i| seen[*i] && exits[*i].is_empty()).map(name).collect();
        let map: Vec<String> = (0..n).map(|i| format!("{} -> {}", i + 1, if exits[i].is_empty() { "(nothing)".into() } else { exits[i].iter().map(|j| (j + 1).to_string()).collect::<Vec<_>>().join(", ") })).collect();
        done(json!({
            "slides": n, "map": map, "unreachable_slides": unreachable, "dead_ends": dead_ends,
            "note": "Worked out from the next-slide order and the triggers that go to a slide; it ignores conditions, the slide's own navigation rules and the player's menu, so a slide listed as unreachable may still be reachable from the menu.",
            "next": if unreachable.is_empty() && dead_ends.is_empty() { "Every slide can be reached and none is a dead end." } else { "Add a button or trigger that reaches each unreachable slide, and a way forward from each dead end (or confirm they are meant to be)." },
        }))
    }

    // ---- variables and triggers ----

    /// A variable triggers and conditions can use.
    pub(super) fn mcp_add_variable(&mut self, a: &Value) -> Result<String, String> {
        let name = text_arg(a, "name")?.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).ok_or("`name` must be the variable's name, such as \"visited_safety\".")?;
        let initial = match a.get("initial") { None | Some(Value::Null) => brainbend_doc::Value::Bool(false), Some(v) => value_arg(v, "initial")? };
        let p = self.project.as_ref().ok_or("No project is open.")?;
        if p.variables.iter().any(|v| v.name.eq_ignore_ascii_case(&name)) { return Err(format!("There is already a variable called {name}.")); }
        let id = self.new_id("var");
        self.snapshot();
        self.project.as_mut().unwrap().variables.push(Variable { id: id.clone(), name: name.clone(), initial: initial.clone(), built_in: false });
        self.dirty = true;
        done(json!({ "variable": name, "starts_as": format!("{initial:?}"), "note": "Use its name in add_trigger (set_variable, adjust_variable, variable_changed) and in conditions." }))
    }

    /// Adds a trigger from plain words.
    pub(super) fn mcp_add_trigger(&mut self, a: &Value, count: usize) -> Result<String, String> {
        let i = slide_arg(a, "slide", count)?;
        let p = self.project.as_ref().unwrap();
        let slide = &p.slides[i];
        let var_id = |v: &Value, what: &str| -> Result<String, String> {
            let n = v.as_str().ok_or_else(|| format!("`{what}` must be a variable's name; add one with add_variable."))?;
            p.variables.iter().find(|x| x.name.eq_ignore_ascii_case(n) || x.id == n).map(|x| x.id.clone()).ok_or_else(|| format!("There is no variable called {n:?}. Add it with add_variable first."))
        };
        let object_id = |which: &str| -> Result<String, String> { let (li, oi) = find_object(slide, which)?; Ok(slide.layers[li].objects[oi].id.clone()) };
        let layer_id = |which: &str| -> Result<String, String> {
            slide.layers.iter().find(|l| l.id == which || l.name.eq_ignore_ascii_case(which)).map(|l| l.id.clone())
                .ok_or_else(|| format!("There is no layer called {which:?} on slide {}; its layers are {}.", i + 1, slide.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>().join(", ")))
        };
        let owner = match (text_arg(a, "object")?, text_arg(a, "layer")?) {
            (Some(_), Some(_)) => return Err("Give `object` or `layer`, not both. Leave both out for a trigger of the slide itself.".into()),
            (Some(o), None) => Owner::Object(object_id(&o)?),
            (None, Some(l)) => Owner::Layer(layer_id(&l)?),
            (None, None) => Owner::Slide,
        };
        let on_object = |owner: &Owner| -> Result<String, String> { match owner { Owner::Object(id) => Ok(id.clone()), _ => Err("This event needs `object` (the object it belongs to).".into()) } };
        let ev = key(&text_arg(a, "event")?.ok_or("`event` is needed: click, hover, double_click, mouse_leave, slide_start, layer_start, slide_end, next_button, previous_button, key_press, media_ended, media_reaches, timeline_reaches, variable_changed or state_changed.")?);
        let event = match ev.as_str() {
            "click" => Event::Click, "hover" => Event::Hover, "double_click" => Event::DoubleClick, "mouse_leave" => Event::MouseLeave,
            "slide_start" => Event::SlideStart, "layer_start" => Event::LayerStart, "slide_end" => Event::SlideEnd,
            "next_button" => Event::NextButton, "previous_button" => Event::PreviousButton, "media_ended" => Event::MediaEnded,
            "key_press" => Event::KeyPress(text_arg(a, "key")?.filter(|k| !k.is_empty()).ok_or("`key` is needed for key_press, such as \"Enter\" or \"a\".")?),
            "media_reaches" => Event::MediaReaches(num_arg(a, "ms", 0.0, 86_400_000.0)?.ok_or("`ms` is needed: the time in milliseconds.")? as u32),
            "timeline_reaches" => Event::TimelineReaches(num_arg(a, "ms", 0.0, 86_400_000.0)?.ok_or("`ms` is needed: the time in milliseconds.")? as u32),
            "variable_changed" => Event::VariableChanged(var_id(a.get("variable").unwrap_or(&Value::Null), "variable")?),
            "state_changed" => Event::StateChanged(on_object(&owner)?, text_arg(a, "state")?.unwrap_or_default()),
            _ => return Err(format!("Unknown event {ev:?}. Use click, hover, double_click, mouse_leave, slide_start, layer_start, slide_end, next_button, previous_button, key_press, media_ended, media_reaches, timeline_reaches, variable_changed or state_changed.")),
        };
        // A slide number or a name: either may arrive as a number or as text.
        let target = a.get("target").and_then(|v| v.as_str().map(str::to_string).or_else(|| v.as_u64().map(|n| n.to_string())));
        let need_target = |what: &str| -> Result<String, String> { target.clone().ok_or_else(|| format!("`target` is needed for {what}.")) };
        let act = key(&text_arg(a, "action")?.ok_or("`action` is needed: go_to_slide, next_slide, previous_slide, show_layer, hide_layer, show_object, hide_object, set_object_state, set_variable, adjust_variable, open_url, play_media, pause_media, stop_media, play_animation, complete_course, exit_course or restart_course.")?);
        let action = match act.as_str() {
            "go_to_slide" => { let n = target.as_deref().and_then(|t| t.trim().parse::<usize>().ok()).ok_or("`target` must be a slide number for go_to_slide.")?; if n == 0 || n > count { return Err(format!("There is no slide {n}.")); } Action::JumpToSlide(p.slides[n - 1].id.clone()) }
            "next_slide" => Action::NextSlide, "previous_slide" => Action::PreviousSlide,
            "show_layer" => Action::ShowLayer(layer_id(&need_target("show_layer (a layer's name)")?)?),
            "hide_layer" => Action::HideLayer(layer_id(&need_target("hide_layer (a layer's name)")?)?),
            "show_object" => Action::ShowObject(object_id(&need_target("show_object (an object's name)")?)?),
            "hide_object" => Action::HideObject(object_id(&need_target("hide_object (an object's name)")?)?),
            "play_media" => Action::PlayMedia(object_id(&need_target("play_media (a video or audio object's name)")?)?),
            "pause_media" => Action::PauseMedia(object_id(&need_target("pause_media (a video or audio object's name)")?)?),
            "stop_media" => Action::StopMedia(object_id(&need_target("stop_media (a video or audio object's name)")?)?),
            "play_animation" => Action::PlayAnimation(object_id(&need_target("play_animation (an object's name)")?)?),
            "set_object_state" => Action::SetObjectState { object: object_id(&need_target("set_object_state (an object's name)")?)?, state: text_arg(a, "state")?.filter(|s| !s.is_empty()).ok_or("`state` is needed: the name of one of the object's states.")? },
            "set_variable" => Action::SetVariable { variable: var_id(a.get("variable").unwrap_or(&Value::Null), "variable")?, value: value_arg(a.get("value").unwrap_or(&Value::Null), "value")? },
            "adjust_variable" => {
                let op = match key(&text_arg(a, "op")?.unwrap_or_else(|| "add".into())).as_str() { "add" => AdjustOp::Add, "subtract" => AdjustOp::Subtract, "multiply" => AdjustOp::Multiply, "divide" => AdjustOp::Divide, "append" => AdjustOp::Append, o => return Err(format!("`op` must be add, subtract, multiply, divide or append, not {o:?}.")) };
                Action::AdjustVariable { variable: var_id(a.get("variable").unwrap_or(&Value::Null), "variable")?, op, value: value_arg(a.get("value").unwrap_or(&Value::Null), "value")? }
            }
            "open_url" => Action::OpenUrl(text_arg(a, "url")?.filter(|u| u.starts_with("http://") || u.starts_with("https://") || u.starts_with("mailto:")).ok_or("`url` must be a web or mail address (http, https or mailto).")?),
            "complete_course" => Action::CompleteCourse, "exit_course" => Action::ExitCourse, "restart_course" => Action::RestartCourse,
            _ => return Err(format!("Unknown action {act:?}. Use go_to_slide, next_slide, previous_slide, show_layer, hide_layer, show_object, hide_object, set_object_state, set_variable, adjust_variable, open_url, play_media, pause_media, stop_media, play_animation, complete_course, exit_course or restart_course.")),
        };
        let mut conditions = vec![];
        if let Some(list) = a.get("conditions").filter(|v| !v.is_null()) {
            for c in list.as_array().ok_or("`conditions` must be a list of { variable, is, value }.")? {
                let cmp = match key(c.get("is").and_then(Value::as_str).unwrap_or("eq")).as_str() { "eq" | "equals" => Cmp::Eq, "ne" | "not_equal" => Cmp::Ne, "gt" => Cmp::Gt, "lt" => Cmp::Lt, "ge" => Cmp::Ge, "le" => Cmp::Le, o => return Err(format!("A condition's `is` must be eq, ne, gt, lt, ge or le, not {o:?}.")) };
                conditions.push(Condition { variable: var_id(c.get("variable").unwrap_or(&Value::Null), "a condition's variable")?, cmp, value: value_arg(c.get("value").unwrap_or(&Value::Null), "a condition's value")?, or_with_previous: c.get("or").and_then(Value::as_bool).unwrap_or(false) });
            }
        }
        let id = self.new_id("trig");
        self.snapshot();
        self.project.as_mut().unwrap().slides[i].triggers.push(Trigger { id: id.clone(), owner, event, action, conditions });
        self.view.slide = i;
        self.dirty = true;
        self.status = format!("AI tool: added a {ev} trigger on slide {}", i + 1);
        done(json!({ "trigger": id, "slide": i + 1, "event": ev, "action": act, "note": "get_slide lists the slide's triggers; remove_trigger takes one away." }))
    }

    /// Takes a trigger away.
    pub(super) fn mcp_remove_trigger(&mut self, a: &Value, count: usize) -> Result<String, String> {
        let i = slide_arg(a, "slide", count)?;
        let id = text_arg(a, "trigger")?.ok_or("`trigger` must be a trigger's id from get_slide.")?;
        if !self.project.as_ref().unwrap().slides[i].triggers.iter().any(|t| t.id == id) { return Err(format!("Slide {} has no trigger with id {id}; get_slide lists them.", i + 1)); }
        self.snapshot();
        self.project.as_mut().unwrap().slides[i].triggers.retain(|t| t.id != id);
        self.dirty = true;
        done(json!({ "removed": id }))
    }

    // ---- animation ----

    /// Gives an object an entrance, exit, emphasis or motion path, or takes it away.
    pub(super) fn mcp_animate(&mut self, a: &Value, count: usize) -> Result<String, String> {
        let i = slide_arg(a, "slide", count)?;
        let which = text_arg(a, "object")?.ok_or("`object` must be an object's name or id from get_slide.")?;
        let (li, oi) = find_object(&self.project.as_ref().unwrap().slides[i], &which)?;
        let when = key(&text_arg(a, "when")?.ok_or("`when` is needed: entrance, exit, emphasis or motion.")?);
        let remove = a.get("remove").and_then(Value::as_bool).unwrap_or(false);
        let delay = num_arg(a, "delay_ms", 0.0, 600_000.0)?.unwrap_or(0.0) as u32;
        let duration = num_arg(a, "duration_ms", 50.0, 600_000.0)?;
        let effect = text_arg(a, "effect")?.map(|e| key(&e));
        let new: Result<Option<Anim>, String> = (|| {
            let effect_kind = |e: &Option<String>| -> Result<EffectKind, String> {
                let e = e.as_deref().ok_or_else(|| format!("`effect` is needed: {}.", names(&EFFECTS)))?;
                EFFECTS.iter().find(|(n, _)| *n == e).map(|(_, k)| *k).ok_or_else(|| format!("Unknown effect {e:?}. Use {}.", names(&EFFECTS)))
            };
            let new = match (when.as_str(), remove) {
                ("entrance" | "exit" | "emphasis" | "motion", true) => None,
                ("entrance" | "exit", false) => Some(Anim::Effect(Entrance { kind: effect_kind(&effect)?, delay_ms: delay, duration_ms: duration.unwrap_or(500.0) as u32 })),
                ("emphasis", false) => {
                    const EM: [(&str, EmphasisKind); 7] = [("pulse", EmphasisKind::Pulse), ("spin", EmphasisKind::Spin), ("grow", EmphasisKind::Grow), ("shake", EmphasisKind::Shake), ("flash", EmphasisKind::Flash), ("bounce", EmphasisKind::Bounce), ("swing", EmphasisKind::Swing)];
                    let e = effect.as_deref().ok_or_else(|| format!("`effect` is needed: {}.", names(&EM)))?;
                    let kind = EM.iter().find(|(n, _)| *n == e).map(|(_, k)| *k).ok_or_else(|| format!("Unknown emphasis {e:?}. Use {}.", names(&EM)))?;
                    Some(Anim::Emphasis(Emphasis { kind, delay_ms: delay, duration_ms: duration.unwrap_or(900.0) as u32, repeat: num_arg(a, "repeat", 0.0, 1000.0)?.unwrap_or(1.0) as u32 }))
                }
                ("motion", false) => {
                    let dir = effect.as_deref().ok_or("`effect` is needed for motion: right, left, up, down, arc, circle or zigzag.")?;
                    let preset = match dir { "right" => PathPreset::Right, "left" => PathPreset::Left, "up" => PathPreset::Up, "down" => PathPreset::Down, "arc" => PathPreset::Arc, "circle" => PathPreset::Circle, "zigzag" => PathPreset::Zigzag, o => return Err(format!("Unknown motion {o:?}. Use right, left, up, down, arc, circle or zigzag.")) };
                    let mut m = MotionPath::preset(preset);
                    if let Some(d) = num_arg(a, "distance", 20.0, 5000.0)? { let k = d / 300.0; for pt in &mut m.points { pt.0 *= k; pt.1 *= k; } }
                    m.delay_ms = delay;
                    if let Some(d) = duration { m.duration_ms = d as u32; }
                    Some(Anim::Motion(m))
                }
                (o, _) => return Err(format!("`when` must be entrance, exit, emphasis or motion, not {o:?}.")),
            };
            Ok(new)
        })();
        let new = new?;
        self.snapshot();
        Self::set_anim(&mut self.project.as_mut().unwrap().slides[i].layers[li].objects[oi], &when, new);
        self.dirty = true;
        self.view.slide = i;
        let o = &self.project.as_ref().unwrap().slides[i].layers[li].objects[oi];
        done(json!({ "object": describe_object(o), "note": "Animations play when the object's layer or slide shows. To start one from a click, use add_trigger with play_animation (emphasis and motion) or show_object." }))
    }

    fn set_anim(o: &mut Object, when: &str, new: Option<Anim>) {
        match (when, new) {
            ("entrance", Some(Anim::Effect(e))) => o.entrance = Some(e),
            ("exit", Some(Anim::Effect(e))) => o.exit = Some(e),
            ("emphasis", Some(Anim::Emphasis(e))) => o.emphasis = Some(e),
            ("motion", Some(Anim::Motion(m))) => o.motion = Some(m),
            ("entrance", None) => o.entrance = None,
            ("exit", None) => o.exit = None,
            ("emphasis", None) => o.emphasis = None,
            ("motion", None) => o.motion = None,
            _ => {}
        }
    }
}

enum Anim { Effect(Entrance), Emphasis(Emphasis), Motion(MotionPath) }

#[cfg(test)]
mod tests {
    use super::*;

    fn run(a: &mut App, name: &str, args: Value) -> Result<Value, String> { a.mcp_run(name, &args).map(|t| serde_json::from_str(&t).expect("a tool answers in JSON")) }

    /// A project of three slides, the second with a text box called "Heading".
    fn three() -> App {
        let mut a = App::default();
        a.new_project();
        run(&mut a, "add_slide", json!({ "name": "Second" })).unwrap();
        run(&mut a, "add_slide", json!({ "name": "Third" })).unwrap();
        run(&mut a, "add_text", json!({ "slide": 2, "text": "Stay safe", "name": "Heading" })).unwrap();
        a.dirty = false;
        a
    }

    fn names(a: &App) -> Vec<String> { a.project.as_ref().unwrap().slides.iter().map(|s| s.name.clone()).collect() }

    #[test]
    fn a_slide_is_moved_and_copied_and_both_can_be_undone() {
        let mut a = three();
        let first = names(&a)[0].clone();
        let r = run(&mut a, "move_slide", json!({ "slide": 3, "to": 1 })).unwrap();
        assert_eq!(names(&a), vec!["Third".to_string(), first.clone(), "Second".into()]);
        assert_eq!(r["now_number"], 1);
        run(&mut a, "undo", json!({})).unwrap();
        assert_eq!(names(&a), vec![first, "Second".to_string(), "Third".into()]);
        let c = run(&mut a, "duplicate_slide", json!({ "slide": 2 })).unwrap();
        assert_eq!(c["copy_number"], 3);
        assert_eq!(names(&a).len(), 4);
        assert!(a.project.as_ref().unwrap().slides[2].layers[0].objects.iter().any(|o| o.name == "Heading"), "the copy has the objects");
        assert_ne!(a.project.as_ref().unwrap().slides[1].layers[0].objects[0].id, a.project.as_ref().unwrap().slides[2].layers[0].objects[0].id, "with ids of their own");
        assert!(run(&mut a, "move_slide", json!({ "slide": 9, "to": 1 })).unwrap_err().contains("no slide 9"));
    }

    #[test]
    fn misspellings_are_found_with_suggestions_and_a_custom_word_stops_being_flagged() {
        let mut a = three();
        run(&mut a, "add_text", json!({ "slide": 1, "text": "Welcome to Brainbend. Safty first.", "name": "Intro" })).unwrap();
        let r = run(&mut a, "check_spelling", json!({})).unwrap();
        let words: Vec<&str> = r["words"].as_array().unwrap().iter().map(|w| w["word"].as_str().unwrap()).collect();
        assert!(words.contains(&"Safty") && words.contains(&"Brainbend"), "{words:?}");
        let safty = r["words"].as_array().unwrap().iter().find(|w| w["word"] == "Safty").unwrap();
        assert!(safty["suggestions"].as_array().unwrap().iter().any(|s| s == "Safety"));
        run(&mut a, "add_custom_words", json!({ "words": ["Brainbend", "brainbend"] })).unwrap();
        let after = run(&mut a, "check_spelling", json!({ "slide": 1 })).unwrap();
        let left: Vec<&str> = after["words"].as_array().unwrap().iter().map(|w| w["word"].as_str().unwrap()).collect();
        assert_eq!(left, vec!["Safty"]);
        // It works on a web lesson too.
        let mut w = App::default();
        w.new_lesson_project(ProjectKind::WebLesson);
        assert!(run(&mut w, "check_spelling", json!({})).is_ok());
    }

    #[test]
    fn a_trigger_is_added_in_plain_words_checked_and_removed() {
        let mut a = three();
        run(&mut a, "add_variable", json!({ "name": "visited_safety" })).unwrap();
        assert!(run(&mut a, "add_variable", json!({ "name": "Visited_Safety" })).unwrap_err().contains("already"));
        let t = run(&mut a, "add_trigger", json!({ "slide": 2, "object": "Heading", "event": "click", "action": "set_variable", "variable": "visited_safety", "value": true })).unwrap();
        let id = t["trigger"].as_str().unwrap().to_string();
        run(&mut a, "add_trigger", json!({ "slide": 2, "object": "Heading", "event": "click", "action": "go_to_slide", "target": 3,
            "conditions": [{ "variable": "visited_safety", "is": "eq", "value": true }] })).unwrap();
        let s = &a.project.as_ref().unwrap().slides[1];
        assert_eq!(s.triggers.len(), 2);
        assert!(matches!(&s.triggers[0].action, Action::SetVariable { value: brainbend_doc::Value::Bool(true), .. }));
        assert!(matches!(&s.triggers[1].action, Action::JumpToSlide(id) if *id == a.project.as_ref().unwrap().slides[2].id) && s.triggers[1].conditions.len() == 1);
        assert!(a.project.as_ref().unwrap().check().iter().all(|i| !i.message.contains("A trigger")), "no trigger is broken");
        assert!(run(&mut a, "add_trigger", json!({ "slide": 2, "event": "click", "action": "next_slide", "object": "Nothing" })).is_err());
        assert!(run(&mut a, "add_trigger", json!({ "slide": 2, "event": "click", "action": "set_variable", "variable": "nope", "value": 1 })).unwrap_err().contains("add_variable"));
        assert!(run(&mut a, "add_trigger", json!({ "slide": 2, "event": "wiggle", "action": "next_slide" })).unwrap_err().contains("Unknown event"));
        assert!(run(&mut a, "add_trigger", json!({ "slide": 2, "event": "click", "action": "go_to_slide", "target": 9 })).unwrap_err().contains("no slide 9"));
        assert!(run(&mut a, "add_trigger", json!({ "slide": 2, "event": "timeline_reaches", "action": "show_layer", "target": "Missing" })).is_err());
        run(&mut a, "remove_trigger", json!({ "slide": 2, "trigger": id })).unwrap();
        assert_eq!(a.project.as_ref().unwrap().slides[1].triggers.len(), 1);
        assert!(run(&mut a, "remove_trigger", json!({ "slide": 2, "trigger": "nope" })).is_err());
    }

    #[test]
    fn the_map_of_where_learners_can_go_finds_a_slide_nobody_reaches() {
        let mut a = three();
        let r = run(&mut a, "check_navigation", json!({})).unwrap();
        assert_eq!(r["unreachable_slides"].as_array().unwrap().len(), 0, "in order, every slide follows the one before");
        run(&mut a, "add_trigger", json!({ "slide": 1, "event": "next_button", "action": "go_to_slide", "target": 3 })).unwrap();
        let r = run(&mut a, "check_navigation", json!({})).unwrap();
        let lost: Vec<&str> = r["unreachable_slides"].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect();
        assert_eq!(lost.len(), 1, "{lost:?}");
        assert!(lost[0].starts_with("2 ("), "{lost:?}");
    }

    #[test]
    fn an_object_is_given_an_entrance_an_emphasis_and_a_motion_and_they_can_be_taken_away() {
        let mut a = three();
        run(&mut a, "animate", json!({ "slide": 2, "object": "Heading", "when": "entrance", "effect": "zoom", "duration_ms": 800, "delay_ms": 100 })).unwrap();
        run(&mut a, "animate", json!({ "slide": 2, "object": "Heading", "when": "emphasis", "effect": "pulse", "repeat": 3 })).unwrap();
        run(&mut a, "animate", json!({ "slide": 2, "object": "Heading", "when": "motion", "effect": "right", "distance": 600 })).unwrap();
        run(&mut a, "animate", json!({ "slide": 2, "object": "Heading", "when": "exit", "effect": "fade" })).unwrap();
        let o = &a.project.as_ref().unwrap().slides[1].layers[0].objects[0];
        assert_eq!(o.entrance, Some(Entrance { kind: EffectKind::Zoom, delay_ms: 100, duration_ms: 800 }));
        assert_eq!(o.emphasis.map(|e| (e.kind, e.repeat)), Some((EmphasisKind::Pulse, 3)));
        assert_eq!(o.motion.as_ref().map(|m| m.points.last().copied()), Some(Some((600.0, 0.0))));
        assert!(o.exit.is_some());
        run(&mut a, "animate", json!({ "slide": 2, "object": "Heading", "when": "entrance", "remove": true })).unwrap();
        assert!(a.project.as_ref().unwrap().slides[1].layers[0].objects[0].entrance.is_none());
        assert!(run(&mut a, "animate", json!({ "slide": 2, "object": "Heading", "when": "entrance", "effect": "explode" })).unwrap_err().contains("Unknown effect"));
        assert!(run(&mut a, "animate", json!({ "slide": 2, "object": "Heading", "when": "sparkle", "effect": "fade" })).is_err());
        run(&mut a, "undo", json!({})).unwrap();
        run(&mut a, "undo", json!({})).unwrap();
        assert!(a.project.as_ref().unwrap().slides[1].layers[0].objects[0].entrance.is_some(), "each change is one undo step");
    }

    #[test]
    fn audio_goes_on_a_slide_from_a_file_and_the_wrong_kind_of_file_is_refused() {
        let mut a = three();
        let dir = std::env::temp_dir().join(format!("brainbend-media-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("hello.wav");
        // A tiny silent WAV: header and a few samples.
        let mut bytes = b"RIFF".to_vec();
        bytes.extend_from_slice(&(36u32 + 8).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        for v in [1u16, 1] { bytes.extend_from_slice(&v.to_le_bytes()); }
        bytes.extend_from_slice(&8000u32.to_le_bytes());
        bytes.extend_from_slice(&8000u32.to_le_bytes());
        for v in [1u16, 8] { bytes.extend_from_slice(&v.to_le_bytes()); }
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&8u32.to_le_bytes());
        bytes.extend_from_slice(&[128u8; 8]);
        std::fs::write(&wav, bytes).unwrap();
        let r = run(&mut a, "add_slide_audio", json!({ "slide": 3, "path": wav.to_str().unwrap(), "name": "Narration", "alt": "Narration for this slide" })).unwrap();
        assert_eq!(r["added"]["name"], "Narration");
        let objects = &a.project.as_ref().unwrap().slides[2].layers[0].objects;
        assert!(objects.iter().any(|o| matches!(o.kind, Kind::Audio) && o.alt == "Narration for this slide"));
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        assert!(run(&mut a, "add_slide_audio", json!({ "slide": 3, "path": dir.join("notes.txt").to_str().unwrap() })).unwrap_err().contains("must be mp3"));
        assert!(run(&mut a, "add_slide_video", json!({ "slide": 3, "path": "relative.mp4" })).unwrap_err().contains("full path"));
        assert!(run(&mut a, "add_slide_video", json!({ "slide": 3 })).unwrap_err().contains("url"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The new tools used together the way an AI would: a small branching course, built, checked, and taken back step by step.
    #[test]
    fn a_small_branching_course_is_built_with_the_new_tools_checked_and_undone() {
        let mut a = three();
        let steps_before = a.project.as_ref().unwrap().slides.len();
        run(&mut a, "add_variable", json!({ "name": "visited_safety", "initial": false })).unwrap();
        run(&mut a, "add_button", json!({ "slide": 1, "text": "Safety", "name": "Safety button", "action": "go_to_slide", "target": 2 })).unwrap();
        run(&mut a, "add_trigger", json!({ "slide": 1, "event": "next_button", "action": "go_to_slide", "target": 3 })).unwrap();
        run(&mut a, "add_trigger", json!({ "slide": 2, "event": "slide_start", "action": "set_variable", "variable": "visited_safety", "value": true })).unwrap();
        run(&mut a, "add_trigger", json!({ "slide": 2, "event": "slide_start", "action": "show_object", "target": "Heading",
            "conditions": [{ "variable": "visited_safety", "is": "eq", "value": true }] })).unwrap();
        run(&mut a, "animate", json!({ "slide": 2, "object": "Heading", "when": "entrance", "effect": "slide_left", "duration_ms": 500 })).unwrap();
        let copy = run(&mut a, "duplicate_slide", json!({ "slide": 2 })).unwrap();
        assert!(copy.to_string().contains('3'), "the copy follows the slide: {copy}");
        run(&mut a, "move_slide", json!({ "slide": 3, "to": 1 })).unwrap();
        let spelling = run(&mut a, "check_spelling", json!({})).unwrap();
        assert!(spelling.is_object() || spelling.is_array(), "{spelling}");
        let nav = run(&mut a, "check_navigation", json!({})).unwrap();
        assert!(nav["unreachable_slides"].is_array(), "{nav}");
        let access = run(&mut a, "check_accessibility", json!({})).unwrap();
        assert!(access.is_object() || access.is_array(), "{access}");
        assert_eq!(a.project.as_ref().unwrap().slides.len(), steps_before + 1);
        // Every change is one step; taking them all back leaves the project as it started.
        let back = |a: &App| { let p = a.project.as_ref().unwrap(); p.slides.len() == steps_before && p.slides.iter().all(|s| s.triggers.is_empty()) };
        for _ in 0..12 { if back(&a) || run(&mut a, "undo", json!({})).is_err() { break; } }
        assert_eq!(a.project.as_ref().unwrap().slides.len(), steps_before);
        assert!(a.project.as_ref().unwrap().slides.iter().all(|s| s.triggers.is_empty()), "no trigger is left");
    }
}
