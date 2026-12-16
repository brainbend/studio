// Narration with captions, for the player tests: narration <out_dir> [top] [speed]
//
// `top` makes the author's caption position Top; `speed` adds the Playback Speed control, so Captions and Speed share
// the settings menu.
// Slide 1 has a narration sound with captions on its base layer and a button that opens a layer which pauses the base
// layer and has its own captioned sound; slide 2 is empty. The player bar has the Captions control.
use brainbend_doc::*;

fn sound(id: &str, captions: &str) -> Object {
    let mut o = Object::new(id, id, Kind::Audio, 0.0, 0.0, 40.0, 40.0);
    o.asset = Some("mp3".into());
    o.captions = Some(captions.into());
    o.media = MediaPlay { autoplay: true, controls: false, looped: false, muted: false, volume: 1.0 };
    o
}

fn vtt(name: &str, body: &str) -> Asset {
    Asset { name: name.into(), mime: "text/vtt".into(), bytes: body.as_bytes().to_vec(), file: None }
}

fn main() {
    let out = std::env::args().nth(1).unwrap();
    let mut p = Project::new("Narration");
    p.assets.insert("mp3".into(), Asset { name: "voice.mp3".into(), mime: "audio/mpeg".into(), bytes: vec![0xff, 0xfb, 0x90, 0x00], file: None });
    // A byte-order mark, Windows line ends, a NOTE block, a voice tag and an entity, as caption editors write them.
    p.assets.insert("cc1".into(), vtt("voice.vtt", "\u{feff}WEBVTT\r\n\r\nNOTE\r\nKind: captions\r\n\r\n00:00:00.500 --> 00:00:02.000\r\n<v Guide>Welcome to the course.\r\n\r\n1\r\n00:00:02.500 --> 00:00:04.000 align:center\r\nSafety &amp; you,\r\nline two.\r\n"));
    p.assets.insert("cc2".into(), vtt("tip.vtt", "WEBVTT\n\n00:01.000 --> 00:03.000\nA tip on the layer.\n"));
    let mut a = Slide::new("a", "A", 1280.0, 720.0);
    let mut open = Object::new("open", "Open", Kind::Rect, 300.0, 100.0, 200.0, 60.0);
    open.text = "Open".into();
    a.layers[0].objects = vec![sound("narr", "cc1"), open];
    a.layers.push(Layer { id: "tip".into(), name: "Tip".into(), objects: vec![sound("tipsound", "cc2")], duration_ms: None, modal: false, hide_others: false, pause_base: true, group_names: Default::default(), focus_order: vec![] });
    a.triggers = vec![Trigger { id: "t".into(), owner: Owner::Object("open".into()), event: Event::Click, action: Action::ShowLayer("tip".into()), conditions: vec![] }];
    p.slides = vec![a, Slide::new("b", "B", 1280.0, 720.0)];
    let args: Vec<String> = std::env::args().skip(2).collect();
    p.player.controls = PlayerControls { captions: true, speed: args.iter().any(|a| a == "speed"), ..Default::default() };
    if args.iter().any(|a| a == "top") { p.player.caption_position = CaptionPosition::Top; }
    brainbend_publish_html::export(&p, std::path::Path::new(&out)).unwrap();
}
