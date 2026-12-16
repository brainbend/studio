// A scrolling panel for the player tests: panel <out_dir>
// The panel holds a heading and a quote far longer than the panel is tall; a button outside it is not a member.
use brainbend_doc::*;
fn main() {
    let out = std::env::args().nth(1).unwrap();
    let mut p = Project::new("Panel");
    let mut a = Slide::new("a", "A", 1920.0, 1080.0);
    let mut panel = Object::new("panel", "Quote panel", Kind::Panel(ScrollPanel { members: vec!["head".into(), "quote".into()] }), 700.0, 200.0, 1000.0, 400.0);
    panel.fill = Some(Rgba(240, 240, 250, 255));
    panel.stroke = Some(Stroke { color: Rgba(80, 80, 120, 255), width: 2.0 });
    panel.alt = "Quote".into();
    let mut head = Object::new("head", "Heading", Kind::Text, 720.0, 210.0, 900.0, 80.0);
    head.text = "Host".into();
    let mut quote = Object::new("quote", "Quote", Kind::Text, 720.0, 300.0, 900.0, 900.0);
    quote.text = (1..=30).map(|i| format!("Line {i} of a long quote.")).collect::<Vec<_>>().join("\n");
    quote.style.valign = VAlign::Top;
    let mut next = Object::new("next", "Next", Kind::Rect, 700.0, 700.0, 300.0, 80.0);
    next.text = "Next".into();
    // The panel comes after its members in the stacking order, as Storyline keeps it.
    a.layers[0].objects = vec![head, quote, panel, next];
    p.slides = vec![a];
    brainbend_publish_html::export(&p, std::path::Path::new(&out)).unwrap();
}
