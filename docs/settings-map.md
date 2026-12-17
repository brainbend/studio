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
| Pass Mark | Number field, % | Scoring › "Pass Mark" (" %") | SCORM Grading › "Pass Mark for knowledge checks" ("%") | one group name "Scoring", one label "Pass Mark", one unit style |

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
| Show Menu | Checkbox | Player tabs › "Menu" | "Show navigation" | both: "Show Menu" |
| Menu Style (media: "Sidebar") | Visual picker | Sidebar off, left or right | Sidebar, compact, overlay | both: a picker after "Show Menu"; media keeps the name "Sidebar" because its choice is where the sidebar is, web calls it "Menu Style" |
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
- **Arrange (moving, deleting) is not in Properties.** Web sections and blocks use the Outline's menus. Media objects use the object list's menu (Bring to front, Send to back, Group, Ungroup, Align, Distribute) and the ribbon's Arrange menu.
- The media "Settings" group is split: Settings, and Accessibility (Alt Text, Decorative, Read As, a video's Captions), drawn after the formatting groups. Done.
- Layout choices (image width, picture side, items layout, header style, cover style, heading level) become visual pickers.

## Slide and Layer Panels (media)

Draft inventory, from reading the code and the screenshots in the shot tests. Not built yet. These are the panels beside Properties: Slide Layers, Timeline, Triggers, States, Slide Notes and Focus Order.

### Slide Layers (right, below Properties)
- **Has:** a list of the slide's layers (thumbnail, name, "(Base Layer)", an eye to show or hide); under it three icon buttons (New Layer, Duplicate Layer, Delete Layer), a "Dim" checkbox, and a gear that opens "Layer settings" (a Name field, and a "Layer length" checkbox with a number).
- **Out of step with the guide:** "Dim" is a checkbox (should be a switch, Title Case, and say what it dims); the gear's popup repeats two things that live elsewhere (a layer's name is renamed in the list by double-click or its menu, and its length is in Properties › Timeline); the buttons are icons only (fine, but they need the same size, spacing and tips as the other panels' footers).
- **Proposal:** a shared footer toolbar helper, used by Slide Layers, States and the Slide List. Drop the gear popup (Name and length stay where they are); keep Dim as a switch called "Dim Base Layer".

### Timeline (bottom)
- **Has:** a header "Timeline: Base layer" with Length (a number field in seconds) and "Fit to objects"; one row per object (an icon, its name, an eye, and its bar), drag to move or resize; right-click menus ("Show for the whole timeline", "Start at the beginning", "Show for part of the timeline", "Leave after 2 seconds", "Last until the end", Rename, Duplicate, order, Group and Align items, Delete).
- **Out of step:** menu entries and buttons in sentence case ("Fit to objects"); the Length field is a bare number field with a label beside it, not a shared row.
- **Proposal:** Title Case the entries; the header's Length becomes the shared number control; the menus keep their commands (the Arrange commands are already the same as the canvas menu's).

### Triggers (right, a tab beside Properties)
- **Has:** "Selected | All" tabs and "Variables…" at the top; a heading "Triggers: Button"; each trigger is a bordered card with "When [event] → [action]" as inline drop-downs, "Delete", "+ condition" and under the cards "+ Add trigger".
- **Out of step:** the cards are hand-built (inline combos, small buttons), sentence-case entries ("+ condition", "+ Add trigger"), and the top row mixes tabs and a button.
- **Proposal:** the heading is the shared panel heading; each trigger card uses shared rows (When, Do, then one row per condition), with Delete, "+ Add Condition" and "+ Add Trigger" as the shared buttons; "Selected | All" becomes a two-button choice in the shared style; "Variables…" a full-width button.

### States (bottom, a tab beside Timeline)
- **Has:** a strip of state cards (the first marked with a flag), a one-line explanation, and under it icon buttons (new, delete), a "Dim" checkbox and a gear (state settings).
- **Out of step:** the same footer problems as Slide Layers.
- **Proposal:** the shared footer toolbar; "Dim" as a switch.

### Slide Notes (bottom, a tab)
- **Has:** one large text area with the hint "Notes for this slide".
- **Proposal:** none; it is already a single field. Check its border matches other text fields.

### Focus Order (a tool, from Window)
- **Has:** the objects in the order a screen reader reaches them, with up and down buttons, a note for skipped or hidden objects, and "Reset Order".
- **Proposal:** the shared buttons; "Reset Order" already Title Case.

### Found while looking
- **Button Set** row at the bottom of a button's Properties was outside any group: move it into a group of its own (done).
- The Slide List's footer has "+ Add slide" and a "Slide" menu button, which is the third footer style. It belongs in the shared footer toolbar too (that is the next step in the list).

### To decide
1. Drop the Slide Layers gear popup (its two items are elsewhere)?
2. Should "Dim" be called "Dim Base Layer" (it dims the base layer while a layer is being edited, as far as I can tell from the code)?
3. Does the Triggers panel keep its "Selected | All" choice at the top, or move it into the panel heading?

### Built so far (slide and layer panels)
- Slide Layers: the shared footer buttons, a "Dim Base Layer" switch, no settings popup.
- States: the shared footer buttons, a "Dim Other Objects" switch (the gear stays).
- Triggers: the new heading (title with what is selected, "Variables…", and a Selected | All choice); a trigger is two lines, "When ..." and "Then ...", then its conditions ("Only If ..."); "+ Add Condition", "+ Add Trigger". The event and action drop-downs and their small inputs are still inline (not shared rows).
- Timeline: labels and menu entries in Title Case.
- Not built: shared rows inside the trigger cards, and the Slide List footer (step 2).

## Outline, Slide List and Overview (both lesson types)

Draft inventory, from the code and from screenshots (`/tmp/shots/lists-*.png`). Not built yet. The Slide List and the Outline are the same idea (the contents of the scene or section being edited), and the Scene View and the web Overview are the same idea (every scene or section at a glance).

### What each has today

| | Media: Slide List | Web: Outline |
|---|---|---|
| Picker | Scene drop-down, full width | Section drop-down (Cover, each section, + New section), with a "..." button beside it |
| Actions on the chosen scene or section | Not in the panel (scene cards in the Scene View have a menu; the picker has New scene) | In the "..." menu: Rename, Move up, Move down, Delete section |
| Modes | Large, Icons, Text | Large, Icons, Text (same bar) |
| Rows | Slides: a flow in Large; numbered rows in Icons and Text | Blocks: icon, kind and first words |
| Footer | "+ Add slide" (a menu) and "Slide" (a menu: Duplicate, Move up, Move down, Move to scene, Delete) | None: blocks are added from the insert bar; a block's actions are in its right-click menu |
| Rename | Double-click, or Rename in the right-click menu | F2, or Rename in the menu |

| | Media: Scene View | Web: Overview |
|---|---|---|
| Content | A card per scene with its slides as a flow | A card for the cover and one per section, with a row per block |
| Card menu | An arrow menu on each scene card | An arrow menu on each card (Open, New Block Here, Rename, Move, Delete) |
| Adding | "New scene" only from a right-click on the background | A visible "+ Add section" button under the cards |

### Out of step
- The header of the two lists differs: web has a "..." menu beside its picker, media has none.
- The footer differs: media has "+ Add slide" and a "Slide" menu button; web has no footer, so adding a block and a block's actions are not where a person who knows the Slide List would look.
- The "Slide" menu button is a text button that is easy to mistake for a label; "..." is an icon-like button. Two kinds of menu buttons.
- The media Scene View can only add a scene by right-clicking; the web Overview has a visible button.
- Labels in sentence case ("+ Add slide", "New layer"...).

### Proposal
1. **Header, both:** the picker with a "..." menu beside it, for the chosen scene or section. Media's menu: Rename Scene, Move Earlier, Move Later, Delete Scene, New Scene. Web's stays as it is.
2. **Footer, both:** "+ Add Slide" or "+ Add Block" (a menu of what can be added), and a menu button named "Slide" or "Block" for the chosen one (Duplicate, Move Up, Move Down, Move to Scene or Section, Delete). Web blocks get this footer; media's stays, in the same shared style as the Layers and States footers.
3. **Overview, both:** a visible "+ Add Scene" button under the scene cards, as the web Overview has "+ Add Section".
4. **Words:** Title Case on every entry.
5. **Not changed here:** the branching tree view (issue #83) and the rows themselves.

### To decide
1. Add the "..." menu to the media Slide List header as above?
2. Add the footer ("+ Add Block" and a "Block" menu) to the web Outline?
3. Add the "+ Add Scene" button to the media Scene View?

### Built (Outline, Slide List and Overview)
- Media Slide List: a "..." menu beside the scene picker (Rename Scene, Move Earlier, Move Later, Delete Scene); rename is a text box in the picker's place; the footer is "+ Add Slide" and "Slide" in Title Case.
- Media Scene View: a visible "+ Add Scene" button under the scene cards.
- Web Outline: a footer with "+ Add Block" (the catalog of blocks) and a "Block" menu (Duplicate, Move Up, Move Down, Move to Section, Delete) for the chosen block; the list scrolls above it.
- Title Case on every menu entry of these lists and of the slide, scene card and Overview card right-click menus.

## Dialogs, File Pages and Tool Windows

Draft inventory, from the code and screenshots (`/tmp/shots/dialogs-*.png`). Not built yet.

### What there is
- **Player Settings** (File view, media lessons): three tabs, Features, Colors & Effects, Resources & Glossary, with a live preview of the player at the right. Features has four blocks under large headings: Player tabs (five checkboxes in one line: Menu, Glossary, Notes, Resources, Search), Player features (Title with a field; Sidebar drop-down and "Starts collapsed"; Logo; Banner photo), Navigation (three checkboxes), Player controls (seven checkboxes). 17 checkboxes in all.
- **Publish page:** a list of targets at the left (BrainBend BMS, Other LMS, Video, Web, PDF, Print, Word, PowerPoint; BrainBend Review is "Soon"), the chosen target's details at the right (description, a read-only Properties table, the fonts that are included) and a Publish button. The options of a target are radio buttons and checkboxes: SCORM 1.2 or 2004; handouts (slides per page, orientation, range, Correct answers, Space for notes, Slide notes, Alt text); video (height, frame rate).
- **Studio Settings page:** group names in sentence case (Windows and panels, Where things are, What shows), switches (done in the Properties pass), three layout buttons.
- **Help page:** a checkbox, "Check when BrainBend Studio starts".
- **AI settings** (in the AI panel): checkboxes "Let AI tools connect", "Change the open project", and "Let AI tools connect when ... starts".
- **Tool windows:** Variables, Find and Replace, Spelling, Accessibility Check, Brand Colors, Focus Order, the Equation editor. Each has the same header (title, Dock, ×). Inside: hand-built rows (Find and Replace: "Find" and "Replace" labels with fields; "Match case", "Whole word" checkboxes), small buttons, sentence-case labels.
- **Left over in Properties:** the question editor of a question slide has its own checkboxes and rows ("Place the question in its own area", "Match upper/lower case", "oval", "Rev") and a tick box for each correct answer. These are in the Properties panel but outside the parts converted so far.

### Out of step
- Checkboxes and radio buttons everywhere on these pages, where Properties and Project Settings use switches.
- Player Settings repeats options that Project Settings now mirrors (Menu, Search, Progress, Previous and Next, skipping questions, Sidebar, Logo) under different names ("Menu" and not "Show Menu", "Progress bar" and not "Progress", "Previous / Next buttons" and not "Previous and Next Buttons").
- Large sentence-case headings, a different style from the group bars used elsewhere.
- Several rows are a label and a control side by side with their own widths.

### Proposal
1. **Player Settings:** the same switches, shared rows and Title Case as Project Settings, with the mirrored options named exactly as in Project Settings; the blocks become groups (collapsible, with Expand all and Collapse all); the controls sit in a column of a fixed width beside the live preview.
2. **Publish:** switches for the yes or no options; the one-of choices become a row of equal buttons when there are two to four short options (SCORM version, slides per page, orientation) and a drop-down when there are more or the names are long (range, video height, frame rate); Title Case labels.
3. **Studio Settings and Help:** Title Case group names; the Help checkbox becomes a switch.
4. **AI settings:** switches.
5. **Tool windows:** the shared rows and switches inside; "Find" and "Replace" as rows; "Match Case" and "Whole Word" as switches; the window header unchanged.
6. **Question editor:** its checkboxes become switches and its rows the shared rows (done with the final sweep if you prefer).

### To decide
1. Should the Player Settings blocks be collapsible groups, as in the Properties panels?
2. Are the Publish choices as proposed (a row of buttons for 2 to 4 short options, a drop-down for the rest)?

### Fixed along the way
- The Studio Settings page's "What shows" rows overlapped after the switch change in the Properties pass: a switch among other controls in one line filled the whole line. A switch now takes only the width it needs when it is in a line with other controls.

### Built (dialogs, file pages and tool windows)
- Player Settings: all three tabs use collapsible groups (with Expand all and Collapse all), switches, the shared rows and Title Case; the options Project Settings mirrors have the same names there (Show Menu, Search, Progress, Previous and Next Buttons, Learners Can Skip Questions From the Menu, Sidebar as a picker, Logo as a button); the theme choice is three small pictures of the player; resources and glossary entries use the shared rows.
- Publish: SCORM version, orientation and slides per page are rows of equal buttons; slides to include, video height and frame rate are drop-downs; the yes or no options are switches; Title Case.
- Studio Settings, Help, the AI settings, Find and Replace, the Equation editor and the status bar: switches; Studio Settings group names in Title Case.
- Not done: the rest of the tool windows' rows and words (Variables, Spelling, Accessibility Check, Brand Colors, Focus Order), and the question editor's checkboxes and rows. They are in the final sweep.

## Final sweep (done)
- Every check box in the app is now a switch, except the tick that marks a row of a list; the radio buttons are button rows or drop-downs (the Completion rule is a drop-down, a 360 image's navigation is two buttons).
- Every menu entry and button label is in Title Case. A test guards against new check boxes and radio buttons.
- The question editor (in a media question slide's Properties and in a web lesson's Question block): switches, Title Case captions with their help in notes, and the shared rows for Type, Points, Answer and Within, Minimum Words and Plays Allowed. Its list editors keep their compact rows.
- The Find and Replace window, the group panel (Name, Alt Text) and the 360 image panel: shared rows and switches.
- Still hand-built (left on purpose): the compact rows of the list editors; the Variables, Spelling, Accessibility Check, Brand Colors and Focus Order windows' own layouts (their buttons and labels are Title Case); the trigger cards' inputs.

### Built: Completion rules (issue #82)
- A Completion group in Project Settings of both lesson types, with the same switches: All Slides (Sections) Viewed, At Least Some Slides (Sections) Viewed (with a number), Quiz Completed, Quiz Passed, and "All of These" or "Any of These" once two are ticked. "Reset to Default" goes back to the way the lesson completed before (the project then has no rules).
- Viewed means it has appeared on the learner's screen: a slide when it is shown; a section when all of its blocks have appeared (a web lesson's blocks scroll into view).
- Both players use the same check (`shared_completion.js`). A score is told to the LMS once the quiz is done, and completion when the rules hold. SCORM 2004 keeps completion and pass or fail apart (completed and failed is possible); SCORM 1.2 has one status, where failed outranks completed.
- A Complete Course trigger still completes the lesson at once, whatever the rules say.
- The issues list warns about a quiz condition with no questions, and about more slides (sections) to view than there are.
- Old lessons are unchanged: a project with no rules completes as it did (a web lesson by its older three-way choice).
