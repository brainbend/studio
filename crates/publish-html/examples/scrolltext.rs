// A scrolling text box for the player tests: scrolltext <out_dir>
// A quote far longer than its box, set to scroll; a short one beside it that does not.
use brainbend_doc::*;
fn main() {
    let out = std::env::args().nth(1).unwrap();
    let mut p = Project::new("Scrolling text");
    let mut a = Slide::new("a", "A", 1920.0, 1080.0);
    let mut quote = Object::new("quote", "Quote", Kind::Text, 700.0, 200.0, 900.0, 400.0);
    quote.text = (1..=30).map(|i| format!("Line {i} of a long quote.")).collect::<Vec<_>>().join("\n");
    quote.style.valign = VAlign::Middle;
    quote.scroll = true;
    let mut short = Object::new("short", "Short", Kind::Text, 100.0, 200.0, 400.0, 400.0);
    short.text = "Short".into();
    a.layers[0].objects = vec![quote, short];
    p.slides = vec![a];
    brainbend_publish_html::export(&p, std::path::Path::new(&out)).unwrap();
}
