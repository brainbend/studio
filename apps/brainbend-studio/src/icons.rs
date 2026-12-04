//! The Icons gallery: Phosphor's regular-weight icons, inserted as ordinary vector shapes.
//!
//! The icon font (MIT, in `assets/icons`) is already bundled for the app's own buttons. Its glyphs are outlines, so an
//! icon placed on a slide is a freeform path: it scales without blurring, takes Shape Fill and publishes as SVG.
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::FontRef;
use skrifa::MetadataProvider;
use std::sync::OnceLock;
use brainbend_doc::PathCmd;

static FONT: &[u8] = include_bytes!("../../../assets/icons/Phosphor.ttf");
static NAMES: &str = include_str!("../../../assets/icons/names.txt");

/// One icon: the character it has in the icon font, and its names (the first is the main one).
pub struct Icon {
    pub ch: char,
    pub names: Vec<&'static str>,
}

impl Icon {
    /// The name as words, for alt text and the object's name: "magnifying glass".
    pub fn title(&self) -> String { self.names[0].replace('-', " ") }
}

/// Every icon, in the font's order.
pub fn all() -> &'static [Icon] {
    static ALL: OnceLock<Vec<Icon>> = OnceLock::new();
    ALL.get_or_init(|| {
        NAMES.lines().filter_map(|l| {
            let mut it = l.split(' ');
            let ch = char::from_u32(u32::from_str_radix(it.next()?, 16).ok()?)?;
            let names: Vec<&str> = it.collect();
            (!names.is_empty()).then_some(Icon { ch, names })
        }).collect()
    })
}

/// The icons whose name contains every word of `query` (all of them for an empty query).
pub fn search(query: &str) -> Vec<&'static Icon> {
    let words: Vec<String> = query.to_lowercase().split_whitespace().map(|w| w.replace('-', " ")).collect();
    all().iter().filter(|i| {
        let hay = i.names.join(" ").replace('-', " ");
        words.iter().all(|w| hay.contains(w.as_str()))
    }).collect()
}

/// Collects a glyph's outline as path commands in font units.
#[derive(Default)]
struct Pen { cmds: Vec<Seg>, at: (f32, f32) }

#[derive(Clone, Copy)]
enum Seg { Move(f32, f32), Line(f32, f32), Cubic([f32; 6]), Close }

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) { self.cmds.push(Seg::Move(x, y)); self.at = (x, y); }
    fn line_to(&mut self, x: f32, y: f32) { self.cmds.push(Seg::Line(x, y)); self.at = (x, y); }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        // A quadratic curve as the equal cubic: both control points two thirds of the way to the quadratic one.
        let (px, py) = self.at;
        self.cmds.push(Seg::Cubic([px + 2.0 / 3.0 * (cx - px), py + 2.0 / 3.0 * (cy - py), x + 2.0 / 3.0 * (cx - x), y + 2.0 / 3.0 * (cy - y), x, y]));
        self.at = (x, y);
    }
    fn curve_to(&mut self, c1x: f32, c1y: f32, c2x: f32, c2y: f32, x: f32, y: f32) { self.cmds.push(Seg::Cubic([c1x, c1y, c2x, c2y, x, y])); self.at = (x, y); }
    fn close(&mut self) { self.cmds.push(Seg::Close); }
}

/// The icon's outline as a path in 0..1 coordinates of its own bounding box (y down), and the box's width over height.
pub fn outline(icon: &Icon) -> Option<(Vec<PathCmd>, f32)> {
    let (cmds, w, h) = outline_units(icon.ch)?;
    Some((cmds, w / h))
}

/// The same, with the box's width and height in the font's units, which is what the weight of the lines is measured against.
fn outline_units(ch: char) -> Option<(Vec<PathCmd>, f32, f32)> {
    let font = FontRef::new(FONT).ok()?;
    let gid = font.charmap().map(ch as u32)?;
    let glyph = font.outline_glyphs().get(gid)?;
    let mut pen = Pen::default();
    glyph.draw(DrawSettings::unhinted(Size::unscaled(), LocationRef::default()), &mut pen).ok()?;
    // The box the drawing really fills: on-curve points plus a few samples along each curve.
    let (mut lo, mut hi) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
    let mut grow = |x: f32, y: f32| { lo = (lo.0.min(x), lo.1.min(y)); hi = (hi.0.max(x), hi.1.max(y)); };
    let mut cur = (0.0, 0.0);
    for s in &pen.cmds {
        match *s {
            Seg::Move(x, y) | Seg::Line(x, y) => { grow(x, y); cur = (x, y); }
            Seg::Cubic([a, b, c, d, x, y]) => {
                for i in 1..=8 {
                    let (t, u) = (i as f32 / 8.0, 1.0 - i as f32 / 8.0);
                    grow(cur.0 * u * u * u + 3.0 * a * u * u * t + 3.0 * c * u * t * t + x * t * t * t, cur.1 * u * u * u + 3.0 * b * u * u * t + 3.0 * d * u * t * t + y * t * t * t);
                }
                cur = (x, y);
            }
            Seg::Close => {}
        }
    }
    let (w, h) = ((hi.0 - lo.0).max(1.0), (hi.1 - lo.1).max(1.0));
    let (nx, ny) = (move |x: f32| (x - lo.0) / w, move |y: f32| (hi.1 - y) / h);
    let cmds = pen.cmds.iter().map(|s| match *s {
        Seg::Move(x, y) => PathCmd::Move(nx(x), ny(y)),
        Seg::Line(x, y) => PathCmd::Line(nx(x), ny(y)),
        Seg::Cubic([a, b, c, d, x, y]) => PathCmd::Curve(nx(a), ny(b), nx(c), ny(d), nx(x), ny(y)),
        Seg::Close => PathCmd::Close,
    }).collect();
    Some((cmds, w, h))
}

/// How thick the lines of the library's icons are drawn, in the font's units: the height of the "minus" icon, which is one line.
fn line_units() -> f32 {
    static T: OnceLock<f32> = OnceLock::new();
    *T.get_or_init(|| outline_units('\u{e32a}').map(|(_, _, h)| h).unwrap_or(32.0))
}

/// How thick the lines of icon `ch` are as the library draws them in a frame `w` by `h` (slide px): the weight a new icon starts at, so it looks as designed.
pub fn designed_weight(ch: char, w: f32, h: f32) -> f32 {
    let Some((_, uw, uh)) = outline_units(ch) else { return 4.0 };
    line_units() * ((w.max(1.0) / uw) * (h.max(1.0) / uh)).sqrt()
}

/// The icon `ch`, drawn for a frame `w` by `h` (slide px) with its lines `weight` px thick: its outline offset from the weight it is drawn with
/// to the one asked for, so the lines are as thick as asked at any size. `None` when there is no such icon.
pub fn weighted(ch: char, w: f32, h: f32, weight: f32) -> Option<Vec<PathCmd>> {
    use i_overlay::core::fill_rule::FillRule;
    use i_overlay::float::simplify::SimplifyShape;
    use i_overlay::mesh::float::outline::offset::OutlineOffset;
    use i_overlay::mesh::float::style::{LineJoin, OutlineStyle};
    let (cmds, uw, uh) = outline_units(ch)?;
    let (w, h) = (w.max(1.0), h.max(1.0));
    // How thick the lines are as drawn at this size (the frame stretched, so the thickness is taken across both directions).
    let drawn = line_units() * ((w / uw) * (h / uh)).sqrt();
    let d = (weight.max(0.25) - drawn) / 2.0;
    // Near enough to the designed weight: the drawing as it is, curves and all.
    if d.abs() < 0.3 { return Some(cmds); }
    // The outline as polygons in slide px.
    let mut contours: Vec<Vec<[f32; 2]>> = vec![];
    let mut at = [0.0f32, 0.0];
    for c in &cmds {
        match *c {
            PathCmd::Move(x, y) => { at = [x * w, y * h]; contours.push(vec![at]); }
            PathCmd::Line(x, y) => { at = [x * w, y * h]; if let Some(c) = contours.last_mut() { c.push(at); } }
            PathCmd::Curve(a, b, c2, d2, x, y) => {
                let (p0, p1, p2, p3) = (at, [a * w, b * h], [c2 * w, d2 * h], [x * w, y * h]);
                if let Some(c) = contours.last_mut() {
                    for i in 1..=16 {
                        let (t, u) = (i as f32 / 16.0, 1.0 - i as f32 / 16.0);
                        c.push([u * u * u * p0[0] + 3.0 * u * u * t * p1[0] + 3.0 * u * t * t * p2[0] + t * t * t * p3[0], u * u * u * p0[1] + 3.0 * u * u * t * p1[1] + 3.0 * u * t * t * p2[1] + t * t * t * p3[1]]);
                    }
                }
                at = p3;
            }
            PathCmd::Close => {}
        }
    }
    contours.retain(|c| c.len() > 2);
    let shapes = contours.simplify_shape(FillRule::NonZero);
    let style = OutlineStyle::new(d).line_join(LineJoin::Round(0.2));
    let grown = shapes.outline(&style);
    let mut out = vec![];
    for shape in grown {
        for contour in shape {
            if contour.len() < 3 { continue; }
            for (i, p) in contour.iter().enumerate() {
                let (x, y) = (p[0] / w, p[1] / h);
                out.push(if i == 0 { PathCmd::Move(x, y) } else { PathCmd::Line(x, y) });
            }
            out.push(PathCmd::Close);
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Makes the object a live icon of `ch` (see `IconSrc`): its path is drawn for its size and weight now.
pub fn make_live(o: &mut brainbend_doc::Object, ch: char) {
    o.icon_src = Some(brainbend_doc::IconSrc { ch, made: [0.0; 3] });
    refresh(o);
}

/// Whether the object is an icon from before icons were live: a library icon's path with no link back to its character, so
/// its lines could not be given another weight and its colors were the fill's alone.
pub fn is_old_icon(o: &brainbend_doc::Object) -> bool {
    o.icon.is_some() && o.icon_src.is_none() && matches!(o.kind, brainbend_doc::Kind::Path(_))
}

/// Which library icon an old icon's path is: the one named like the object whose outline it is, else any whose outline it is.
fn character_of(o: &brainbend_doc::Object) -> Option<char> {
    let brainbend_doc::Kind::Path(cmds) = &o.kind else { return None };
    let same = |icon: &Icon| outline(icon).is_some_and(|(c, _)| c == *cmds);
    let name = o.name.trim().to_lowercase();
    all().iter().filter(|i| i.title().to_lowercase() == name).find(|i| same(i)).or_else(|| all().iter().find(|i| same(i))).map(|i| i.ch)
}

/// Makes an old icon a live one with the look it has now: its lines the color they were drawn in (the outline color), its inside
/// the fill if it had an outline color too, and its outline size the weight it is drawn at, so nothing seems to change. False when
/// it is not an old icon or is not one of the library's.
pub fn make_old_icon_live(o: &mut brainbend_doc::Object) -> bool {
    if !is_old_icon(o) { return false; }
    let Some(look) = o.icon_look() else { return false };
    let Some(ch) = character_of(o) else { return false };
    let weight = ((designed_weight(ch, o.w, o.h) + look.bold) * 2.0).round() / 2.0;
    o.stroke = Some(brainbend_doc::Stroke { color: look.lines, width: weight });
    o.fill = look.inside;
    make_live(o, ch);
    true
}

/// Draws a live icon's path again when its size or weight is not the one it was made for. True when it did.
pub fn refresh(o: &mut brainbend_doc::Object) -> bool {
    let Some(src) = o.icon_src else { return false };
    let weight = o.stroke.map(|s| s.width).unwrap_or(0.0);
    let now = [o.w, o.h, weight];
    if src.made == now { return false; }
    if let Some(cmds) = weighted(src.ch, o.w, o.h, weight) { o.kind = brainbend_doc::Kind::Path(cmds); }
    o.icon_src = Some(brainbend_doc::IconSrc { ch: src.ch, made: now });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_icon_becomes_a_live_one_that_looks_the_same() {
        let house = all().iter().find(|i| i.names[0] == "house").unwrap();
        let (cmds, aspect) = outline(house).unwrap();
        let mk = |stroke: Option<brainbend_doc::Stroke>, fill| {
            let mut o = brainbend_doc::Object::new("i", "house", brainbend_doc::Kind::Path(cmds.clone()), 0.0, 0.0, 200.0, 200.0 / aspect);
            o.icon = Some(brainbend_doc::shapes::silhouette(&cmds));
            o.stroke = stroke;
            o.fill = fill;
            o
        };
        let red = brainbend_doc::Rgba(192, 57, 43, 255);
        let cream = brainbend_doc::Rgba(249, 231, 159, 255);
        // Fill only: the lines were drawn in that color, with nothing inside.
        let mut a = mk(None, Some(cream));
        assert!(is_old_icon(&a));
        let before = a.icon_look().unwrap();
        assert!(make_old_icon_live(&mut a) && !is_old_icon(&a) && a.icon_src.is_some());
        let after = a.icon_look().unwrap();
        assert_eq!((after.lines, after.inside), (before.lines, before.inside), "same colors");
        assert!(a.fill.is_none() && a.stroke.is_some_and(|s| s.color == cream && s.width > 1.0), "the fill color is now the outline color, at the designed weight");
        // Outline and fill, with extra weight on the lines.
        let mut b = mk(Some(brainbend_doc::Stroke { color: red, width: 6.0 }), Some(cream));
        let before = b.icon_look().unwrap();
        let designed = designed_weight(house.ch, b.w, b.h);
        assert!(make_old_icon_live(&mut b));
        let after = b.icon_look().unwrap();
        assert_eq!((after.lines, after.inside), (before.lines, before.inside));
        assert!((b.stroke.unwrap().width - (designed + 6.0)).abs() <= 0.5, "the old extra weight is kept on top of the designed one");
        // Done once; a live icon, a plain shape and a path that is no library icon are left alone.
        assert!(!make_old_icon_live(&mut b));
        let mut shape = brainbend_doc::Object::new("s", "S", brainbend_doc::Kind::Rect, 0.0, 0.0, 10.0, 10.0);
        assert!(!make_old_icon_live(&mut shape));
        let mut odd = mk(None, Some(cream));
        odd.kind = brainbend_doc::Kind::Path(vec![brainbend_doc::PathCmd::Move(0.0, 0.0), brainbend_doc::PathCmd::Line(1.0, 1.0), brainbend_doc::PathCmd::Close]);
        assert!(!make_old_icon_live(&mut odd), "not a library icon: it cannot be made live");
    }

    #[test]
    fn the_names_cover_the_font_and_search_finds_by_any_word() {
        assert!(all().len() > 1500);
        let globe = search("globe");
        assert!(globe.iter().any(|i| i.names[0] == "globe"));
        assert!(search("magnifying glass").iter().any(|i| i.names[0] == "magnifying-glass"), "words match across the hyphen");
        assert!(search("zzzz-not-an-icon").is_empty());
        // The names were checked against the bundled font: these codes are the icons the ribbon already uses.
        let named = |ch: char| all().iter().find(|i| i.ch == ch).map(|i| i.names[0]);
        assert_eq!((named('\u{e288}'), named('\u{e30c}'), named('\u{e4a6}')), (Some("globe"), Some("magnifying-glass"), Some("trash")));
    }

    #[test]
    fn an_icon_becomes_a_closed_path_in_the_unit_box_with_its_holes() {
        let ring = all().iter().find(|i| i.names[0] == "circle").unwrap();
        let (cmds, aspect) = outline(ring).unwrap();
        assert!((aspect - 1.0).abs() < 0.05, "a circle is square: {aspect}");
        assert_eq!(cmds.iter().filter(|c| matches!(c, PathCmd::Move(..))).count(), 2, "an outer and an inner contour");
        for c in &cmds {
            let pts: Vec<f32> = match *c { PathCmd::Move(x, y) | PathCmd::Line(x, y) => vec![x, y], PathCmd::Curve(a, b, c, d, e, f) => vec![a, b, c, d, e, f], PathCmd::Close => vec![] };
            assert!(pts.iter().all(|v| (-0.2..=1.2).contains(v)), "{pts:?} stays inside the box (curve handles may poke out a little)");
        }
    }

    #[test]
    fn every_icon_has_an_outline() {
        let missing: Vec<_> = all().iter().filter(|i| outline(i).is_none()).map(|i| i.names[0]).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }

    /// The tallest extent of a path in slide px.
    fn extent(cmds: &[PathCmd], w: f32, h: f32) -> (f32, f32) {
        let pts: Vec<(f32, f32)> = cmds.iter().filter_map(|c| match *c { PathCmd::Move(x, y) | PathCmd::Line(x, y) => Some((x * w, y * h)), PathCmd::Curve(.., x, y) => Some((x * w, y * h)), PathCmd::Close => None }).collect();
        let (x0, x1) = pts.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
        let (y0, y1) = pts.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
        (x1 - x0, y1 - y0)
    }

    #[test]
    fn an_icons_lines_are_as_thick_as_asked_at_any_size() {
        // The "minus" icon is one line, so its height is the line's thickness.
        let minus = '\u{e32a}';
        let (_, uw, uh) = outline_units(minus).unwrap();
        for width in [150.0f32, 400.0, 900.0] {
            let h = width * uh / uw;
            for weight in [3.0f32, 6.0, 12.0] {
                let cmds = weighted(minus, width, h, weight).unwrap();
                let (_, thick) = extent(&cmds, width, h);
                assert!((thick - weight).abs() < 0.6, "a {width} px icon with weight {weight} has lines {thick} px thick");
            }
        }
    }

    #[test]
    fn a_new_icon_starts_at_the_weight_it_was_designed_with_and_keeps_it_when_resized() {
        let house = all().iter().find(|i| i.names[0] == "house").unwrap();
        let (cmds, aspect) = outline(house).unwrap();
        let (w, h) = (200.0, 200.0 / aspect);
        let mut o = brainbend_doc::Object::new("i", "house", brainbend_doc::Kind::Path(cmds.clone()), 0.0, 0.0, w, h);
        let weight = (designed_weight(house.ch, w, h) * 2.0).round() / 2.0;
        o.stroke = Some(brainbend_doc::Stroke { color: brainbend_doc::Rgba(0, 0, 0, 255), width: weight });
        make_live(&mut o, house.ch);
        assert!(matches!(&o.kind, brainbend_doc::Kind::Path(c) if *c == cmds), "at the designed weight the drawing is exactly as the library has it");
        // Made three times as big, the lines stay as thick as they were: the path is drawn again, thinner in proportion.
        o.w *= 3.0; o.h *= 3.0;
        assert!(refresh(&mut o));
        assert_ne!(o.icon_src.unwrap().made, [0.0; 3]);
        assert!(!refresh(&mut o), "nothing to do when nothing changed");
    }

    #[test]
    fn a_live_icon_draws_its_path_again_when_resized_or_given_another_weight() {
        let ring = all().iter().find(|i| i.names[0] == "circle").unwrap();
        let (cmds, _) = outline(ring).unwrap();
        let mut o = brainbend_doc::Object::new("i", "ring", brainbend_doc::Kind::Path(cmds), 0.0, 0.0, 200.0, 200.0);
        o.stroke = Some(brainbend_doc::Stroke { color: brainbend_doc::Rgba(0, 0, 0, 255), width: 6.0 });
        make_live(&mut o, ring.ch);
        let wall = |o: &brainbend_doc::Object| -> f32 {
            // The ring's two contours are circles: the gap between them is the line.
            let brainbend_doc::Kind::Path(c) = &o.kind else { panic!() };
            let mut sizes = vec![];
            let mut cur: Vec<PathCmd> = vec![];
            for cmd in c { if matches!(cmd, PathCmd::Move(..)) && !cur.is_empty() { sizes.push(extent(&cur, o.w, o.h).0); cur.clear(); } cur.push(*cmd); }
            sizes.push(extent(&cur, o.w, o.h).0);
            assert_eq!(sizes.len(), 2, "an outer and an inner circle");
            (sizes[0] - sizes[1]).abs() / 2.0
        };
        assert!((wall(&o) - 6.0).abs() < 0.6, "weight 6 at 200 px: {}", wall(&o));
        o.w = 700.0; o.h = 700.0;
        assert!(refresh(&mut o), "resizing draws it again");
        assert!((wall(&o) - 6.0).abs() < 0.6, "weight 6 at 700 px: {}", wall(&o));
        o.stroke = Some(brainbend_doc::Stroke { color: brainbend_doc::Rgba(0, 0, 0, 255), width: 20.0 });
        assert!(refresh(&mut o) && (wall(&o) - 20.0).abs() < 1.0, "weight 20: {}", wall(&o));
        // An icon from before this existed is left as it was drawn.
        let mut old = brainbend_doc::Object::new("o", "old", brainbend_doc::Kind::Path(vec![]), 0.0, 0.0, 10.0, 10.0);
        assert!(!refresh(&mut old));
    }
}
