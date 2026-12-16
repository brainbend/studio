//! Scrolling panels on the canvas: a panel draws the objects it holds clipped to its frame, just above itself, as the
//! published lesson does. While the panel or one of its objects is selected, what reaches past the frame shows faded
//! around it, so the author can see and edit all of it (the learner scrolls to it). Also: inserting a panel, putting
//! objects in it and taking them out, and keeping a panel's objects with it when it moves.
use super::*;

/// How much of a panel's hidden part shows while it is being edited.
pub(crate) const FADED: f32 = 0.3;

/// One pass of painting an object: its index, the clip it is painted with (None: the canvas's own), and whether it is
/// the faded part outside its panel.
pub(crate) type PaintPass = (usize, Option<egui::Rect>, bool);

/// For each object of `objects` that a panel there holds, the panel's index (the first panel that lists it).
pub(crate) fn panel_index(objects: &[Object]) -> HashMap<usize, usize> {
    let mut out = HashMap::new();
    for (pi, p) in objects.iter().enumerate() {
        let Kind::Panel(sp) = &p.kind else { continue };
        for (k, o) in objects.iter().enumerate() {
            if k != pi && sp.members.contains(&o.id) && !matches!(o.kind, Kind::Panel(_)) { out.entry(k).or_insert(pi); }
        }
    }
    out
}

/// Whether the panel at `pi` is being edited: it or one of the objects it holds is the selection.
fn revealed(objects: &[Object], held: &HashMap<usize, usize>, pi: usize, selected: Option<usize>) -> bool {
    selected.is_some_and(|s| s == pi || held.get(&s) == Some(&pi)) && !objects[pi].hidden
}

/// The order objects are painted in, back to front: each object in its place, except that a panel's objects come
/// straight after the panel, clipped to its frame (`frame` gives an object's frame on screen). While a panel is being
/// edited, the parts of its objects outside its frame are painted first, faded.
pub(crate) fn paint_plan(objects: &[Object], selected: Option<usize>, frame: &dyn Fn(&Object) -> egui::Rect) -> Vec<PaintPass> {
    let held = panel_index(objects);
    let mut out = vec![];
    for (k, o) in objects.iter().enumerate() {
        if held.contains_key(&k) { continue; }
        out.push((k, None, false));
        if !matches!(o.kind, Kind::Panel(_)) { continue; }
        let r = frame(o);
        let mut mine: Vec<usize> = held.iter().filter(|&(_, &p)| p == k).map(|(&m, _)| m).collect();
        mine.sort();
        if revealed(objects, &held, k, selected) {
            // The four bands around the frame, so the faded copy never lies under the part drawn in full.
            let big = 1.0e6;
            let bands = [
                egui::Rect::from_min_max(egui::pos2(-big, -big), egui::pos2(big, r.top())),
                egui::Rect::from_min_max(egui::pos2(-big, r.bottom()), egui::pos2(big, big)),
                egui::Rect::from_min_max(egui::pos2(-big, r.top()), egui::pos2(r.left(), r.bottom())),
                egui::Rect::from_min_max(egui::pos2(r.right(), r.top()), egui::pos2(big, r.bottom())),
            ];
            for &m in &mine { for b in bands { out.push((m, Some(b), true)); } }
        }
        for m in mine { out.push((m, Some(r), false)); }
    }
    out
}

/// The topmost object at `p` (slide coordinates) among `objects`, tested front to back in the painting order: a
/// panel's objects only where they show (inside its frame, or anywhere while the panel is being edited).
pub(crate) fn hit_in(objects: &[Object], selected: Option<usize>, p: egui::Vec2, test: &dyn Fn(&Object, egui::Vec2) -> bool) -> Option<usize> {
    let held = panel_index(objects);
    let plan = paint_plan(objects, selected, &|o| egui::Rect::from_min_size(egui::pos2(o.x, o.y), egui::vec2(o.w, o.h)));
    for &(k, clip, _) in plan.iter().rev() {
        let o = &objects[k];
        if let (Some(c), Some(&pi)) = (clip, held.get(&k)) {
            // A faded pass stands for the whole object; a clipped one only for what is inside the panel.
            if !revealed(objects, &held, pi, selected) && !c.contains(p.to_pos2()) { continue; }
            if objects[pi].hidden { continue; }
        }
        if test(o, p) { return Some(k); }
    }
    None
}

impl App {
    /// Insert a scrolling panel. With objects selected on the slide, the panel is drawn around them and holds them;
    /// otherwise it is an empty box to put objects in.
    pub(crate) fn insert_scroll_panel(&mut self) {
        let sel = self.selection();
        let Some(slide) = self.project.as_ref().and_then(|p| p.slide_get(self.view.slide)) else { return };
        let slide_h = slide.height;
        let objs: Vec<Object> = sel.iter().filter_map(|&(l, k)| slide.layers.get(l).and_then(|ly| ly.objects.get(k))).filter(|o| !matches!(o.kind, Kind::Panel(_))).cloned().collect();
        let id = self.new_id("obj");
        if objs.is_empty() {
            let mut o = blank_object(id, "Scrolling panel", Kind::Panel(ScrollPanel::default()), 0.0, 0.0, 800.0, 500.0);
            o.stroke = Some(Stroke { color: Rgba(166, 166, 166, 255), width: 1.0 });
            self.insert(o);
            self.status = "Put objects in the panel from their Properties (Scrolling Panel), or select them and insert a panel around them.".into();
            return;
        }
        let li = sel[0].0;
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for o in &objs { x0 = x0.min(o.x); y0 = y0.min(o.y); x1 = x1.max(o.x + o.w); y1 = y1.max(o.y + o.h); }
        let members: Vec<String> = objs.iter().map(|o| o.id.clone()).collect();
        let pad = 16.0;
        let (w, h) = (x1 - x0 + 2.0 * pad, ((y1 - y0) + 2.0 * pad).min(slide_h - (y0 - pad).max(0.0)));
        let mut o = Object::new(&id, "Scrolling panel", Kind::Panel(ScrollPanel { members }), x0 - pad, (y0 - pad).max(0.0), w, h.max(40.0));
        o.stroke = Some(Stroke { color: Rgba(166, 166, 166, 255), width: 1.0 });
        self.snapshot();
        let layer = &mut self.project.as_mut().unwrap().slide_mut(self.view.slide).layers[li];
        // Behind what it holds, so it can be picked up by its edge: its objects are drawn above it anyway.
        let at = sel.iter().map(|s| s.1).min().unwrap_or(0);
        layer.objects.insert(at, o);
        self.view.selected = Some((li, at));
        self.view.multi.clear();
        self.status = "Resize the panel: what does not fit scrolls.".into();
    }

    /// Put object `oi` of layer `li` in the scrolling panel with id `panel`, or take it out of any panel (None).
    pub(crate) fn set_object_panel(&mut self, slide_idx: usize, li: usize, oi: usize, panel: Option<&str>) {
        let Some(layer) = self.project.as_ref().and_then(|p| p.slide_get(slide_idx)).and_then(|s| s.layers.get(li)) else { return };
        let Some(id) = layer.objects.get(oi).map(|o| o.id.clone()) else { return };
        let now = layer.objects.iter().find(|o| matches!(&o.kind, Kind::Panel(p) if p.members.contains(&id))).map(|o| o.id.clone());
        if now.as_deref() == panel || panel == Some(id.as_str()) { return; }
        self.snapshot();
        let layer = &mut self.project.as_mut().unwrap().slide_mut(slide_idx).layers[li];
        for o in layer.objects.iter_mut() {
            let own = o.id.clone();
            if let Kind::Panel(p) = &mut o.kind {
                p.members.retain(|m| *m != id);
                if panel == Some(own.as_str()) { p.members.push(id.clone()); }
            }
        }
        self.dirty = true;
    }

    /// The objects held by the selected panels that are not selected themselves: they go wherever their panel goes.
    pub(crate) fn panel_passengers(&self, slide_idx: usize, sel: &[(usize, usize)]) -> Vec<(usize, usize)> {
        let Some(slide) = self.project.as_ref().and_then(|p| p.slide_get(slide_idx)) else { return vec![] };
        let mut out = vec![];
        for &(l, k) in sel {
            if !slide.layers.get(l).and_then(|ly| ly.objects.get(k)).is_some_and(|o| matches!(o.kind, Kind::Panel(_))) { continue; }
            for m in slide.panel_members(l, k) { if !sel.contains(&(l, m)) && !out.contains(&(l, m)) { out.push((l, m)); } }
        }
        out
    }

    /// The Scrolling Panel part of Properties for the object at `oi`: for a panel, what it holds (each can be taken
    /// out); for anything else, which panel it is in. Returns the change to make: (object, panel or None).
    pub(crate) fn panel_properties(ui: &mut egui::Ui, layer: &Layer, oi: usize) -> Option<(usize, Option<String>)> {
        let o = layer.objects.get(oi)?;
        let panels: Vec<(String, String)> = layer.objects.iter().filter(|p| matches!(p.kind, Kind::Panel(_)) && p.id != o.id).map(|p| (p.id.clone(), p.name.clone())).collect();
        let mut change = None;
        if let Kind::Panel(sp) = &o.kind {
            ribbon::format_panel::section(ui, "scroll-panel", "Scrolling Panel", true, |ui| {
                let held: Vec<(usize, &Object)> = layer.objects.iter().enumerate().filter(|(k, x)| *k != oi && sp.members.contains(&x.id)).collect();
                if held.is_empty() { ui.weak("Holds nothing yet. Select an object and choose this panel under Scrolling Panel in its Properties."); }
                for (k, x) in held {
                    panel::row(ui, &x.name, "", |ui, _| { if panel::button(ui, "Take Out", "Take it out of the panel: it stays on the slide").clicked() { change = Some((k, None)); } });
                }
                ui.weak("What does not fit scrolls in the published lesson. While the panel is selected, the hidden part shows faded around it. Its alt text names it for screen readers.");
            });
        } else if !panels.is_empty() {
            let now = layer.objects.iter().find(|p| matches!(&p.kind, Kind::Panel(sp) if sp.members.contains(&o.id))).map(|p| p.id.clone());
            let mut pick = now.clone();
            panel::row(ui, "Scrolling Panel", "The panel that holds it: it is clipped to the panel and scrolls with it", |ui, cw| {
                let shown = pick.as_ref().and_then(|id| panels.iter().find(|p| &p.0 == id)).map(|p| p.1.clone()).unwrap_or_else(|| "None".into());
                egui::ComboBox::from_id_salt(("scroll-panel-of", &o.id)).width(cw).selected_text(shown).show_ui(ui, |ui| {
                    ui.selectable_value(&mut pick, None, "None");
                    for (id, name) in &panels { ui.selectable_value(&mut pick, Some(id.clone()), name); }
                });
            });
            if pick != now { change = Some((oi, pick)); }
        }
        change
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn obj(id: &str, kind: Kind, x: f32, y: f32, w: f32, h: f32) -> Object { Object::new(id, id, kind, x, y, w, h) }

    fn sample() -> Vec<Object> {
        vec![
            obj("quote", Kind::Text, 110.0, 110.0, 180.0, 400.0),
            obj("panel", Kind::Panel(ScrollPanel { members: vec!["quote".into()] }), 100.0, 100.0, 200.0, 100.0),
            obj("other", Kind::Rect, 400.0, 100.0, 50.0, 50.0),
        ]
    }

    #[test]
    fn members_paint_after_their_panel_clipped_to_it() {
        let objs = sample();
        let frame = |o: &Object| egui::Rect::from_min_size(egui::pos2(o.x, o.y), egui::vec2(o.w, o.h));
        let plan = paint_plan(&objs, None, &frame);
        assert_eq!(plan, vec![(1, None, false), (0, Some(frame(&objs[1])), false), (2, None, false)]);
        // Selected: the hidden part shows faded around the frame, then the part inside in full.
        let plan = paint_plan(&objs, Some(0), &frame);
        assert_eq!(plan.iter().filter(|p| p.0 == 0 && p.2).count(), 4);
        assert_eq!(plan.last().map(|p| p.0), Some(2));
    }

    #[test]
    fn hits_only_where_a_member_shows() {
        let objs = sample();
        let inside = |o: &Object, p: egui::Vec2| p.x >= o.x && p.x <= o.x + o.w && p.y >= o.y && p.y <= o.y + o.h;
        assert_eq!(hit_in(&objs, None, egui::vec2(150.0, 150.0), &inside), Some(0), "the quote is above its panel");
        assert_eq!(hit_in(&objs, None, egui::vec2(150.0, 400.0), &inside), None, "below the panel the quote is hidden");
        assert_eq!(hit_in(&objs, Some(1), egui::vec2(150.0, 400.0), &inside), Some(0), "while the panel is edited its hidden part can be picked");
        assert_eq!(hit_in(&objs, None, egui::vec2(105.0, 105.0), &inside), Some(1), "the panel's edge picks the panel");
    }

    pub(crate) fn studio_with_quote() -> App {
        let mut a = App::default();
        a.new_project();
        let mut quote = Object::new("quote", "Quote", Kind::Text, 300.0, 300.0, 600.0, 700.0);
        quote.text = (1..=20).map(|i| format!("Line {i} of a long quote.")).collect::<Vec<_>>().join("\n");
        quote.style.valign = VAlign::Top;
        a.project.as_mut().unwrap().slides[0].layers[0].objects = vec![quote];
        a.view.selected = Some((0, 0));
        a
    }

    #[test]
    fn a_panel_inserted_around_the_selection_holds_it_and_moves_it() {
        let mut a = studio_with_quote();
        a.insert_scroll_panel();
        let objs = &a.project.as_ref().unwrap().slides[0].layers[0].objects;
        assert_eq!(objs.len(), 2);
        assert!(matches!(&objs[0].kind, Kind::Panel(p) if p.members == ["quote"]), "the panel goes behind and holds the quote");
        assert_eq!(a.view.selected, Some((0, 0)), "the new panel is selected");
        let (px, py) = (objs[0].x, objs[0].y);
        assert_eq!((px, py), (284.0, 284.0));
        // Nudging the panel takes the quote along.
        a.nudge_selected(10.0, 5.0);
        let objs = &a.project.as_ref().unwrap().slides[0].layers[0].objects;
        assert_eq!((objs[0].x, objs[0].y, objs[1].x, objs[1].y), (294.0, 289.0, 310.0, 305.0));
        // Taking the quote out, then putting it back, from Properties' choice.
        a.set_object_panel(0, 0, 1, None);
        assert!(matches!(&a.project.as_ref().unwrap().slides[0].layers[0].objects[0].kind, Kind::Panel(p) if p.members.is_empty()));
        let pid = a.project.as_ref().unwrap().slides[0].layers[0].objects[0].id.clone();
        a.set_object_panel(0, 0, 1, Some(&pid));
        assert!(matches!(&a.project.as_ref().unwrap().slides[0].layers[0].objects[0].kind, Kind::Panel(p) if p.members == ["quote"]));
        // Deleting the quote empties the panel; deleting the panel leaves what it held.
        a.view.selected = Some((0, 1));
        a.delete_selected();
        assert!(matches!(&a.project.as_ref().unwrap().slides[0].layers[0].objects[0].kind, Kind::Panel(p) if p.members.is_empty()));
    }

}

