//! The text of a web lesson's block: the plain words, and runs that say where the words differ from the page's own style.
//!
//! It is the same model a slide's text box uses (`Object::text` and `Object::rich`), edited by the same code, so selecting a few
//! words and making them bold, colored or a link behaves the same in a media lesson and a web lesson. Lessons saved before
//! this held a small Markdown subset in a plain string; reading one converts it, and the MCP tools still speak Markdown.
use crate::lesson::{parse_inline, Span};
use crate::richtext::{marker_len, Fmt, RichBuf};
use crate::*;

/// Words with formatting on some of them. `text` is always the plain words, paragraphs on `'\n'`; `runs` is `None` when
/// nothing is formatted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rich {
    pub text: String,
    pub runs: Option<Vec<Paragraph>>,
}

/// What formatting is measured from: nothing set, so any color or size an author picks is kept.
fn base_style() -> TextStyle {
    TextStyle { font_family: String::new(), size: 0.0, bold: false, italic: false, underline: false, color: Rgba(0, 0, 0, 0), align: Align::Left, valign: VAlign::Top }
}

/// A leading "12. " or "12) " of a line: the number and the rest.
fn numbered(t: &str) -> Option<(String, &str)> {
    let d = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if d == 0 { return None; }
    t[d..].strip_prefix(". ").or_else(|| t[d..].strip_prefix(") ")).map(|r| (t[..d].to_string(), r))
}

impl Rich {
    /// Words with no formatting. (Nothing in `text` is read as Markdown.)
    pub fn plain(text: impl Into<String>) -> Self { Rich { text: text.into(), runs: None } }

    /// Read the Markdown subset older lessons and the AI tools use: `**bold**`, `*italic*`, `[text](url)`, and lines
    /// starting `- ` or `1. ` for bullets and numbers (which become the same "• " and "1. " markers a slide's list has).
    pub fn from_markdown(md: &str) -> Self {
        let mut chars: Vec<(char, Fmt)> = vec![];
        for (i, line) in md.replace("\r\n", "\n").split('\n').enumerate() {
            if i > 0 { chars.push(('\n', Fmt::default())); }
            let t = line.trim_start();
            let number = numbered(t);
            let (marker, body) = if let Some(r) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) { ("• ".to_string(), r) }
                else if let Some((n, r)) = number { (format!("{n}. "), r) } else { (String::new(), line) };
            chars.extend(marker.chars().map(|c| (c, Fmt::default())));
            for span in parse_inline(body) {
                let (text, f) = match span {
                    Span::Text(t) => (t, Fmt::default()),
                    Span::Bold(t) => (t, Fmt { bold: Some(true), ..Fmt::default() }),
                    Span::Italic(t) => (t, Fmt { italic: Some(true), ..Fmt::default() }),
                    Span::Link(t, url) => (t, Fmt { link: Some(url), ..Fmt::default() }),
                };
                chars.extend(text.chars().map(|c| (c, f.clone())));
            }
        }
        let mut b = RichBuf { text: String::new(), rich: None, style: base_style() };
        b.set_chars(chars);
        Rich { text: b.text, runs: b.rich }
    }

    /// The same words as Markdown. Bold, italic, links and lists survive; underline, color, size and the rest do not
    /// (see `markdown_loses_formatting`).
    pub fn to_markdown(&self) -> String {
        let mut lines = vec![];
        for (_, runs) in self.lines() {
            let plain: String = runs.iter().map(|r| r.text.as_str()).collect();
            let skip = marker_len(&plain);
            let marker = if plain.starts_with("• ") { "- ".to_string() } else { plain[..skip].to_string() };
            let mut line = marker;
            let mut left = skip;
            for r in &runs {
                let cut = left.min(r.text.len());
                left -= cut;
                let t = &r.text[cut..];
                if t.is_empty() { continue; }
                line += &match (&r.link, r.bold == Some(true), r.italic == Some(true)) {
                    (Some(u), _, _) => format!("[{t}]({u})"),
                    (None, true, _) => format!("**{t}**"),
                    (None, false, true) => format!("*{t}*"),
                    _ => t.to_string(),
                };
            }
            lines.push(line);
        }
        lines.join("\n")
    }

    /// Whether turning this into Markdown would drop some formatting.
    pub fn markdown_loses_formatting(&self) -> bool {
        self.runs.iter().flatten().flat_map(|p| &p.runs).any(|r| r.underline.is_some() || r.color.is_some() || r.size.is_some() || r.font_family.is_some() || r.strike.is_some() || r.highlight.is_some() || r.spacing.is_some())
    }

    /// Each paragraph's indent and its runs, a plain one when nothing is formatted.
    pub fn lines(&self) -> Vec<(u8, Vec<Run>)> {
        match &self.runs {
            Some(p) => p.iter().map(|p| (p.indent, p.runs.clone())).collect(),
            None => self.text.split('\n').map(|l| (0, if l.is_empty() { vec![] } else { vec![Run { text: l.to_string(), ..Run::default() }] })).collect(),
        }
    }

    fn with_buf<R>(&mut self, f: impl FnOnce(&mut RichBuf) -> R) -> R {
        let mut b = RichBuf { text: std::mem::take(&mut self.text), rich: self.runs.take(), style: base_style() };
        let r = f(&mut b);
        self.text = b.text;
        self.runs = b.rich;
        r
    }
    fn buf(&self) -> RichBuf { RichBuf { text: self.text.clone(), rich: self.runs.clone(), style: base_style() } }

    /// One entry per character, with how it differs from the page's style.
    pub fn char_fmts(&self) -> Vec<(char, Fmt)> { self.buf().char_fmts() }
    /// Apply an attribute to characters `start..end`.
    pub fn format_range(&mut self, start: usize, end: usize, attr: &Attr) { self.with_buf(|b| b.format_range(start, end, attr)) }
    /// The same, for words whose own style is already bold or italic (a heading), so that turning bold off is a change that is kept.
    pub fn format_range_on(&mut self, start: usize, end: usize, attr: &Attr, bold: bool, italic: bool) {
        self.with_buf(|b| { b.style.bold = bold; b.style.italic = italic; b.format_range(start, end, attr) })
    }
    pub fn change_case(&mut self, start: usize, end: usize, case: richtext::Case) { self.with_buf(|b| b.change_case(start, end, case)) }
    /// Replace the words, keeping the formatting of the characters that stay; new ones take the format before them.
    pub fn edit_text(&mut self, new: &str) { self.with_buf(|b| b.edit_text(new)) }
    pub fn list_style(&self) -> ListStyle { self.buf().list_style() }
    pub fn set_list(&mut self, style: ListStyle) { self.with_buf(|b| b.set_list(style)) }
}

impl std::ops::Deref for Rich {
    type Target = str;
    fn deref(&self) -> &str { &self.text }
}
impl From<&str> for Rich { fn from(s: &str) -> Self { Rich::plain(s) } }
impl From<String> for Rich { fn from(s: String) -> Self { Rich::plain(s) } }
impl PartialEq<str> for Rich { fn eq(&self, o: &str) -> bool { self.text == o } }
impl PartialEq<&str> for Rich { fn eq(&self, o: &&str) -> bool { self.text == *o } }

impl Serialize for Rich {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut m = s.serialize_map(Some(1 + self.runs.is_some() as usize))?;
        m.serialize_entry("text", &self.text)?;
        if let Some(r) = &self.runs { m.serialize_entry("runs", r)?; }
        m.end()
    }
}

impl<'de> Deserialize<'de> for Rich {
    /// A string is Markdown (an older file, or an AI tool); an object is the words and their runs.
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Either {
            Md(String),
            Rich { text: String, #[serde(default)] runs: Option<Vec<Paragraph>> },
        }
        Ok(match Either::deserialize(d)? {
            Either::Md(s) => Rich::from_markdown(&s),
            Either::Rich { text, runs } => Rich { text, runs },
        })
    }
}

impl std::fmt::Display for Rich {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&self.text) }
}

/// For a heading, quote, statement or caption: a string is the words as they are (these were never Markdown, so a `*` in one stays a `*`),
/// and an object is the words and their runs.
pub fn plain_or_rich<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Rich, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Either {
        Plain(String),
        Rich { text: String, #[serde(default)] runs: Option<Vec<Paragraph>> },
    }
    Ok(match Either::deserialize(d)? {
        Either::Plain(s) => Rich::plain(s),
        Either::Rich { text, runs } => Rich { text, runs },
    })
}

#[cfg(feature = "schema")]
impl schemars::JsonSchema for Rich {
    fn schema_name() -> std::borrow::Cow<'static, str> { "Rich".into() }
    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "anyOf": [ {"type": "string"}, {"type": "object", "properties": {"text": {"type": "string"}, "runs": {}}, "required": ["text"]} ] })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_becomes_words_and_runs_and_back() {
        let r = Rich::from_markdown("Read **this** and *that* [here](https://x.com).\n\n- one\n- two\n1. first");
        assert_eq!(r.text, "Read this and that here.\n\n• one\n• two\n1. first");
        let first = &r.runs.as_ref().unwrap()[0].runs;
        assert_eq!((first[1].text.as_str(), first[1].bold), ("this", Some(true)));
        assert_eq!((first[3].text.as_str(), first[3].italic), ("that", Some(true)));
        assert_eq!((first[5].text.as_str(), first[5].link.as_deref()), ("here", Some("https://x.com")));
        assert_eq!(r.to_markdown(), "Read **this** and *that* [here](https://x.com).\n\n- one\n- two\n1. first");
        assert_eq!(r.list_style(), ListStyle::None, "the first paragraph is not a list");
    }

    #[test]
    fn plain_words_stay_plain_and_asterisks_in_them_are_not_markdown() {
        let r = Rich::plain("2*3*4 = 24");
        assert_eq!((r.runs.is_none(), r.to_markdown().as_str()), (true, "2*3*4 = 24"));
        let r = Rich::from_markdown("Just words.");
        assert!(r.runs.is_none() && r.text == "Just words.");
    }

    #[test]
    fn a_selection_is_formatted_alone_and_saved_as_runs() {
        let mut r = Rich::plain("Make this red please");
        r.format_range(5, 9, &Attr::Color(Rgba(255, 0, 0, 255)));
        r.format_range(0, 4, &Attr::ToggleUnderline);
        let runs = &r.runs.as_ref().unwrap()[0].runs;
        assert_eq!(runs.len(), 4, "{runs:?}");
        assert_eq!((runs[0].text.as_str(), runs[0].underline), ("Make", Some(true)));
        assert_eq!((runs[2].text.as_str(), runs[2].color), ("this", Some(Rgba(255, 0, 0, 255))));
        assert!(r.markdown_loses_formatting());
        // Saved and read back the same.
        let back: Rich = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(back, r);
        // Typing inside the colored word keeps its color.
        let mut r = back;
        r.edit_text("Make thiss red please");
        assert_eq!(r.runs.as_ref().unwrap()[0].runs[2].text, "thiss");
    }

    #[test]
    fn an_old_string_is_read_as_markdown_and_a_new_object_is_read_as_it_is() {
        let old: Rich = serde_json::from_str("\"a **b** c\"").unwrap();
        assert_eq!(old.text, "a b c");
        assert_eq!(old.runs.as_ref().unwrap()[0].runs[1].bold, Some(true));
        let plain = Rich::plain("2*3*4");
        let back: Rich = serde_json::from_str(&serde_json::to_string(&plain).unwrap()).unwrap();
        assert_eq!(back, plain, "saved plain words are not read as Markdown again");
    }
}
