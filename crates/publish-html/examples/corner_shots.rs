//! Writes one exported web lesson per corner style, for looking at (temporary).
use brainbend_doc::lesson::*;
use brainbend_doc::Project;
use brainbend_publish_html::{build, Lms};

fn main() {
    let dir = std::env::args().nth(1).expect("output folder");
    for (key, _, radius, pill) in CORNER_PRESETS {
        let mut p = Project::new_web_lesson("Safety Basics", brainbend_doc::ProjectKind::WebLesson);
        let l = p.lesson.as_mut().unwrap();
        (l.corner_radius, l.pill_buttons) = (radius, pill);
        l.nav.search = true;
        let mut blocks = vec![Block { id: "b0".into(), kind: BlockKind::Heading { text: "Why this matters".into(), level: 1 } }];
        let mut n = 1;
        for (_, kinds) in BlockKind::catalog() {
            for k in kinds {
                if matches!(k, BlockKind::Video { .. } | BlockKind::Audio { .. } | BlockKind::Spacer | BlockKind::Heading { .. }) { continue; }
                blocks.push(Block { id: format!("b{n}"), kind: k });
                n += 1;
            }
        }
        l.sections[0].blocks = blocks;
        let mut second = l.sections[0].clone();
        second.id = "section-2".into();
        second.title = "Next steps".into();
        second.blocks.truncate(2);
        l.sections.push(second);
        p.sanitize();
        let files = build(&p, Lms::None).unwrap();
        let html = &files.iter().find(|(n, _)| n == "index.html").unwrap().1;
        std::fs::write(format!("{dir}/{}.html", key), html).unwrap();
    }
}
