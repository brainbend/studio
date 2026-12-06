//! Themes, the slide master, layouts and slide backgrounds.
//!
//! A slide inherits from its layout, and a layout from the master: the background (the slide's
//! own, else the layout's, else the master's) and the decorative objects drawn behind the slide's
//! content. Placeholders are different: they are real objects on the slide that remember which
//! layout placeholder they came from, so the layout can restyle them without hiding the content.
use crate::{Action, Align, Kind, Object, Project, Rgba, Slide, TextStyle, VAlign};
use serde::{Deserialize, Serialize};

/// The shape of a background gradient.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GradientKind {
    /// Along a line at an angle.
    #[default]
    Linear,
    /// Outwards from the centre.
    Radial,
    /// Linear, then back again: the colors mirror about the middle.
    Reflected,
    /// Around the centre, like a color wheel.
    Angular,
}

impl GradientKind {
    pub const ALL: [GradientKind; 4] = [GradientKind::Linear, GradientKind::Radial, GradientKind::Reflected, GradientKind::Angular];
    pub fn is_linear(&self) -> bool { *self == GradientKind::Linear }
    pub fn label(self) -> &'static str {
        match self { GradientKind::Linear => "Linear", GradientKind::Radial => "Radial", GradientKind::Reflected => "Reflected", GradientKind::Angular => "Angular" }
    }
    /// Whether the angle means anything for this kind.
    pub fn uses_angle(self) -> bool { self != GradientKind::Radial }
}

/// The stops of a reflected gradient as an ordinary linear one: the colors run out to the middle and back.
pub fn reflect_stops(stops: &[(f32, Rgba)]) -> Vec<(f32, Rgba)> {
    let mut v: Vec<(f32, Rgba)> = stops.iter().map(|(p, c)| (p / 2.0, *c)).collect();
    v.extend(stops.iter().rev().map(|(p, c)| (1.0 - p / 2.0, *c)));
    v
}

/// Where a gradient sits on the slide, as fractions of the slide's width and height.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GradientGeom {
    /// The middle of a radial or angular gradient.
    #[serde(default = "GradientGeom::middle")]
    pub center: (f32, f32),
    /// How far a radial gradient reaches, as a fraction of the slide's width across and height down. The default just
    /// reaches the corners from the middle.
    #[serde(default = "GradientGeom::reach")]
    pub radius: f32,
    /// Where a linear or reflected gradient starts and ends: `[x0, y0, x1, y1]`. Without it the gradient runs across the
    /// whole slide at its angle.
    #[serde(default)]
    pub line: Option<[f32; 4]>,
}

impl Default for GradientGeom {
    fn default() -> Self { GradientGeom { center: Self::middle(), radius: Self::reach(), line: None } }
}

impl GradientGeom {
    fn middle() -> (f32, f32) { (0.5, 0.5) }
    fn reach() -> f32 { std::f32::consts::FRAC_1_SQRT_2 }
    pub fn is_default(&self) -> bool { *self == GradientGeom::default() }

    /// The start and end of a linear gradient on a `w` x `h` slide, in the slide's own units.
    pub fn line_px(&self, angle: f32, w: f32, h: f32) -> ((f32, f32), (f32, f32)) {
        if let Some([x0, y0, x1, y1]) = self.line { return ((x0 * w, y0 * h), (x1 * w, y1 * h)); }
        let a = angle.to_radians();
        let (ux, uy) = (a.sin(), -a.cos());
        let len = (w * a.sin()).abs() + (h * a.cos()).abs();
        let (cx, cy) = (w / 2.0, h / 2.0);
        ((cx - ux * len / 2.0, cy - uy * len / 2.0), (cx + ux * len / 2.0, cy + uy * len / 2.0))
    }

    /// A line through the middle of a `w` x `h` slide at `angle`, from edge to edge: both ends are on the slide.
    pub fn fitted_line(angle: f32, w: f32, h: f32) -> [f32; 4] {
        let a = angle.to_radians();
        let (ux, uy) = (a.sin(), -a.cos());
        let half = [(ux.abs() > 1e-4).then(|| (w / 2.0) / ux.abs()), (uy.abs() > 1e-4).then(|| (h / 2.0) / uy.abs())].into_iter().flatten().fold(f32::MAX, f32::min);
        let (cx, cy) = (w / 2.0, h / 2.0);
        [(cx - ux * half) / w, (cy - uy * half) / h, (cx + ux * half) / w, (cy + uy * half) / h]
    }

    /// Put the line between two points (slide units); returns the angle it now points at.
    pub fn set_line_px(&mut self, a: (f32, f32), b: (f32, f32), w: f32, h: f32) -> f32 {
        self.line = Some([a.0 / w, a.1 / h, b.0 / w, b.1 / h]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        if dx.abs() + dy.abs() < 0.5 { return 0.0 }
        dx.atan2(-dy).to_degrees().rem_euclid(360.0)
    }

    /// Turn the line (if it was moved) about its middle to point at `angle`, keeping its length.
    pub fn turn_line(&mut self, angle: f32, w: f32, h: f32) {
        let Some([x0, y0, x1, y1]) = self.line else { return };
        let (p0, p1) = ((x0 * w, y0 * h), (x1 * w, y1 * h));
        let (mx, my) = ((p0.0 + p1.0) / 2.0, (p0.1 + p1.1) / 2.0);
        let mut half = ((p1.0 - p0.0).powi(2) + (p1.1 - p0.1).powi(2)).sqrt() / 2.0;
        let r = angle.to_radians();
        let (ux, uy) = (r.sin(), -r.cos());
        // Turned about its middle, the ends must stay on the slide: shorten the line if they would not.
        let room = |m: f32, u: f32, size: f32| if u.abs() < 1e-4 { f32::MAX } else if u > 0.0 { (size - m) / u } else { m / -u };
        half = half.min(room(mx, ux, w)).min(room(mx, -ux, w)).min(room(my, uy, h)).min(room(my, -uy, h)).max(1.0);
        self.line = Some([(mx - ux * half) / w, (my - uy * half) / h, (mx + ux * half) / w, (my + uy * half) / h]);
    }
}

/// CSS `background` for a gradient background on a `w` x `h` slide.
pub fn gradient_css(kind: GradientKind, angle: f32, stops: &[(f32, Rgba)], geom: &GradientGeom, w: f32, h: f32) -> String {
    let list = |st: &[(f32, Rgba)]| st.iter().map(|(at, c)| format!("rgba({},{},{},{:.3}) {:.2}%", c.0, c.1, c.2, c.3 as f32 / 255.0, at * 100.0)).collect::<Vec<_>>().join(",");
    let (cx, cy) = (geom.center.0 * 100.0, geom.center.1 * 100.0);
    match kind {
        GradientKind::Linear | GradientKind::Reflected => {
            let st: Vec<(f32, Rgba)> = if kind == GradientKind::Reflected { reflect_stops(stops) } else { stops.to_vec() };
            let Some(_) = geom.line else { return format!("linear-gradient({angle}deg,{})", list(&st)) };
            // The CSS line runs corner to corner through the middle; stops are placed along it to fall where the chosen line does.
            let (p0, p1) = geom.line_px(angle, w, h);
            let (dx, dy) = (p1.0 - p0.0, p1.1 - p0.1);
            let l = (dx * dx + dy * dy).sqrt().max(1.0);
            let th = dx.atan2(-dy);
            let (ux, uy) = (th.sin(), -th.cos());
            let len = (w * th.sin()).abs() + (h * th.cos()).abs();
            let offset = (p0.0 - w / 2.0) * ux + (p0.1 - h / 2.0) * uy + len / 2.0;
            let moved: Vec<(f32, Rgba)> = st.iter().map(|(t, c)| ((offset + t * l) / len.max(1.0), *c)).collect();
            format!("linear-gradient({:.2}deg,{})", th.to_degrees().rem_euclid(360.0), list(&moved))
        }
        GradientKind::Radial => {
            if geom.is_default() { format!("radial-gradient(ellipse farthest-corner at 50% 50%,{})", list(stops)) }
            else { format!("radial-gradient(ellipse {:.1}px {:.1}px at {cx:.2}% {cy:.2}%,{})", geom.radius * w, geom.radius * h, list(stops)) }
        }
        GradientKind::Angular => format!("conic-gradient(from {angle}deg at {cx:.2}% {cy:.2}%,{})", list(stops)),
    }
}

/// What fills a slide's background.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Background {
    /// A flat color. (Serialized as a bare color so older files stay readable.)
    Solid(Rgba),
    /// A gradient. `angle` is in degrees clockwise from "towards the top" (CSS style; for an angular gradient, where it
    /// starts); stops are `(position 0..1, color)`. Older files have no `kind` and are linear.
    Gradient {
        angle: f32,
        stops: Vec<(f32, Rgba)>,
        #[serde(default, skip_serializing_if = "GradientKind::is_linear")]
        kind: GradientKind,
        /// Where it starts, ends and centres (all left at their defaults, the gradient spans the slide from its middle).
        #[serde(default, skip_serializing_if = "GradientGeom::is_default")]
        geom: GradientGeom,
    },
    /// A picture stretched to cover the slide (`asset` is a key into `Project::assets`).
    Image { asset: String },
}

impl Background {
    /// A color that represents the background, for contrast checks and fallbacks.
    pub fn base_color(&self) -> Rgba {
        match self {
            Background::Solid(c) => *c,
            Background::Gradient { stops, .. } => {
                // The average of the stops is a fair stand-in for text contrast.
                let n = stops.len().max(1) as u32;
                let (r, g, b) = stops.iter().fold((0u32, 0u32, 0u32), |a, (_, c)| (a.0 + c.0 as u32, a.1 + c.1 as u32, a.2 + c.2 as u32));
                Rgba((r / n) as u8, (g / n) as u8, (b / n) as u8, 255)
            }
            Background::Image { .. } => Rgba(255, 255, 255, 255),
        }
    }

    pub fn asset(&self) -> Option<&str> {
        match self {
            Background::Image { asset } => Some(asset),
            _ => None,
        }
    }

    /// A two-stop gradient.
    pub fn gradient(angle: f32, a: Rgba, b: Rgba) -> Self {
        Background::Gradient { angle, stops: vec![(0.0, a), (1.0, b)], kind: GradientKind::Linear, geom: GradientGeom::default() }
    }
}

pub const THEME_COLOR_NAMES: [&str; 10] =
    ["Text", "Background", "Dark Accent", "Light Accent", "Accent 1", "Accent 2", "Accent 3", "Accent 4", "Accent 5", "Accent 6"];

/// A palette and a pair of fonts that new content starts from. Objects keep literal colors, so
/// changing the theme does not recolor what already exists.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    pub name: String,
    /// In the order of `THEME_COLOR_NAMES`.
    pub colors: Vec<Rgba>,
    pub heading_font: String,
    pub body_font: String,
}

impl Default for Theme {
    fn default() -> Self {
        Self::presets().remove(0)
    }
}

impl Theme {
    fn make(name: &str, c: [(u8, u8, u8); 10], heading: &str, body: &str) -> Self {
        Self { name: name.into(), colors: c.iter().map(|&(r, g, b)| Rgba(r, g, b, 255)).collect(), heading_font: heading.into(), body_font: body.into() }
    }

    /// Built-in themes (original palettes).
    pub fn presets() -> Vec<Theme> {
        vec![
            Self::make("BrainBend Studio", [(34, 34, 34), (255, 255, 255), (31, 58, 95), (238, 242, 247), (3, 83, 158), (232, 119, 34), (46, 139, 87), (142, 68, 173), (200, 50, 70), (90, 100, 115)], "Montserrat", "Open Sans"),
            Self::make("Ocean", [(16, 42, 67), (255, 255, 255), (11, 61, 99), (230, 244, 250), (0, 119, 182), (0, 180, 216), (72, 202, 228), (3, 4, 94), (244, 162, 97), (42, 157, 143)], "Montserrat", "Open Sans"),
            Self::make("Forest", [(30, 45, 35), (250, 250, 245), (38, 70, 50), (235, 242, 232), (45, 106, 79), (116, 165, 127), (216, 169, 61), (153, 88, 42), (176, 58, 46), (86, 98, 70)], "Open Sans", "Open Sans"),
            Self::make("Sunset", [(51, 28, 38), (255, 250, 245), (110, 36, 60), (253, 236, 226), (214, 69, 80), (245, 140, 60), (250, 190, 70), (140, 60, 140), (60, 90, 160), (110, 80, 70)], "Montserrat", "Montserrat"),
            Self::make("Slate", [(36, 41, 51), (245, 247, 250), (52, 61, 77), (225, 230, 238), (88, 101, 242), (56, 189, 148), (240, 173, 60), (231, 76, 110), (93, 156, 236), (130, 140, 155)], "Open Sans", "Open Sans"),
            Self::make("Midnight", [(236, 240, 247), (18, 22, 33), (10, 14, 24), (36, 44, 66), (92, 160, 255), (255, 170, 80), (110, 220, 170), (200, 140, 255), (255, 110, 130), (150, 160, 180)], "Montserrat", "Open Sans"),
        ]
    }

    /// The theme with its name set to that of the preset whose colors and fonts it has, else "Custom".
    pub fn named(mut self) -> Self {
        self.name = Self::presets().into_iter().find(|p| p.colors == self.colors && p.heading_font == self.heading_font && p.body_font == self.body_font).map(|p| p.name).unwrap_or_else(|| "Custom".into());
        self
    }

    pub fn color(&self, i: usize) -> Rgba {
        self.colors.get(i).copied().unwrap_or(Rgba(0, 0, 0, 255))
    }

    /// Text color, page color.
    pub fn text(&self) -> Rgba { self.color(0) }
    pub fn page(&self) -> Rgba { self.color(1) }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaceholderKind {
    Heading2,
    Heading3,
    Heading4,
    /// Normal text.
    Text,
    // What older versions and PowerPoint files call these: still read, no longer offered.
    Title,
    Subtitle,
    Body,
}

impl PlaceholderKind {
    pub fn label(self) -> &'static str {
        match self {
            PlaceholderKind::Heading2 => "Heading 2",
            PlaceholderKind::Heading3 => "Heading 3",
            PlaceholderKind::Heading4 => "Heading 4",
            PlaceholderKind::Text => "Normal Text",
            PlaceholderKind::Title => "Title",
            PlaceholderKind::Subtitle => "Subtitle",
            PlaceholderKind::Body => "Text",
        }
    }

    /// What the placeholders offered to authors are: the same styles as Text Styles.
    pub const CHOICES: [PlaceholderKind; 4] = [PlaceholderKind::Heading2, PlaceholderKind::Heading3, PlaceholderKind::Heading4, PlaceholderKind::Text];

    /// The text style a placeholder of this kind gives its text. (The older kinds keep the look they were saved with.)
    pub fn role(self) -> crate::TextRole {
        match self {
            PlaceholderKind::Heading2 => crate::TextRole::H2,
            PlaceholderKind::Heading3 => crate::TextRole::H3,
            PlaceholderKind::Heading4 => crate::TextRole::H4,
            _ => crate::TextRole::Normal,
        }
    }

    /// The prompt shown in an empty placeholder while editing.
    pub fn prompt(self) -> &'static str {
        match self {
            PlaceholderKind::Heading2 | PlaceholderKind::Heading3 | PlaceholderKind::Heading4 => "Click to add heading",
            PlaceholderKind::Text => "Click to add text",
            PlaceholderKind::Title => "Click to add title",
            PlaceholderKind::Subtitle => "Click to add subtitle",
            PlaceholderKind::Body => "Click to add text",
        }
    }
}

/// The shapes and background every slide starts from.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Master {
    #[serde(default)]
    pub background: Option<Background>,
    #[serde(default)]
    pub objects: Vec<Object>,
}

/// A page design (Title Slide, Title and Content, ...): placeholders plus optional extra shapes
/// and a background of its own.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SlideLayout {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub background: Option<Background>,
    #[serde(default)]
    pub objects: Vec<Object>,
    /// Draw the master's shapes behind this layout.
    #[serde(default = "yes")]
    pub show_master: bool,
}

fn yes() -> bool {
    true
}

/// A text placeholder object in the theme's fonts.
pub fn placeholder_object(id: &str, kind: PlaceholderKind, theme: &Theme, x: f32, y: f32, w: f32, h: f32) -> Object {
    let mut o = Object::new(id, kind.label(), Kind::Text, x, y, w, h);
    o.placeholder = Some(kind);
    o.text = kind.prompt().into();
    o.margins = [12.0, 8.0, 12.0, 8.0];
    o.role = kind.role();
    o.style = match kind {
        PlaceholderKind::Heading2 | PlaceholderKind::Heading3 | PlaceholderKind::Heading4 | PlaceholderKind::Text => {
            let (size, heading) = kind.role().look();
            TextStyle { font_family: if heading { theme.heading_font.clone() } else { theme.body_font.clone() }, size, bold: false, italic: false, underline: false, color: theme.text(), align: Align::Left, valign: VAlign::Top }
        }
        PlaceholderKind::Title => TextStyle { font_family: theme.heading_font.clone(), size: 72.0, bold: true, italic: false, underline: false, color: theme.text(), align: Align::Left, valign: VAlign::Middle },
        PlaceholderKind::Subtitle => TextStyle { font_family: theme.body_font.clone(), size: 40.0, bold: false, italic: false, underline: false, color: theme.color(9), align: Align::Left, valign: VAlign::Top },
        PlaceholderKind::Body => TextStyle { font_family: theme.body_font.clone(), size: 40.0, bold: false, italic: false, underline: false, color: theme.text(), align: Align::Left, valign: VAlign::Top },
    };
    o
}

impl SlideLayout {
    pub fn new(id: &str, name: &str) -> Self {
        Self { id: id.into(), name: name.into(), background: None, objects: vec![], show_master: true }
    }
}

/// What a new project starts with: one blank layout. Authors build their own.
pub fn default_layouts(_theme: &Theme, _w: f32, _h: f32) -> Vec<SlideLayout> {
    vec![SlideLayout::new("layout-blank", "Blank")]
}

/// A set of ready-made layouts (Title Slide, Title and Content, ...). The app no longer offers
/// these; tests use them as a ready-made set of layouts with placeholders.
#[doc(hidden)]
pub fn sample_layouts(theme: &Theme, w: f32, h: f32) -> Vec<SlideLayout> {
    use PlaceholderKind::*;
    let m = w * 0.06;
    let ph = |id: &str, k, x, y, ww, hh| placeholder_object(id, k, theme, x, y, ww, hh);
    let mut title_slide = SlideLayout::new("layout-title", "Title Slide");
    let mut t = ph("layout-title-t", Title, m, h * 0.30, w - 2.0 * m, h * 0.22);
    t.style.size = 96.0;
    t.style.valign = VAlign::Bottom;
    title_slide.objects = vec![t, ph("layout-title-s", Subtitle, m, h * 0.54, w - 2.0 * m, h * 0.14)];

    let mut content = SlideLayout::new("layout-content", "Title and Content");
    content.objects = vec![ph("layout-content-t", Title, m, h * 0.06, w - 2.0 * m, h * 0.16), ph("layout-content-b", Body, m, h * 0.26, w - 2.0 * m, h * 0.62)];

    let mut section = SlideLayout::new("layout-section", "Section Header");
    let mut st = ph("layout-section-t", Title, m, h * 0.36, w - 2.0 * m, h * 0.2);
    st.style.size = 84.0;
    section.objects = vec![st, ph("layout-section-s", Subtitle, m, h * 0.58, w - 2.0 * m, h * 0.12)];

    let mut two = SlideLayout::new("layout-two", "Two Content");
    let half = (w - 3.0 * m) / 2.0;
    two.objects = vec![ph("layout-two-t", Title, m, h * 0.06, w - 2.0 * m, h * 0.16), ph("layout-two-l", Body, m, h * 0.26, half, h * 0.62), ph("layout-two-r", Body, 2.0 * m + half, h * 0.26, half, h * 0.62)];

    let mut title_only = SlideLayout::new("layout-title-only", "Title Only");
    title_only.objects = vec![ph("layout-to-t", Title, m, h * 0.06, w - 2.0 * m, h * 0.16)];

    let blank = SlideLayout::new("layout-blank", "Blank");
    vec![title_slide, content, section, two, title_only, blank]
}

impl Project {
    pub fn layout(&self, id: &str) -> Option<&SlideLayout> {
        self.layouts.iter().find(|l| l.id == id)
    }

    /// Give a project that has no layouts the one blank layout.
    pub fn ensure_layouts(&mut self) {
        if self.layouts.is_empty() {
            let (w, h) = self.slides.first().map(|s| (s.width, s.height)).unwrap_or((1920.0, 1080.0));
            self.layouts = default_layouts(&self.theme, w, h);
        }
    }

    /// The background `slide` shows: its own, else its layout's, else the master's.
    pub fn resolved_background<'a>(&'a self, slide: &'a Slide) -> Option<&'a Background> {
        slide.background.as_ref().or_else(|| slide.layout.as_deref().and_then(|id| self.layout(id)).and_then(|l| l.background.as_ref())).or(self.master.background.as_ref())
    }

    /// Decorative objects drawn behind `slide`'s own content: the master's shapes (unless the
    /// layout hides them), then the layout's. Placeholders are templates, never drawn behind.
    /// Slides without a layout inherit nothing.
    pub fn backdrop(&self, slide: &Slide) -> Vec<&Object> {
        let Some(id) = slide.layout.as_deref() else { return vec![] };
        if slide.hide_backdrop { return vec![]; }
        let layout = self.layout(id);
        let mut out: Vec<&Object> = vec![];
        if layout.is_none_or(|l| l.show_master) {
            out.extend(self.master.objects.iter().filter(|o| o.placeholder.is_none() && !o.hidden));
        }
        if let Some(l) = layout {
            out.extend(l.objects.iter().filter(|o| o.placeholder.is_none() && !o.hidden));
        }
        out
    }

    /// Give `slide_idx` the layout `layout_id`: placeholders on the slide that match one on the
    /// layout take its position and style (keeping their text), missing ones are added, and
    /// empty leftovers are removed.
    pub fn apply_layout(&mut self, slide_idx: usize, layout_id: &str, new_id: &mut dyn FnMut() -> String) {
        let Some(layout) = self.layout(layout_id).cloned() else { return };
        let slide = &mut self.slides[slide_idx];
        slide.layout = Some(layout.id.clone());
        let Some(base) = slide.layers.first_mut() else { return };
        let mut used = vec![false; base.objects.len()];
        for lo in layout.objects.iter().filter(|o| o.placeholder.is_some()) {
            let found = (0..base.objects.len()).find(|&i| !used[i] && base.objects[i].placeholder == lo.placeholder);
            match found {
                Some(i) => {
                    used[i] = true;
                    let o = &mut base.objects[i];
                    (o.x, o.y, o.w, o.h) = (lo.x, lo.y, lo.w, lo.h);
                    o.style = lo.style.clone();
                    o.role = lo.role;
                    o.margins = lo.margins;
                    o.fill = lo.fill;
                    o.stroke = lo.stroke;
                    o.rich = None;
                }
                None => {
                    let mut o = lo.clone();
                    o.id = new_id();
                    o.text = String::new();
                    base.objects.push(o);
                    used.push(true);
                }
            }
        }
        // Placeholders the new layout has no use for: drop the empty ones, keep content as plain objects.
        let mut i = base.objects.len();
        while i > 0 {
            i -= 1;
            let o = &mut base.objects[i];
            if o.placeholder.is_some() && !used.get(i).copied().unwrap_or(false) {
                if o.text.trim().is_empty() { base.objects.remove(i); } else { o.placeholder = None; }
            }
        }
    }

    /// A copy with everything resolved for publishing: each slide has its final background and
    /// its backdrop objects at the bottom of the base layer, and the master/layouts are gone.
    pub fn flattened(&self) -> Project {
        let mut out = self.clone();
        for (i, s) in out.slides.iter_mut().enumerate() {
            s.background = self.resolved_background(&self.slides[i]).cloned();
            let back: Vec<Object> = self
                .backdrop(&self.slides[i])
                .into_iter()
                .enumerate()
                .map(|(n, o)| {
                    let mut o = o.clone();
                    o.id = format!("bd-{}-{n}", self.slides[i].id);
                    o
                })
                .collect();
            if !back.is_empty() {
                if let Some(base) = s.layers.first_mut() {
                    base.objects.splice(0..0, back);
                }
            }
            s.layout = None;
        }
        out.master = Master::default();
        out.layouts.clear();
        out
    }
}

/// Placeholders of `kind` in the order they appear on `objects`.
fn placeholders(objects: &[Object], kind: PlaceholderKind) -> Vec<usize> {
    (0..objects.len()).filter(|&i| objects[i].placeholder == Some(kind)).collect()
}

/// Carry changes made to a layout's placeholders over to slides that still use the old look.
pub fn propagate(old: &SlideLayout, new: &SlideLayout, slide: &mut Slide) {
    let Some(base) = slide.layers.first_mut() else { return };
    for kind in [PlaceholderKind::Title, PlaceholderKind::Subtitle, PlaceholderKind::Body] {
        let (olds, news) = (placeholders(&old.objects, kind), placeholders(&new.objects, kind));
        let mine = placeholders(&base.objects, kind);
        for (n, &mi) in mine.iter().enumerate() {
            let (Some(&oi), Some(&ni)) = (olds.get(n), news.get(n)) else { continue };
            let (o, nw) = (&old.objects[oi], &new.objects[ni]);
            let so = &mut base.objects[mi];
            // Only placeholders the author has not restyled or moved follow the layout.
            if (so.x, so.y, so.w, so.h) == (o.x, o.y, o.w, o.h) {
                (so.x, so.y, so.w, so.h) = (nw.x, nw.y, nw.w, nw.h);
            }
            if so.style == o.style {
                so.style = nw.style.clone();
                so.margins = nw.margins;
            }
        }
    }
}


impl Project {
    /// A copy holding only the slides at `indices` (in slide order), for previewing part of a project.
    /// Jumps to slides that are not in the copy are dropped so the player never goes missing.
    pub fn subset(&self, indices: &[usize]) -> Project {
        let mut out = self.clone();
        out.slides = self.slides.iter().enumerate().filter(|(i, _)| indices.contains(i)).map(|(_, s)| s.clone()).collect();
        let ids: Vec<String> = out.slides.iter().map(|s| s.id.clone()).collect();
        for s in out.slides.iter_mut() {
            s.triggers.retain(|t| !matches!(&t.action, Action::JumpToSlide(id) if !ids.contains(id)));
        }
        let used: Vec<String> = out.slides.iter().map(|s| s.scene.clone()).collect();
        out.scenes.retain(|sc| used.contains(&sc.id));
        out
    }
}

impl Project {
    /// Every color in the slides, master, layouts and web lesson that is exactly one of the current theme's colors becomes
    /// the same place in `new`. A color that is not a theme color (one picked by hand) is left alone, and so is one that two
    /// theme places share when only one of them changed (it is not clear which was meant). Returns how many colors changed.
    pub fn recolor_for_theme(&mut self, new: &Theme) -> usize {
        let old = &self.theme;
        let mut map: Vec<(Rgba, Rgba)> = vec![];
        for from in old.colors.iter() {
            if from.3 != 255 || map.iter().any(|(f, _)| f == from) { continue; }
            // What every place that has this color becomes.
            let targets: Vec<Rgba> = old.colors.iter().enumerate().filter(|(_, c)| *c == from).map(|(j, _)| new.color(j)).collect();
            if targets.iter().all(|t| *t == targets[0]) && targets[0] != *from && targets[0].3 == 255 { map.push((*from, targets[0])); }
        }
        if map.is_empty() { return 0; }
        let mut count = 0;
        count += recolor_through_json(&mut self.slides, &map);
        count += recolor_through_json(&mut self.layouts, &map);
        count += recolor_through_json(&mut self.master, &map);
        if let Some(l) = self.lesson.as_mut() { count += recolor_through_json(l, &map); }
        count
    }

    /// Switch to `theme`: colors on the slides that were the old theme's follow it, the master's and layouts' placeholders
    /// take its fonts and colors, and slides whose placeholders still look like their layout's follow.
    pub fn set_theme(&mut self, theme: Theme) {
        // First, colors already on the slides, so the placeholders' own restyling below is not mistaken for them.
        self.recolor_for_theme(&theme);
        let old_layouts = self.layouts.clone();
        let restyle = |o: &mut Object| {
            let Some(k) = o.placeholder else { return };
            o.style.font_family = if k == PlaceholderKind::Title { theme.heading_font.clone() } else { theme.body_font.clone() };
            o.style.color = if k == PlaceholderKind::Subtitle { theme.color(9) } else { theme.text() };
        };
        self.master.objects.iter_mut().for_each(restyle);
        for l in self.layouts.iter_mut() { l.objects.iter_mut().for_each(restyle); }
        let new_layouts = self.layouts.clone();
        for s in self.slides.iter_mut() {
            let Some(id) = s.layout.clone() else { continue };
            if let (Some(old), Some(new)) = (old_layouts.iter().find(|l| l.id == id), new_layouts.iter().find(|l| l.id == id)) { propagate(old, new, s); }
        }
        self.theme = theme;
    }
}

/// Changes the colors of `value` that are a key of `map`, by writing it as JSON (where every color is a four-number list
/// of whole numbers), changing those, and reading it back. Anything that cannot be read back is left as it was.
fn recolor_through_json<T: serde::Serialize + serde::de::DeserializeOwned>(value: &mut T, map: &[(Rgba, Rgba)]) -> usize {
    fn walk(v: &mut serde_json::Value, map: &[(Rgba, Rgba)]) -> usize {
        use serde_json::Value;
        match v {
            Value::Array(a) => {
                if a.len() == 4 && a.iter().all(|n| n.as_u64().is_some_and(|n| n <= 255)) {
                    let c = Rgba(a[0].as_u64().unwrap() as u8, a[1].as_u64().unwrap() as u8, a[2].as_u64().unwrap() as u8, a[3].as_u64().unwrap() as u8);
                    if let Some((_, to)) = map.iter().find(|(f, _)| *f == c) {
                        *a = vec![to.0.into(), to.1.into(), to.2.into(), to.3.into()];
                        return 1;
                    }
                    return 0;
                }
                a.iter_mut().map(|x| walk(x, map)).sum()
            }
            Value::Object(o) => o.values_mut().map(|x| walk(x, map)).sum(),
            _ => 0,
        }
    }
    let Ok(mut json) = serde_json::to_value(&*value) else { return 0 };
    let n = walk(&mut json, map);
    if n == 0 { return 0; }
    match serde_json::from_value::<T>(json) { Ok(back) => { *value = back; n } Err(_) => 0 }
}

/// The id of the master's stand-in slide. A layout's is `m:` and its id.
pub const MASTER_STAND_IN: &str = "m:master";
/// The scene the stand-ins belong to (they are not in the project's list of scenes).
pub const LAYOUT_SCENE: &str = "master-scene";

impl Project {
    /// Whether the master and the layouts are open as editable slides.
    pub fn layouts_open(&self) -> bool { !self.layout_slides.is_empty() }

    /// Open the master and the layouts as slides the editor can work on: slide 0 of them is the master, then one per layout. Their slides come after
    /// the project's own in the numbering (`slide`, `slide_mut`). A no-op while they are open.
    pub fn open_layouts(&mut self) {
        if self.layouts_open() || self.slides.is_empty() { return; }
        let (w, h) = (self.slides[0].width, self.slides[0].height);
        let stand_in = |id: String, name: &str, bg: &Option<Background>, objects: &[Object], layout: Option<String>| {
            let mut s = Slide::new(&id, name, w, h);
            s.background = bg.clone();
            s.layers[0].objects = objects.to_vec();
            s.layout = layout;
            s.scene = LAYOUT_SCENE.into();
            s
        };
        let mut v = vec![stand_in(MASTER_STAND_IN.into(), "Layout Master", &self.master.background, &self.master.objects, None)];
        for l in &self.layouts { v.push(stand_in(format!("m:{}", l.id), &l.name, &l.background, &l.objects, Some(l.id.clone()))); }
        self.layout_slides = v;
    }

    /// Copy what has been done to the stand-ins into the master and the layouts, and carry the changes over to the slides that use a layout (as
    /// leaving the Layout Builder always did). A stand-in that has gone is a layout that was deleted; one that is new is a layout that was added.
    /// Returns whether anything changed. Does nothing while the stand-ins are not open.
    pub fn sync_layouts(&mut self) -> bool {
        if !self.layouts_open() { return false; }
        let master = Master { background: self.layout_slides[0].background.clone(), objects: self.layout_slides[0].layers[0].objects.clone() };
        let layouts: Vec<SlideLayout> = self.layout_slides[1..].iter().filter_map(|s| {
            let id = s.layout.clone()?;
            let show_master = self.layouts.iter().find(|l| l.id == id).is_none_or(|l| l.show_master);
            Some(SlideLayout { id, name: s.name.clone(), background: s.background.clone(), objects: s.layers[0].objects.clone(), show_master })
        }).collect();
        let key = |m: &Master, l: &[SlideLayout]| serde_json::to_string(&(m, l)).unwrap_or_default();
        if key(&master, &layouts) == key(&self.master, &self.layouts) { return false; }
        for s in self.slides.iter_mut() {
            let Some(id) = s.layout.clone() else { continue };
            match (layouts.iter().find(|l| l.id == id), self.layouts.iter().find(|l| l.id == id)) {
                (Some(new), Some(old)) => propagate(old, new, s),
                (None, _) => s.layout = None,
                _ => {}
            }
        }
        self.layouts = layouts;
        self.master = master;
        true
    }

    /// Close the stand-ins, after copying what is in them into the master and the layouts.
    pub fn close_layouts(&mut self) -> bool {
        let changed = self.sync_layouts();
        self.layout_slides.clear();
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> Project {
        let mut p = Project::new("t");
        p.slides.push(Slide::new("s1", "S1", 1920.0, 1080.0));
        p.sanitize();
        p.layouts = sample_layouts(&p.theme, 1920.0, 1080.0);
        p
    }

    #[test]
    fn gradient_kinds_are_saved_only_when_not_linear_and_older_files_read_as_linear() {
        let old: Background = serde_json::from_str(r#"{"angle":90.0,"stops":[[0.0,[0,0,0,255]],[1.0,[255,255,255,255]]]}"#).unwrap();
        assert!(matches!(&old, Background::Gradient { kind: GradientKind::Linear, .. }));
        assert!(!serde_json::to_string(&old).unwrap().contains("kind"));
        let radial = match old { Background::Gradient { angle, stops, .. } => Background::Gradient { angle, stops, kind: GradientKind::Radial, geom: GradientGeom { center: (0.25, 0.5), ..Default::default() } }, b => b };
        let back: Background = serde_json::from_str(&serde_json::to_string(&radial).unwrap()).unwrap();
        assert_eq!(back, radial);
        let st = [(0.0, Rgba(0, 0, 0, 255)), (1.0, Rgba(255, 255, 255, 255))];
        let g = GradientGeom::default();
        assert!(gradient_css(GradientKind::Radial, 0.0, &st, &g, 1920.0, 1080.0).starts_with("radial-gradient(ellipse farthest-corner"));
        assert!(gradient_css(GradientKind::Angular, 45.0, &st, &g, 1920.0, 1080.0).starts_with("conic-gradient(from 45deg at 50.00% 50.00%"));
        // A moved centre is written out; so is a line that does not span the slide.
        let moved = GradientGeom { center: (0.2, 0.8), ..g };
        assert!(gradient_css(GradientKind::Radial, 0.0, &st, &moved, 1000.0, 500.0).contains("at 20.00% 80.00%"));
        let fit = GradientGeom::fitted_line(135.0, 1000.0, 500.0);
        assert!(fit.iter().all(|v| (-0.001..=1.001).contains(v)), "{fit:?}: both ends are on the slide");
        let mut line = GradientGeom::default();
        let angle = line.set_line_px((250.0, 250.0), (750.0, 250.0), 1000.0, 500.0);
        assert!((angle - 90.0).abs() < 0.01);
        // Left to right over the middle half of a 1000-wide slide: the CSS line is 1000 long, so the stops sit at 25% and 75%.
        let css = gradient_css(GradientKind::Linear, angle, &st, &line, 1000.0, 500.0);
        assert!(css.contains("25.00%") && css.contains("75.00%"), "{css}");
        // Reflected runs out and back: the last stop sits in the middle.
        let r = reflect_stops(&st);
        assert_eq!((r.len(), r[1].0, r[2].0), (4, 0.5, 0.5));
    }

    #[test]
    fn solid_backgrounds_keep_the_old_file_shape_and_others_round_trip() {
        let solid: Background = serde_json::from_str("[1,2,3,255]").unwrap();
        assert_eq!(solid, Background::Solid(Rgba(1, 2, 3, 255)));
        assert_eq!(serde_json::to_string(&solid).unwrap(), "[1,2,3,255]");
        for b in [Background::gradient(90.0, Rgba(0, 0, 0, 255), Rgba(255, 255, 255, 255)), Background::Image { asset: "a".into() }] {
            let back: Background = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
            assert_eq!(back, b);
        }
    }

    #[test]
    fn placeholders_offer_the_text_styles_and_give_their_text_that_style() {
        use crate::TextRole;
        let t = Theme::default();
        let labels: Vec<&str> = PlaceholderKind::CHOICES.iter().map(|k| k.label()).collect();
        assert_eq!(labels, ["Heading 2", "Heading 3", "Heading 4", "Normal Text"]);
        for k in PlaceholderKind::CHOICES {
            let o = placeholder_object("p", k, &t, 0.0, 0.0, 100.0, 50.0);
            assert_eq!(o.role, k.role());
            assert_eq!(o.style.size, k.role().look().0, "{k:?} has the size its text style has");
        }
        assert_eq!(placeholder_object("p", PlaceholderKind::Heading3, &t, 0.0, 0.0, 1.0, 1.0).role, TextRole::H3);
        // A slide following a layout takes the layout's heading level.
        let mut p = project();
        let mut l = SlideLayout::new("lay", "L");
        l.objects.push(placeholder_object("lp", PlaceholderKind::Heading4, &p.theme, 0.0, 0.0, 100.0, 50.0));
        p.layouts.push(l);
        p.apply_layout(0, "lay", &mut || "new".to_string());
        let o = p.slides[0].layers[0].objects.iter().find(|o| o.placeholder == Some(PlaceholderKind::Heading4)).unwrap();
        assert_eq!(o.role, TextRole::H4);
    }

    #[test]
    fn a_new_project_has_one_blank_layout_and_old_ones_without_layouts_get_it() {
        let p = Project::new("t");
        let mut q = p.clone();
        q.sanitize();
        assert_eq!(q.layouts.len(), 1);
        assert_eq!((q.layouts[0].id.as_str(), q.layouts[0].name.as_str(), q.layouts[0].objects.len()), ("layout-blank", "Blank", 0));
        let mut p = project();
        assert!(p.layouts.len() >= 5, "the sample set is still there for tests");
        p.layouts.clear();
        let json = p.to_json().unwrap();
        let mut back = Project::from_json(&json).unwrap();
        back.sanitize();
        assert_eq!(back.layouts.len(), 1);
    }

    #[test]
    fn changing_a_theme_color_recolors_what_uses_it_on_the_slides_but_not_colors_picked_by_hand() {
        let mut p = project();
        let accent = p.theme.color(4);
        let hand = Rgba(1, 2, 3, 255);
        let mut o = Object::new("a", "A", Kind::Rect, 0.0, 0.0, 50.0, 50.0);
        o.fill = Some(accent);
        o.stroke = Some(crate::Stroke { color: accent, width: 2.0 });
        let mut by_hand = Object::new("b", "B", Kind::Rect, 0.0, 0.0, 50.0, 50.0);
        by_hand.fill = Some(hand);
        p.slides[0].layers[0].objects.extend([o, by_hand]);
        p.master.background = Some(Background::Solid(accent));
        let mut next = p.theme.clone();
        next.colors[4] = Rgba(200, 10, 10, 255);
        p.set_theme(next.named());
        let objs = &p.slides[0].layers[0].objects;
        let a = objs.iter().find(|o| o.id == "a").unwrap();
        assert_eq!(a.fill, Some(Rgba(200, 10, 10, 255)), "a fill that was the accent follows it");
        assert_eq!(a.stroke.as_ref().unwrap().color, Rgba(200, 10, 10, 255), "and so does a line");
        assert_eq!(objs.iter().find(|o| o.id == "b").unwrap().fill, Some(hand), "a color picked by hand stays");
        assert_eq!(p.master.background, Some(Background::Solid(Rgba(200, 10, 10, 255))), "the master's background too");
    }

    #[test]
    fn a_color_two_theme_places_share_is_left_alone_when_only_one_of_them_changes() {
        let mut p = project();
        let mut t = p.theme.clone();
        t.colors[5] = t.colors[0];
        p.theme = t.clone();
        let mut o = Object::new("a", "A", Kind::Rect, 0.0, 0.0, 50.0, 50.0);
        o.fill = Some(t.colors[0]);
        p.slides[0].layers[0].objects.push(o);
        let mut next = t.clone();
        next.colors[5] = Rgba(9, 9, 200, 255);
        assert_eq!(p.recolor_for_theme(&next), 0, "text and the sixth color were the same: which was meant is not known");
        assert_eq!(p.slides[0].layers[0].objects.last().unwrap().fill, Some(t.colors[0]));
        // Both changing the same way is clear.
        let mut both = t.clone();
        both.colors[0] = Rgba(5, 5, 5, 255);
        both.colors[5] = Rgba(5, 5, 5, 255);
        assert!(p.recolor_for_theme(&both) >= 1);
        assert_eq!(p.slides[0].layers[0].objects.last().unwrap().fill, Some(Rgba(5, 5, 5, 255)));
    }

    #[test]
    fn a_changed_theme_is_named_for_the_preset_it_matches_or_custom() {
        let base = Theme::presets().remove(1);
        assert_eq!(base.clone().named().name, base.name);
        let mut changed = base.clone();
        changed.colors[4] = Rgba(1, 2, 3, 255);
        assert_eq!(changed.clone().named().name, "Custom");
        changed.colors[4] = base.colors[4];
        assert_eq!(changed.named().name, base.name, "put back, it is the preset again");
    }

    #[test]
    fn slide_follows_layout_background_and_master_shapes() {
        let mut p = project();
        p.master.background = Some(Background::Solid(Rgba(10, 20, 30, 255)));
        p.master.objects.push(Object::new("logo", "Logo", Kind::Rect, 0.0, 0.0, 50.0, 50.0));
        p.layouts[1].background = Some(Background::Solid(Rgba(1, 1, 1, 255)));
        let id = p.layouts[1].id.clone();
        p.slides[0].layout = Some(id.clone());
        assert_eq!(p.resolved_background(&p.slides[0]), Some(&Background::Solid(Rgba(1, 1, 1, 255))));
        assert_eq!(p.backdrop(&p.slides[0]).len(), 1);
        p.slides[0].background = Some(Background::Solid(Rgba(9, 9, 9, 255)));
        assert_eq!(p.resolved_background(&p.slides[0]), Some(&Background::Solid(Rgba(9, 9, 9, 255))));
        p.layouts[1].show_master = false;
        assert!(p.backdrop(&p.slides[0]).is_empty(), "layout can hide master shapes");
        p.layouts[1].show_master = true;
        assert_eq!(p.backdrop(&p.slides[0]).len(), 1);
        p.slides[0].hide_backdrop = true;
        assert!(p.backdrop(&p.slides[0]).is_empty(), "a slide can hide the background graphics itself");
        p.slides[0].layout = None;
        assert!(p.backdrop(&p.slides[0]).is_empty(), "no layout, no inheritance");
    }

    #[test]
    fn applying_a_layout_adds_placeholders_keeps_content_and_drops_empty_leftovers() {
        let mut p = project();
        let mut n = 0;
        let mut ids = || { n += 1; format!("new{n}") };
        p.apply_layout(0, "layout-content", &mut ids);
        let objs = &p.slides[0].layers[0].objects;
        assert_eq!(objs.iter().filter(|o| o.placeholder == Some(PlaceholderKind::Title)).count(), 1);
        assert_eq!(objs.iter().filter(|o| o.placeholder == Some(PlaceholderKind::Body)).count(), 1);
        p.slides[0].layers[0].objects.iter_mut().find(|o| o.placeholder == Some(PlaceholderKind::Title)).unwrap().text = "Hello".into();
        // Title Only: Title keeps its text and moves; the empty Body goes away.
        p.apply_layout(0, "layout-title-only", &mut ids);
        let objs = &p.slides[0].layers[0].objects;
        assert_eq!(objs.len(), 1);
        assert_eq!(objs[0].text, "Hello");
        // Blank: the filled title stays as plain content.
        p.apply_layout(0, "layout-blank", &mut ids);
        let objs = &p.slides[0].layers[0].objects;
        assert_eq!(objs.len(), 1);
        assert!(objs[0].placeholder.is_none());
    }

    #[test]
    fn flattening_bakes_backgrounds_and_backdrop_into_slides() {
        let mut p = project();
        p.master.background = Some(Background::Solid(Rgba(5, 5, 5, 255)));
        p.master.objects.push(Object::new("logo", "Logo", Kind::Rect, 0.0, 0.0, 50.0, 50.0));
        p.slides[0].layout = Some("layout-blank".into());
        p.slides[0].layers[0].objects.push(Object::new("mine", "Mine", Kind::Rect, 0.0, 0.0, 10.0, 10.0));
        let f = p.flattened();
        assert_eq!(f.slides[0].background, Some(Background::Solid(Rgba(5, 5, 5, 255))));
        let ids: Vec<&str> = f.slides[0].layers[0].objects.iter().map(|o| o.id.as_str()).collect();
        assert_eq!(ids, ["bd-s1-0", "mine"], "master shapes sit below the slide's own");
        assert!(f.layouts.is_empty() && f.slides[0].layout.is_none());
    }

    #[test]
    fn a_subset_keeps_chosen_slides_and_drops_jumps_out_of_it() {
        use crate::{Action, Event, Owner, Trigger};
        let mut p = project();
        p.slides.push(Slide::new("s2", "S2", 1920.0, 1080.0));
        p.slides.push(Slide::new("s3", "S3", 1920.0, 1080.0));
        p.slides[0].triggers.push(Trigger { id: "a".into(), owner: Owner::Slide, event: Event::SlideStart, action: Action::JumpToSlide("s2".into()), conditions: vec![] });
        p.slides[0].triggers.push(Trigger { id: "b".into(), owner: Owner::Slide, event: Event::SlideStart, action: Action::JumpToSlide("s3".into()), conditions: vec![] });
        let sub = p.subset(&[0, 1]);
        assert_eq!(sub.slides.len(), 2);
        assert_eq!(sub.slides[0].triggers.len(), 1, "the jump to the missing slide is gone");
        assert_eq!(p.slides.len(), 3, "the original is untouched");
    }

    #[test]
    fn background_pictures_count_as_used_assets() {
        let mut p = project();
        p.assets.insert("bg".into(), crate::Asset { name: "bg.png".into(), mime: "image/png".into(), bytes: vec![1], file: None });
        p.layouts[0].background = Some(Background::Image { asset: "bg".into() });
        assert!(p.referenced_assets().contains("bg"));
        assert_eq!(p.prune_unused_assets(), 0);
    }

    #[test]
    fn the_master_and_layouts_open_as_slides_that_are_edited_in_place_and_sync_back() {
        let mut p = project();
        // A slide that follows the layout "lay": its heading is where the layout puts it.
        let mut lay = SlideLayout::new("lay", "L");
        lay.objects.push(placeholder_object("lp", PlaceholderKind::Title, &p.theme, 10.0, 20.0, 400.0, 100.0));
        p.layouts.push(lay);
        p.apply_layout(0, "lay", &mut || "new".to_string());
        let before = p.slides[0].layers[0].objects.iter().find(|o| o.placeholder == Some(PlaceholderKind::Title)).map(|o| (o.x, o.y)).unwrap();
        assert_eq!(before, (10.0, 20.0));
        assert!(!p.layouts_open() && p.slide_count() == p.slides.len());
        let (n, layouts) = (p.slides.len(), p.layouts.len());
        // Open them: the master and each layout, after the slides, in the same numbering.
        p.open_layouts();
        assert!(p.layouts_open());
        assert_eq!(p.slide_count(), n + 1 + layouts);
        assert_eq!(p.slide(n).id, MASTER_STAND_IN);
        let li = p.slide_index_of("m:lay").expect("the layout's stand-in");
        assert_eq!(li, n + 1 + p.layouts.iter().position(|l| l.id == "lay").unwrap());
        assert_eq!(p.slide_index_of("s1"), Some(0), "a slide is found by its number as before");
        // Nothing has been changed, so nothing syncs.
        assert!(!p.sync_layouts());
        // Edit the layout's heading in place, through the same accessors a slide is edited with.
        {
            let o = p.slide_mut(li).layers[0].objects.iter_mut().find(|o| o.placeholder == Some(PlaceholderKind::Title)).unwrap();
            (o.x, o.y) = (50.0, 60.0);
        }
        p.slide_mut(li).name = "Renamed".into();
        p.slide_mut(n).layers[0].objects.push(Object::new("logo", "Logo", Kind::Rect, 0.0, 0.0, 50.0, 50.0));
        assert!(p.layouts.iter().find(|l| l.id == "lay").unwrap().name == "L", "until it syncs the saved form is as it was");
        assert!(p.sync_layouts());
        let l = p.layouts.iter().find(|l| l.id == "lay").unwrap();
        assert_eq!(l.name, "Renamed");
        assert_eq!(l.objects.iter().find(|o| o.placeholder == Some(PlaceholderKind::Title)).map(|o| (o.x, o.y)), Some((50.0, 60.0)));
        assert!(p.master.objects.iter().any(|o| o.id == "logo"), "the master got the shape");
        // The slide that followed the layout follows it.
        let after = p.slides[0].layers[0].objects.iter().find(|o| o.placeholder == Some(PlaceholderKind::Title)).map(|o| (o.x, o.y)).unwrap();
        assert_eq!(after, (50.0, 60.0));
        assert!(!p.sync_layouts(), "synced, nothing is left to copy");
        // A layout added or taken away as a stand-in is added or taken away.
        let mut extra = Slide::new("m:extra", "Extra", 1920.0, 1080.0);
        extra.layout = Some("extra".into());
        p.layout_slides.push(extra);
        assert!(p.sync_layouts() && p.layouts.iter().any(|l| l.id == "extra" && l.name == "Extra"));
        let at = p.layout_slides.iter().position(|s| s.id == "m:lay").unwrap();
        p.layout_slides.remove(at);
        assert!(p.sync_layouts() && p.layouts.iter().all(|l| l.id != "lay"));
        assert_eq!(p.slides[0].layout, None, "a slide that followed it no longer does");
        // Closing copies what is left, and the stand-ins are gone; they are never saved.
        p.slide_mut(n).name = "Master".into();
        let json = String::from_utf8(p.to_json().unwrap()).unwrap();
        assert!(!json.contains("m:master"), "stand-ins are not in the file");
        assert!(!p.close_layouts());
        assert!(!p.layouts_open() && p.slide_count() == p.slides.len());
    }
}
