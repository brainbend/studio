//! The AI tools for a Web Lesson: a scrolling page of sections made of blocks, where a media lesson has slides made of objects.
//!
//! They work like the slide tools do: one undo step each, the change shows on screen as it happens (the section being worked on is
//! opened in its tab), and sections and blocks are numbered from 1 as in the Outline. A block's content is given as the same JSON the file holds
//! (`{"Heading": {"text": "Welcome", "level": 2}}`), and `block_kinds` lists every kind with an example of it.
use super::*;
use crate::mcp_tools::{bool_arg, color_arg, done, num_arg, symbol_warning, text_arg};
use brainbend_doc::lesson::*;
use serde_json::{json, Value};

/// What the AI is told about Web Lessons when it connects (after what it is told about slides).
pub const LESSON_INSTRUCTIONS: &str = "\n\nA Web Lesson (get_project says its kind is Web Lesson) is a scrolling page, not slides: it has a title page with a card for each section \
(the table of contents), and sections made of blocks (headings, text, quotes, statements, accordions, tabs, steps, timelines, flashcards, knowledge checks, buttons and more). The slide tools do not apply to it. \
Call get_project, then get_lesson to see every section and block with its number and id, and block_kinds to see each kind of block with an example of its JSON. \
Build it with add_section (a title and a one or two sentence summary, which the learner sees on the section's card) and add_block (a section number and the block as JSON); change it with update_section, update_block, move_section, move_block, delete_section and delete_block; \
set_lesson changes the lesson's title, whether it opens on the table of contents, the section menu, its banner and how it counts as complete. Every change can be undone with undo. \
Write a section as a learner would meet it: a heading, then short blocks of text broken up with a statement, a list, an accordion or steps where they help, and a knowledge check to finish. \
Text blocks use a small Markdown subset (paragraphs, **bold**, *italic*, links, lines starting with - for bullets or 1. for numbers). The author can also color, underline or resize words by hand, which you cannot see or write: rewriting a block's text with update_block replaces that formatting, so change only the blocks you were asked to. Use plain words, not symbols or emoji. \
Give every picture alt text. \
Add pictures with add_picture: a real photograph from find_images (pass its url, and its credit when one is required), a picture you made and saved as a file (pass its path; a diagram or chart is easiest to write as an SVG file), \
or `placeholder` (some words saying what belongs there) when there is no good picture yet, which makes a labelled stand-in the author can replace. \
add_video and add_audio take a web address or a file you saved, or no source at all to leave a captioned empty block for the author to fill. Prefer a picture to a block of plain text where a picture would teach better. \
set_banner_picture sets the picture on the title page. Do not use pictures, video or audio you have no right to use.\n\nLook at your own work. After you build or change a section, call look_at_section and judge the picture the way a learner would: crowded or empty areas, uneven spacing, hard-to-read contrast, a picture that does not suit the words, buttons and corners that do not match the lesson. Check the phone layout once with width 500 before you finish. Fix what is wrong and look again; two rounds per section is usually enough, so stop when it looks right.";

/// A block's JSON as the AI reads it: formatted text (the words and their runs) is shown as the Markdown the AI writes it in.
fn markdown_for_ai(v: &mut Value) { markdown_in(v, false) }

/// `plain` is for a heading, statement, quotation or caption, which are words and not Markdown: the AI reads and writes their words alone.
fn markdown_in(v: &mut Value, plain: bool) {
    match v {
        Value::Object(m) => {
            for (k, x) in m.iter_mut() {
                let words = matches!(k.as_str(), "Heading" | "Statement" | "Quote" | "caption" | "by") || plain && k == "text";
                let is_rich = matches!(x, Value::Object(o) if o.get("text").is_some_and(Value::is_string) && o.keys().all(|k| k == "text" || k == "runs"));
                if is_rich {
                    if let Ok(r) = serde_json::from_value::<Rich>(x.clone()) { *x = Value::String(if plain || k == "caption" || k == "by" { r.text } else { r.to_markdown() }); continue; }
                }
                markdown_in(x, words);
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|x| markdown_in(x, plain)),
        _ => {}
    }
}

/// A block as the AI reads it.
fn describe_block(n: usize, b: &Block) -> Value {
    let mut block = serde_json::to_value(&b.kind).unwrap_or(Value::Null);
    markdown_for_ai(&mut block);
    json!({ "number": n + 1, "id": b.id, "type": b.kind.label(), "block": block })
}

fn describe_section(i: usize, s: &Section, l: &WebLesson) -> Value {
    json!({ "number": i + 1, "id": s.id, "title": s.title, "summary": s.summary, "header_style": s.header(l).key(), "has_header_picture": s.image.is_some(), "blocks": s.blocks.iter().enumerate().map(|(n, b)| describe_block(n, b)).collect::<Vec<_>>() })
}

/// A section number (from 1) as a position.
pub(super) fn section_arg(a: &Value, key: &str, count: usize) -> Result<usize, String> {
    let n = a.get(key).and_then(Value::as_u64).ok_or_else(|| format!("`{key}` must be a section number, counting from 1."))? as usize;
    if n == 0 || n > count { return Err(format!("There is no section {n}; the lesson has {count} section{}.", if count == 1 { "" } else { "s" })); }
    Ok(n - 1)
}

/// A block of a section, by its number (from 1) or its id.
fn block_arg(a: &Value, s: &Section) -> Result<usize, String> {
    match a.get("block") {
        Some(Value::Number(n)) => {
            let n = n.as_u64().unwrap_or(0) as usize;
            if n == 0 || n > s.blocks.len() { return Err(format!("There is no block {n} in this section; it has {}.", s.blocks.len())); }
            Ok(n - 1)
        }
        Some(Value::String(id)) => s.blocks.iter().position(|b| b.id == *id).ok_or_else(|| format!("There is no block {id:?} in this section. get_lesson lists the blocks and their ids.")),
        _ => Err("`block` must be a block's number (from 1) or its id.".into()),
    }
}

/// The block the AI wrote, checked: it must be a kind we have, and any file it names must be in the lesson.
fn kind_arg(a: &Value, assets: &std::collections::BTreeMap<String, brainbend_doc::Asset>) -> Result<BlockKind, String> {
    let v = a.get("kind").filter(|v| !v.is_null()).ok_or("`kind` is the block, as JSON such as {\"Heading\": {\"text\": \"Welcome\", \"level\": 2}}. block_kinds lists every kind with an example.")?;
    let kind: BlockKind = serde_json::from_value(v.clone()).map_err(|e| format!("That is not a block I can read ({e}). block_kinds lists every kind with an example of its JSON."))?;
    for key in kind.assets() { if !assets.contains_key(key) { return Err(format!("The lesson has no file {key:?}. Leave the picture, video or audio empty (null): the author adds the file in the editor.")); } }
    if let BlockKind::Heading { level, .. } = &kind { if !(1..=4).contains(level) { return Err("A heading's `level` is 1 to 4 (use 2 for a section's headings).".into()); } }
    Ok(kind)
}

fn warn(kind: &BlockKind) -> Option<String> {
    kind.texts().iter().find_map(|t| symbol_warning(t))
}

impl App {
    /// Shows the AI's work: the section it touched is the one chosen, in its own tab.
    fn lesson_shown(&mut self, si: usize, block: Option<usize>) {
        self.sec = si;
        self.blk = block;
        self.toc_pick = web_tabs::TocPick::Nothing;
        self.web_show_section(si);
    }

    /// Runs one of the Web Lesson tools.
    pub(super) fn mcp_run_lesson(&mut self, name: &str, a: &Value) -> Result<String, String> {
        let count = self.project.as_ref().and_then(|p| p.lesson.as_ref()).map_or(0, |l| l.sections.len());
        match name {
            "get_project" => {
                let p = self.project.as_ref().unwrap();
                let l = p.lesson.as_ref().unwrap();
                done(json!({
                    "name": p.name, "kind": p.kind.label(), "sections": l.sections.len(), "blocks": l.sections.iter().map(|s| s.blocks.len()).sum::<usize>(),
                    "pass_mark_percent": p.pass_mark, "unsaved_changes": self.dirty, "saved_at": self.path.as_ref().map(|p| p.display().to_string()),
                    "opens_on_table_of_contents": l.show_toc, "corner_radius_px": l.corner_radius, "section_menu": l.show_menu, "fonts": json!({ "headings": p.theme.heading_font, "content": p.theme.body_font }), "has_logo": l.logo.is_some(), "header_style": l.header_style.key(), "animate_blocks": l.animate_blocks, "navigation": json!({ "on": l.show_menu, "style": l.nav.style.key(), "search": l.nav.search, "sequential": l.nav.sequential, "mark_complete": l.nav.mark_complete, "progress": l.nav.progress.key() }), "completion": l.completion.label(),
                    "note": "This is a Web Lesson: use get_lesson, add_section and add_block, not the slide tools."
                }))
            }
            "get_lesson" => {
                let p = self.project.as_ref().unwrap();
                let l = p.lesson.as_ref().unwrap();
                done(json!({
                    "title": p.name, "opens_on_table_of_contents": l.show_toc, "section_menu": l.show_menu, "completion": l.completion.label(), "pass_mark_percent": p.pass_mark,
                    "banner": l.cover.as_ref().map(|c| json!({ "subtitle": c.subtitle, "description": c.description, "has_picture": c.image.is_some(), "style": c.style.key(), "has_logo": c.logo.is_some(), "start_button": c.start_button })),
                    "sections": l.sections.iter().enumerate().map(|(i, s)| describe_section(i, s, l)).collect::<Vec<_>>(),
                    "files": p.assets.iter().map(|(k, a)| json!({ "id": k, "name": a.name })).collect::<Vec<_>>(),
                }))
            }
            "block_kinds" => {
                let kinds: Vec<Value> = BlockKind::catalog().into_iter().flat_map(|(_, v)| v).map(|k| { let mut block = serde_json::to_value(&k).unwrap_or(Value::Null); markdown_for_ai(&mut block); json!({ "type": k.label(), "block": block }) }).collect();
                done(json!({
                    "how": "Give a block's `block` value as `kind` to add_block or update_block. Edit the text in the examples; keep the shape.",
                    "text": brainbend_doc::lesson::markdown_hint(),
                    "kinds": kinds,
                }))
            }
            "set_lesson" => {
                let title = text_arg(a, "title")?;
                let show_toc = bool_arg(a, "show_toc")?;
                let show_menu = bool_arg(a, "show_menu")?;
                let (subtitle, description) = (text_arg(a, "subtitle")?, text_arg(a, "description")?);
                let start_button = bool_arg(a, "start_button")?;
                let animate = bool_arg(a, "animate_blocks")?;
                let (heading_font, body_font) = (super::mcp_design::font_arg(a, "heading_font")?, super::mcp_design::font_arg(a, "body_font")?);
                let header_style = match text_arg(a, "header_style")? {
                    None => None,
                    Some(k) => Some(HeaderStyle::from_key(k.trim()).ok_or_else(|| format!("`header_style` must be one of {}, not {k:?}.", HeaderStyle::ALL.map(|s| s.key()).join(", ")))?),
                };
                let (search, sequential, mark_complete) = (bool_arg(a, "search")?, bool_arg(a, "sequential")?, bool_arg(a, "mark_complete")?);
                let nav_style = match text_arg(a, "nav_style")? {
                    None => None,
                    Some(k) => Some(NavStyle::from_key(k.trim()).ok_or_else(|| format!("`nav_style` must be one of {}, not {k:?}.", NavStyle::ALL.map(|s| s.key()).join(", ")))?),
                };
                let corners = match text_arg(a, "corners")? {
                    None => None,
                    Some(k) => Some(corner_preset(&k).ok_or_else(|| format!("`corners` must be one of {}, not {k:?}.", CORNER_PRESETS.map(|p| p.0).join(", ")))?),
                };
                let corner_radius = num_arg(a, "corner_radius", 0.0, CORNER_MAX as f64)?.map(|n| n.round() as u32);
                let progress_style = match text_arg(a, "progress_style")? {
                    None => None,
                    Some(k) => Some(ProgressStyle::from_key(k.trim()).ok_or_else(|| format!("`progress_style` must be one of {}, not {k:?}.", ProgressStyle::ALL.map(|s| s.key()).join(", ")))?),
                };
                let cover_style = match text_arg(a, "cover_style")? {
                    None => None,
                    Some(k) => Some(CoverStyle::from_key(k.trim()).ok_or_else(|| format!("`cover_style` must be one of {}, not {k:?}.", CoverStyle::ALL.map(|s| s.key()).join(", ")))?),
                };
                let (primary, secondary) = (color_arg(a, "primary_color")?, color_arg(a, "secondary_color")?);
                let pass = num_arg(a, "pass_mark", 0.0, 100.0)?;
                let completion = match text_arg(a, "completion")?.as_deref() {
                    None => None, Some("all_viewed") => Some(Completion::AllViewed), Some("checks_passed") => Some(Completion::ChecksPassed), Some("both") => Some(Completion::Both),
                    Some(o) => return Err(format!("`completion` must be all_viewed, checks_passed or both, not {o:?}.")),
                };
                if [title.is_some(), show_toc.is_some(), show_menu.is_some(), subtitle.is_some(), description.is_some(), start_button.is_some(), animate.is_some(), heading_font.is_some(), body_font.is_some(), header_style.is_some(), cover_style.is_some(), search.is_some(), sequential.is_some(), mark_complete.is_some(), nav_style.is_some(), progress_style.is_some(), corners.is_some(), corner_radius.is_some(), primary.is_some(), secondary.is_some(), pass.is_some(), completion.is_some()].iter().all(|b| !b) {
                    return Err("Give at least one of title, show_toc, show_menu, subtitle, description, cover_style, start_button, animate_blocks, heading_font, body_font, header_style, nav_style, search, sequential, mark_complete, progress_style, corners, corner_radius, primary_color, secondary_color, pass_mark or completion.".into());
                }
                self.snapshot();
                let p = self.project.as_mut().unwrap();
                if let Some(t) = title.filter(|t| !t.trim().is_empty()) { p.name = t.trim().to_string(); }
                if let Some(n) = pass { p.pass_mark = n.round() as u32; }
                if heading_font.is_some() || body_font.is_some() {
                    let mut t = p.theme.clone();
                    if let Some(f) = heading_font { t.heading_font = f; }
                    if let Some(f) = body_font { t.body_font = f; }
                    p.set_theme(t.named());
                }
                let l = p.lesson.as_mut().unwrap();
                if let Some(v) = show_toc { l.show_toc = v; }
                if let Some(v) = show_menu { l.show_menu = v; }
                if let Some(c) = completion { l.completion = c; }
                if let Some(v) = header_style { l.header_style = v; for s in &mut l.sections { s.header_style = Some(v); } }
                if let Some(v) = animate { l.animate_blocks = v; }
                if let Some(v) = search { l.nav.search = v; }
                if let Some(v) = sequential { l.nav.sequential = v; }
                if let Some(v) = mark_complete { l.nav.mark_complete = v; }
                if let Some(v) = nav_style { l.nav.style = v; }
                if let Some(v) = progress_style { l.nav.progress = v; }
                if let Some(r) = corners { l.corner_radius = r; }
                if let Some(v) = corner_radius { l.corner_radius = v; }
                if primary.is_some() { l.primary = primary; }
                if secondary.is_some() { l.secondary = secondary; }
                if subtitle.is_some() || description.is_some() || start_button.is_some() || cover_style.is_some() {
                    let c = l.cover.get_or_insert_with(Cover::default);
                    if let Some(v) = start_button { c.start_button = v; }
                    if let Some(v) = cover_style { c.style = v; }
                    if let Some(s) = subtitle { c.subtitle = s; }
                    if let Some(d) = description { c.description = d; }
                }
                self.status = "AI tool: changed the lesson's settings".into();
                self.mcp_run_lesson("get_project", &json!({}))
            }
            "add_section" => {
                let title = text_arg(a, "title")?.filter(|t| !t.trim().is_empty()).ok_or("`title` must be some text.")?;
                let summary = text_arg(a, "summary")?.unwrap_or_default();
                let at = match a.get("after") { None | Some(Value::Null) => count, Some(_) => section_arg(a, "after", count)? + 1 };
                let id = self.new_id("section");
                self.snapshot();
                let l = self.lesson_mut();
                // Like the section before it, so a lesson stays consistent.
                let header_style = at.checked_sub(1).and_then(|k| l.sections.get(k)).map(|s| s.header(l)).or(Some(l.header_style));
                l.sections.insert(at, Section { id: id.clone(), title: title.trim().to_string(), summary, blocks: vec![], image: None, header_style });
                self.lesson_shown(at, None);
                self.status = format!("AI tool: added section {}", at + 1);
                done(json!({ "number": at + 1, "id": id, "title": title.trim() }))
            }
            "update_section" => {
                let i = section_arg(a, "section", count)?;
                let (title, summary) = (text_arg(a, "title")?, text_arg(a, "summary")?);
                let style = match text_arg(a, "header_style")? {
                    None => None,
                    Some(k) => Some(HeaderStyle::from_key(k.trim()).ok_or_else(|| format!("`header_style` must be one of {}, not {k:?}.", HeaderStyle::ALL.map(|s| s.key()).join(", ")))?),
                };
                if title.is_none() && summary.is_none() && style.is_none() { return Err("Give a `title`, a `summary` or a `header_style`.".into()); }
                if title.as_ref().is_some_and(|t| t.trim().is_empty()) { return Err("`title` must not be empty.".into()); }
                self.snapshot();
                let s = &mut self.lesson_mut().sections[i];
                if let Some(t) = title { s.title = t.trim().to_string(); }
                if let Some(t) = summary { s.summary = t; }
                if style.is_some() { s.header_style = style; }
                self.lesson_shown(i, None);
                self.status = format!("AI tool: changed section {}", i + 1);
                done(describe_section(i, &self.lesson_ref().sections[i], self.lesson_ref()))
            }
            "move_section" => {
                let i = section_arg(a, "section", count)?;
                let to = section_arg(a, "to", count)?;
                self.snapshot();
                let s = self.lesson_mut().sections.remove(i);
                self.lesson_mut().sections.insert(to, s);
                self.lesson_shown(to, None);
                self.status = format!("AI tool: moved section {} to {}", i + 1, to + 1);
                done(json!({ "now": to + 1 }))
            }
            "delete_section" => {
                let i = section_arg(a, "section", count)?;
                if count <= 1 { return Err("The last section cannot be deleted.".into()); }
                self.snapshot();
                self.lesson_mut().sections.remove(i);
                let now = i.min(count - 2);
                self.lesson_shown(now, None);
                self.status = format!("AI tool: deleted section {}", i + 1);
                done(json!({ "deleted": i + 1, "sections_left": count - 1 }))
            }
            "add_block" => {
                let i = section_arg(a, "section", count)?;
                let kind = kind_arg(a, &self.project.as_ref().unwrap().assets)?;
                let blocks = self.lesson_ref().sections[i].blocks.len();
                let at = match a.get("after") {
                    None | Some(Value::Null) => blocks,
                    Some(v) => { let n = v.as_u64().ok_or("`after` must be a block number (0 puts it first).")? as usize; if n > blocks { return Err(format!("`after` must be 0 to {blocks}.")); } n }
                };
                let id = self.new_id("block");
                let warning = warn(&kind);
                self.snapshot();
                self.lesson_mut().sections[i].blocks.insert(at, Block { id: id.clone(), kind });
                self.lesson_shown(i, Some(at));
                self.status = format!("AI tool: added a block to section {}", i + 1);
                let mut out = describe_block(at, &self.lesson_ref().sections[i].blocks[at]);
                if let Some(w) = warning { out["warning"] = json!(w); }
                done(out)
            }
            "update_block" => {
                let i = section_arg(a, "section", count)?;
                let n = block_arg(a, &self.lesson_ref().sections[i])?;
                let kind = kind_arg(a, &self.project.as_ref().unwrap().assets)?;
                let warning = warn(&kind);
                self.snapshot();
                self.lesson_mut().sections[i].blocks[n].kind = kind;
                self.lesson_shown(i, Some(n));
                self.status = format!("AI tool: changed a block of section {}", i + 1);
                let mut out = describe_block(n, &self.lesson_ref().sections[i].blocks[n]);
                if let Some(w) = warning { out["warning"] = json!(w); }
                done(out)
            }
            "move_block" => {
                let i = section_arg(a, "section", count)?;
                let n = block_arg(a, &self.lesson_ref().sections[i])?;
                let to_section = match a.get("to_section") { None | Some(Value::Null) => i, Some(_) => section_arg(a, "to_section", count)? };
                let there = self.lesson_ref().sections[to_section].blocks.len() - if to_section == i { 1 } else { 0 };
                let to = match a.get("to") { None | Some(Value::Null) => there, Some(v) => { let t = v.as_u64().filter(|t| *t >= 1).ok_or("`to` must be a position, counting from 1.")? as usize; if t - 1 > there { return Err(format!("`to` must be 1 to {}.", there + 1)); } t - 1 } };
                self.snapshot();
                let b = self.lesson_mut().sections[i].blocks.remove(n);
                self.lesson_mut().sections[to_section].blocks.insert(to, b);
                self.lesson_shown(to_section, Some(to));
                self.status = "AI tool: moved a block".into();
                done(json!({ "section": to_section + 1, "now": to + 1 }))
            }
            "delete_block" => {
                let i = section_arg(a, "section", count)?;
                let n = block_arg(a, &self.lesson_ref().sections[i])?;
                self.snapshot();
                self.lesson_mut().sections[i].blocks.remove(n);
                self.lesson_shown(i, None);
                self.status = format!("AI tool: deleted a block of section {}", i + 1);
                done(json!({ "deleted": n + 1, "blocks_left": self.lesson_ref().sections[i].blocks.len() }))
            }
            "add_picture" => self.lesson_add_picture(a, count),
            "add_video" => self.lesson_add_media(a, count, true),
            "add_audio" => self.lesson_add_media(a, count, false),
            "set_banner_picture" => {
                let (pic, name, credit) = self.lesson_picture(a)?;
                let key = self.new_id("asset");
                self.snapshot();
                let p = self.project.as_mut().unwrap();
                p.assets.insert(key.clone(), brainbend_doc::Asset { name, mime: pic.mime.into(), bytes: pic.bytes, file: None });
                let l = p.lesson.as_mut().unwrap();
                l.cover.get_or_insert_with(Cover::default).image = Some(key);
                self.toc_pick = web_tabs::TocPick::Nothing;
                self.status = "AI tool: set the banner picture".into();
                done(json!({ "banner_picture": "set", "picture_pixels": [pic.w, pic.h], "credit": credit }))
            }
            "set_logo" => {
                let (pic, name, credit) = self.lesson_picture(a)?;
                let key = self.new_id("asset");
                self.snapshot();
                let p = self.project.as_mut().unwrap();
                p.assets.insert(key.clone(), brainbend_doc::Asset { name, mime: pic.mime.into(), bytes: pic.bytes, file: None });
                p.lesson.as_mut().unwrap().logo = Some(key);
                self.status = "AI tool: set the logo".into();
                done(json!({ "logo": "set", "picture_pixels": [pic.w, pic.h], "credit": credit }))
            }
            "set_section_picture" => {
                let i = section_arg(a, "section", count)?;
                let (pic, name, credit) = self.lesson_picture(a)?;
                let key = self.new_id("asset");
                self.snapshot();
                let p = self.project.as_mut().unwrap();
                p.assets.insert(key.clone(), brainbend_doc::Asset { name, mime: pic.mime.into(), bytes: pic.bytes, file: None });
                p.lesson.as_mut().unwrap().sections[i].image = Some(key);
                self.lesson_shown(i, None);
                self.status = format!("AI tool: set the header picture of section {}", i + 1);
                done(json!({ "section": i + 1, "header_picture": "set", "shown_when": "the lesson's header_style is picture", "picture_pixels": [pic.w, pic.h], "credit": credit }))
            }
            // The slide tools: say what to use instead.
            other => Err(format!("{other} works on slides, and this is a Web Lesson. Use get_lesson to see it, add_section and add_block to build it, update_section and update_block to change it (read and patch work on any part of the file).")),
        }
    }
}

/// A stand-in picture: a grey frame with a cross and the words saying what belongs there, drawn from an SVG.
fn placeholder_png(label: &str, shape: &str) -> Result<Vec<u8>, String> {
    let (w, h) = match shape { "tall" => (900, 1200), "square" => (1200, 1200), _ => (1600, 900) };
    let words: String = label.chars().take(60).collect::<String>().replace('&', "and").replace(['<', '>', '"'], "");
    let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><rect width="{w}" height="{h}" fill="#E5E9F0"/><path d="M0 0L{w} {h}M{w} 0L0 {h}" stroke="#C9D0DC" stroke-width="4"/><rect x="{rx}" y="{ry}" width="{rw}" height="130" rx="8" fill="#FFFFFF"/><text x="{cx}" y="{ty}" text-anchor="middle" font-family="Open Sans" font-size="40" fill="#4B5563">{words}</text></svg>"##,
        rx = w / 2 - w * 3 / 8, ry = h / 2 - 65, rw = w * 3 / 4, cx = w / 2, ty = h / 2 + 14);
    Ok(crate::svg::render(svg.as_bytes())?.png)
}

impl App {
    /// A picture for a block, from a web address, a file or (for a stand-in) some words: its stored form, its file name and the credit asked for.
    fn lesson_picture(&mut self, a: &Value) -> Result<(crate::mcp_images::Picture, String, Option<String>), String> {
        let (url, path, holder) = (text_arg(a, "url")?, text_arg(a, "path")?, text_arg(a, "placeholder")?.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()));
        let credit = text_arg(a, "credit")?.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
        let (bytes, name) = match (url.as_deref(), path.as_deref(), holder.as_deref()) {
            (Some(u), None, None) => (crate::mcp_images::download(u)?, u.split(['?', '#']).next().and_then(|u| u.rsplit('/').next()).filter(|n| !n.is_empty()).unwrap_or("picture").to_string()),
            (None, Some(p), None) => crate::mcp_images::read_file(p)?,
            (None, None, Some(words)) => (placeholder_png(words, text_arg(a, "shape")?.as_deref().unwrap_or("wide"))?, "placeholder.png".to_string()),
            _ => return Err("Give one of `url` (a web address of a picture), `path` (a picture file on this computer) or `placeholder` (words saying what the picture should show, for a stand-in).".into()),
        };
        Ok((crate::mcp_images::prepare(bytes)?, name, credit))
    }

    fn lesson_add_picture(&mut self, a: &Value, count: usize) -> Result<String, String> {
        let i = section_arg(a, "section", count)?;
        let alt = text_arg(a, "alt")?.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
        let decorative = bool_arg(a, "decorative")?.unwrap_or(false);
        if alt.is_none() && !decorative { return Err("`alt` is needed: a short description of the picture for people who cannot see it (or set decorative to true for a picture that only decorates).".into()); }
        let caption = text_arg(a, "caption")?.unwrap_or_default();
        let text = text_arg(a, "text")?;
        let width = match text_arg(a, "width")?.as_deref() { None | Some("full") => ImageWidth::Full, Some("medium") => ImageWidth::Medium, Some("small") => ImageWidth::Small, Some(o) => return Err(format!("`width` must be full, medium or small, not {o:?}.")) };
        let image_right = bool_arg(a, "image_right")?.unwrap_or(false);
        let existing = match a.get("block") { None | Some(Value::Null) => None, Some(_) => Some(block_arg(a, &self.lesson_ref().sections[i])?) };
        let blocks = self.lesson_ref().sections[i].blocks.len();
        let at = match a.get("after") {
            None | Some(Value::Null) => blocks,
            Some(v) => { let n = v.as_u64().ok_or("`after` must be a block number (0 puts it first).")? as usize; if n > blocks { return Err(format!("`after` must be 0 to {blocks}.")); } n }
        };
        let (pic, name, credit) = self.lesson_picture(a)?;
        let key = self.new_id("asset");
        let id = self.new_id("block");
        self.snapshot();
        let credit_line = credit.as_ref().map(|c| format!("Photo: {c}"));
        let p = self.project.as_mut().unwrap();
        p.assets.insert(key.clone(), brainbend_doc::Asset { name, mime: pic.mime.into(), bytes: pic.bytes, file: None });
        let l = p.lesson.as_mut().unwrap();
        let n = match existing {
            Some(n) => {
                match &mut l.sections[i].blocks[n].kind {
                    BlockKind::Image { asset, alt: a2, decorative: d2, caption: c2, .. } => { *asset = Some(key); if let Some(t) = alt { *a2 = t; } *d2 = decorative; if let Some(c) = &credit_line { *c2 = if c2.is_empty() { c.clone().into() } else { format!("{c2} {c}").into() }; } }
                    BlockKind::ImageText { asset, alt: a2, .. } => { *asset = Some(key); if let Some(t) = alt { *a2 = t; } }
                    _ => return Err("That block is not a picture block. Leave out `block` to add a new one.".into()),
                }
                n
            }
            None => {
                let caption = match (&credit_line, caption.is_empty()) { (Some(c), true) => c.clone(), (Some(c), false) => format!("{caption} {c}"), (None, _) => caption };
                let kind = match text {
                    Some(t) => BlockKind::ImageText { asset: Some(key), alt: alt.unwrap_or_default(), text: Rich::from_markdown(&match &credit_line { Some(c) => format!("{t}\n\n*{c}*"), None => t }), image_right, crop: None },
                    None => BlockKind::Image { asset: Some(key), alt: alt.unwrap_or_default(), caption: caption.into(), width, decorative, crop: None },
                };
                l.sections[i].blocks.insert(at, Block { id, kind });
                at
            }
        };
        self.lesson_shown(i, Some(n));
        self.status = format!("AI tool: added a picture to section {}", i + 1);
        let mut out = describe_block(n, &self.lesson_ref().sections[i].blocks[n]);
        out["picture_pixels"] = json!([pic.w, pic.h]);
        out["credit_in_caption"] = json!(credit_line.is_some());
        done(out)
    }

    /// A video or audio block, from a web address or a file; with neither, an empty one the author fills.
    fn lesson_add_media(&mut self, a: &Value, count: usize, video: bool) -> Result<String, String> {
        let i = section_arg(a, "section", count)?;
        let caption = text_arg(a, "caption")?.unwrap_or_default();
        let (url, path) = (text_arg(a, "url")?, text_arg(a, "path")?);
        let existing = match a.get("block") { None | Some(Value::Null) => None, Some(_) => Some(block_arg(a, &self.lesson_ref().sections[i])?) };
        let blocks = self.lesson_ref().sections[i].blocks.len();
        let at = match a.get("after") {
            None | Some(Value::Null) => blocks,
            Some(v) => { let n = v.as_u64().ok_or("`after` must be a block number (0 puts it first).")? as usize; if n > blocks { return Err(format!("`after` must be 0 to {blocks}.")); } n }
        };
        // The file, from the address (kept in a temporary file, then added as the editor adds one) or from the path.
        let file: Option<std::path::PathBuf> = match (url.as_deref(), path.as_deref()) {
            (Some(_), Some(_)) => return Err("Give `url` or `path`, not both.".into()),
            (None, None) => None,
            (None, Some(p)) => { let pb = std::path::PathBuf::from(p); if !pb.is_absolute() { return Err("`path` must be the full path of a file, starting from the root of the disk.".into()); } Some(pb) }
            (Some(u), None) => Some(download_media(u, video)?),
        };
        let asset = match &file {
            None => None,
            Some(f) => {
                let ext = f.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                let ok: &[&str] = if video { &["mp4", "m4v", "webm"] } else { &["mp3", "wav", "ogg", "oga", "m4a"] };
                if !ok.contains(&ext.as_str()) { return Err(format!("A {} file must be {}, not .{ext}.", if video { "video" } else { "audio" }, ok.join(", "))); }
                let k = self.load_media_file(f).map(|(k, _)| k);
                if url.is_some() { let _ = std::fs::remove_file(f); }
                Some(k.ok_or_else(|| self.status.clone())?)
            }
        };
        let had_file = asset.is_some();
        let id = self.new_id("block");
        self.snapshot();
        let l = self.lesson_mut();
        let n = match existing {
            Some(n) => {
                match (&mut l.sections[i].blocks[n].kind, video) {
                    (BlockKind::Video { asset: a2, caption: c2, .. }, true) | (BlockKind::Audio { asset: a2, caption: c2 }, false) => {
                        if asset.is_some() { *a2 = asset; }
                        if !caption.is_empty() { *c2 = caption.into(); }
                    }
                    _ => return Err(format!("That block is not a {} block. Leave out `block` to add a new one.", if video { "video" } else { "audio" })),
                }
                n
            }
            None => {
                let kind = if video { BlockKind::Video { asset, captions: None, caption: caption.clone().into() } } else { BlockKind::Audio { asset, caption: caption.into() } };
                l.sections[i].blocks.insert(at, Block { id, kind });
                at
            }
        };
        self.lesson_shown(i, Some(n));
        self.status = format!("AI tool: added {} to section {}", if video { "a video" } else { "audio" }, i + 1);
        let mut out = describe_block(n, &self.lesson_ref().sections[i].blocks[n]);
        if !had_file { out["note"] = json!("This block has no file yet: it shows as an empty placeholder with its caption until the author chooses one (or you add one with a url or path)."); }
        done(out)
    }
}

/// Downloads a video or audio file to a temporary file (the largest taken is 300 MB).
pub(super) fn download_media(url: &str, video: bool) -> Result<std::path::PathBuf, String> {
    const LIMIT: u64 = 300 * 1024 * 1024;
    if !(url.starts_with("https://") || url.starts_with("http://")) { return Err("`url` must be a web address starting with https://.".into()); }
    let mut reply = crate::mcp_images::agent(120).get(url).header("User-Agent", crate::mcp_images::USER_AGENT).call().map_err(|e| format!("The file could not be downloaded from {url}: {e}"))?;
    let bytes = reply.body_mut().with_config().limit(LIMIT).read_to_vec().map_err(|e| format!("The file at {url} could not be read (is it over 300 MB?): {e}"))?;
    let ext = url.split(['?', '#']).next().and_then(|u| u.rsplit('.').next()).map(|e| e.to_ascii_lowercase()).filter(|e| e.len() <= 4).unwrap_or_else(|| if video { "mp4".into() } else { "mp3".into() });
    let path = std::env::temp_dir().join(format!("brainbend-ai-{}-{}.{ext}", std::process::id(), bytes.len()));
    std::fs::write(&path, &bytes).map_err(|e| format!("The file could not be kept to add it ({e})."))?;
    Ok(path)
}

/// The tools of a Web Lesson, by name.
pub(super) fn is_lesson_tool(name: &str) -> bool {
    matches!(name, "add_picture" | "add_video" | "add_audio" | "set_banner_picture" | "set_section_picture" | "set_logo" | "get_project" | "get_lesson" | "block_kinds" | "set_lesson" | "add_section" | "update_section" | "move_section" | "delete_section" | "add_block" | "update_block" | "move_block" | "delete_block")
}
