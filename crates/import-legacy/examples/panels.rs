// List the scrolling panels a .story file imports to: panels <file.story>
use brainbend_doc::Kind;
fn main() {
    let p = std::env::args().nth(1).expect("a .story file");
    let proj = brainbend_import_legacy::import(std::fs::File::open(&p).unwrap(), "x").unwrap();
    let mut n = 0;
    for (si, s) in proj.slides.iter().enumerate() {
        for (li, l) in s.layers.iter().enumerate() {
            for (oi, o) in l.objects.iter().enumerate() {
                if let Kind::Panel(_) = &o.kind {
                    n += 1;
                    let m = s.panel_members(li, oi);
                    let text: Vec<String> = m.iter().map(|&k| { let x = &l.objects[k]; format!("{} {:.0},{:.0} {:.0}x{:.0} {:?}", x.name, x.x, x.y, x.w, x.h, x.text.chars().take(30).collect::<String>()) }).collect();
                    println!("slide {} {:?}: {:?} at {:.0},{:.0} {:.0}x{:.0} fill {:?} stroke {:?}: {} members\n   {}", si + 1, s.name, o.name, o.x, o.y, o.w, o.h, o.fill, o.stroke, m.len(), text.join("\n   "));
                }
            }
        }
    }
    println!("{n} panels");
    for note in &proj.notes { println!("note: {note}"); }
}
