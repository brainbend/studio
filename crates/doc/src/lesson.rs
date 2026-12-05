//! Web Lessons: a scrolling lesson built from content blocks.
//!
//! A lesson is a list of sections (chapters), each an ordered list of blocks. Knowledge-check
//! blocks hold an ordinary `Question`, so every question type the slide player supports works
//! here too. Text blocks use a small Markdown subset (see `markdown_hint`).
use crate::check::{Issue, Location, Severity};
use crate::*;

/// When the lesson counts as complete.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Completion {
    /// Every block has been scrolled into view.
    AllViewed,
    /// Every knowledge check has been answered and the score reaches the pass mark.
    ChecksPassed,
    /// Both of the above.
    #[default]
    Both,
}

impl Completion {
    pub const ALL: [Completion; 3] = [Completion::Both, Completion::AllViewed, Completion::ChecksPassed];

    pub fn label(self) -> &'static str {
        match self {
            Completion::AllViewed => "All blocks viewed",
            Completion::ChecksPassed => "Knowledge checks passed",
            Completion::Both => "All blocks viewed and knowledge checks passed",
        }
    }
}

/// How an `Items` block lays out its entries.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemsStyle {
    #[default]
    Accordion,
    Tabs,
    /// Numbered steps.
    Process,
    Timeline,
    /// Cards that flip from the title (front) to the body (back).
    Flashcards,
}

impl ItemsStyle {
    pub const ALL: [ItemsStyle; 5] = [ItemsStyle::Accordion, ItemsStyle::Tabs, ItemsStyle::Process, ItemsStyle::Timeline, ItemsStyle::Flashcards];

    pub fn label(self) -> &'static str {
        match self {
            ItemsStyle::Accordion => "Accordion",
            ItemsStyle::Tabs => "Tabs",
            ItemsStyle::Process => "Process",
            ItemsStyle::Timeline => "Timeline",
            ItemsStyle::Flashcards => "Flashcards",
        }
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub title: String,
    pub body: Rich,
}

/// One piece of text of a block, plain or with formatting, to be read and replaced alike.
pub enum TextMut<'a> {
    Plain(&'a mut String),
    Rich(&'a mut Rich),
}

impl TextMut<'_> {
    pub fn get(&self) -> &str { match self { TextMut::Plain(s) => s, TextMut::Rich(r) => &r.text } }
    /// Replace the words; formatted text keeps the formatting of the characters that stay.
    pub fn set(&mut self, new: &str) { match self { TextMut::Plain(s) => **s = new.to_string(), TextMut::Rich(r) => r.edit_text(new) } }
}

/// How wide an image block is drawn.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImageWidth {
    #[default]
    Full,
    Medium,
    Small,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum BlockKind {
    /// 1, 2 or 3: published as H2, H3 or H4 under the section's title, which is the H1.
    Heading { #[serde(deserialize_with = "crate::rich::plain_or_rich")] text: Rich, level: u8 },
    /// Paragraphs, bullets and numbers in the Markdown subset.
    Text { text: Rich },
    Image { asset: Option<String>, alt: String, #[serde(deserialize_with = "crate::rich::plain_or_rich")] caption: Rich, width: ImageWidth, decorative: bool, #[serde(default)] crop: Option<[f32; 4]> },
    /// A picture beside text; on narrow screens they stack.
    ImageText { asset: Option<String>, alt: String, text: Rich, image_right: bool, #[serde(default)] crop: Option<[f32; 4]> },
    Video { asset: Option<String>, captions: Option<String>, #[serde(deserialize_with = "crate::rich::plain_or_rich")] caption: Rich },
    Audio { asset: Option<String>, #[serde(deserialize_with = "crate::rich::plain_or_rich")] caption: Rich },
    /// A button that opens a web or mail address.
    Button { label: String, url: String },
    Divider,
    Spacer,
    Quote { #[serde(deserialize_with = "crate::rich::plain_or_rich")] text: Rich, #[serde(deserialize_with = "crate::rich::plain_or_rich")] by: Rich },
    /// A large callout sentence.
    Statement { #[serde(deserialize_with = "crate::rich::plain_or_rich")] text: Rich },
    Items { style: ItemsStyle, items: Vec<Item> },
    /// A graded or survey question (any style the slide player supports).
    KnowledgeCheck(Question),
    /// Hides everything below until the learner presses the button.
    Continue { label: String },
}

impl BlockKind {
    pub fn label(&self) -> &'static str {
        match self {
            BlockKind::Heading { .. } => "Heading",
            BlockKind::Text { .. } => "Text",
            BlockKind::Image { .. } => "Image",
            BlockKind::ImageText { .. } => "Image and Text",
            BlockKind::Video { .. } => "Video",
            BlockKind::Audio { .. } => "Audio",
            BlockKind::Button { .. } => "Button",
            BlockKind::Divider => "Divider",
            BlockKind::Spacer => "Spacer",
            BlockKind::Quote { .. } => "Quote",
            BlockKind::Statement { .. } => "Statement",
            BlockKind::Items { style, .. } => style.label(),
            BlockKind::KnowledgeCheck(_) => "Knowledge Check",
            BlockKind::Continue { .. } => "Continue",
        }
    }

    /// The layout a block was given, when it has more than one to choose from (an items block's style is already in its label).
    pub fn variant(&self) -> Option<&'static str> {
        match self {
            BlockKind::Image { width, .. } => Some(match width { ImageWidth::Full => "Full width", ImageWidth::Medium => "Medium", ImageWidth::Small => "Small" }),
            BlockKind::ImageText { image_right, .. } => Some(if *image_right { "Picture right" } else { "Picture left" }),
            _ => None,
        }
    }

    /// A fresh block of each kind a menu offers, in menu order, with a group heading for each run.
    pub fn catalog() -> Vec<(&'static str, Vec<BlockKind>)> {
        let items = |style, a: &str, b: &str| BlockKind::Items { style, items: vec![Item { title: a.into(), body: "Add the details here.".into() }, Item { title: b.into(), body: "Add the details here.".into() }] };
        vec![
            ("Text", vec![
                BlockKind::Heading { text: "Heading".into(), level: 1 },
                BlockKind::Text { text: Rich::from_markdown("Write your text here. Use **bold**, *italic*, [links](https://example.com), and lines starting with - for bullets.") },
                BlockKind::Quote { text: "A quotation worth remembering.".into(), by: "Someone".into() },
                BlockKind::Statement { text: "The one thing to remember.".into() },
            ]),
            ("Media", vec![
                BlockKind::Image { asset: None, alt: String::new(), caption: Rich::default(), width: ImageWidth::Full, decorative: false, crop: None },
                BlockKind::ImageText { asset: None, alt: String::new(), text: "Describe the picture here.".into(), image_right: false, crop: None },
                BlockKind::Video { asset: None, captions: None, caption: Rich::default() },
                BlockKind::Audio { asset: None, caption: Rich::default() },
            ]),
            ("Interactive", vec![
                items(ItemsStyle::Accordion, "First topic", "Second topic"),
                items(ItemsStyle::Tabs, "Tab one", "Tab two"),
                items(ItemsStyle::Process, "Step one", "Step two"),
                items(ItemsStyle::Timeline, "2020", "2024"),
                items(ItemsStyle::Flashcards, "Front of card", "Another card"),
            ]),
            ("Knowledge check", vec![BlockKind::KnowledgeCheck(Question::new_single())]),
            ("Layout", vec![
                BlockKind::Button { label: "Learn more".into(), url: "https://example.com".into() },
                BlockKind::Continue { label: "Continue".into() },
                BlockKind::Divider,
                BlockKind::Spacer,
            ]),
        ]
    }

    /// Every piece of author-written text in the block (for find, replace and spelling).
    pub fn texts_mut(&mut self) -> Vec<TextMut<'_>> {
        use TextMut::{Plain as P, Rich as R};
        match self {
            BlockKind::Heading { text, .. } | BlockKind::Statement { text } => vec![R(text)],
            BlockKind::Text { text } => vec![R(text)],
            BlockKind::Image { alt, caption, .. } => vec![P(alt), R(caption)],
            BlockKind::ImageText { alt, text, .. } => vec![P(alt), R(text)],
            BlockKind::Video { caption, .. } | BlockKind::Audio { caption, .. } => vec![R(caption)],
            BlockKind::Button { label, .. } | BlockKind::Continue { label } => vec![P(label)],
            BlockKind::Quote { text, by } => vec![R(text), R(by)],
            BlockKind::Items { items, .. } => items.iter_mut().flat_map(|i| [P(&mut i.title), R(&mut i.body)]).collect(),
            BlockKind::KnowledgeCheck(q) => {
                let mut v: Vec<TextMut<'_>> = vec![P(&mut q.prompt), P(&mut q.feedback_correct), P(&mut q.feedback_incorrect)];
                v.extend(q.choices.iter_mut().map(|c| P(&mut c.text)));
                v
            }
            BlockKind::Divider | BlockKind::Spacer => vec![],
        }
    }

    pub fn texts(&self) -> Vec<String> {
        self.clone().texts_mut().into_iter().map(|t| t.get().to_string()).collect()
    }

    /// The media this block uses.
    pub fn assets(&self) -> Vec<&str> {
        match self {
            BlockKind::Image { asset, .. } | BlockKind::ImageText { asset, .. } | BlockKind::Audio { asset, .. } => asset.as_deref().into_iter().collect(),
            BlockKind::Video { asset, captions, .. } => asset.as_deref().into_iter().chain(captions.as_deref()).collect(),
            BlockKind::KnowledgeCheck(q) => q.style.asset().into_iter().collect(),
            _ => vec![],
        }
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Block {
    pub id: String,
    pub kind: BlockKind,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub id: String,
    pub title: String,
    /// One or two sentences shown on the module's card on the title page.
    #[serde(default)]
    pub summary: String,
    pub blocks: Vec<Block>,
    /// A picture for the section's header, used by the Picture header style.
    #[serde(default)]
    pub image: Option<String>,
    /// The look of this section's header. None: the lesson's `header_style`, which is what a file from before each section had its own holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header_style: Option<HeaderStyle>,
}

impl Section {
    /// How this section's header looks, given the lesson it is in.
    pub fn header(&self, lesson: &WebLesson) -> HeaderStyle { self.header_style.unwrap_or(lesson.header_style) }
}

/// How each section's header (its title, summary and progress) looks.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeaderStyle {
    /// Left-aligned on a soft band.
    #[default]
    Band,
    /// Centered on a soft band.
    Centered,
    /// White text on the lesson's dark color.
    Bold,
    /// White text over the section's picture (the dark color when it has none).
    Picture,
    /// Just the title, with a rule under it, on the page itself.
    Minimal,
}

impl HeaderStyle {
    pub const ALL: [HeaderStyle; 5] = [Self::Band, Self::Centered, Self::Bold, Self::Picture, Self::Minimal];
    pub fn label(self) -> &'static str { match self { Self::Band => "Band", Self::Centered => "Centered Band", Self::Bold => "Bold (Dark)", Self::Picture => "Picture", Self::Minimal => "Minimal" } }
    pub fn key(self) -> &'static str { match self { Self::Band => "band", Self::Centered => "centered", Self::Bold => "bold", Self::Picture => "picture", Self::Minimal => "minimal" } }
    pub fn from_key(k: &str) -> Option<HeaderStyle> { Self::ALL.into_iter().find(|s| s.key() == k || s.label().eq_ignore_ascii_case(k)) }
}

/// The title banner at the top of the lesson.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cover {
    pub subtitle: String,
    /// A short paragraph under the title on the title page.
    #[serde(default)]
    pub description: String,
    pub image: Option<String>,
    /// How the title page is laid out.
    #[serde(default)]
    pub style: CoverStyle,
    /// Where the logo was kept before it became the lesson's own (`WebLesson::logo`). Read from old files, never written.
    #[serde(default, skip_serializing)]
    pub logo: Option<String>,
    /// A Start / Continue button on the title page. Off, learners choose the section they want from its card.
    #[serde(default = "default_true")]
    pub start_button: bool,
}

impl Default for Cover {
    fn default() -> Self { Cover { subtitle: String::new(), description: String::new(), image: None, style: CoverStyle::default(), logo: None, start_button: true } }
}

/// The layouts of the title page. The side in a split names where the picture goes; in the overlay styles the picture fills the page behind the text.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverStyle {
    /// Text in the middle, the picture under it.
    Centered,
    /// The picture fills the page, the text in the middle over it.
    CenteredOverlay,
    /// Text at the left, the picture under it.
    Left,
    /// The picture fills the page, the text at the left over it.
    LeftOverlay,
    /// The picture, inset, at the left; the text beside it.
    SplitLeft,
    /// The picture, inset, at the right; the text beside it.
    #[default]
    SplitRight,
    /// The picture fills the left half, edge to edge.
    SplitImageLeft,
    /// The picture fills the right half, edge to edge.
    SplitImageRight,
}

impl CoverStyle {
    pub const ALL: [CoverStyle; 8] = [Self::Centered, Self::CenteredOverlay, Self::Left, Self::LeftOverlay, Self::SplitLeft, Self::SplitRight, Self::SplitImageLeft, Self::SplitImageRight];
    pub fn label(self) -> &'static str {
        match self {
            Self::Centered => "Centered", Self::CenteredOverlay => "Centered Overlay", Self::Left => "Left", Self::LeftOverlay => "Left Overlay",
            Self::SplitLeft => "Split Left", Self::SplitRight => "Split Right", Self::SplitImageLeft => "Split Image Left", Self::SplitImageRight => "Split Image Right",
        }
    }
    /// The name the published page uses.
    pub fn key(self) -> &'static str {
        match self {
            Self::Centered => "centered", Self::CenteredOverlay => "centered_overlay", Self::Left => "left", Self::LeftOverlay => "left_overlay",
            Self::SplitLeft => "split_left", Self::SplitRight => "split_right", Self::SplitImageLeft => "split_image_left", Self::SplitImageRight => "split_image_right",
        }
    }
    pub fn from_key(k: &str) -> Option<CoverStyle> { Self::ALL.into_iter().find(|s| s.key() == k || s.label().eq_ignore_ascii_case(k)) }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WebLesson {
    pub sections: Vec<Section>,
    #[serde(default)]
    pub completion: Completion,
    /// Show the section menu (a sidebar on wide screens, a drawer on phones).
    #[serde(default = "default_true")]
    pub show_menu: bool,
    /// Open on the table of contents (the title page with a card for each section). Off, learners start in the first section.
    #[serde(default = "default_true")]
    pub show_toc: bool,
    #[serde(default)]
    pub cover: Option<Cover>,
    /// Overrides the theme's primary (buttons, progress, highlights) and secondary colors.
    #[serde(default)]
    pub primary: Option<Rgba>,
    #[serde(default)]
    pub secondary: Option<Rgba>,
    /// How learners move between sections and how their progress shows.
    #[serde(default)]
    pub nav: Navigation,
    /// The look of the header of a section that has none of its own (see `Section::header_style`).
    #[serde(default)]
    pub header_style: HeaderStyle,
    /// Blocks fade in as they scroll into view. Off for a learner who prefers reduced motion, whatever this says.
    #[serde(default)]
    pub animate_blocks: bool,
    /// The lesson's logo: on the title page and in the bar at the top of each section.
    #[serde(default)]
    pub logo: Option<String>,
    /// How round the corners of cards, images and fields are, in pixels (0 to `CORNER_MAX`). A new lesson has the 4 px corner of Studio's own screens.
    /// A lesson saved before this setting existed reads as 18 with pill buttons, the look it was published with.
    #[serde(default = "old_corner_radius")]
    pub corner_radius: u32,
    /// Buttons, chips and badges are pills. Off, they take the corner radius too.
    #[serde(default = "default_true")]
    pub pill_buttons: bool,
}

fn old_corner_radius() -> u32 { 18 }

/// The largest corner radius a lesson can have.
pub const CORNER_MAX: u32 = 40;

/// Ready-made corner choices: (key, label, corner radius, pill buttons).
pub const CORNER_PRESETS: [(&str, &str, u32, bool); 3] = [("square", "Square", 0, false), ("subtle", "Subtle", 4, false), ("rounded", "Rounded", 18, true)];

/// The corner choice with this key or label.
pub fn corner_preset(k: &str) -> Option<(u32, bool)> {
    CORNER_PRESETS.iter().find(|p| p.0 == k.trim() || p.1.eq_ignore_ascii_case(k.trim())).map(|p| (p.2, p.3))
}

/// The navigation of a published web lesson. (Whether it shows at all is `WebLesson::show_menu`.)
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Navigation {
    #[serde(default)]
    pub style: NavStyle,
    /// A search box in the navigation that finds sections by their words.
    #[serde(default)]
    pub search: bool,
    /// A section opens only when the ones before it are complete.
    #[serde(default)]
    pub sequential: bool,
    /// Learners can mark a section complete themselves.
    #[serde(default)]
    pub mark_complete: bool,
    #[serde(default)]
    pub progress: ProgressStyle,
}

/// Where the list of sections is.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavStyle {
    /// A column at the left (a drawer on a phone).
    #[default]
    Sidebar,
    /// A bubble at the bottom left that opens the list.
    Compact,
    /// A list that slides down from the top bar.
    Overlay,
}

impl NavStyle {
    pub const ALL: [NavStyle; 3] = [Self::Sidebar, Self::Compact, Self::Overlay];
    pub fn label(self) -> &'static str { match self { Self::Sidebar => "Sidebar", Self::Compact => "Compact (bubble)", Self::Overlay => "Overlay (slides down)" } }
    pub fn key(self) -> &'static str { match self { Self::Sidebar => "sidebar", Self::Compact => "compact", Self::Overlay => "overlay" } }
    pub fn from_key(k: &str) -> Option<NavStyle> { Self::ALL.into_iter().find(|s| s.key() == k || s.label().eq_ignore_ascii_case(k)) }
}

/// How progress shows.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressStyle {
    #[default]
    Bar,
    Circle,
    /// Only whether it is complete.
    Status,
}

impl ProgressStyle {
    pub const ALL: [ProgressStyle; 3] = [Self::Bar, Self::Circle, Self::Status];
    pub fn label(self) -> &'static str { match self { Self::Bar => "Horizontal bar", Self::Circle => "Circle", Self::Status => "Complete / incomplete" } }
    pub fn key(self) -> &'static str { match self { Self::Bar => "bar", Self::Circle => "circle", Self::Status => "status" } }
    pub fn from_key(k: &str) -> Option<ProgressStyle> { Self::ALL.into_iter().find(|s| s.key() == k || s.label().eq_ignore_ascii_case(k)) }
}

impl WebLesson {
    /// How much of the usual rounding is kept: every corner size in the published page is multiplied by this.
    pub fn corner_scale(&self) -> f32 { self.corner_radius.min(CORNER_MAX) as f32 / 18.0 }
    /// The corner of a button, chip or badge as CSS: a pill, or the lesson's corner radius.
    pub fn button_corner_css(&self) -> String { if self.pill_buttons { "999px".into() } else { format!("{}px", self.corner_radius.min(CORNER_MAX)) } }

    /// Bring an older file up to date: a logo kept on the cover becomes the lesson's.
    pub fn migrate(&mut self) {
        if let Some(c) = self.cover.as_mut() {
            if let Some(l) = c.logo.take() { if self.logo.is_none() { self.logo = Some(l); } }
        }
    }

    /// A starter lesson: one section with a heading and a paragraph.
    pub fn starter() -> Self {
        WebLesson {
            sections: vec![Section {
                id: "section-1".into(),
                title: "Welcome".into(),
                summary: String::new(),
                blocks: vec![
                    Block { id: "block-1".into(), kind: BlockKind::Heading { text: "Why this matters".into(), level: 1 } },
                    Block { id: "block-2".into(), kind: BlockKind::Text { text: "Tell learners what this lesson covers and why it matters.".into() } },
                ],
                image: None,
                header_style: None,
            }],
            completion: Completion::default(),
            show_menu: true,
            show_toc: true,
            cover: Some(Cover::default()),
            primary: None,
            secondary: None,
            nav: Navigation::default(),
            header_style: HeaderStyle::default(),
            animate_blocks: false,
            logo: None,
            corner_radius: 4,
            pill_buttons: false,
        }
    }

    pub fn blocks(&self) -> impl Iterator<Item = (usize, usize, &Block)> {
        self.sections.iter().enumerate().flat_map(|(si, s)| s.blocks.iter().enumerate().map(move |(bi, b)| (si, bi, b)))
    }

    pub fn question_count(&self) -> usize {
        self.blocks().filter(|(_, _, b)| matches!(b.kind, BlockKind::KnowledgeCheck(_))).count()
    }
}

impl Project {
    /// A new, empty Web Lesson project.
    pub fn new_web_lesson(name: &str, kind: ProjectKind) -> Self {
        let mut p = Project::new(name);
        p.kind = kind;
        p.lesson = Some(WebLesson::starter());
        p.sanitize();
        p
    }

    pub fn is_web(&self) -> bool {
        self.kind == ProjectKind::WebLesson && self.lesson.is_some()
    }

    /// Problems in a Web Lesson. `Location::slide` is the section and `object` is (block, 0).
    pub fn check_lesson(&self) -> Vec<Issue> {
        let mut out = vec![];
        let Some(l) = &self.lesson else { return out };
        let at = |s: usize, b: Option<usize>| Location { slide: s, object: b.map(|b| (b, 0)) };
        let issue = |sev, at, m: String| Issue { severity: sev, at, message: m };
        if l.sections.is_empty() {
            out.push(issue(Severity::Error, at(0, None), "The lesson has no sections.".into()));
        }
        let has_questions = l.sections.iter().any(|s| s.blocks.iter().any(|b| matches!(b.kind, BlockKind::KnowledgeCheck(_))));
        out.extend(self.completion_issues(has_questions, l.sections.len(), "sections"));
        for (si, s) in l.sections.iter().enumerate() {
            if s.title.trim().is_empty() { out.push(issue(Severity::Warning, at(si, None), format!("Section {} has no title, so the menu shows it blank.", si + 1))); }
            if s.blocks.is_empty() { out.push(issue(Severity::Warning, at(si, None), format!("Section {} has no blocks.", si + 1))); }
            // The section's title is the H1, and a heading goes down one level at a time (the page publishes the one that fits when it does not).
            let mut last = 1u8;
            for (bi, b) in s.blocks.iter().enumerate() {
                let here = |sev, m: &str| issue(sev, at(si, Some(bi)), format!("Section {}, block {} ({}): {m}", si + 1, bi + 1, b.kind.label()));
                if let BlockKind::Heading { level, .. } = &b.kind {
                    let want = (*level).clamp(1, 3) + 1;
                    if want > last + 1 { out.push(here(Severity::Warning, &format!("is an H{want} with no H{} above it, so it is published as an H{}.", want - 1, last + 1))); }
                    last = want.min(last + 1);
                }
                match &b.kind {
                    BlockKind::Heading { text, .. } | BlockKind::Statement { text } | BlockKind::Quote { text, .. } if text.trim().is_empty() => out.push(here(Severity::Warning, "has no text.")),
                    BlockKind::Text { text } if text.trim().is_empty() => out.push(here(Severity::Warning, "has no text.")),
                    BlockKind::Image { asset, alt, decorative, .. } => {
                        if !asset.as_ref().is_some_and(|a| self.assets.contains_key(a)) { out.push(here(Severity::Error, "has no picture.")); }
                        else if alt.trim().is_empty() && !decorative { out.push(here(Severity::Warning, "has no alt text (describe it, or mark it decorative).")); }
                    }
                    BlockKind::ImageText { asset, alt, .. } => {
                        if !asset.as_ref().is_some_and(|a| self.assets.contains_key(a)) { out.push(here(Severity::Error, "has no picture.")); }
                        else if alt.trim().is_empty() { out.push(here(Severity::Warning, "has no alt text.")); }
                    }
                    BlockKind::Video { asset, captions, .. } => {
                        if !asset.as_ref().is_some_and(|a| self.assets.contains_key(a)) { out.push(here(Severity::Error, "has no video.")); }
                        else if captions.is_none() { out.push(here(Severity::Warning, "has no captions.")); }
                    }
                    BlockKind::Audio { asset, .. } if !asset.as_ref().is_some_and(|a| self.assets.contains_key(a)) => out.push(here(Severity::Error, "has no audio clip.")),
                    BlockKind::Button { label, url } => {
                        if label.trim().is_empty() { out.push(here(Severity::Error, "has no label.")); }
                        if !(url.starts_with("https://") || url.starts_with("http://") || url.starts_with("mailto:")) { out.push(here(Severity::Error, "needs an address starting with https://, http:// or mailto:.")); }
                    }
                    BlockKind::Items { items, .. } => {
                        if items.is_empty() { out.push(here(Severity::Warning, "has no items.")); }
                        if items.iter().any(|i| i.title.trim().is_empty()) { out.push(here(Severity::Warning, "has an item with no title.")); }
                    }
                    BlockKind::KnowledgeCheck(q) => {
                        let mut qs = vec![];
                        self.check_question(q, &at(si, Some(bi)), &mut qs);
                        for mut i in qs { i.message = format!("Section {}, block {} (Knowledge check): {}", si + 1, bi + 1, i.message); out.push(i); }
                        if q.prompt.trim().is_empty() { /* already reported by check_question */ }
                    }
                    _ => {}
                }
            }
        }
        out
    }
}

/// A styled piece of a line of text.
#[derive(Clone, Debug, PartialEq)]
pub enum Span {
    Text(String),
    Bold(String),
    Italic(String),
    /// Link text and address (only http, https and mailto addresses become links).
    Link(String, String),
}

/// One paragraph or list of a text block.
#[derive(Clone, Debug, PartialEq)]
pub enum MdBlock {
    Paragraph(Vec<Vec<Span>>),
    Bullets(Vec<Vec<Span>>),
    Numbers(Vec<Vec<Span>>),
}

fn is_safe_url(u: &str) -> bool {
    let l = u.to_ascii_lowercase();
    l.starts_with("https://") || l.starts_with("http://") || l.starts_with("mailto:")
}

/// Split one line into spans: `**bold**`, `*italic*`, `[text](url)`.
pub fn parse_inline(line: &str) -> Vec<Span> {
    let chars: Vec<char> = line.chars().collect();
    let mut out: Vec<Span> = vec![];
    let mut buf = String::new();
    let mut i = 0;
    let flush = |buf: &mut String, out: &mut Vec<Span>| { if !buf.is_empty() { out.push(Span::Text(std::mem::take(buf))); } };
    while i < chars.len() {
        let rest = &chars[i..];
        let find = |from: usize, pat: &[char]| (from..chars.len().saturating_sub(pat.len() - 1)).find(|&k| chars[k..k + pat.len()] == *pat);
        if rest.starts_with(&['*', '*']) {
            if let Some(end) = find(i + 2, &['*', '*']).filter(|&e| e > i + 2) {
                flush(&mut buf, &mut out);
                out.push(Span::Bold(chars[i + 2..end].iter().collect()));
                i = end + 2;
                continue;
            }
        } else if rest[0] == '*' {
            if let Some(end) = find(i + 1, &['*']).filter(|&e| e > i + 1) {
                flush(&mut buf, &mut out);
                out.push(Span::Italic(chars[i + 1..end].iter().collect()));
                i = end + 1;
                continue;
            }
        } else if rest[0] == '[' {
            if let Some(close) = find(i + 1, &[']']).filter(|&c| chars.get(c + 1) == Some(&'(')) {
                if let Some(end) = find(close + 2, &[')']) {
                    let label: String = chars[i + 1..close].iter().collect();
                    let url: String = chars[close + 2..end].iter().collect();
                    if !url.chars().any(char::is_whitespace) {
                        flush(&mut buf, &mut out);
                        out.push(if is_safe_url(&url) { Span::Link(label, url) } else { Span::Text(label) });
                        i = end + 1;
                        continue;
                    }
                }
            }
        }
        buf.push(chars[i]);
        i += 1;
    }
    flush(&mut buf, &mut out);
    out
}

/// Parse a text block: blank lines separate paragraphs; lines starting `- ` or `* ` make bullets,
/// `1. ` numbers a list.
pub fn parse_markdown(text: &str) -> Vec<MdBlock> {
    let mut out = vec![];
    for para in text.split("\n\n") {
        let lines: Vec<&str> = para.lines().filter(|l| !l.trim().is_empty()).collect();
        if lines.is_empty() { continue; }
        let bullet = |l: &str| { let t = l.trim_start(); t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).map(str::to_string) };
        let number = |l: &str| { let t = l.trim_start(); let d = t.chars().take_while(|c| c.is_ascii_digit()).count(); (d > 0).then(|| t[d..].strip_prefix(". ").or_else(|| t[d..].strip_prefix(") "))).flatten().map(str::to_string) };
        if lines.iter().all(|l| bullet(l).is_some()) {
            out.push(MdBlock::Bullets(lines.iter().map(|l| parse_inline(&bullet(l).unwrap())).collect()));
        } else if lines.iter().all(|l| number(l).is_some()) {
            out.push(MdBlock::Numbers(lines.iter().map(|l| parse_inline(&number(l).unwrap())).collect()));
        } else {
            out.push(MdBlock::Paragraph(lines.iter().map(|l| parse_inline(l)).collect()));
        }
    }
    out
}

/// What the text editor tells authors about the text syntax.
pub fn markdown_hint() -> &'static str {
    "Blank line = new paragraph. **bold**, *italic*, [text](https://link). Lines starting with - are bullets; 1. numbers a list."
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lesson_saved_before_header_styles_keeps_its_band() {
        let l = WebLesson::starter();
        let mut v = serde_json::to_value(&l).unwrap();
        v.as_object_mut().unwrap().remove("header_style");
        v.as_object_mut().unwrap().remove("animate_blocks");
        v["sections"][0].as_object_mut().unwrap().remove("image");
        let back: WebLesson = serde_json::from_value(v).unwrap();
        assert_eq!((back.header_style, back.sections[0].image.clone(), back.animate_blocks), (HeaderStyle::Band, None, false));
        // A section with no style of its own takes the lesson's, which is how a file from before each section had its own looks.
        let mut old = WebLesson::starter();
        old.header_style = HeaderStyle::Bold;
        assert_eq!(old.sections[0].header(&old), HeaderStyle::Bold);
        old.sections[0].header_style = Some(HeaderStyle::Minimal);
        assert_eq!(old.sections[0].header(&old), HeaderStyle::Minimal);
        let json = serde_json::to_string(&WebLesson::starter()).unwrap();
        assert!(!json.contains("\"header_style\":null"), "an unset style is not written");
        for st in HeaderStyle::ALL { assert_eq!(HeaderStyle::from_key(st.key()), Some(st)); assert_eq!(HeaderStyle::from_key(st.label()), Some(st)); }
    }

    #[test]
    fn a_lesson_saved_before_navigation_options_keeps_its_sidebar_and_bar() {
        let l = WebLesson::starter();
        let mut v = serde_json::to_value(&l).unwrap();
        v.as_object_mut().unwrap().remove("nav");
        let back: WebLesson = serde_json::from_value(v).unwrap();
        assert_eq!(back.nav, Navigation::default());
        assert_eq!((back.nav.style, back.nav.progress, back.nav.sequential), (NavStyle::Sidebar, ProgressStyle::Bar, false));
        for st in NavStyle::ALL { assert_eq!(NavStyle::from_key(st.key()), Some(st)); }
        for st in ProgressStyle::ALL { assert_eq!(ProgressStyle::from_key(st.label()), Some(st)); }
    }

    #[test]
    fn a_cover_saved_before_styles_looks_as_it_did_and_every_style_has_a_name() {
        let c: Cover = serde_json::from_str(r#"{"subtitle":"a","description":"b","image":null}"#).unwrap();
        assert_eq!((c.style, c.start_button, c.logo.is_none()), (CoverStyle::SplitRight, true, true));
        let mut l = WebLesson::starter();
        l.cover = Some(Cover { logo: Some("mark".into()), ..Default::default() });
        l.migrate();
        assert_eq!((l.logo.as_deref(), l.cover.unwrap().logo), (Some("mark"), None), "a logo kept on the cover becomes the lesson's");
        for st in CoverStyle::ALL {
            assert_eq!(CoverStyle::from_key(st.key()), Some(st));
            assert_eq!(CoverStyle::from_key(st.label()), Some(st));
            let back: Cover = serde_json::from_str(&serde_json::to_string(&Cover { style: st, ..Default::default() }).unwrap()).unwrap();
            assert_eq!(back.style, st);
        }
    }

    #[test]
    fn a_new_web_lesson_has_a_section_and_survives_json() {
        let p = Project::new_web_lesson("L", ProjectKind::WebLesson);
        assert!(p.is_web());
        assert_eq!(p.lesson.as_ref().unwrap().sections[0].blocks.len(), 2);
        let back = Project::from_json(&p.to_json().unwrap()).unwrap();
        assert_eq!(back.lesson, p.lesson);
        // Older files without a lesson still load.
        assert!(Project::new("old").lesson.is_none());
    }

    #[test]
    fn every_catalog_block_has_a_label_and_the_check_flags_the_empty_ones() {
        let mut p = Project::new_web_lesson("L", ProjectKind::WebLesson);
        let blocks: Vec<Block> = BlockKind::catalog().into_iter().flat_map(|(_, v)| v).enumerate().map(|(i, k)| Block { id: format!("b{i}"), kind: k }).collect();
        assert!(blocks.iter().all(|b| !b.kind.label().is_empty()));
        p.lesson.as_mut().unwrap().sections[0].blocks = blocks;
        let msgs: Vec<String> = p.check_lesson().into_iter().map(|i| i.message).collect();
        assert!(msgs.iter().any(|m| m.contains("(Image): has no picture")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("(Video): has no video")), "{msgs:?}");
        assert!(!msgs.iter().any(|m| m.contains("Button")), "the default button has a valid address: {msgs:?}");
    }

    #[test]
    fn the_check_flags_completion_rules_that_cannot_be_met() {
        use crate::CompletionRules;
        let mut p = Project::new_web_lesson("L", ProjectKind::WebLesson);
        assert!(!p.check_lesson().iter().any(|i| i.message.contains("Completion")), "no rules, nothing to flag");
        p.completion = Some(CompletionRules { quiz_passed: true, viewed_count: Some(9), ..Default::default() });
        let msgs: Vec<String> = p.check_lesson().into_iter().map(|i| i.message).collect();
        assert!(msgs.iter().any(|m| m.contains("no questions")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("9 sections viewed")), "{msgs:?}");
        let r = CompletionRules::from_web(crate::lesson::Completion::Both);
        assert!(r.all_viewed && r.quiz_passed && !r.any && r.count() == 2);
        assert_eq!(CompletionRules::default_for(true), CompletionRules { quiz_completed: true, ..Default::default() });
    }

    #[test]
    fn only_blocks_with_a_choice_of_layout_name_one() {
        let all: Vec<BlockKind> = BlockKind::catalog().into_iter().flat_map(|(_, v)| v).collect();
        let named: Vec<&str> = all.iter().filter_map(|k| k.variant()).collect();
        assert!(named.contains(&"Full width") && named.contains(&"Picture left"), "{named:?}");
        assert!(all.iter().filter(|k| matches!(k, BlockKind::Heading { .. } | BlockKind::Text { .. } | BlockKind::Items { .. })).all(|k| k.variant().is_none()));
    }

    #[test]
    fn the_check_flags_a_heading_that_skips_a_level() {
        let mut p = Project::new_web_lesson("L", ProjectKind::WebLesson);
        let h = |i: usize, level: u8| Block { id: format!("h{i}"), kind: BlockKind::Heading { text: "T".into(), level } };
        // H2, H3, H4 in order, and a step back up, are fine.
        p.lesson.as_mut().unwrap().sections[0].blocks = vec![h(0, 1), h(1, 2), h(2, 3), h(3, 1)];
        assert!(!p.check_lesson().iter().any(|i| i.message.contains("published as an")), "{:?}", p.check_lesson());
        // An H4 straight under the section's H1 skips two levels.
        p.lesson.as_mut().unwrap().sections[0].blocks = vec![h(0, 3)];
        assert!(p.check_lesson().iter().any(|i| i.message.contains("is an H4 with no H3 above it, so it is published as an H2")), "{:?}", p.check_lesson());
        // An H3 right after an H2 is fine; an H4 right after an H2 is not.
        p.lesson.as_mut().unwrap().sections[0].blocks = vec![h(0, 1), h(1, 3)];
        assert!(p.check_lesson().iter().any(|i| i.message.contains("is an H4 with no H3 above it, so it is published as an H3")), "{:?}", p.check_lesson());
    }

    #[test]
    fn markdown_parses_paragraphs_lists_and_inline_styles() {
        let md = parse_markdown("Read **this** and *that* [here](https://x.com) [bad](javascript:alert(1))\n\n- one\n- two\n\n1. first\n2. second");
        assert_eq!(md.len(), 3);
        let MdBlock::Paragraph(lines) = &md[0] else { panic!() };
        assert_eq!(lines[0][1], Span::Bold("this".into()));
        assert_eq!(lines[0][3], Span::Italic("that".into()));
        assert_eq!(lines[0][5], Span::Link("here".into(), "https://x.com".into()));
        assert!(matches!(&lines[0][7], Span::Text(t) if t == "bad"), "unsafe links lose their address: {:?}", lines[0]);
        assert!(matches!(&md[1], MdBlock::Bullets(b) if b.len() == 2));
        assert!(matches!(&md[2], MdBlock::Numbers(n) if n.len() == 2));
    }

    #[test]
    fn block_text_is_reachable_for_search() {
        let mut k = BlockKind::Items { style: ItemsStyle::Tabs, items: vec![Item { title: "A".into(), body: "b".into() }] };
        for mut t in k.texts_mut() { let n = format!("{}!", t.get()); t.set(&n); }
        assert_eq!(k.texts(), vec!["A!".to_string(), "b!".to_string()]);
    }

    #[test]
    fn the_completion_rules_read_as_a_sentence() {
        use crate::CompletionRules;
        assert_eq!(CompletionRules { quiz_passed: true, ..Default::default() }.summary("Slides"), "Quiz Passed");
        assert_eq!(CompletionRules { all_viewed: true, quiz_passed: true, ..Default::default() }.summary("Sections"), "All Sections Viewed and Quiz Passed");
        assert_eq!(CompletionRules { viewed_count: Some(3), quiz_completed: true, any: true, ..Default::default() }.summary("Slides"), "At Least 3 Slides Viewed or Quiz Completed");
        assert!(CompletionRules::default().summary("Slides").starts_with("No conditions"));
        let q = CompletionRules { quiz_passed: true, ..Default::default() };
        assert_eq!(q.summary_with_trigger("Slides", true), "Quiz Passed, or at once when a trigger completes it");
        assert_eq!(CompletionRules { ignore_trigger: true, ..q }.summary_with_trigger("Slides", true), "Quiz Passed");
    }
}
