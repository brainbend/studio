//! Talking to a Chromium browser through its remote-control port (the Chrome DevTools Protocol), to make the lesson in the Preview's device
//! frame behave like a phone or a tablet: a touch screen, a mobile user agent.
//!
//! The browser is started with a control port of its own and writes where it is into its profile folder. The lesson is shown in a frame that
//! comes from another address than the Preview's own page (`localhost` against `127.0.0.1`), so the browser gives it a process of its own, which
//! the protocol can set apart: what is changed for the frame is not changed for the page that holds it. What the protocol allows for a frame
//! is the user agent, touch points and the touch-screen media features (`pointer: coarse`, `hover: none`). It does not allow a viewport, a
//! pixel density, or touch events made from the mouse; those only a whole page can have, so they are not part of this.
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::net::TcpStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

// ---- what a device is made to look like ---------------------------------------------------------------------------

/// What to set for a device: the user agent (empty for the browser's own) and how many fingers the screen has (0 for none, a mouse).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Emulation { pub user_agent: &'static str, pub touch_points: u32 }

/// The look of a device by its key (see `preview::DEVICES`): a phone and a tablet are touch screens with a mobile user agent, and
/// everything else is the browser as it is.
pub fn emulation_for(device: &str) -> Emulation {
    match device {
        "phone" => Emulation { user_agent: "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1", touch_points: 5 },
        "tablet" => Emulation { user_agent: "Mozilla/5.0 (iPad; CPU OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1", touch_points: 5 },
        _ => Emulation { user_agent: "", touch_points: 0 },
    }
}

/// The two commands that give a frame an emulation (or take it away).
pub fn emulation_commands(e: &Emulation) -> [(&'static str, Value); 2] {
    [
        ("Emulation.setTouchEmulationEnabled", if e.touch_points > 0 { json!({ "enabled": true, "maxTouchPoints": e.touch_points }) } else { json!({ "enabled": false }) }),
        ("Emulation.setUserAgentOverride", json!({ "userAgent": e.user_agent })),
    ]
}

/// The port and the address of the browser's control socket, from the file the browser writes in its profile: the port on the first line and
/// the path on the second.
pub fn parse_active_port(text: &str) -> Option<(u16, String)> {
    let mut lines = text.lines();
    let port: u16 = lines.next()?.trim().parse().ok()?;
    let path = lines.next()?.trim().to_string();
    (port > 0 && path.starts_with('/')).then_some((port, path))
}

/// Whether a page the browser lists is the Preview's own page (the one that holds the frame).
pub fn is_shell(url: &str, server_port: u16, token: &str) -> bool { url.starts_with(&format!("http://127.0.0.1:{server_port}/{token}/shell.html")) }

// ---- the connection --------------------------------------------------------------------------------------------

pub struct Cdp {
    sock: WebSocket<TcpStream>,
    next: u64,
    /// Events that came while a reply was being waited for.
    events: VecDeque<Value>,
}

impl Cdp {
    /// Connects to the browser's control socket.
    pub fn connect(port: u16, path: &str) -> Result<Cdp, String> {
        let stream = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
        let _ = stream.set_nodelay(true);
        let (sock, _) = tungstenite::client(format!("ws://127.0.0.1:{port}{path}"), stream).map_err(|e| e.to_string())?;
        sock.get_ref().set_read_timeout(Some(Duration::from_millis(150))).map_err(|e| e.to_string())?;
        Ok(Cdp { sock, next: 0, events: VecDeque::new() })
    }

    fn read(&mut self) -> Result<Option<Value>, String> {
        match self.sock.read() {
            Ok(Message::Text(t)) => Ok(serde_json::from_str(t.as_str()).ok()),
            Ok(Message::Close(_)) => Err("the browser closed the connection".into()),
            Ok(_) => Ok(None),
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Sends a command (to the session of a page or frame, or to the browser) and waits for its answer.
    pub fn call(&mut self, method: &str, params: Value, session: Option<&str>) -> Result<Value, String> {
        self.next += 1;
        let id = self.next;
        let mut msg = json!({ "id": id, "method": method, "params": params });
        if let Some(s) = session { msg["sessionId"] = json!(s); }
        self.sock.send(Message::Text(msg.to_string().into())).map_err(|e| e.to_string())?;
        let until = Instant::now() + Duration::from_secs(8);
        while Instant::now() < until {
            let Some(v) = self.read()? else { continue };
            if v.get("id").and_then(Value::as_u64) == Some(id) {
                return match v.get("error") { Some(e) => Err(e.get("message").and_then(Value::as_str).unwrap_or("the browser refused").to_string()), None => Ok(v.get("result").cloned().unwrap_or(Value::Null)) };
            }
            if v.get("method").is_some() { self.events.push_back(v); }
        }
        Err(format!("{method}: no answer"))
    }

    /// The next event, waiting a moment for one.
    pub fn event(&mut self) -> Result<Option<Value>, String> {
        if let Some(e) = self.events.pop_front() { return Ok(Some(e)); }
        Ok(self.read()?.filter(|v| v.get("method").is_some()))
    }
}

// ---- what the Preview wants of the browser ---------------------------------------------------------------------

/// The device the Preview's frame is showing, and how far the browser has got in setting it. The page asks the server to change the device,
/// and the server waits for `applied` to catch up with `wanted` before it answers, so the frame is not loaded (or reloaded) before it is set.
#[derive(Default)]
pub struct Wanted { pub device: String, pub wanted: u64, pub applied: u64 }

pub struct Shared {
    pub state: Mutex<Wanted>,
    pub changed: Condvar,
    /// Whether something is listening, so a request to change the device is worth waiting for.
    pub listening: AtomicBool,
    pub stop: AtomicBool,
}

impl Shared {
    pub fn new(device: &str) -> Arc<Shared> {
        Arc::new(Shared { state: Mutex::new(Wanted { device: device.to_string(), wanted: 1, applied: 0 }), changed: Condvar::new(), listening: AtomicBool::new(false), stop: AtomicBool::new(false) })
    }

    /// Asks for a device, and waits (a little) until the browser has it. True when it was set.
    pub fn ask(&self, device: &str, wait: Duration) -> bool {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if st.device != device { st.device = device.to_string(); st.wanted += 1; self.changed.notify_all(); }
        if !self.listening.load(Ordering::SeqCst) { return false; }
        let want = st.wanted;
        let (st, _) = self.changed.wait_timeout_while(st, wait, |s| s.applied < want && self.listening.load(Ordering::SeqCst)).unwrap_or_else(|e| e.into_inner());
        st.applied >= want
    }

    fn snapshot(&self) -> (String, u64) { let st = self.state.lock().unwrap_or_else(|e| e.into_inner()); (st.device.clone(), st.wanted) }

    fn done(&self, version: u64) { let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner()); if st.applied < version { st.applied = version; } self.changed.notify_all(); }
}

/// Follows the browser for as long as its window lives: sets each frame of the lesson up as the device asks, before the lesson in it starts.
/// `profile` is the browser's profile folder (where it writes its control port), `server_port` and `token` say which page and frame are ours.
pub fn run(profile: &Path, server_port: u16, token: &str, shared: Arc<Shared>) -> Result<(), String> {
    // The control port: the browser writes it a moment after it starts.
    let file = profile.join("DevToolsActivePort");
    let until = Instant::now() + Duration::from_secs(20);
    let (port, path) = loop {
        if let Some(found) = std::fs::read_to_string(&file).ok().and_then(|t| parse_active_port(&t)) { break found; }
        if shared.stop.load(Ordering::SeqCst) || Instant::now() > until { return Err("the browser did not say where to reach it".into()); }
        std::thread::sleep(Duration::from_millis(100));
    };
    let mut cdp = Cdp::connect(port, &path)?;
    // The page that holds the frame: it may take a moment to load.
    let until = Instant::now() + Duration::from_secs(20);
    let page_session = loop {
        let targets = cdp.call("Target.getTargets", json!({}), None)?;
        let page = targets["targetInfos"].as_array().and_then(|a| a.iter().find(|t| t["type"] == "page" && is_shell(t["url"].as_str().unwrap_or(""), server_port, token)).cloned());
        if let Some(p) = page {
            let r = cdp.call("Target.attachToTarget", json!({ "targetId": p["targetId"], "flatten": true }), None)?;
            break r["sessionId"].as_str().ok_or("no session")?.to_string();
        }
        if shared.stop.load(Ordering::SeqCst) || Instant::now() > until { return Err("the preview page never opened".into()); }
        std::thread::sleep(Duration::from_millis(150));
    };
    // From now on every frame the page makes (the lesson's) is held, still, until it has been set up.
    cdp.call("Target.setAutoAttach", json!({ "autoAttach": true, "waitForDebuggerOnStart": true, "flatten": true }), Some(&page_session))?;
    let mut sessions: Vec<String> = vec![];
    let apply = |cdp: &mut Cdp, session: &str, device: &str| {
        for (method, params) in emulation_commands(&emulation_for(device)) { let _ = cdp.call(method, params, Some(session)); }
    };
    shared.listening.store(true, Ordering::SeqCst);
    let mut done_version = 0u64;
    let result = loop {
        if shared.stop.load(Ordering::SeqCst) { break Ok(()); }
        let (device, version) = shared.snapshot();
        if version != done_version {
            for s in sessions.clone() { apply(&mut cdp, &s, &device); }
            done_version = version;
            shared.done(version);
        }
        match cdp.event() {
            Err(e) => break Err(e),
            Ok(None) => {}
            Ok(Some(ev)) => match ev["method"].as_str() {
                Some("Target.attachedToTarget") => {
                    let info = &ev["params"]["targetInfo"];
                    let session = ev["params"]["sessionId"].as_str().unwrap_or("").to_string();
                    if info["type"] == "iframe" && !session.is_empty() {
                        let (device, _) = shared.snapshot();
                        apply(&mut cdp, &session, &device);
                        if ev["params"]["waitingForDebugger"].as_bool().unwrap_or(false) { let _ = cdp.call("Runtime.runIfWaitingForDebugger", json!({}), Some(&session)); }
                        sessions.push(session);
                    }
                }
                Some("Target.detachedFromTarget") => { if let Some(s) = ev["params"]["sessionId"].as_str() { sessions.retain(|x| x != s); } }
                _ => {}
            },
        }
    };
    shared.listening.store(false, Ordering::SeqCst);
    shared.changed.notify_all();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phone_and_a_tablet_are_touch_screens_and_everything_else_is_the_browser_as_it_is() {
        for d in ["phone", "tablet"] {
            let e = emulation_for(d);
            assert!(e.touch_points > 0 && e.user_agent.contains("Mobile"), "{d}");
        }
        assert!(emulation_for("phone").user_agent.contains("iPhone") && emulation_for("tablet").user_agent.contains("iPad"));
        for d in ["laptop", "desktop", "full", ""] { assert_eq!(emulation_for(d), Emulation { user_agent: "", touch_points: 0 }, "{d}"); }
        let on = emulation_commands(&emulation_for("phone"));
        assert_eq!((on[0].0, on[0].1["enabled"].clone(), on[0].1["maxTouchPoints"].clone()), ("Emulation.setTouchEmulationEnabled", json!(true), json!(5)));
        assert_eq!(on[1].0, "Emulation.setUserAgentOverride");
        let off = emulation_commands(&emulation_for("desktop"));
        assert_eq!((off[0].1["enabled"].clone(), off[1].1["userAgent"].clone()), (json!(false), json!("")), "off clears both");
    }

    #[test]
    fn the_browsers_control_port_and_our_own_pages_are_recognised() {
        assert_eq!(parse_active_port("9222\n/devtools/browser/abc-123\n"), Some((9222, "/devtools/browser/abc-123".to_string())));
        assert_eq!(parse_active_port("0\n/x"), None);
        assert_eq!(parse_active_port("not a port\n/x"), None);
        assert_eq!(parse_active_port("9222"), None);
        assert!(is_shell("http://127.0.0.1:5000/tok/shell.html?device=phone", 5000, "tok"));
        assert!(!is_shell("http://127.0.0.1:5001/tok/shell.html", 5000, "tok") && !is_shell("http://127.0.0.1:5000/other/shell.html", 5000, "tok"));
    }

    #[test]
    fn asking_for_a_device_waits_for_the_browser_only_when_something_is_listening() {
        let s = Shared::new("");
        let t = Instant::now();
        assert!(!s.ask("phone", Duration::from_secs(5)), "nobody is listening, so it does not wait");
        assert!(t.elapsed() < Duration::from_millis(500));
        s.listening.store(true, Ordering::SeqCst);
        // A listener that sets it a moment later.
        let s2 = s.clone();
        let h = std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(150)); let (_, v) = s2.snapshot(); s2.done(v); });
        assert!(s.ask("tablet", Duration::from_secs(5)), "it waited until the browser had it");
        h.join().unwrap();
        assert!(!s.ask("laptop", Duration::from_millis(100)), "and gives up when it is not set in time");
        // Asking for what it already is does not make it wait for anything new.
        let (_, v) = s.snapshot();
        s.done(v);
        assert!(s.ask("laptop", Duration::from_millis(100)));
    }
}
