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

## Panels still to map
Object and block Properties, section and cover Properties, slide and layer panels, Outline and Slide List, dialogs.
