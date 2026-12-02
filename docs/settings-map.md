# Settings map

Draft for review. Tracked in issue #81. One section per panel, done one panel at a time. This is the record of where each option lives and what it is called in web lessons and media lessons; an option is added here before it is added to a panel.

Order in every panel: the groups both lesson types have, in the order below, then the groups of one lesson type.

## Project Settings

### Group order
1. Brand (both)
2. Scoring (both)
3. Completion (both)
4. Navigation (both)
5. Slide size (media only)
6. Table of contents (web only)
7. Animation (web only)

### Brand (both)

| Option | Control | Media today | Web today | Change |
|---|---|---|---|---|
| Heading font | Font menu | "Headings" | "Headings" | none |
| Body font | Font menu | "Body" | "Content" | web: rename to "Body" |
| Logo | Thumbnail, Choose logo…, Remove | Player Settings only | Brand | media: add to Brand (same stored logo as the player's); web: none |
| Colors | Grid of labelled swatches: Text, Background, Dark accent, Light accent, Accent 1 to 6 | 10 theme colors are stored but edited only through the Brand colors dialog | Primary and Secondary only (Accent 1 and 2 as overrides); the rest come from the theme with no way to change them | both: the same grid. Web labels Accent 1 "Accent 1 (primary)" and Accent 2 "Accent 2 (secondary)" in the tip. Presets are not offered in either. |
| Brand colors… | Button | Brand | none | web: add (project colors offered first in every color menu) |
| Layout Builder… | Button | Brand | none | media only; after the shared rows |

Open: the web lesson's Primary and Secondary are stored as overrides of the theme colors. They become the theme's Accent 1 and 2 directly, and old lessons keep their look.

### Scoring (both)

| Option | Control | Media today | Web today | Change |
|---|---|---|---|---|
| Pass mark | Number field, % | Scoring › "Pass mark" (" %") | SCORM Grading › "Pass mark for knowledge checks" ("%") | one group name "Scoring", one label "Pass mark", one unit style |

### Completion (both)

Today a web lesson picks one of three rules (all blocks viewed, all knowledge checks passed, or both). A media lesson has no setting: it completes when all slides have been visited if it has no questions, reports a score when the quiz is done if it has, and a slide trigger can also mark it complete ("Complete course" action). Both need more options.

| Option | Control | Media today | Web today | Proposal |
|---|---|---|---|---|
| The lesson is complete when | Checkboxes (what is required) and a choice of "all of these" or "any of these" | fixed behavior, plus the trigger action | one of three radio buttons | both: the same list below |
| All slides (sections) viewed | Checkbox | implied | "All viewed" | both |
| At least N slides (sections) viewed | Checkbox and number | none | none | both: new |
| The quiz is completed (every question answered) | Checkbox | implied by reporting a score | none | both: new |
| The quiz is passed (score reaches the pass mark) | Checkbox | implied | "Checks passed" | both |
| A trigger completes it | Checkbox | the Complete course action always works | none | media: shown as on when a trigger uses the action; web has no triggers |

Open: what each SCORM version can report (completion and pass or fail are reported separately in SCORM 2004 and together in 1.2), and whether "viewed" means the slide or section was shown or reached the end of its timeline.

### Navigation (both)

Mirrored: these options are in Project Settings and in the media Player Settings dialog, editing the same stored values.

| Option | Control | Media today | Web today | Change |
|---|---|---|---|---|
| Show menu | Checkbox | Player tabs › "Menu" | "Show navigation" | both: "Show menu" |
| Menu style (media: "Sidebar") | Visual picker | Sidebar off, left or right | Sidebar, compact, overlay | both: a picker after "Show menu"; media keeps the name "Sidebar" because its choice is where the sidebar is, web calls it "Menu style" |
| Search | Checkbox | Player tabs › "Search" | "Add a search box" | both: "Search" |
| Progress | Checkbox (media); visual picker (web) | "Progress bar" | Horizontal bar, circle or complete/incomplete | both: "Progress"; web adds the style picker |
| Previous and Next buttons | Checkbox | Navigation › "Previous / Next buttons" | none (Next module buttons are always on) | media only; after the shared rows |
| Complete sections in order | Checkbox | none | "Learners complete sections in order" | web only |
| Learners can mark a section complete | Checkbox | none | yes | web only |
| Learners can skip questions from the menu | Checkbox | yes | none | media only |

Player tabs (Glossary, Notes, Resources), Player controls (play, seekbar, volume and so on), title, banner photo, glossary terms and resources stay in the Player Settings dialog only.

### Slide size (media only)

Unchanged: one row of picker tiles, each showing the slide's shape.

### Table of contents (web only)

| Option | Control | Change |
|---|---|---|
| Open on the table of contents | Checkbox | unchanged |

### Animation (web only)

| Option | Control | Change |
|---|---|---|
| Blocks fade in as learners scroll | Checkbox | unchanged |

## Properties

Draft inventory, from reading the code. The Properties panel shows what is chosen: in a media lesson a slide, a layer or an object; in a web lesson the cover, a section or a block.

### What each lesson type has today

**Media lesson, slide** (nothing chosen): Settings (Name, Show master shapes), Background, Timeline (slide length), Transition (and Apply to all slides), Navigation (Next button, Previous button works, On return), Random Questions (a scene's questions), and for a question slide Question, for a results slide Results.

**Media lesson, layer:** When This Layer Shows (Block clicks beneath, Hide other layers, Pause the base layer), Timeline (layer length).

**Media lesson, object** (the groups vary with the kind of object): Settings (Name, accessibility: use the text for screen readers, Alt text, Decorative, Read as; and per kind: captions file, poster frame, equation, card title and description, 360° image, web address, text), Text Formatting, Paragraph, Playback (autoplay, loop, muted, volume), Size and Position, Arrange (align, order, group), Fill and Line, Effects, Animation (entrance, exit, emphasis, motion path, Hidden when the slide starts), Slider.

**Web lesson, cover:** Layout (Show a title banner, Style, Show a Start button), Picture.

**Web lesson, section:** Header (Style, Picture), Arrange (Move up, Move down, Delete section).

**Web lesson, block** (varies with the block): Heading: Appearance (Level). Image: Picture (picture, crop), Appearance (Width), Accessibility (Decorative, Alt text). Image and text: Picture, Layout (Picture on the right), Accessibility (Alt text). Video: Video, Accessibility (Captions). Audio: Audio. Button: Link (Address). Items: Layout (style), Items (list). Question: Question. Text, Quote, Statement, Continue, Divider, Spacer: no settings (the words are written on the page).

### Same idea, different place or name

| Idea | Media | Web | Proposal |
|---|---|---|---|
| Accessibility | Inside "Settings", mixed with Name and the kind-specific rows | Its own "Accessibility" group, only on some blocks | Both: an "Accessibility" group with the same rows in the same order: Decorative, Alt text, then Captions where there is media. Media's "Settings" keeps Name and the kind-specific rows. |
| Alt text label | "Alt text" | "Alt text (describe the picture)" | Both: "Alt text"; the hint goes in the field's placeholder. |
| Decorative | "Decorative (screen readers skip it)" | same | Both: "Decorative", with the explanation in a tip. |
| Captions | "Choose .vtt…" with Remove | "Choose captions (.vtt)…" with "Remove captions" | Both: one row "Captions": Choose captions…, then Remove. |
| Arrange | Align, order, group of an object | Move and delete a section only | Both: "Arrange" is where the thing sits among others. Web blocks get an Arrange group: Move up, Move down, Move to section, Duplicate, Delete. Web sections keep theirs. These are today only in the Outline and a block's right-click menu. |
| Name of the thing | Slide: "Name" in Settings | Section: title and summary are written only on the page | Web sections get Title and Summary rows in section Properties, editing the same text (as the logo is in two places). |
| Layout | "Layout" is a slide's layout (Layout Builder) | "Layout" is how an Items or Image and text block is arranged | Rename the web groups to "Layout" for every block that has a layout choice, and use a visual picker. Media's slide layout stays where it is. |
| Appearance | Fill and Line, Effects, Text Formatting, Paragraph | "Appearance" holds one row (Level or Width) | Web: use "Appearance" for the choices that change how a block looks (Level, Width), as now; it is not the same as Layout. |
| Picture | Picture settings are inside Fill and Line / Settings | "Picture" group (picture, crop) | Media and web: the picture's own rows (choose, replace, crop, remove) read the same: Choose picture…, Change, Remove, Crop. |
| Animation | Per-object animation | One project switch (Project Settings › Animation) | No change now. |
| Timeline, Transition, Background, Navigation, Random Questions | Slide | none | Media only. |

### Order of groups in a Properties panel
For every kind of thing: its own content first (Picture, Video, Audio, Items, Question, Link), then Layout, then Appearance, then Accessibility. In a media lesson the groups that only slides, layers and objects have (Timeline, Transition, Playback, Animation and so on) keep their place between Appearance and Accessibility.

### Decided
- Properties is for formatting and describing the selected thing: how it looks, behaves and is described to assistive technology. It does not hold the thing's name or its words, and it does not hold where it sits in the lesson.
- **Names** are written in the Outline and the Slide List (double-click, F2, or Rename in the menu), not in Properties. Done for media slides and objects; web section titles stay written on the page.
- **Arrange (moving, deleting) is not in Properties.** Web sections and blocks use the Outline's menus. Media objects: to decide (the Arrange group has align, order and group).
- The media "Settings" group is split: Settings, and Accessibility with the same rows as the web lesson's.
- Layout choices (image width, picture side, items layout, header style, cover style, heading level) become visual pickers.

### Open
- Whether media's Arrange group (align, order, group, ungroup) also leaves Properties, with its commands moving to the Objects panel's menu (the ribbon has them already).
