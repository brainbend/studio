//! Publishing from Studio to a BrainBend BMS running on this computer, start to finish, as Studio does it: browser sign-in
//! (loopback + PKCE), refresh rotation, a new course, an update, a second "first" publish of the same project (which must
//! reuse its course), the device-code sign-in, and sign-out.
//!
//! Needs `npm run dev` and `npm run dev:content` in BrainBend BMS, and something to play the author in the browser: the
//! example writes each address the author would open to `$BMS_E2E_HANDOFF` (one line per address) and waits.
//! Usage: BMS_E2E_HANDOFF=/tmp/handoff cargo run -p brainbend-bms-client --example e2e_local [base url]
use brainbend_bms_client::*;
use std::io::Write;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

fn hand_off(url: &str) -> Result<(), String> {
    let path = std::env::var("BMS_E2E_HANDOFF").map_err(|_| "set BMS_E2E_HANDOFF".to_string())?;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).map_err(|e| e.to_string())?;
    writeln!(f, "{url}").map_err(|e| e.to_string())
}

fn main() {
    let base = std::env::args().nth(1).unwrap_or_else(|| DEV_BASE_URL.into());
    let store = Arc::new(MemoryStore::default());
    let client = Client::new(&base, Box::new(store.clone()));
    let no = AtomicBool::new(false);

    let account = client.sign_in_browser(&hand_off, &no).expect("browser sign-in");
    println!("✔ browser sign-in: {}", account.label());
    let first_refresh = store.load().unwrap().expect("refresh token kept");
    let me = client.me().expect("me");
    assert_eq!(me.workspace, account.workspace);
    assert!(me.scope.contains("courses:write"), "{}", me.scope);
    println!("✔ /me: {} · {} ({:?}, {})", me.user.email, me.workspace.name, me.role, me.scope);

    // A second client from the same keychain entry: no access token yet, so its first call refreshes. The new refresh
    // token is in the store before the call goes on.
    let client = Client::new(&base, Box::new(store.clone()));
    client.me().expect("me after refresh");
    let second_refresh = store.load().unwrap().unwrap();
    assert_ne!(first_refresh, second_refresh, "refresh rotates");
    println!("✔ refresh rotated the refresh token and saved it");

    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let project_id = format!("studio-e2e-{stamp}");
    let mut project = brainbend_doc::Project::new_web_lesson(&format!("Studio E2E {stamp}"), brainbend_doc::ProjectKind::WebLesson);
    project.id = project_id.clone();
    let zip = brainbend_publish_html::scorm_zip(&project, brainbend_publish_html::Lms::Scorm2004).expect("zip");
    println!("  package: {} bytes", zip.len());

    let stages = Mutex::new(Vec::<String>::new());
    let record = |p: Progress| stages.lock().unwrap().push(match p {
        Progress::CreatingCourse => "creating course".into(),
        Progress::Course(c) => format!("course {}", c.id),
        Progress::Uploading(n) => format!("uploading {n}"),
        Progress::Processing(v) => v.stage_text(),
    });
    let new = Target::New { title: project.name.clone(), studio_project_id: Some(project_id.clone()) };
    let v1 = client.publish(&new, &zip, &record, &no).expect("first publish");
    assert_eq!(v1.version.version, 1);
    assert_eq!(v1.course.studio_project_id.as_deref(), Some(project_id.as_str()));
    assert_eq!(v1.course.title, project.name);
    assert_eq!(v1.course.visibility, "private");
    assert_eq!(v1.course.urls.share, None);
    println!("✔ first publish made course {} and version 1: {:?}", v1.course.id, stages.lock().unwrap());
    println!("  Open in BMS: {}", v1.course.urls.course);

    stages.lock().unwrap().clear();
    let v2 = client.publish(&Target::Existing(v1.course.id.clone()), &zip, &record, &no).expect("update");
    assert_eq!((v2.course.id.as_str(), v2.version.version), (v1.course.id.as_str(), 2));
    println!("✔ update published version 2: {:?}", stages.lock().unwrap());

    let v3 = client.publish(&new, &zip, &|_| {}, &no).expect("publish as new again");
    assert_eq!((v3.course.id.as_str(), v3.version.version), (v1.course.id.as_str(), 3), "the project's course is reused");
    assert_eq!(client.list_courses(Some(&project_id)).unwrap().len(), 1);
    println!("✔ a 'first' publish of the same project reused its course (version 3); one course for the project");

    let bad = client.publish(&Target::Existing("no-such-course".into()), &zip, &|_| {}, &no).unwrap_err();
    assert!(matches!(bad, Error::NotFound(_)), "{bad:?}");
    let junk = client.create_upload(&v1.course.id).unwrap();
    let e = client.put_upload(&junk, b"%PDF-1.7 not a zip").unwrap_err();
    println!("✔ a missing course is NotFound; a non-zip upload is refused: {e}");
    // A zip with no manifest: uploaded, then BMS says why it failed.
    let mut empty = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    empty.start_file("hello.txt", zip::write::SimpleFileOptions::default()).unwrap();
    empty.write_all(b"hi").unwrap();
    let empty = empty.finish().unwrap().into_inner();
    match client.publish(&Target::Existing(v1.course.id.clone()), &empty, &|_| {}, &no) {
        Err(Error::ProcessingFailed(m)) => println!("✔ a package BMS cannot process fails with its reason: {m}"),
        other => panic!("expected ProcessingFailed, got {other:?}"),
    }

    client.sign_out().expect("sign out");
    assert_eq!(store.load().unwrap(), None);
    // The rotated-away token is dead too; the revoked one ends the sign-in.
    let stale = Client::new(&base, Box::new(MemoryStore(Mutex::new(Some(second_refresh)))));
    assert_eq!(stale.me().unwrap_err(), Error::SignedOut);
    println!("✔ signed out: the sign-in is revoked in BMS");

    let d = client.device_start().expect("device start");
    println!("  device code {} at {}", d.user_code, d.link());
    hand_off(&format!("DEVICE {}", d.link())).unwrap();
    let account = client.device_finish(&d, &no).expect("device sign-in");
    client.me().expect("me with device sign-in");
    println!("✔ device-code sign-in: {}", account.label());
    client.sign_out().unwrap();
    println!("All good.");
}
