//! The client against a small stand-in for BMS that answers as `docs/STUDIO-API.md` says.
use super::*;
use std::sync::Arc;

#[derive(Clone, Debug)]
struct Req {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Req {
    fn path(&self) -> &str { self.url.split('?').next().unwrap_or("") }
    fn form(&self) -> BTreeMap<String, String> { form_urlencoded::parse(&self.body).into_owned().collect() }
    fn header(&self, name: &str) -> Option<&str> { self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str()) }
}

type Handler = dyn Fn(&Req) -> (u16, Value, Option<&'static str>) + Send + Sync;

/// A stand-in BMS on a port of its own. Answers with the handler's status, JSON and `WWW-Authenticate` header.
struct Fake {
    base: String,
    seen: Arc<Mutex<Vec<Req>>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Fake {
    fn drop(&mut self) { self.stop.store(true, Ordering::Relaxed); }
}

fn fake(handler: impl Fn(&Req) -> (u16, Value, Option<&'static str>) + Send + Sync + 'static) -> Fake {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", server.server_addr().to_ip().unwrap().port());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let stop = Arc::new(AtomicBool::new(false));
    let (s, st) = (seen.clone(), stop.clone());
    let handler: Box<Handler> = Box::new(handler);
    std::thread::spawn(move || {
        while !st.load(Ordering::Relaxed) {
            let Ok(Some(mut r)) = server.recv_timeout(Duration::from_millis(50)) else { continue };
            let mut body = Vec::new();
            let _ = std::io::Read::read_to_end(r.as_reader(), &mut body);
            let req = Req { method: r.method().to_string(), url: r.url().to_string(), headers: r.headers().iter().map(|h| (h.field.to_string(), h.value.to_string())).collect(), body };
            s.lock().unwrap().push(req.clone());
            let (status, json, www) = handler(&req);
            let mut resp = tiny_http::Response::from_string(json.to_string()).with_status_code(status).with_header(tiny_http::Header::from_bytes("Content-Type", "application/json").unwrap());
            if let Some(w) = www { resp = resp.with_header(tiny_http::Header::from_bytes("WWW-Authenticate", w).unwrap()); }
            let _ = r.respond(resp);
        }
    });
    Fake { base, seen, stop }
}

fn tokens(n: u32) -> Value {
    json!({ "access_token": format!("bmsa_{n}"), "token_type": "Bearer", "expires_in": 3600, "refresh_token": format!("bmsr_{n}"), "scope": "courses:read courses:write",
            "workspace": { "id": "ws1", "name": "Acme Learning" }, "user": { "email": "ada@example.com", "name": "Ada" } })
}

use serde_json::json;

fn client(base: &str, refresh: Option<&str>) -> (Client, Arc<MemoryStore>) {
    let store = Arc::new(MemoryStore(Mutex::new(refresh.map(str::to_string))));
    (Client::new(base, Box::new(store.clone())), store)
}

#[test]
fn pkce_challenge_is_base64url_sha256_without_padding() {
    // sha256("abc"), worked out with Python's hashlib and base64.urlsafe_b64encode.
    assert_eq!(pkce_challenge("abc"), "ungWv48Bz-pBQUDeXa4iI7ADYaOWF3qctBD_YfIAFa0");
}

#[test]
fn base_addresses() {
    assert_eq!(normalize_base(" http://localhost:3000/ "), "http://localhost:3000");
    assert!(valid_base("http://localhost:3000") && valid_base("https://bms.brainbend.net/"));
    assert!(!valid_base("bms.brainbend.net") && !valid_base("https://") && !valid_base("https://x.net/path"));
}

#[test]
fn a_refresh_saves_the_new_refresh_token_before_the_access_token_is_used() {
    let store_seen = Arc::new(Mutex::new(None::<String>));
    let store_ref: Arc<Mutex<Option<Arc<MemoryStore>>>> = Arc::new(Mutex::new(None));
    let (sr, ss) = (store_ref.clone(), store_seen.clone());
    let f = fake(move |r| match r.path() {
        "/oauth/token" => {
            assert_eq!(r.form()["grant_type"], "refresh_token");
            assert_eq!(r.form()["refresh_token"], "bmsr_1");
            assert_eq!(r.form()["client_id"], CLIENT_ID);
            (200, tokens(2), None)
        }
        "/api/v1/me" => {
            // What the keychain held when the new access token was first used.
            *ss.lock().unwrap() = sr.lock().unwrap().as_ref().unwrap().load().unwrap();
            assert_eq!(r.header("Authorization"), Some("Bearer bmsa_2"));
            (200, json!({ "user": { "email": "ada@example.com", "name": "Ada" }, "workspace": { "id": "ws1", "name": "Acme Learning" }, "role": "owner", "scope": "courses:read courses:write" }), None)
        }
        _ => (404, json!({}), None),
    });
    let (c, store) = client(&f.base, Some("bmsr_1"));
    *store_ref.lock().unwrap() = Some(store.clone());
    let me = c.me().unwrap();
    assert_eq!(me.workspace.name, "Acme Learning");
    assert_eq!(store_seen.lock().unwrap().as_deref(), Some("bmsr_2"));
    // The access token is reused while it is good: no second refresh.
    c.me().unwrap();
    assert_eq!(f.seen.lock().unwrap().iter().filter(|r| r.path() == "/oauth/token").count(), 1);
}

#[test]
fn invalid_grant_means_signed_out() {
    let f = fake(|r| match r.path() {
        "/oauth/token" => (400, json!({ "error": "invalid_grant", "error_description": "This sign-in has ended." }), None),
        _ => (200, json!({}), None),
    });
    let (c, store) = client(&f.base, Some("bmsr_old"));
    assert_eq!(c.me().unwrap_err(), Error::SignedOut);
    assert_eq!(store.load().unwrap(), None);
    assert!(!c.has_sign_in().unwrap());
    // Nothing is sent without a sign-in.
    assert_eq!(c.list_courses(None).unwrap_err(), Error::SignedOut);
    assert_eq!(f.seen.lock().unwrap().len(), 1);
}

#[test]
fn an_expired_access_token_is_refreshed_and_the_call_tried_once_more() {
    let n = Arc::new(Mutex::new(0));
    let n2 = n.clone();
    let f = fake(move |r| match r.path() {
        "/oauth/token" => { let mut n = n2.lock().unwrap(); *n += 1; (200, tokens(*n), None) }
        "/api/v1/courses" if r.header("Authorization") == Some("Bearer bmsa_1") => (401, json!({ "error": "The access token has expired." }), Some("Bearer error=\"invalid_token\"")),
        "/api/v1/courses" => (200, json!({ "courses": [] }), None),
        _ => (404, json!({}), None),
    });
    let (c, store) = client(&f.base, Some("bmsr_0"));
    assert!(c.list_courses(Some("proj 1")).unwrap().is_empty());
    assert_eq!(*n.lock().unwrap(), 2);
    assert_eq!(store.load().unwrap().as_deref(), Some("bmsr_2"));
    assert!(f.seen.lock().unwrap().iter().any(|r| r.url == "/api/v1/courses?studioProjectId=proj+1"));
}

#[test]
fn browser_sign_in_with_pkce_and_a_loopback_redirect() {
    let base: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
    let b2 = base.clone();
    let f = fake(move |r| match r.path() {
        "/oauth/token" => {
            let form = r.form();
            assert_eq!(form["grant_type"], "authorization_code");
            assert_eq!(form["code"], "the-code");
            assert!(form["redirect_uri"].starts_with("http://127.0.0.1:") && form["redirect_uri"].ends_with("/callback"));
            *b2.lock().unwrap() = form["code_verifier"].clone();
            (200, tokens(1), None)
        }
        _ => (404, json!({}), None),
    });
    let (c, store) = client(&f.base, None);
    let iss = f.base.clone();
    let challenge = Arc::new(Mutex::new(String::new()));
    let ch2 = challenge.clone();
    let open = move |url: &str| -> Result<(), String> {
        let q: BTreeMap<String, String> = form_urlencoded::parse(url.split_once('?').unwrap().1.as_bytes()).into_owned().collect();
        assert!(url.starts_with(&format!("{iss}/oauth/authorize?")));
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["client_id"], CLIENT_ID);
        assert_eq!(q["scope"], SCOPE);
        *ch2.lock().unwrap() = q["code_challenge"].clone();
        let (redirect, state, iss) = (q["redirect_uri"].clone(), q["state"].clone(), iss.clone());
        // The browser: a stray request and one with the wrong state are ignored, then the real one.
        std::thread::spawn(move || {
            let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
            let _ = agent.get(&redirect.replace("/callback", "/favicon.ico")).call();
            let _ = agent.get(&format!("{redirect}?code=evil&state=wrong&iss={iss}")).call();
            let mut ok = agent.get(&format!("{redirect}?code=the-code&state={state}&iss={}", form_urlencoded::byte_serialize(iss.as_bytes()).collect::<String>())).call().unwrap();
            assert!(ok.body_mut().read_to_string().unwrap().contains("close this tab"));
        });
        Ok(())
    };
    let account = c.sign_in_browser(&open, &AtomicBool::new(false)).unwrap();
    assert_eq!(account.label(), "Ada · Acme Learning");
    assert_eq!(pkce_challenge(&base.lock().unwrap()), *challenge.lock().unwrap());
    assert_eq!(store.load().unwrap().as_deref(), Some("bmsr_1"));
}

#[test]
fn browser_sign_in_cancelled_in_bms_and_from_another_server() {
    for (error, iss_other, expect) in [(true, false, Error::Denied), (false, true, Error::Protocol(String::new()))] {
        let f = fake(|_| (500, json!({}), None));
        let (c, _) = client(&f.base, None);
        let iss = if iss_other { "http://evil.example".to_string() } else { f.base.clone() };
        let open = move |url: &str| -> Result<(), String> {
            let q: BTreeMap<String, String> = form_urlencoded::parse(url.split_once('?').unwrap().1.as_bytes()).into_owned().collect();
            let u = format!("{}?{}state={}&iss={iss}", q["redirect_uri"], if error { "error=access_denied&" } else { "code=c&" }, q["state"]);
            std::thread::spawn(move || { let _ = ureq::get(&u).call(); });
            Ok(())
        };
        let e = c.sign_in_browser(&open, &AtomicBool::new(false)).unwrap_err();
        match expect { Error::Protocol(_) => assert!(matches!(e, Error::Protocol(_)), "{e:?}"), _ => assert_eq!(e, expect) }
    }
}

#[test]
fn no_browser_is_said_so_and_cancel_stops_waiting() {
    let (c, _) = client("http://127.0.0.1:9", None);
    assert!(matches!(c.sign_in_browser(&|_| Err("no browser".into()), &AtomicBool::new(false)), Err(Error::NoBrowser(_))));
    let cancel = Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(300)); c2.store(true, Ordering::Relaxed); });
    assert_eq!(c.sign_in_browser(&|_| Ok(()), &cancel).unwrap_err(), Error::Cancelled);
}

#[test]
fn device_code_waits_while_pending() {
    let polls = Arc::new(Mutex::new(0));
    let p2 = polls.clone();
    let f = fake(move |r| match r.path() {
        "/oauth/device_authorization" => (200, json!({ "device_code": "dc", "user_code": "BCDF-GHJK", "verification_uri": "/device", "verification_uri_complete": "/device?user_code=BCDF-GHJK", "expires_in": 600, "interval": 1 }), None),
        "/oauth/token" => {
            assert_eq!(r.form()["grant_type"], "urn:ietf:params:oauth:grant-type:device_code");
            assert_eq!(r.form()["device_code"], "dc");
            let mut n = p2.lock().unwrap();
            *n += 1;
            if *n < 2 { (400, json!({ "error": "authorization_pending" }), None) } else { (200, tokens(1), None) }
        }
        _ => (404, json!({}), None),
    });
    let (c, store) = client(&f.base, None);
    let d = c.device_start().unwrap();
    assert_eq!(d.user_code, "BCDF-GHJK");
    assert_eq!(d.link(), format!("{}/device?user_code=BCDF-GHJK", f.base));
    assert_eq!(c.device_finish(&d, &AtomicBool::new(false)).unwrap().workspace.id, "ws1");
    assert_eq!(store.load().unwrap().as_deref(), Some("bmsr_1"));
}

#[test]
fn device_code_denied_and_expired() {
    for (error, expect) in [("access_denied", Error::Denied), ("expired_token", Error::Expired)] {
        let f = fake(move |_| (400, json!({ "error": error }), None));
        let (c, _) = client(&f.base, None);
        let d = DeviceStart { device_code: "dc".into(), user_code: "X".into(), verification_uri: "/device".into(), verification_uri_complete: None, expires_in: 60, interval: 1 };
        assert_eq!(c.device_finish(&d, &AtomicBool::new(false)).unwrap_err(), expect);
    }
}

#[test]
fn sign_out_revokes_and_forgets_even_when_bms_is_unreachable() {
    let f = fake(|r| {
        assert_eq!(r.path(), "/oauth/revoke");
        assert_eq!(r.form()["token"], "bmsr_9");
        (200, json!({}), None)
    });
    let (c, store) = client(&f.base, Some("bmsr_9"));
    c.sign_out().unwrap();
    assert_eq!(store.load().unwrap(), None);
    assert_eq!(f.seen.lock().unwrap().len(), 1);

    let (c, store) = client("http://127.0.0.1:9", Some("bmsr_9"));
    assert!(matches!(c.sign_out(), Err(Error::Network(_))));
    assert_eq!(store.load().unwrap(), None);
    assert!(!c.has_sign_in().unwrap());
}

fn course(base: &str, share: Option<&str>) -> Value {
    json!({ "id": "c1", "title": "Safety Basics", "visibility": "private", "studioProjectId": "p1", "createdAt": "2026-12-17T00:00:00Z", "latestVersion": null,
            "urls": { "course": format!("{base}/courses/c1"), "share": share } })
}

#[test]
fn publish_a_new_course_from_start_to_finish() {
    let base = Arc::new(Mutex::new(String::new()));
    let b = base.clone();
    let polls = Arc::new(Mutex::new(0));
    let p2 = polls.clone();
    let f = fake(move |r| {
        let base = b.lock().unwrap().clone();
        let version = |stage: &str, status: &str| json!({ "id": "v1", "courseId": "c1", "version": 1, "status": status, "stage": stage, "error": null, "scormVersion": "2004", "fileCount": 10, "processedFiles": 4, "statusUrl": format!("{base}/api/v1/courses/c1/versions/v1") });
        match (r.method.as_str(), r.path()) {
            ("POST", "/oauth/token") => (200, tokens(1), None),
            ("GET", "/api/v1/courses") => {
                assert_eq!(r.url, "/api/v1/courses?studioProjectId=p1");
                (200, json!({ "courses": [] }), None)
            }
            ("POST", "/api/v1/courses") => {
                let body: Value = serde_json::from_slice(&r.body).unwrap();
                assert_eq!(body, json!({ "title": "Safety Basics", "studioProjectId": "p1" }));
                (201, course(&base, None), None)
            }
            ("POST", "/api/v1/courses/c1/uploads") => (201, json!({ "uploadId": "u1", "uploadUrl": format!("{base}/api/v1/uploads/u1?key=k"), "method": "PUT", "headers": { "Content-Type": "application/zip" }, "maxBytes": 1_000_000, "expiresAt": "x", "completeUrl": format!("{base}/api/v1/courses/c1/uploads/u1/complete") }), None),
            ("PUT", "/api/v1/uploads/u1") => {
                assert_eq!(r.url, "/api/v1/uploads/u1?key=k");
                assert_eq!(r.header("Authorization"), None, "the upload URL is the credential");
                assert_eq!(r.header("Content-Type"), Some("application/zip"));
                assert_eq!(r.body, b"PK\x03\x04zip");
                (200, json!({ "uploadId": "u1" }), None)
            }
            ("POST", "/api/v1/courses/c1/uploads/u1/complete") => (202, version("queued", "processing"), None),
            ("GET", "/api/v1/courses/c1/versions/v1") => {
                let mut n = p2.lock().unwrap();
                *n += 1;
                if *n == 1 { (200, version("unpacking", "processing"), None) } else {
                    let mut v = version("ready", "ready");
                    v["course"] = course(&base, Some("https://bms.example/l/safety"));
                    (200, v, None)
                }
            }
            _ => (404, json!({ "error": "no" }), None),
        }
    });
    *base.lock().unwrap() = f.base.clone();
    let (c, _) = client(&f.base, Some("bmsr_0"));
    let stages = Mutex::new(Vec::new());
    let target = Target::New { title: "Safety Basics".into(), studio_project_id: Some("p1".into()) };
    let done = c.publish(&target, b"PK\x03\x04zip", &|p| stages.lock().unwrap().push(match p {
        Progress::CreatingCourse => "creating".to_string(),
        Progress::Course(c) => format!("course {}", c.id),
        Progress::Uploading(n) => format!("uploading {n}"),
        Progress::Processing(v) => v.stage_text(),
    }), &AtomicBool::new(false)).unwrap();
    assert_eq!(done.version.stage, Stage::Ready);
    assert_eq!(done.course.urls.share.as_deref(), Some("https://bms.example/l/safety"));
    assert_eq!(*stages.lock().unwrap(), ["creating", "course c1", "uploading 7", "Waiting to be processed", "Unpacking 4 of 10 files", "Version 1 is ready"]);
}

#[test]
fn publish_to_a_course_that_is_gone_or_fails_processing() {
    let f = fake(|r| match (r.method.as_str(), r.path()) {
        ("POST", "/oauth/token") => (200, tokens(1), None),
        ("GET", "/api/v1/courses/gone") => (404, json!({ "error": "Course not found." }), None),
        ("GET", "/api/v1/courses/c1") => (200, course("http://x", None), None),
        ("POST", "/api/v1/courses/c1/uploads") => (201, json!({ "uploadId": "u1", "uploadUrl": "http://127.0.0.1:9/never", "method": "PUT", "headers": {}, "maxBytes": 3, "completeUrl": "/x" }), None),
        _ => (500, json!({}), None),
    });
    let (c, _) = client(&f.base, Some("bmsr_0"));
    assert_eq!(c.publish(&Target::Existing("gone".into()), b"PK", &|_| {}, &AtomicBool::new(false)).unwrap_err(), Error::NotFound("Course not found.".into()));
    // Too big for the upload: refused before sending.
    assert!(matches!(c.publish(&Target::Existing("c1".into()), b"PK\x03\x04", &|_| {}, &AtomicBool::new(false)), Err(Error::Http { status: 413, .. })));

}

#[test]
fn processing_failure_carries_bms_reason() {
    let base = Arc::new(Mutex::new(String::new()));
    let b = base.clone();
    let f = fake(move |r| {
        let base = b.lock().unwrap().clone();
        match r.path() {
            "/oauth/token" => (200, tokens(1), None),
            "/api/v1/courses/c1" => (200, course(&base, None), None),
            "/api/v1/courses/c1/uploads" => (201, json!({ "uploadId": "u1", "uploadUrl": format!("{base}/put"), "headers": {}, "completeUrl": format!("{base}/complete") }), None),
            "/put" => (200, json!({}), None),
            "/complete" => (202, json!({ "id": "v1", "courseId": "c1", "version": 3, "status": "failed", "stage": "failed", "error": "The package has no imsmanifest.xml.", "statusUrl": format!("{base}/status") }), None),
            _ => (500, json!({}), None),
        }
    });
    *base.lock().unwrap() = f.base.clone();
    let (c, _) = client(&f.base, Some("bmsr_0"));
    let e = c.publish(&Target::Existing("c1".into()), b"PK", &|_| {}, &AtomicBool::new(false)).unwrap_err();
    assert_eq!(e, Error::ProcessingFailed("The package has no imsmanifest.xml.".into()));
}

#[test]
fn a_new_target_reuses_the_course_already_made_for_the_project() {
    let f = fake(|r| match (r.method.as_str(), r.path()) {
        ("POST", "/oauth/token") => (200, tokens(1), None),
        ("GET", "/api/v1/courses") => (200, json!({ "courses": [course("http://x", None)] }), None),
        ("POST", "/api/v1/courses/c1/uploads") => (403, json!({ "error": "stop here" }), None),
        _ => panic!("no new course: {} {}", r.method, r.url),
    });
    let (c, _) = client(&f.base, Some("bmsr_0"));
    let seen = Mutex::new(Vec::new());
    let target = Target::New { title: "T".into(), studio_project_id: Some("p1".into()) };
    let _ = c.publish(&target, b"PK", &|p| seen.lock().unwrap().push(p), &AtomicBool::new(false));
    assert!(matches!(seen.lock().unwrap().as_slice(), [Progress::Course(c)] if c.id == "c1"));
}
