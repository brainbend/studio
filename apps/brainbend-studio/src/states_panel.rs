//! The States tab: a strip of cards (one per state of the selected object) and a toolbar.
//! While the tab is open the object takes the look of the state being viewed, so the ribbon, the Properties
//! panel and the canvas edit that state like any object; the look is copied back into the state when the frame ends.
use eframe::egui;
use brainbend_doc::{Gradient, Kind, Object, ObjectState, Paragraph, Rgba, Shadow, Shine, Slide, Stroke, TextStyle};
use std::collections::HashMap;

/// Objects that can have states. Media, hotspots, lines and sliders keep to their own controls.
pub fn supports_states(o: &Object) -> bool {
    !matches!(o.kind, Kind::Video | Kind::Audio | Kind::Hotspot | Kind::Line | Kind::LineUp | Kind::Slider(_) | Kind::Web(_) | Kind::Pano(_) | Kind::Unsupported(_))
}

/// The parts of an object a state restyles.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub fill: Option<Rgba>,
    pub gradient: Option<Gradient>,
    pub stroke: Option<Stroke>,
    pub shadow: Option<Shadow>,
    pub text: String,
    pub style: TextStyle,
    pub rich: Option<Vec<Paragraph>>,
    pub asset: Option<String>,
}

impl Look {
    pub fn of(o: &Object) -> Look {
        Look { fill: o.fill, gradient: o.gradient.clone(), stroke: o.stroke, shadow: o.shadow, text: o.text.clone(), style: o.style.clone(), rich: o.rich.clone(), asset: o.asset.clone() }
    }

    pub fn restore(&self, o: &mut Object) {
        o.fill = self.fill;
        o.gradient = self.gradient.clone();
        o.stroke = self.stroke;
        o.shadow = self.shadow;
        o.text = self.text.clone();
        o.style = self.style.clone();
        o.rich = self.rich.clone();
        o.asset = self.asset.clone();
    }
}

/// The object looks like `st` (a state's fill replaces any gradient; a picture state swaps the picture).
pub fn show_state(o: &mut Object, st: &ObjectState) {
    o.fill = st.fill;
    o.gradient = st.gradient.clone();
    o.stroke = st.stroke;
    o.shadow = st.shadow;
    o.text = st.text.clone();
    o.style = st.style.clone();
    o.rich = st.rich.clone();
    if let (Kind::Image, Some(a)) = (&o.kind, &st.asset) {
        o.asset = Some(a.clone());
    }
}

/// The object takes the look of its starting state.
pub fn sync_initial(o: &mut Object) {
    let Some(st) = o.states.iter().find(|s| s.name == o.initial_state).cloned() else { return };
    show_state(o, &st);
}

/// An open States tab. The viewed state's look sits on the object while the frame runs.
#[derive(Clone, Debug)]
pub struct Swap {
    slide: usize,
    id: String,
    viewed: String,
    /// The starting state's name when the swap began.
    initial_name: String,
    /// The object's own look before the viewed state's was put on it; `None` when the viewed state is the starting one.
    own: Option<Look>,
    /// Set while the state is being edited: its shapes are on the slide, among the objects of this layer, for the frame.
    edit: Option<EditPart>,
}

/// What it takes to put a state's shapes back where they belong at the end of the frame.
#[derive(Clone, Debug)]
struct EditPart {
    layer: usize,
    /// The ids of the layer's own objects before the shapes were put among them: anything else is a shape of the state.
    base: Vec<String>,
}

impl Swap {
    /// The object whose state is open.
    pub fn owner(&self) -> &str { &self.id }
    /// Whether an object on the slide this frame is one of the state's shapes (and not one of the slide's own).
    pub fn is_shape(&self, id: &str) -> bool { self.edit.as_ref().is_some_and(|e| !e.base.iter().any(|b| b == id)) && id != self.id }
    /// The state was renamed this frame: its shapes still go to it.
    pub fn renamed(&mut self, from: &str, to: &str) { if self.viewed == from { self.viewed = to.into(); } }
}

/// The shapes of `st`, put on the object's layer at the slide's own coordinates (they are saved measured from the object's corner).
fn raise_shapes(slides: &mut [Slide], slide: usize, id: &str, st: &ObjectState) -> Option<EditPart> {
    let sl = slides.get_mut(slide)?;
    let (li, o) = sl.layers.iter().enumerate().find_map(|(li, l)| l.objects.iter().find(|o| o.id == id).map(|o| (li, (o.x, o.y))))?;
    let layer = &mut sl.layers[li];
    let base = layer.objects.iter().map(|x| x.id.clone()).collect();
    // The shapes are on the slide now; the state holds them again when the frame ends (`lower_shapes`).
    if let Some(own) = layer.objects.iter_mut().find(|x| x.id == id).and_then(|x| x.states.iter_mut().find(|s| s.name == st.name)) { own.extras.clear(); }
    for e in &st.extras {
        let mut e = e.clone();
        e.x += o.0;
        e.y += o.1;
        layer.objects.push(e);
    }
    Some(EditPart { layer: li, base })
}

/// Take the state's shapes off the layer (the objects that were not there before) and save them in the state, measured from the object.
fn lower_shapes(slides: &mut [Slide], slide: usize, swap: &Swap) {
    let Some(part) = &swap.edit else { return };
    let Some(layer) = slides.get_mut(slide).and_then(|s| s.layers.get_mut(part.layer)) else { return };
    let Some((ox, oy)) = layer.objects.iter().find(|o| o.id == swap.id).map(|o| (o.x, o.y)) else { return };
    let (own, shapes): (Vec<Object>, Vec<Object>) = std::mem::take(&mut layer.objects).into_iter().partition(|o| part.base.iter().any(|b| *b == o.id));
    layer.objects = own;
    let Some(st) = layer.objects.iter_mut().find(|o| o.id == swap.id).and_then(|o| o.states.iter_mut().find(|s| s.name == swap.viewed)) else { return };
    st.extras = shapes.into_iter().map(|mut e| { e.x -= ox; e.y -= oy; e }).collect();
}

fn find_object<'a>(slides: &'a mut [Slide], slide: usize, id: &str) -> Option<&'a mut Object> {
    slides.get_mut(slide)?.layers.iter_mut().flat_map(|l| l.objects.iter_mut()).find(|o| o.id == id)
}

/// Put the viewed state's look on the object. Returns the swap to undo at the end of the frame. While the state is being edited
/// (`editing`) its shapes go on the slide too, so the canvas, the insert bar and the panels work on them like any objects.
pub fn begin(slides: &mut [Slide], slide: usize, id: &str, viewed: &str, editing: bool) -> Option<Swap> {
    let o = find_object(slides, slide, id)?;
    if o.states.is_empty() || !supports_states(o) { return None; }
    let st = o.states.iter().find(|s| s.name == viewed)?.clone();
    let own = (st.name != o.initial_state).then(|| Look::of(o));
    if own.is_some() { show_state(o, &st); }
    let initial_name = o.initial_state.clone();
    let edit = if editing { raise_shapes(slides, slide, id, &st) } else { None };
    Some(Swap { slide, id: id.into(), viewed: viewed.into(), initial_name, own, edit })
}

/// Copy the object's look back into the viewed state and give the object its own look again.
pub fn end(slides: &mut [Slide], swap: Swap) {
    // The shapes go back into the state first, while the object is still where they were measured from.
    lower_shapes(slides, swap.slide, &swap);
    let Some(o) = find_object(slides, swap.slide, &swap.id) else { return };
    let seen = Look::of(o);
    let own_asset = swap.own.as_ref().map(|l| l.asset.clone()).unwrap_or_else(|| seen.asset.clone());
    let is_image = matches!(o.kind, Kind::Image);
    if let Some(st) = o.states.iter_mut().find(|s| s.name == swap.viewed) {
        st.fill = seen.fill;
        st.gradient = seen.gradient.clone();
        st.stroke = seen.stroke;
        st.shadow = seen.shadow;
        st.text = seen.text.clone();
        st.style = seen.style.clone();
        st.rich = seen.rich.clone();
        // A picture the state did not choose stays unset, so it keeps following the object's.
        if is_image && (st.asset.is_some() || seen.asset != own_asset) { st.asset = seen.asset.clone(); }
    }
    match swap.own {
        Some(own) if o.initial_state == swap.initial_name => own.restore(o),
        Some(_) => sync_initial(o),
        None => {}
    }
}

/// What an undo step captured mid-frame should hold: the object with its own look, not the viewed state's.
pub fn unswap(slides: &mut [Slide], swap: &Swap) {
    lower_shapes(slides, swap.slide, swap);
    if let (Some(own), Some(o)) = (&swap.own, find_object(slides, swap.slide, &swap.id)) {
        own.restore(o);
    }
}

fn state_of(o: &Object) -> ObjectState {
    ObjectState { extras: vec![], shine: None, gradient: o.gradient.clone(), name: "Normal".into(), rich: o.rich.clone(), fill: o.fill, stroke: o.stroke, shadow: o.shadow, text: o.text.clone(), style: o.style.clone(), asset: o.asset.clone().filter(|_| matches!(o.kind, Kind::Image)), size: None }
}

/// Add whichever of Normal, Hover, Down, Visited and Disabled the object does not have yet.
pub fn add_button_states(o: &mut Object) {
    if o.states.is_empty() {
        o.states.push(state_of(o));
        o.initial_state = "Normal".into();
    }
    let base = o.states.iter().find(|s| s.name == o.initial_state).cloned().unwrap_or_else(|| o.states[0].clone());
    let has = |o: &Object, n: &str| o.states.iter().any(|s| s.name == n);
    if !has(o, "Hover") {
        let mut s = base.clone();
        s.name = "Hover".into();
        s.shine = Some(Shine { alpha: 0.6, reverse: false });
        o.states.push(s);
    }
    if !has(o, "Down") {
        let mut s = base.clone();
        s.name = "Down".into();
        s.stroke = Some(Stroke { color: Rgba(0, 0, 0, 102), width: 3.0 });
        s.shine = Some(Shine { alpha: 0.25, reverse: true });
        o.states.push(s);
    }
    if !has(o, "Visited") {
        let mut s = base.clone();
        s.name = "Visited".into();
        o.states.push(s);
    }
    if !has(o, "Disabled") {
        let mut s = base.clone();
        s.name = "Disabled".into();
        s.fill = s.fill.map(|_| Rgba(190, 195, 200, 255));
        s.style.color = Rgba(120, 125, 130, 255);
        o.states.push(s);
    }
}

fn next_name(o: &Object) -> String {
    let mut n = o.states.len() + 1;
    while o.states.iter().any(|s| s.name == format!("State {n}")) {
        n += 1;
    }
    format!("State {n}")
}

/// "Try it": what each object with states shows while the author presses buttons on the canvas, as the player would.
/// `chosen` maps an object id to the state a press left it in (absent = its starting state).
pub fn tried_state<'a>(o: &'a Object, chosen: Option<&String>, hover: bool, down: bool) -> Option<&'a ObjectState> {
    if o.states.is_empty() { return None; }
    let name = chosen.map(String::as_str).unwrap_or(o.initial_state.as_str());
    let has = |n: &str| o.states.iter().any(|s| s.name == n);
    let name = if name == o.initial_state || name == "Normal" || name == "Visited" {
        if down && has("Down") { "Down" } else if hover && has("Hover") { "Hover" } else { name }
    } else { name };
    o.states.iter().find(|s| s.name == name).or_else(|| o.states.iter().find(|s| s.name == o.initial_state))
}

/// Base-layer objects that the layers being shown hide ("hide objects on base layer").
pub fn hidden_by_layers(slide: &Slide, shown: &[String]) -> Vec<String> {
    slide.layers.first().map(|b| b.objects.iter().filter(|o| o.hide_on_layers.iter().any(|l| shown.contains(l))).map(|o| o.id.clone()).collect()).unwrap_or_default()
}

/// The sentence for the Try It dialog, or `None` when nothing was left out. `parts` are phrases such as "runs JavaScript".
pub fn not_run_note(parts: &[String]) -> Option<String> {
    let shown: Vec<&str> = parts.iter().take(3).map(String::as_str).collect();
    let list = match shown.as_slice() {
        [] => return None,
        [one] => one.to_string(),
        [a, b] => format!("{a} and {b}"),
        [a, b, c] => format!("{a}, {b} and {c}"),
        _ => unreachable!(),
    };
    let more = if parts.len() > 3 { " and more" } else { "" };
    Some(format!("Try It does not run everything yet: something there {list}{more}. Use Preview to test it."))
}

/// What the panel asks the app to do.
#[derive(Default)]
pub struct Outcome {
    pub changed: bool,
    pub want_picture: bool,
    /// A state was renamed: (from, to).
    pub renamed: Option<(String, String)>,
    /// A press landed in the panel, so the keys are about its states.
    pub focus: bool,
}

/// One card: the state drawn small, its name under it, a flag on the starting state.
fn card(ui: &mut egui::Ui, o: &Object, st: &ObjectState, selected: bool, starts: bool) -> egui::Response {
    let size = egui::vec2(112.0, 98.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let p = ui.painter();
    let accent = ui.visuals().selection.bg_fill;
    p.rect_filled(rect, 4.0, ui.visuals().extreme_bg_color);
    p.rect_stroke(rect, 4.0, egui::Stroke::new(if selected { 2.0 } else { 1.0 }, if selected { accent } else { ui.visuals().widgets.noninteractive.bg_stroke.color }), egui::StrokeKind::Inside);
    // The preview keeps the object's proportions inside the card.
    let area = egui::Rect::from_min_max(rect.min + egui::vec2(8.0, 8.0), rect.max - egui::vec2(8.0, 26.0));
    let k = (area.width() / o.w.max(1.0)).min(area.height() / o.h.max(1.0));
    let pv = egui::Rect::from_center_size(area.center(), egui::vec2(o.w * k, o.h * k));
    let q = p.with_clip_rect(pv);
    if matches!(o.kind, Kind::Image) {
        q.rect_filled(pv, 0.0, egui::Color32::from_gray(120));
        q.text(pv.center(), egui::Align2::CENTER_CENTER, "Picture", egui::FontId::proportional(11.0), egui::Color32::WHITE);
    } else {
        if let Some(g) = st.gradient.as_ref().filter(|g| !g.stops.is_empty()) { crate::paint_gradient(&q, pv, g.angle, &g.stops); }
        else if let Some(f) = st.fill { q.rect_filled(pv, 2.0, crate::color(f)); }
        if let Some(s) = st.stroke { q.rect_stroke(pv, 2.0, egui::Stroke::new((s.width * k).max(1.0), crate::color(s.color)), egui::StrokeKind::Inside); }
        if let Some(sh) = st.shine {
            q.rect_filled(pv, 2.0, egui::Color32::from_white_alpha((sh.alpha * 90.0) as u8));
        }
        let first = st.text.lines().next().unwrap_or("");
        if !first.is_empty() {
            let size = (st.style.size * k).clamp(6.0, 14.0);
            q.text(pv.left_center() + egui::vec2(3.0, 0.0), egui::Align2::LEFT_CENTER, first, egui::FontId::proportional(size), crate::color(st.style.color));
        }
    }
    // The shapes the state holds sit on the preview where they sit on the object.
    for e in st.extras.iter().filter(|e| !e.hidden) {
        let r = egui::Rect::from_min_size(pv.min + egui::vec2(e.x, e.y) * k, egui::vec2(e.w, e.h) * k);
        // An icon is drawn in its line color (its outline is a solid band); other shapes in their fill.
        let Some(f) = e.icon_look().map(|l| l.lines).or(e.fill).map(crate::color) else { continue };
        match &e.kind {
            Kind::Path(cmds) => for poly in crate::path_polygons(cmds, r) {
                // Shapes such as a chevron are not convex, so the fill is cut into triangles.
                if poly.len() < 3 { continue; }
                let mut mesh = egui::Mesh::default();
                for p in &poly { mesh.colored_vertex(*p, f); }
                for t in crate::triangulate(&poly) { mesh.add_triangle(t[0] as u32, t[1] as u32, t[2] as u32); }
                q.add(egui::Shape::mesh(mesh));
            },
            Kind::Ellipse => { q.add(egui::epaint::EllipseShape::filled(r.center(), r.size() / 2.0, f)); }
            _ => { q.rect_filled(r, 0.0, f); }
        }
    }
    p.text(egui::pos2(rect.center().x, rect.bottom() - 12.0), egui::Align2::CENTER_CENTER, &st.name, egui::FontId::proportional(12.0), ui.visuals().text_color());
    if starts {
        p.text(rect.left_top() + egui::vec2(6.0, 5.0), egui::Align2::LEFT_TOP, "\u{2691}", egui::FontId::proportional(11.0), accent);
    }
    resp
}

/// What the keyboard (or the menus) ask of the panel: acts on the state being viewed.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd { Rename, Delete, Duplicate, Prev, Next }

/// The panel body: the state cards, and under them the buttons (as the other panels have them). `viewed` is the state on the canvas;
/// `dim` dims the other objects while it is open; `cmd` is a key the app took for the panel.
pub fn editor(ui: &mut egui::Ui, o: &mut Object, viewed: &mut String, dim: &mut bool, editing: bool, cmd: Option<Cmd>) -> Outcome {
    let mut out = Outcome::default();
    if o.states.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{} has no states yet.", if o.name.is_empty() { "This object" } else { &o.name }));
            if ui.button("Add Button States").on_hover_text("Normal, Hover, Down, Visited and Disabled").clicked() {
                add_button_states(o);
                *viewed = o.initial_state.clone();
                out.changed = true;
            }
            if ui.button("Add a State").clicked() {
                o.states.push(state_of(o));
                o.initial_state = "Normal".into();
                *viewed = "Normal".into();
                out.changed = true;
            }
        });
        ui.weak("A state is a look the object can switch to. A trigger sets it, and buttons use Hover, Down and Disabled by themselves.");
        return out;
    }
    if !o.states.iter().any(|s| &s.name == viewed) {
        *viewed = o.initial_state.clone();
    }
    let init = o.initial_state.clone();
    let is_image = matches!(o.kind, Kind::Image);
    // What was asked, and of which state (a right-click names the card it was on).
    #[derive(Clone, Copy, PartialEq)]
    enum Act { Cmd(Cmd), StartAs, ButtonSet }
    let mut act: Option<(Act, String)> = cmd.map(|c| (Act::Cmd(c), viewed.clone()));
    // A press anywhere in the panel gives it the keyboard.
    let panel = ui.max_rect();
    out.focus = ui.input(|i| (i.pointer.any_pressed() || i.pointer.any_released()) && i.pointer.interact_pos().is_some_and(|p| panel.contains(p)));
    let rename_id = egui::Id::new(("state-rename", o.id.clone()));
    let mut renaming: Option<(String, String)> = ui.data(|d| d.get_temp(rename_id));
    if renaming.as_ref().is_some_and(|(from, _)| !o.states.iter().any(|s| &s.name == from)) { renaming = None; }

    // The cards flow in rows that fit the width, so the layout follows the space the panel has, and every card stays in view without a
    // horizontal scroll bar. The buttons under them always fit in the room there is; the cards take what is left (and scroll).
    let list_h = (ui.available_height() - 64.0).max(60.0);
    let snapshot: Vec<ObjectState> = o.states.clone();
    egui::ScrollArea::vertical().id_salt("state-cards").max_height(list_h).auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for s in &snapshot {
                let selected = &s.name == viewed;
                let r = card(ui, o, s, selected, s.name == init);
                if r.clicked() || r.secondary_clicked() { *viewed = s.name.clone(); }
                if r.double_clicked() { *viewed = s.name.clone(); renaming = Some((s.name.clone(), s.name.clone())); }
                if let Some((from, text)) = renaming.as_mut().filter(|(from, _)| *from == s.name) {
                    // The name is edited where it is written.
                    let at = egui::Rect::from_center_size(egui::pos2(r.rect.center().x, r.rect.bottom() - 12.0), egui::vec2(r.rect.width() - 8.0, 20.0));
                    let id = egui::Id::new(("state-rename-field", from.clone()));
                    // Drawn in a child area of its own, so the row of cards is not asked to make room for it.
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(at).layout(egui::Layout::top_down(egui::Align::Center)));
                    let field = child.add(egui::TextEdit::singleline(text).id(id).font(egui::FontId::proportional(12.0)).desired_width(at.width()).horizontal_align(egui::Align::Center));
                    if !field.has_focus() && !field.lost_focus() { field.request_focus(); }
                    if field.lost_focus() {
                        let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
                        if !escaped { act = Some((Act::Cmd(Cmd::Rename), format!("{from}\u{1}{text}"))); }
                        renaming = None;
                    }
                }
                let can_delete = s.name != init && o.states.len() > 1;
                r.context_menu(|ui| {
                    if ui.add(egui::Button::new("Rename").shortcut_text("F2")).clicked() { act = Some((Act::Cmd(Cmd::Rename), s.name.clone())); ui.close(); }
                    if ui.add(egui::Button::new("New (a copy of this state)").shortcut_text(if cfg!(target_os = "macos") { "\u{2318}D" } else { "Ctrl+D" })).clicked() { act = Some((Act::Cmd(Cmd::Duplicate), s.name.clone())); ui.close(); }
                    if ui.add_enabled(s.name != init, egui::Button::new("Start as This")).on_hover_text("The object begins in this state").clicked() { act = Some((Act::StartAs, s.name.clone())); ui.close(); }
                    ui.separator();
                    if ui.add_enabled(can_delete, egui::Button::new("Delete").shortcut_text("Delete")).clicked() { act = Some((Act::Cmd(Cmd::Delete), s.name.clone())); ui.close(); }
                });
            }
        });
    });
    ui.add_space(4.0);
    // Where what is inserted goes: into the state being viewed, or (the state the object starts in, as it is on the slide) onto the slide.
    ui.weak(if editing { format!("Adding to {viewed}: shapes you insert belong to this state") } else { "Adding to the slide: this is the object as it is on the slide".to_string() });
    ui.add_space(2.0);

    // The buttons: New, Delete, Dim, and the settings (the other panels keep theirs here too).
    ui.horizontal_wrapped(|ui| {
        use crate::ribbon::icons;
        crate::ribbon::flat(ui);
        ui.spacing_mut().item_spacing.y = 6.0;
        let btn = |ui: &mut egui::Ui, icon: char, tip: &str, enabled: bool| crate::panel::tool_button(ui, icon, tip, enabled);
        let can_delete = *viewed != init && o.states.len() > 1;
        if btn(ui, '\u{e236}', "New state: a copy of the one you are viewing", true).clicked() { act = Some((Act::Cmd(Cmd::Duplicate), viewed.clone())); }
        if btn(ui, '\u{e4a6}', "Delete this state (not the one the object starts in)", can_delete).clicked() { act = Some((Act::Cmd(Cmd::Delete), viewed.clone())); }
        let gear = btn(ui, '\u{e270}', "State settings", true);
        egui::Popup::from_toggle_button_response(&gear).close_behavior(egui::PopupCloseBehavior::CloseOnClick).show(|ui| {
            ui.set_min_width(200.0);
            if ui.add(egui::Button::new("Rename").shortcut_text("F2")).clicked() { act = Some((Act::Cmd(Cmd::Rename), viewed.clone())); }
            if ui.add_enabled(*viewed != init, egui::Button::new("Start as This")).on_hover_text("The object begins in this state").clicked() { act = Some((Act::StartAs, viewed.clone())); }
            if ui.add(egui::Button::new("New (a copy of this state)").shortcut_text(if cfg!(target_os = "macos") { "\u{2318}D" } else { "Ctrl+D" })).clicked() { act = Some((Act::Cmd(Cmd::Duplicate), viewed.clone())); }
            if ui.add_enabled(can_delete, egui::Button::new("Delete").shortcut_text("Delete")).clicked() { act = Some((Act::Cmd(Cmd::Delete), viewed.clone())); }
            ui.separator();
            if ui.button("Add the Button States").on_hover_text("Add any missing Hover, Down, Visited and Disabled").clicked() { act = Some((Act::ButtonSet, viewed.clone())); }
            if is_image && ui.button("Choose Picture…").clicked() { out.want_picture = true; }
        });
    });
    crate::panel::toggle(ui, dim, "Dim Other Objects", "Dim the other objects on the slide while you work on this one");

    // Do what was asked.
    if let Some((what, target)) = act {
        match what {
            Act::Cmd(Cmd::Rename) if target.contains('\u{1}') => {
                // An inline edit finished: from, then the new name.
                let (from, to) = target.split_once('\u{1}').map(|(a, b)| (a.to_string(), b.trim().to_string())).unwrap();
                if !to.is_empty() && to != from && !o.states.iter().any(|s| s.name == to) {
                    if let Some(i) = o.states.iter().position(|s| s.name == from) {
                        if o.initial_state == from { o.initial_state = to.clone(); }
                        o.states[i].name = to.clone();
                        out.renamed = Some((from, to.clone()));
                        *viewed = to;
                        out.changed = true;
                    }
                }
            }
            Act::Cmd(Cmd::Rename) => { *viewed = target.clone(); renaming = Some((target.clone(), target)); }
            Act::Cmd(Cmd::Prev | Cmd::Next) => {
                let i = o.states.iter().position(|s| &s.name == viewed).unwrap_or(0);
                let j = if matches!(what, Act::Cmd(Cmd::Prev)) { i.saturating_sub(1) } else { (i + 1).min(o.states.len() - 1) };
                *viewed = o.states[j].name.clone();
            }
            Act::Cmd(Cmd::Duplicate) => {
                if let Some(src) = o.states.iter().find(|s| s.name == target).cloned() {
                    let mut copy = src;
                    copy.name = next_name(o);
                    // The copy's shapes are its own, so their ids are new (a trigger finds an object by its id).
                    for (k, e) in copy.extras.iter_mut().enumerate() { e.id = format!("{}-{}-{k}", e.id, copy.name.replace(' ', "_")); }
                    *viewed = copy.name.clone();
                    o.states.push(copy);
                    out.changed = true;
                }
            }
            Act::Cmd(Cmd::Delete) => {
                if target != o.initial_state && o.states.len() > 1 {
                    if let Some(i) = o.states.iter().position(|s| s.name == target) {
                        o.states.remove(i);
                        *viewed = o.initial_state.clone();
                        out.changed = true;
                    }
                }
            }
            Act::StartAs => {
                if o.states.iter().any(|s| s.name == target) { o.initial_state = target.clone(); *viewed = target; out.changed = true; }
            }
            Act::ButtonSet => { add_button_states(o); out.changed = true; }
        }
    }
    ui.data_mut(|d| match renaming { Some(r) => { d.insert_temp(rename_id, r); } None => d.remove::<(String, String)>(rename_id) });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> Object {
        let mut o = Object::new("a", "a", Kind::Rect, 100.0, 100.0, 200.0, 80.0);
        o.fill = Some(Rgba(10, 20, 30, 255));
        o.text = "Go".into();
        o
    }

    fn slides_with(o: Object) -> Vec<Slide> {
        let mut s = Slide::new("s", "S", 1280.0, 720.0);
        s.layers[0].objects.push(o);
        vec![s]
    }

    fn obj(slides: &[Slide]) -> &Object {
        &slides[0].layers[0].objects[0]
    }

    #[test]
    fn button_states_start_from_the_object_and_only_fill_in_what_is_missing() {
        let mut o = rect();
        add_button_states(&mut o);
        let names: Vec<_> = o.states.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Normal", "Hover", "Down", "Visited", "Disabled"]);
        assert_eq!(o.initial_state, "Normal");
        assert_eq!(o.states[1].fill, Some(Rgba(10, 20, 30, 255)));
        assert!(o.states[1].shine.is_some_and(|s| s.alpha > o.states[0].shine.map_or(0.0, |n| n.alpha)), "hover shines brighter");
        assert_eq!(o.states[4].text, "Go");
        o.states[1].fill = Some(Rgba(1, 2, 3, 255));
        add_button_states(&mut o);
        assert_eq!(o.states.len(), 5, "nothing added twice");
        assert_eq!(o.states[1].fill, Some(Rgba(1, 2, 3, 255)), "existing states are left alone");
    }

    #[test]
    fn the_banner_note_reads_as_a_sentence() {
        assert_eq!(not_run_note(&[]), None);
        assert_eq!(not_run_note(&["runs JavaScript".into()]).unwrap(), "Try It does not run everything yet: something there runs JavaScript. Use Preview to test it.");
        assert_eq!(not_run_note(&["runs JavaScript".into(), "plays an animation".into()]).unwrap(), "Try It does not run everything yet: something there runs JavaScript and plays an animation. Use Preview to test it.");
        let many: Vec<String> = ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
        assert_eq!(not_run_note(&many).unwrap(), "Try It does not run everything yet: something there a, b and c and more. Use Preview to test it.");
    }

    fn button(id: &str, set: Option<&str>) -> Object {
        let mut o = rect();
        o.id = id.into();
        o.button_set = set.map(String::from);
        add_button_states(&mut o);
        o.states.push(ObjectState { name: "Selected".into(), ..o.states[0].clone() });
        o
    }

    #[test]
    fn a_tried_button_shows_hover_and_down_over_normal_and_visited_but_not_over_selected() {
        let o = button("a", None);
        let name = |chosen: Option<&str>, hover, down| tried_state(&o, chosen.map(String::from).as_ref(), hover, down).map(|s| s.name.clone());
        assert_eq!(name(None, false, false).as_deref(), Some("Normal"));
        assert_eq!(name(None, true, false).as_deref(), Some("Hover"));
        assert_eq!(name(None, true, true).as_deref(), Some("Down"));
        assert_eq!(name(Some("Visited"), true, false).as_deref(), Some("Hover"));
        assert_eq!(name(Some("Selected"), true, true).as_deref(), Some("Selected"));
    }

    #[test]
    fn a_viewed_state_sits_on_the_object_and_edits_go_back_to_the_state() {
        let mut o = rect();
        add_button_states(&mut o);
        o.states[1].fill = Some(Rgba(200, 0, 0, 255));
        let mut slides = slides_with(o);
        let swap = begin(&mut slides, 0, "a", "Hover", false).unwrap();
        assert_eq!(obj(&slides).fill, Some(Rgba(200, 0, 0, 255)), "the object shows Hover");
        // The ribbon recolors the object.
        slides[0].layers[0].objects[0].fill = Some(Rgba(0, 200, 0, 255));
        slides[0].layers[0].objects[0].text = "Over".into();
        end(&mut slides, swap);
        let o = obj(&slides);
        assert_eq!((o.fill, o.text.as_str()), (Some(Rgba(10, 20, 30, 255)), "Go"), "the object has its own look again");
        assert_eq!(o.states[1].fill, Some(Rgba(0, 200, 0, 255)), "Hover took the edit");
        assert_eq!(o.states[1].text, "Over");
        assert_eq!(o.states[0].fill, Some(Rgba(10, 20, 30, 255)), "Normal is untouched");
    }

    #[test]
    fn editing_the_starting_state_edits_the_object_and_that_state() {
        let mut o = rect();
        add_button_states(&mut o);
        let mut slides = slides_with(o);
        let swap = begin(&mut slides, 0, "a", "Normal", false).unwrap();
        slides[0].layers[0].objects[0].fill = Some(Rgba(9, 9, 9, 255));
        end(&mut slides, swap);
        assert_eq!(obj(&slides).fill, Some(Rgba(9, 9, 9, 255)));
        assert_eq!(obj(&slides).states[0].fill, Some(Rgba(9, 9, 9, 255)));
        assert_eq!(obj(&slides).states[1].fill, Some(Rgba(10, 20, 30, 255)), "other states keep their own");
    }

    #[test]
    fn an_undo_step_taken_mid_frame_holds_the_objects_own_look() {
        let mut o = rect();
        add_button_states(&mut o);
        o.states[1].fill = Some(Rgba(200, 0, 0, 255));
        let mut slides = slides_with(o);
        let swap = begin(&mut slides, 0, "a", "Hover", false).unwrap();
        let mut before = slides.clone();
        unswap(&mut before, &swap);
        assert_eq!(obj(&before).fill, Some(Rgba(10, 20, 30, 255)), "not Hover's red");
        assert_eq!(obj(&before).states[1].fill, Some(Rgba(200, 0, 0, 255)), "Hover is as it was");
    }

    #[test]
    fn making_the_viewed_state_the_starting_one_keeps_its_look_on_the_object() {
        let mut o = rect();
        add_button_states(&mut o);
        o.states[1].fill = Some(Rgba(200, 0, 0, 255));
        let mut slides = slides_with(o);
        let swap = begin(&mut slides, 0, "a", "Hover", false).unwrap();
        slides[0].layers[0].objects[0].initial_state = "Hover".into();
        end(&mut slides, swap);
        assert_eq!(obj(&slides).fill, Some(Rgba(200, 0, 0, 255)), "the object now starts as Hover");
    }

    #[test]
    fn a_picture_states_own_picture_comes_back_to_it_and_not_to_the_object() {
        let mut o = Object::new("p", "p", Kind::Image, 0.0, 0.0, 100.0, 100.0);
        o.asset = Some("one".into());
        add_button_states(&mut o);
        let mut slides = slides_with(o);
        let swap = begin(&mut slides, 0, "p", "Hover", false).unwrap();
        end(&mut slides, swap);
        assert_eq!(obj(&slides).states[1].asset.as_deref(), Some("one"), "viewing without editing changes nothing");
        let swap = begin(&mut slides, 0, "p", "Hover", false).unwrap();
        slides[0].layers[0].objects[0].asset = Some("two".into());
        end(&mut slides, swap);
        assert_eq!(obj(&slides).states[1].asset.as_deref(), Some("two"));
        assert_eq!(obj(&slides).asset.as_deref(), Some("one"), "the object keeps its own picture");
    }
}
