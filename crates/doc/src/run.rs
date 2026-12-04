//! A run of a media lesson inside the editor ("Try It"): what the learner would do, and what the lesson would do in answer.
//!
//! It is the same rules as the published player's (`runtime.js`): triggers have an event, optional conditions and an action;
//! variables change; slides jump; layers show and hide; objects change state. The player is JavaScript and this is Rust, so each
//! rule exists twice and the two must be kept in step. What this does not run yet (timelines, animations, media, JavaScript,
//! the LMS) is not done silently: the run keeps a list of what was asked for and left out, for the editor to say.
use crate::*;
use std::collections::HashMap;

/// Triggers that start triggers (a variable changes, a state changes) go no deeper than this, as in the player.
const MAX_DEPTH: u8 = 20;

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

impl Run {
    /// Starts a run at `slide`: every variable at its starting value, and the slide as it shows when the learner arrives.
    pub fn start(p: &Project, slide: usize) -> Run {
        let mut r = Run { vars: p.variables.iter().map(|v| (v.id.clone(), v.initial.clone())).collect(), ..Run::default() };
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
        self.run_where(p, |t| matches!(t.event, Event::SlideStart));
    }

    /// What was asked for since the last call that this run does not do (each said once, in a few words).
    pub fn take_left_out(&mut self) -> Vec<String> { std::mem::take(&mut self.left_out) }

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
        self.press_state(p, id);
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
    pub fn can_step(&self, p: &Project, by: i32) -> bool {
        let to = self.slide as i32 + by;
        to >= 0 && (to as usize) < p.slides.len()
    }

    /// Whether the player's Next (or Previous) button would do something here: a slide to move to, or a trigger on the button.
    pub fn can_press(&self, p: &Project, next: bool) -> bool {
        self.can_step(p, if next { 1 } else { -1 })
            || self.slide(p).is_some_and(|s| s.triggers.iter().any(|t| if next { matches!(t.event, Event::NextButton) } else { matches!(t.event, Event::PreviousButton) }))
    }

    fn step(&mut self, p: &Project, by: i32) {
        if self.can_step(p, by) { self.enter(p, (self.slide as i32 + by) as usize); }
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

    fn show_layer(&mut self, p: &Project, id: &str) {
        let Some(slide) = self.slide(p) else { return };
        let Some(l) = slide.layers.iter().skip(1).find(|l| l.id == id) else { return };
        if self.layers.iter().any(|x| x == id) { return; }
        if l.hide_others { let gone: Vec<String> = std::mem::take(&mut self.layers); for g in gone { self.reset_layer(p, &g); } }
        self.layers.push(id.to_string());
        let id = id.to_string();
        self.run_where(p, |t| matches!(t.event, Event::LayerStart) && matches!(&t.owner, Owner::Layer(l) if *l == id));
    }

    fn hide_layer(&mut self, p: &Project, id: &str) {
        if !self.layers.iter().any(|x| x == id) { return; }
        self.layers.retain(|x| x != id);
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
            Action::JumpToSlide(id) => { if let Some(i) = p.slides.iter().position(|s| s.id == *id) { if i != self.slide { self.enter(p, i); } } }
            Action::NextSlide => self.step(p, 1),
            Action::PreviousSlide => self.step(p, -1),
            Action::RestartCourse => { *self = Run::start(p, 0); }
            Action::RunJavaScript(_) => self.skip("runs JavaScript"),
            Action::SeekTimeline { .. } => self.skip("moves a timeline or a video to a time"),
            Action::PlayAnimation(_) => self.skip("plays an animation"),
            Action::PlayMedia(_) | Action::PauseMedia(_) | Action::StopMedia(_) => self.skip("plays or stops a video or audio"),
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
        self.visible.get(&o.id).copied().unwrap_or(!o.hidden)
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
            trig("2", Owner::Object("b".into()), Event::Click, Action::PlayMedia("m".into())),
            trig("3", Owner::Object("c".into()), Event::Click, Action::RunJavaScript("y".into())),
        ];
        let mut r = Run::start(&p, 0);
        r.click(&p, "b");
        r.click(&p, "c");
        assert_eq!(r.take_left_out(), ["runs JavaScript", "plays or stops a video or audio"]);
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
}
