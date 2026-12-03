//! An SVG as editable shapes: one freeform shape for each path of the SVG, so a logo can be recolored or a diagram restyled by hand.
//!
//! What turns into shapes: paths, the basic shapes (usvg turns rectangles, circles and the rest into paths), groups, text whose font is
//! available (usvg turns its letters into paths), solid colors, outlines and linear gradients. Anything else stays a picture, and the reason
//! is given: filters, masks, clipping, pictures inside the SVG, radial gradients and patterns, and an SVG with very many paths.
//!
//! Not kept, because a shape has no place for it: dashes, line caps and corners of an outline.
use crate::svg;
use crate::App;
use eframe::egui;
use brainbend_doc::{Gradient, Kind, Object, PathCmd, Rgba, Stroke};
use resvg::usvg::{self, tiny_skia_path::PathSegment};

/// The most shapes an SVG may become; more than this is a picture.
pub const MAX_SHAPES: usize = 300;

/// One shape: its place and size in the SVG's own units, its outline in 0..1 of that box, and how it is painted.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub name: String,
    pub cmds: Vec<PathCmd>,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub fill: Option<Rgba>,
    pub gradient: Option<Gradient>,
    /// Outline color and width, in the SVG's units.
    pub stroke: Option<(Rgba, f32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Converted {
    /// The SVG's size.
    pub w: f32,
    pub h: f32,
    pub shapes: Vec<Shape>,
}

/// Turns an SVG into shapes, or says why it cannot be (it is then inserted as a picture).
pub fn convert(bytes: &[u8]) -> Result<Converted, String> {
    let tree = svg::parse(bytes)?;
    let size = tree.size();
    let (w, h) = (size.width(), size.height());
    if !(w >= 1.0 && h >= 1.0) || !w.is_finite() || !h.is_finite() { return Err("That SVG has no size (no width, height or viewBox).".into()); }
    let mut shapes = vec![];
    walk(tree.root(), 1.0, &mut shapes)?;
    if shapes.is_empty() { return Err("That SVG has nothing in it to turn into shapes.".into()); }
    Ok(Converted { w, h, shapes })
}

fn walk(group: &usvg::Group, opacity: f32, out: &mut Vec<Shape>) -> Result<(), String> {
    for node in group.children() {
        match node {
            usvg::Node::Group(g) => {
                if !g.filters().is_empty() { return Err("That SVG uses filters (blurs or shadows), so it stays a picture.".into()); }
                if g.mask().is_some() { return Err("That SVG uses masks, so it stays a picture.".into()); }
                if g.clip_path().is_some() { return Err("That SVG uses clipping, so it stays a picture.".into()); }
                walk(g, opacity * g.opacity().get(), out)?;
            }
            usvg::Node::Path(p) => {
                if let Some(s) = shape_of(p, opacity, out.len())? { out.push(s); }
            }
            usvg::Node::Image(_) => return Err("That SVG has a picture inside it, so it stays a picture.".into()),
            usvg::Node::Text(t) => walk(t.flattened(), opacity, out)?,
        }
        if out.len() > MAX_SHAPES { return Err(format!("That SVG has more than {MAX_SHAPES} shapes, so it stays a picture.")); }
    }
    Ok(())
}

type Pt = (f32, f32);

fn shape_of(p: &usvg::Path, opacity: f32, n: usize) -> Result<Option<Shape>, String> {
    if !p.is_visible() { return Ok(None); }
    let t = p.abs_transform();
    let map = |pt: usvg::tiny_skia_path::Point| -> Pt { (t.sx * pt.x + t.kx * pt.y + t.tx, t.ky * pt.x + t.sy * pt.y + t.ty) };
    // The path as absolute commands in the SVG's units. Quadratic curves become cubic ones.
    let mut abs: Vec<Seg> = vec![];
    let mut last: Pt = (0.0, 0.0);
    for seg in p.data().segments() {
        match seg {
            PathSegment::MoveTo(a) => { last = map(a); abs.push(Seg::Move(last)); }
            PathSegment::LineTo(a) => { last = map(a); abs.push(Seg::Line(last)); }
            PathSegment::QuadTo(c, a) => {
                let (c, a) = (map(c), map(a));
                abs.push(Seg::Curve((last.0 + 2.0 / 3.0 * (c.0 - last.0), last.1 + 2.0 / 3.0 * (c.1 - last.1)), (a.0 + 2.0 / 3.0 * (c.0 - a.0), a.1 + 2.0 / 3.0 * (c.1 - a.1)), a));
                last = a;
            }
            PathSegment::CubicTo(c1, c2, a) => { let a = map(a); abs.push(Seg::Curve(map(c1), map(c2), a)); last = a; }
            PathSegment::Close => abs.push(Seg::Close),
        }
    }
    if abs.iter().any(|s| s.points().any(|(x, y)| !x.is_finite() || !y.is_finite())) { return Ok(None); }
    // Even-odd fills (holes by overlap) become holes by direction, which is how a shape is filled here.
    if p.fill().is_some_and(|f| f.rule() == usvg::FillRule::EvenOdd) { abs = even_odd_to_direction(abs); }

    let fill = p.fill();
    let (mut fill_color, mut gradient) = (None, None);
    if let Some(f) = fill {
        let alpha = f.opacity().get() * opacity;
        match f.paint() {
            usvg::Paint::Color(c) => fill_color = Some(rgba(c, alpha)),
            usvg::Paint::LinearGradient(g) => gradient = Some(linear(g, t, alpha)),
            usvg::Paint::RadialGradient(_) => return Err("That SVG has a radial gradient, so it stays a picture.".into()),
            usvg::Paint::Pattern(_) => return Err("That SVG has a pattern fill, so it stays a picture.".into()),
        }
    }
    let scale = (t.sx * t.sy - t.kx * t.ky).abs().sqrt();
    let mut stroke = None;
    if let Some(s) = p.stroke() {
        match s.paint() {
            usvg::Paint::Color(c) => stroke = Some((rgba(c, s.opacity().get() * opacity), s.width().get() * scale)),
            usvg::Paint::LinearGradient(_) | usvg::Paint::RadialGradient(_) => return Err("That SVG has a gradient outline, so it stays a picture.".into()),
            usvg::Paint::Pattern(_) => return Err("That SVG has a pattern outline, so it stays a picture.".into()),
        }
    }
    if fill_color.is_none() && gradient.is_none() && stroke.is_none() { return Ok(None); }
    // The box around the shape, from the curves themselves and not their control points.
    let (min, max) = bounds(&abs);
    let (w, h) = ((max.0 - min.0).max(0.01), (max.1 - min.1).max(0.01));
    let rel = |q: Pt| (((q.0 - min.0) / w), ((q.1 - min.1) / h));
    let cmds: Vec<PathCmd> = abs.iter().map(|s| match *s {
        Seg::Move(a) => { let a = rel(a); PathCmd::Move(a.0, a.1) }
        Seg::Line(a) => { let a = rel(a); PathCmd::Line(a.0, a.1) }
        Seg::Curve(c1, c2, a) => { let (c1, c2, a) = (rel(c1), rel(c2), rel(a)); PathCmd::Curve(c1.0, c1.1, c2.0, c2.1, a.0, a.1) }
        Seg::Close => PathCmd::Close,
    }).collect();
    let id = p.id();
    let name = if id.trim().is_empty() { format!("Shape {}", n + 1) } else { id.to_string() };
    Ok(Some(Shape { name, cmds, x: min.0, y: min.1, w, h, fill: fill_color, gradient, stroke }))
}

fn rgba(c: &usvg::Color, alpha: f32) -> Rgba { Rgba(c.red, c.green, c.blue, (alpha.clamp(0.0, 1.0) * 255.0).round() as u8) }

/// A linear gradient as an angle (CSS style: 0 is towards the top, turning clockwise) and its stops. Where it starts and ends along that
/// line is the box's, not the SVG's own, which is near enough for the usual logo gradient.
fn linear(g: &usvg::LinearGradient, path_t: usvg::Transform, alpha: f32) -> Gradient {
    let full = path_t.pre_concat(g.transform());
    let map = |x: f32, y: f32| (full.sx * x + full.kx * y + full.tx, full.ky * x + full.sy * y + full.ty);
    let (a, b) = (map(g.x1(), g.y1()), map(g.x2(), g.y2()));
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let angle = if dx == 0.0 && dy == 0.0 { 180.0 } else { dx.atan2(-dy).to_degrees().rem_euclid(360.0) };
    Gradient { angle, stops: g.stops().iter().map(|s| (s.offset().get(), rgba(&s.color(), s.opacity().get() * alpha))).collect() }
}

#[derive(Clone, Copy, Debug)]
enum Seg { Move(Pt), Line(Pt), Curve(Pt, Pt, Pt), Close }

impl Seg {
    fn points(&self) -> impl Iterator<Item = Pt> {
        let v: Vec<Pt> = match *self { Seg::Move(a) | Seg::Line(a) => vec![a], Seg::Curve(a, b, c) => vec![a, b, c], Seg::Close => vec![] };
        v.into_iter()
    }
}

/// The tight box around a path: line ends, and each curve sampled.
fn bounds(abs: &[Seg]) -> (Pt, Pt) {
    let (mut lo, mut hi) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
    let mut add = |p: Pt| { lo = (lo.0.min(p.0), lo.1.min(p.1)); hi = (hi.0.max(p.0), hi.1.max(p.1)); };
    let mut last = (0.0, 0.0);
    for s in abs {
        match *s {
            Seg::Move(a) | Seg::Line(a) => { add(a); last = a; }
            Seg::Curve(c1, c2, a) => {
                for k in 1..=16 { add(cubic(last, c1, c2, a, k as f32 / 16.0)); }
                last = a;
            }
            Seg::Close => {}
        }
    }
    if lo.0 > hi.0 { return ((0.0, 0.0), (0.0, 0.0)); }
    (lo, hi)
}

fn cubic(p0: Pt, p1: Pt, p2: Pt, p3: Pt, t: f32) -> Pt {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    (a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0, a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1)
}

/// Each closed piece of a path as a list of points (curves sampled), with where it starts and ends in the command list.
fn pieces(abs: &[Seg]) -> Vec<(usize, usize, Vec<Pt>)> {
    let mut out = vec![];
    let mut start = 0;
    let mut pts: Vec<Pt> = vec![];
    let mut last = (0.0, 0.0);
    for (i, s) in abs.iter().enumerate() {
        match *s {
            Seg::Move(a) => {
                if !pts.is_empty() { out.push((start, i, std::mem::take(&mut pts))); }
                start = i; pts.push(a); last = a;
            }
            Seg::Line(a) => { pts.push(a); last = a; }
            Seg::Curve(c1, c2, a) => { for k in 1..=8 { pts.push(cubic(last, c1, c2, a, k as f32 / 8.0)); } last = a; }
            Seg::Close => {}
        }
    }
    if !pts.is_empty() { out.push((start, abs.len(), pts)); }
    out
}

fn area(p: &[Pt]) -> f32 { (0..p.len()).map(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); a.0 * b.1 - b.0 * a.1 }).sum::<f32>() / 2.0 }

fn inside(p: Pt, poly: &[Pt]) -> bool {
    let mut c = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 { c = !c; }
        j = i;
    }
    c
}

/// Reverses the pieces that sit inside an odd number of others, and turns the rest the other way, so that filling by direction leaves the
/// holes the even-odd rule would.
fn even_odd_to_direction(abs: Vec<Seg>) -> Vec<Seg> {
    let ps = pieces(&abs);
    if ps.len() < 2 { return abs; }
    let mut out = vec![];
    for (k, (from, to, pts)) in ps.iter().enumerate() {
        let depth = ps.iter().enumerate().filter(|(j, (_, _, other))| *j != k && other.len() > 2 && inside(pts[0], other)).count();
        let want_positive = depth % 2 == 0;
        let is_positive = area(pts) > 0.0;
        let piece = &abs[*from..*to];
        if want_positive == is_positive { out.extend_from_slice(piece); } else { out.extend(reverse(piece)); }
    }
    out
}

/// One piece (a Move, then lines and curves, maybe a Close) drawn backwards.
fn reverse(piece: &[Seg]) -> Vec<Seg> {
    let closed = piece.iter().any(|s| matches!(s, Seg::Close));
    let mut pts: Vec<(Pt, Option<(Pt, Pt)>)> = vec![]; // each point, and the curve controls that led to it (in the forward direction)
    for s in piece {
        match *s {
            Seg::Move(a) | Seg::Line(a) => pts.push((a, None)),
            Seg::Curve(c1, c2, a) => pts.push((a, Some((c1, c2)))),
            Seg::Close => {}
        }
    }
    let Some(&(end, _)) = pts.last() else { return piece.to_vec() };
    let mut out = vec![Seg::Move(end)];
    for i in (1..pts.len()).rev() {
        let target = pts[i - 1].0;
        match pts[i].1 { Some((c1, c2)) => out.push(Seg::Curve(c2, c1, target)), None => out.push(Seg::Line(target)) }
    }
    if closed { out.push(Seg::Close); }
    out
}

/// An SVG that can become shapes, waiting for the choice.
pub(crate) struct Pending {
    pub path: std::path::PathBuf,
    pub conv: Converted,
}

impl App {
    /// If the SVG at `path` can become shapes, ask whether it should; true when the question is up. An SVG that cannot says why in the status line
    /// and is left to be added as a picture.
    pub(crate) fn offer_svg_shapes(&mut self, path: &std::path::Path) -> bool {
        let Ok(bytes) = std::fs::read(path) else { return false };
        if !svg::looks_like_svg(&bytes) { return false; }
        match convert(&bytes) {
            Ok(conv) => { self.svg_choice = Some(Pending { path: path.to_path_buf(), conv }); true }
            Err(why) => { self.status = format!("{why} It was added as a picture."); false }
        }
    }

    /// The question: editable shapes or a picture.
    pub(crate) fn svg_choice_window(&mut self, ctx: &egui::Context) {
        let Some(p) = &self.svg_choice else { return };
        let name = p.path.file_name().and_then(|n| n.to_str()).unwrap_or("The SVG").to_string();
        let n = p.conv.shapes.len();
        let mut pick: Option<bool> = None;
        let mut open = true;
        crate::dialog_window(ctx, "Add SVG").open(&mut open).collapsible(false).resizable(false).default_width(380.0).show(ctx, |ui| {
            ui.label(format!("{name} is made of {n} shape{}.", if n == 1 { "" } else { "s" }));
            ui.add_space(4.0);
            ui.weak("As shapes, each part can be recolored and restyled, and they stay together as one group. As a picture, it is drawn exactly as the file has it.");
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Editable Shapes").clicked() { pick = Some(true); }
                if ui.button("Picture").clicked() { pick = Some(false); }
            });
        });
        if !open { self.svg_choice = None; return; }
        if let Some(shapes) = pick {
            let p = self.svg_choice.take().unwrap();
            if shapes { self.insert_svg_shapes(&p.conv, &name); } else { self.insert_picture_file(&p.path); }
        }
    }

    /// Adds the shapes of an SVG to the slide as one group, in the SVG's proportions, centered and no bigger than most of the slide.
    pub(crate) fn insert_svg_shapes(&mut self, conv: &Converted, name: &str) {
        let Some(p) = &self.project else { return };
        let slide = p.slide(self.view.slide);
        let li = self.view.layer.min(slide.layers.len() - 1);
        let k = (slide.width * 0.6 / conv.w).min(slide.height * 0.6 / conv.h);
        let (ox, oy) = (((slide.width - conv.w * k) / 2.0).round(), ((slide.height - conv.h * k) / 2.0).round());
        let title = name.rsplit_once('.').map(|(a, _)| a).unwrap_or(name).to_string();
        self.snapshot();
        let group = (conv.shapes.len() > 1).then(|| self.new_id("group"));
        let mut objects = vec![];
        for (i, s) in conv.shapes.iter().enumerate() {
            let mut o = Object::new(&self.new_id("obj"), &s.name, Kind::Path(s.cmds.clone()), ox + s.x * k, oy + s.y * k, s.w * k, s.h * k);
            o.fill = s.fill;
            o.gradient = s.gradient.clone();
            o.stroke = s.stroke.map(|(color, width)| Stroke { color, width: (width * k).max(0.25) });
            o.group = group.clone();
            // The first shape describes the whole drawing; the others are parts of it.
            if i == 0 { o.alt = title.clone(); } else { o.decorative = true; }
            objects.push(o);
        }
        let ids: Vec<String> = objects.iter().map(|o| o.id.clone()).collect();
        let slide = self.project.as_mut().unwrap().slide_mut(self.view.slide);
        slide.layers[li].objects.extend(objects);
        if let Some(g) = &group { slide.layers[li].group_names.insert(g.clone(), title); }
        self.view.selected = slide.layers[li].objects.len().checked_sub(1).map(|i| (li, i));
        self.view.multi = ids;
        self.status = format!("Added {} shapes from the SVG", conv.shapes.len());
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn svg(body: &str) -> String { format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0 0 200 100">{body}</svg>"##) }

    #[test]
    fn paths_and_basic_shapes_become_one_shape_each_with_their_colors() {
        let c = convert(svg(r##"<rect id="box" x="10" y="20" width="50" height="40" fill="#ff0000"/><circle cx="150" cy="50" r="20" fill="none" stroke="#0000ff" stroke-width="4"/><path d="M0 0 L10 0 L5 10 Z" fill="#00ff00" opacity="0.5"/>"##).as_bytes()).unwrap();
        assert_eq!((c.w, c.h, c.shapes.len()), (200.0, 100.0, 3));
        let r = &c.shapes[0];
        assert_eq!((r.name.as_str(), r.x, r.y, r.w, r.h), ("box", 10.0, 20.0, 50.0, 40.0));
        assert_eq!(r.fill, Some(Rgba(255, 0, 0, 255)));
        let o = &c.shapes[1];
        assert!(o.fill.is_none() && o.stroke == Some((Rgba(0, 0, 255, 255), 4.0)), "an outline with nothing inside");
        assert!((o.w - 40.0).abs() < 0.5 && (o.h - 40.0).abs() < 0.5, "the box of a circle is its path, not its outline: {} x {}", o.w, o.h);
        let t = &c.shapes[2];
        assert_eq!(t.fill.map(|f| f.3), Some(128), "an element's opacity is kept in the color's alpha");
        assert!(matches!(t.cmds[0], PathCmd::Move(..)) && matches!(t.cmds.last(), Some(PathCmd::Close)));
    }

    #[test]
    fn groups_and_their_transforms_are_applied_to_the_shapes() {
        let c = convert(svg(r##"<g transform="translate(100 10) scale(2)"><rect x="5" y="5" width="10" height="10" fill="#000000"/></g>"##).as_bytes()).unwrap();
        let s = &c.shapes[0];
        assert_eq!((s.x, s.y, s.w, s.h), (110.0, 20.0, 20.0, 20.0));
    }

    #[test]
    fn a_linear_gradient_keeps_its_direction_and_stops() {
        let c = convert(svg(r##"<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#000000"/><stop offset="1" stop-color="#ffffff"/></linearGradient></defs><rect width="100" height="50" fill="url(#g)"/>"##).as_bytes()).unwrap();
        let g = c.shapes[0].gradient.as_ref().expect("a gradient");
        assert!((g.angle - 90.0).abs() < 1.0, "left to right is 90 degrees: {}", g.angle);
        assert_eq!(g.stops.len(), 2);
        assert_eq!((g.stops[0].1, g.stops[1].1), (Rgba(0, 0, 0, 255), Rgba(255, 255, 255, 255)));
        assert!(c.shapes[0].fill.is_none());
    }

    #[test]
    fn an_even_odd_hole_stays_a_hole() {
        // A square with a smaller square drawn the same way round inside it: even-odd leaves a hole, which direction must be made to.
        let c = convert(svg(r##"<path fill-rule="evenodd" fill="#000000" d="M0 0 L100 0 L100 100 L0 100 Z M25 25 L75 25 L75 75 L25 75 Z"/>"##).as_bytes()).unwrap();
        let cmds = &c.shapes[0].cmds;
        let mut pieces: Vec<Vec<(f32, f32)>> = vec![];
        for cmd in cmds {
            match *cmd {
                PathCmd::Move(x, y) => pieces.push(vec![(x, y)]),
                PathCmd::Line(x, y) => pieces.last_mut().unwrap().push((x, y)),
                _ => {}
            }
        }
        assert_eq!(pieces.len(), 2);
        assert!(area(&pieces[0]) * area(&pieces[1]) < 0.0, "the inner piece runs the other way round");
    }

    #[test]
    fn what_cannot_be_shapes_says_why_and_stays_a_picture() {
        let why = |body: &str| convert(svg(body).as_bytes()).unwrap_err();
        assert!(why(r##"<defs><filter id="f"><feGaussianBlur stdDeviation="2"/></filter></defs><rect width="10" height="10" filter="url(#f)"/>"##).contains("filters"));
        assert!(why(r##"<defs><radialGradient id="r"><stop offset="0" stop-color="#000"/><stop offset="1" stop-color="#fff"/></radialGradient></defs><rect width="10" height="10" fill="url(#r)"/>"##).contains("radial"));
        assert!(why(r##"<defs><clipPath id="c"><rect width="5" height="5"/></clipPath></defs><rect width="10" height="10" clip-path="url(#c)"/>"##).contains("clipping"));
        assert!(why(r##"<defs><mask id="m"><rect width="5" height="5" fill="#fff"/></mask></defs><rect width="10" height="10" mask="url(#m)"/>"##).contains("masks"));
        assert!(why(r##"<image width="10" height="10" href="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=="/>"##).contains("picture"));
        assert!(why("").contains("nothing"));
        let many: String = (0..MAX_SHAPES + 5).map(|i| format!(r##"<rect x="{}" width="1" height="1" fill="#000"/>"##, i % 150)).collect();
        assert!(why(&many).contains("more than"));
        assert!(convert(b"not an svg").unwrap_err().contains("could not be read"));
    }

    #[test]
    fn text_with_a_bundled_font_becomes_shapes() {
        let c = convert(svg(r##"<text x="10" y="70" font-family="Montserrat" font-size="64" fill="#000000">Hi</text>"##).as_bytes()).unwrap();
        assert!(!c.shapes.is_empty() && c.shapes.iter().all(|s| s.fill == Some(Rgba(0, 0, 0, 255))));
    }
}
