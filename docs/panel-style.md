# Panel style guide

Draft for review. Tracked in issue #81. It applies to every panel, dialog and settings page, in web lessons and media lessons alike.

The aim is two things at once: panels that look good, and panels that are organized the same way, so a person who knows where an option is in one lesson type finds it in the same place in the other.

## 1. Where an option lives

1. **Shared options are in the same place in both lesson types.** Same group, same position in the group, same name, same control. The settings map (`docs/settings-map.md`) is the record of this. A new option is added to the map first.
2. **Shared groups come first, in a fixed order, then the groups that belong to one lesson type.** An option may also be reachable from a second place (for example the logo in Brand and in the media player options); both places edit the same stored value.
3. **A group holds one subject.** If a group needs a sub-heading to explain what is in it, it is two groups.
4. **Inside a group, the most-used options come first** and rarely changed ones last. On/off switches that turn other rows on or off come first in the group, and the rows they control are indented under them or hidden when off.
5. **One name for one thing**, everywhere: panels, menus, tool tips, the issues list, help. If a name changes, it changes in all of them.

## 2. Words

- **Title Case for labels:** group names, row labels, switch labels, button labels, picker names and sub-headings capitalize the larger words and leave the small ones (a, an, the, and, or, of, in, on, to, for, with, as, at, by) lower case: "Pass Mark", "Table of Contents", "Show a Title Banner", "Learners Can Skip Questions From the Menu". The first and last word are always capitalized.
- **Sentence case for everything that is read as a sentence:** notes, hover tips, and the values in a drop-down ("Horizontal bar").
- Labels are nouns or short noun phrases: "Heading Font". A switch says what is on: "Show Menu".
- No trailing punctuation on labels. Units are shown in the control ("80 %"), not in the label.
- A hover tip adds detail the label cannot hold. It never repeats the label. The panel never relies on a tip to be understood.
- Notes (grey text under a row or group) are for one thing a person would otherwise get wrong. At most two lines; if it needs more, it belongs in help.

## 3. Rows

A row is a label and one control.

- **Row height** is one value for every row. Controls inside a row fill it; none are taller or shorter.
- **Label beside the control** when the panel is wide enough for both (label column, then control column). **Label above the control** when it is not. The switch is made by the row helper from the panel's width, never by the panel's own code.
- **The control column is one width for every row of a panel.** A drop-down, a text field, a number field, a row of buttons and a swatch all start at the same left edge and end at the same right edge. A control that is naturally small (a number) still takes the column, or sits at its left edge at a fixed set of widths (small, medium, full); there is no third size.
- **Switches have no label column.** Their words are the label, at the left, with the pill at the right edge of the row.
- **Buttons** that run an action (Choose logo…, Brand colors…) are full-column buttons in their own row, or a pair of equal buttons side by side. They end in "…" when they open a dialog.
- **Spacing** comes from one scale: between rows, between a row and its note, between groups, and around the panel. Panels do not add their own `add_space` values.

## 4. Choosing the control

| The choice is… | Use |
|---|---|
| On or off | Switch: a pill at the right of its label, the knob at the left when off and the right when on |
| One of 2 to 8 options that differ in how they look (layouts, styles, alignment, progress) | Visual picker (section 5) |
| One of 2 to 4 short options with no look to show (Low, Medium, High) | A row of equal buttons |
| One of 5 or more options, or long names | Drop-down |
| A number, with a unit and a range | Number field with its unit |
| A color | Swatch (section 6) |
| A font | The font menu, the same one everywhere |
| A picture, audio or video | A thumbnail with Choose… and Remove |
| Free text | Text field (one line) or text area (several) |

A drop-down is never used for two options, and a row of buttons never for more than four.

## 5. Visual pickers

Not everything is a rectangle with text. When the look of an option is the point, show the look.

- A tile is a small drawing with a short label. Tiles in one picker are the same size. The chosen tile has the accent outline and a checkmark corner; hover shows a tip with the full name.
- Tiles wrap: two or three across in a narrow side panel, one strip in a wide top or bottom panel.
- Drawings are painted in code from the theme's colors, so they follow light and dark mode and the lesson's own colors. No image files.
- Every tile has a text label for screen readers, can be reached and chosen with the keyboard, and keeps readable contrast when chosen.
- Used for: cover style, section header style, navigation style, progress style, picture width and side, items style, alignment, heading level, and anywhere else a layout is chosen.

## 6. Colors

- A color is a swatch. Clicking it opens the color picker; the project's brand colors are offered first.
- The theme colors are shown as one wrapped grid of labelled swatches (Text, Background, Dark accent, Light accent, Accent 1 to 6), the same grid in both lesson types. A short role note in a hover tip says what each is used for in that lesson type.
- Colors beside a label follow the control column rule: the swatch is at the left edge of the control column, with its hex value after it.

## 7. Layout at any dock position

Panels are resizable and can be docked at the sides, top or bottom.

- **Narrow (side docks):** one column, labels above controls when needed, tiles wrap to two or three across.
- **Wide (top and bottom docks):** groups flow into columns (a group is never split across columns); rows keep the label-beside-control layout.
- Nothing is cut off at any width. Long labels wrap to a second line or move above their control; they are not truncated.

## 8. Checking it

- A gallery test draws every row helper and picker in light and dark mode, narrow and wide.
- A real panel from each lesson type is drawn at the same widths.
- Looking at the screenshots is part of finishing a panel.

## 9. Exceptions

- **A tick that marks a row** of a list (which answers are correct, which items count) stays a small check box with no words. Every other on or off choice is a switch.
- **List editors** (the choices of a question, the items of a list, the pairs of a matching question) keep a compact row: a field and a small remove button. The group or button above and below them follows the guide.
- **A choice of one among a few short names** is a row of equal buttons (`panel::choice`); among more, or with long names, a drop-down. There are no radio buttons.
- A test (`the_app_uses_switches_and_not_check_boxes_or_radio_buttons`) fails if a check box or radio button is added.
