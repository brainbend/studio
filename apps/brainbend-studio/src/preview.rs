//! Preview in the browser: the published lesson, run by the real player, in the browser the person already uses.
//!
//! The lesson is served from this computer (`127.0.0.1`, a port and a secret path of its own), not opened as a file, so video and audio can be
//! sought and everything behaves as it does when published. Where the default browser can open a window with nothing but the page in it (the
//! Chrome family: Chrome, Edge, Brave, Chromium, Vivaldi, Opera, Arc) that is what opens, with a fresh profile of its own so no extensions or
//! sign-ins come with it. Any other browser (Firefox, Safari) opens a normal window, and so does one that will not start. While that window is
//! open, previewing again only updates it: the page asks the server whether the lesson has changed and reloads when it has.
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How a browser can be asked for a window with only the page in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// Takes `--app=URL`: a window with no address bar, tabs or toolbar.
    Chromium,
    /// Everything else: a normal window.
    Other,
}

/// A browser, as far as launching it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Browser {
    pub name: String,
    pub family: Family,
    /// The program to run (Windows and Linux) or the application's name for `open -a` (macOS).
    pub program: String,
}

// ---- finding the default browser --------------------------------------------------------------------------------

/// A browser by the identifier macOS gives its application.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn browser_for_bundle(id: &str) -> Option<Browser> {
    let (name, family) = match id.to_ascii_lowercase().as_str() {
        "com.google.chrome" => ("Google Chrome", Family::Chromium),
        "com.google.chrome.beta" => ("Google Chrome Beta", Family::Chromium),
        "com.google.chrome.canary" => ("Google Chrome Canary", Family::Chromium),
        "org.chromium.chromium" => ("Chromium", Family::Chromium),
        "com.microsoft.edgemac" => ("Microsoft Edge", Family::Chromium),
        "com.brave.browser" => ("Brave Browser", Family::Chromium),
        "com.brave.browser.beta" => ("Brave Browser Beta", Family::Chromium),
        "com.vivaldi.vivaldi" => ("Vivaldi", Family::Chromium),
        "com.operasoftware.opera" => ("Opera", Family::Chromium),
        "company.thebrowser.browser" => ("Arc", Family::Chromium),
        "org.mozilla.firefox" => ("Firefox", Family::Other),
        "org.mozilla.firefoxdeveloperedition" => ("Firefox Developer Edition", Family::Other),
        "com.apple.safari" => ("Safari", Family::Other),
        _ => return None,
    };
    Some(Browser { name: name.into(), family, program: name.into() })
}

/// The application that handles web addresses, from macOS's launch services settings as JSON.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn parse_macos_handler(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    v.get("LSHandlers")?.as_array()?.iter()
        .find(|h| h.get("LSHandlerURLScheme").and_then(|s| s.as_str()) == Some("https"))
        .and_then(|h| h.get("LSHandlerRoleAll").and_then(|s| s.as_str()).map(String::from))
}

/// A browser by the name of the program Windows registers for web addresses.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))] // read on Windows; its rules are tested everywhere
pub fn browser_for_progid(id: &str) -> Option<(&'static str, Family, &'static [&'static str])> {
    let id = id.to_ascii_lowercase();
    const CHROME: &[&str] = &["Google\\Chrome\\Application\\chrome.exe"];
    const EDGE: &[&str] = &["Microsoft\\Edge\\Application\\msedge.exe"];
    const BRAVE: &[&str] = &["BraveSoftware\\Brave-Browser\\Application\\brave.exe"];
    const VIVALDI: &[&str] = &["Vivaldi\\Application\\vivaldi.exe"];
    const OPERA: &[&str] = &["Opera\\opera.exe", "Programs\\Opera\\opera.exe"];
    const FIREFOX: &[&str] = &["Mozilla Firefox\\firefox.exe"];
    if id.starts_with("chromehtml") { Some(("Google Chrome", Family::Chromium, CHROME)) }
    else if id.starts_with("msedgehtm") || id.starts_with("appxq0fevzme2pys62n3e0fbqa7peapykr8v") { Some(("Microsoft Edge", Family::Chromium, EDGE)) }
    else if id.starts_with("bravehtml") { Some(("Brave", Family::Chromium, BRAVE)) }
    else if id.starts_with("vivaldihtm") { Some(("Vivaldi", Family::Chromium, VIVALDI)) }
    else if id.starts_with("operastable") || id.starts_with("operahtml") { Some(("Opera", Family::Chromium, OPERA)) }
    else if id.starts_with("firefoxurl") || id.starts_with("firefoxhtml") { Some(("Firefox", Family::Other, FIREFOX)) }
    else { None }
}

/// The program id in the output of `reg query ... /v ProgId`.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))] // read on Windows; its rules are tested everywhere
pub fn parse_reg_progid(out: &str) -> Option<String> {
    out.lines().find(|l| l.contains("ProgId")).and_then(|l| l.split_whitespace().last()).map(String::from)
}

/// A browser by its desktop file name on Linux: its name and the programs that start it, in the order to try them.
#[cfg_attr(not(all(unix, not(target_os = "macos"))), allow(dead_code))] // read on Linux; its rules are tested everywhere
pub fn browser_for_desktop(file: &str) -> Option<(&'static str, Family, &'static [&'static str])> {
    let f = file.trim().trim_end_matches(".desktop").to_ascii_lowercase();
    Some(match f.as_str() {
        "google-chrome" | "google-chrome-stable" => ("Google Chrome", Family::Chromium, &["google-chrome-stable", "google-chrome"]),
        "chromium" | "chromium-browser" => ("Chromium", Family::Chromium, &["chromium", "chromium-browser"]),
        "microsoft-edge" | "microsoft-edge-stable" => ("Microsoft Edge", Family::Chromium, &["microsoft-edge-stable", "microsoft-edge"]),
        "brave-browser" | "brave" => ("Brave", Family::Chromium, &["brave-browser", "brave"]),
        "vivaldi" | "vivaldi-stable" => ("Vivaldi", Family::Chromium, &["vivaldi-stable", "vivaldi"]),
        "opera" => ("Opera", Family::Chromium, &["opera"]),
        "firefox" | "firefox-esr" => ("Firefox", Family::Other, &["firefox", "firefox-esr"]),
        _ => return None,
    })
}

/// Whether `program` can be run from the places programs are looked for.
#[cfg_attr(not(all(unix, not(target_os = "macos"))), allow(dead_code))] // read on Linux; its rules are tested everywhere
fn on_path(program: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths).map(|d| d.join(program)).find(|p| p.is_file())
}

/// The browser web addresses open in, when it can be told.
#[cfg(target_os = "macos")]
pub fn default_browser() -> Option<Browser> {
    let home = std::env::var_os("HOME")?;
    let plist = Path::new(&home).join("Library/Preferences/com.apple.LaunchServices/com.apple.launchservices.secure.plist");
    let out = std::process::Command::new("plutil").args(["-convert", "json", "-o", "-"]).arg(plist).output().ok()?;
    let id = parse_macos_handler(&String::from_utf8_lossy(&out.stdout))?;
    browser_for_bundle(&id)
}

#[cfg(target_os = "windows")]
pub fn default_browser() -> Option<Browser> {
    let out = std::process::Command::new("reg").args(["query", r"HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice", "/v", "ProgId"]).output().ok()?;
    let id = parse_reg_progid(&String::from_utf8_lossy(&out.stdout))?;
    let (name, family, files) = browser_for_progid(&id)?;
    let roots: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"].iter().filter_map(|k| std::env::var_os(k)).map(PathBuf::from).collect();
    let exe = roots.iter().flat_map(|r| files.iter().map(move |f| r.join(f))).find(|p| p.is_file())?;
    Some(Browser { name: name.into(), family, program: exe.to_string_lossy().into_owned() })
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn default_browser() -> Option<Browser> {
    let out = std::process::Command::new("xdg-settings").args(["get", "default-web-browser"]).output().ok()?;
    let (name, family, programs) = browser_for_desktop(&String::from_utf8_lossy(&out.stdout))?;
    let exe = programs.iter().find_map(|p| on_path(p))?;
    Some(Browser { name: name.into(), family, program: exe.to_string_lossy().into_owned() })
}

// ---- the browsers that are installed -----------------------------------------------------------------------------

/// A browser Studio knows how to start, and where each system keeps it.
struct Known {
    name: &'static str,
    family: Family,
    /// macOS: the application's name, kept in /Applications or ~/Applications.
    mac: &'static str,
    /// Windows: the program, under Program Files, Program Files (x86) or the person's local application data.
    windows: &'static [&'static str],
    /// Linux: the program, anywhere a program is looked for.
    linux: &'static [&'static str],
}

const KNOWN: &[Known] = &[
    Known { name: "Google Chrome", family: Family::Chromium, mac: "Google Chrome", windows: &["Google\\Chrome\\Application\\chrome.exe"], linux: &["google-chrome-stable", "google-chrome"] },
    Known { name: "Microsoft Edge", family: Family::Chromium, mac: "Microsoft Edge", windows: &["Microsoft\\Edge\\Application\\msedge.exe"], linux: &["microsoft-edge-stable", "microsoft-edge"] },
    Known { name: "Brave", family: Family::Chromium, mac: "Brave Browser", windows: &["BraveSoftware\\Brave-Browser\\Application\\brave.exe"], linux: &["brave-browser", "brave"] },
    Known { name: "Chromium", family: Family::Chromium, mac: "Chromium", windows: &["Chromium\\Application\\chrome.exe"], linux: &["chromium", "chromium-browser"] },
    Known { name: "Vivaldi", family: Family::Chromium, mac: "Vivaldi", windows: &["Vivaldi\\Application\\vivaldi.exe"], linux: &["vivaldi-stable", "vivaldi"] },
    Known { name: "Opera", family: Family::Chromium, mac: "Opera", windows: &["Opera\\opera.exe", "Programs\\Opera\\opera.exe"], linux: &["opera"] },
    Known { name: "Arc", family: Family::Chromium, mac: "Arc", windows: &[], linux: &[] },
    Known { name: "Firefox", family: Family::Other, mac: "Firefox", windows: &["Mozilla Firefox\\firefox.exe"], linux: &["firefox", "firefox-esr"] },
    Known { name: "Safari", family: Family::Other, mac: "Safari", windows: &[], linux: &[] },
];

/// The browsers found, given a way to tell whether a place exists (so it can be tried without a computer that has them).
fn installed_with(exists: &dyn Fn(&Path) -> bool) -> Vec<Browser> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let win_roots: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect();
    let path_dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    KNOWN.iter().filter_map(|k| {
        let program = if cfg!(target_os = "macos") {
            let app = format!("{}.app", k.mac);
            let mut places = vec![PathBuf::from("/Applications").join(&app), PathBuf::from("/System/Cryptexes/App/System/Applications").join(&app)];
            if let Some(h) = &home { places.push(h.join("Applications").join(&app)); }
            places.iter().any(|p| exists(p)).then(|| k.mac.to_string())?
        } else if cfg!(target_os = "windows") {
            k.windows.iter().flat_map(|f| win_roots.iter().map(move |r| r.join(f))).find(|p| exists(p))?.to_string_lossy().into_owned()
        } else {
            k.linux.iter().flat_map(|b| path_dirs.iter().map(move |d| d.join(b))).find(|p| exists(p))?.to_string_lossy().into_owned()
        };
        Some(Browser { name: k.name.into(), family: k.family, program })
    }).collect()
}

/// The browsers installed on this computer, found once.
pub fn installed_browsers() -> &'static [Browser] {
    static FOUND: std::sync::OnceLock<Vec<Browser>> = std::sync::OnceLock::new();
    FOUND.get_or_init(|| installed_with(&|p| p.exists()))
}

/// The default browser, found once (finding it runs a program).
pub fn default_browser_cached() -> Option<&'static Browser> {
    static FOUND: std::sync::OnceLock<Option<Browser>> = std::sync::OnceLock::new();
    FOUND.get_or_init(default_browser).as_ref()
}

/// The browser to open: the one chosen by name when it is installed, else the default browser.
pub fn choose_browser(choice: &str, installed: &[Browser], default: Option<Browser>) -> Option<Browser> {
    if choice.is_empty() { return default; }
    installed.iter().find(|b| b.name == choice).cloned().or(default)
}

// ---- starting it -----------------------------------------------------------------------------------------------

/// What to run to open `url` in `browser` as a window with only the page in it, `size` wide and high, with a profile of its own at
/// `profile`. `None` when the browser has no such window: it is then opened the ordinary way.
pub fn app_window_command(browser: &Browser, url: &str, profile: &Path, size: (u32, u32), control: bool) -> Option<(String, Vec<String>)> {
    if browser.family != Family::Chromium { return None; }
    let mut flags = vec![
        format!("--app={url}"),
        format!("--user-data-dir={}", profile.display()),
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
        "--disable-extensions".into(),
        "--disable-sync".into(),
        "--disable-features=Translate".into(),
        format!("--window-size={},{}", size.0, size.1),
    ];
    // A control port of its own (chosen by the browser, reachable from this computer only), so the lesson's frame can be made to act like a phone.
    // Web pages cannot use it, but any program on this computer can for as long as the window is open: an accepted risk (#90), as the profile is
    // new and empty and such a program already runs with the person's own rights. A pipe (`--remote-debugging-pipe`) would close it to all but
    // Studio, but cannot pass through `open` on macOS and is hard to give the browser on Windows.
    if control { flags.push("--remote-debugging-port=0".into()); }
    if cfg!(target_os = "macos") {
        // A new copy of the application (`-n`), so a window of the browser the person is using is not what is asked.
        let mut args = vec!["-n".into(), "-a".into(), browser.program.clone(), "--args".into()];
        args.extend(flags);
        Some(("open".into(), args))
    } else {
        Some((browser.program.clone(), flags))
    }
}

/// What to run to open `url` in `browser` as an ordinary window.
pub fn normal_command(browser: &Browser, url: &str) -> (String, Vec<String>) {
    if cfg!(target_os = "macos") { ("open".into(), vec!["-a".into(), browser.program.clone(), url.into()]) } else { (browser.program.clone(), vec![url.into()]) }
}

fn system_opener() -> &'static str { if cfg!(target_os = "macos") { "open" } else if cfg!(target_os = "windows") { "explorer" } else { "xdg-open" } }

/// Opens `url` the ordinary way, in the default browser.
fn open_normally(url: &str) -> std::io::Result<()> { std::process::Command::new(system_opener()).arg(url).spawn().map(|_| ()) }

/// The browser a preview opens in: the one chosen, else the default.
pub fn browser_for(choice: &str) -> Option<Browser> { choose_browser(choice, installed_browsers(), default_browser_cached().cloned()) }

/// Opens `url` in the browser chosen (by name; empty for the default browser): as a window with only the page in it when `app_window` is on and
/// the browser has one (with a control port when `control` asks), otherwise as an ordinary window. Says what it did, and whether it opened
/// as an app window.
pub fn open_window(url: &str, size: (u32, u32), profile: &Path, choice: &str, app_window: bool, control: bool) -> (String, bool) {
    let browser = browser_for(choice);
    if let Some(b) = &browser {
        let app = if app_window { app_window_command(b, url, profile, size, control) } else { None };
        if let Some((program, args)) = app {
            let _ = std::fs::create_dir_all(profile);
            // A control port written by an earlier window is not this one's.
            let _ = std::fs::remove_file(profile.join("DevToolsActivePort"));
            if std::process::Command::new(&program).args(&args).spawn().is_ok() { return (format!("Preview opened in {} as an app window", b.name), true); }
        } else if choice.is_empty() && b.family == Family::Other {
            // The default browser, with no special window to ask for: the system opens it as it would any address.
            if open_normally(url).is_ok() { return (format!("Preview opened in {}", b.name), false); }
        } else {
            let (program, args) = normal_command(b, url);
            if std::process::Command::new(&program).args(&args).spawn().is_ok() { return (format!("Preview opened in {}", b.name), false); }
        }
    }
    match open_normally(url) {
        Ok(()) => ("Preview opened in your default browser".into(), false),
        Err(e) => (format!("Preview is ready at {url} but could not be opened: {e}"), false),
    }
}

// ---- device sizes ------------------------------------------------------------------------------------------------

/// The sizes a lesson can be looked at in: the key kept in the settings, the name, and the width and height of the screen.
pub const DEVICES: [(&str, &str, (u32, u32)); 4] = [("phone", "Phone", (390, 844)), ("tablet", "Tablet", (820, 1180)), ("laptop", "Laptop", (1366, 768)), ("desktop", "Desktop", (1920, 1080))];

/// The size of a device by its key, or `None` for the whole window (an empty or unknown key).
pub fn device_size(key: &str) -> Option<(u32, u32)> { DEVICES.iter().find(|d| d.0 == key).map(|d| d.2) }

/// The size of a Full Window preview, before the bar is added: always wider than it is tall, like a computer screen. A slide lesson follows its
/// slides' proportions but is never taller than a laptop screen allows (the player scales the slide to fit); a web lesson is a page, which
/// gets a wide window to be read in.
pub fn whole_window_size(is_web: bool, slide: (f32, f32)) -> (u32, u32) {
    if is_web { return (1280, 780); }
    let tall = (1280.0 * slide.1 / slide.0.max(1.0)).round();
    (1280, (tall.max(360.0) as u32 + 40).clamp(360, 780))
}

/// The size of the browser window to open: the screen of the device with the bar and the window's own edges around it, kept to what a screen
/// holds (the frame then scales to fit), or `whole` (with the bar added on top) when there is no device.
pub fn window_size(whole: (u32, u32), device: &str) -> (u32, u32) {
    match device_size(device) {
        Some((w, h)) => ((w + 56).clamp(520, 1500), (h + 44 + 28 + 40).clamp(480, 1000)),
        None => (whole.0, whole.1 + 44),
    }
}

/// The page that holds the lesson in a frame of a device's size, with a bar to change the device, turn it and fit it to the window. It is
/// the browser's own page with nothing of the lesson in it: the lesson is the frame, so it is the same lesson, and what a narrow window does
/// to its layout is what a narrow frame does.
const SHELL: &str = r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Preview</title>
<style>
:root{color-scheme:dark}
html,body{height:100%;margin:0;background:#1d2026;color:#e7e9ee;font:13px system-ui,-apple-system,"Segoe UI",sans-serif}
body{display:flex;flex-direction:column}
#bar{flex:none;height:44px;box-sizing:border-box;display:flex;align-items:center;gap:12px;padding:0 12px;background:#14171c;border-bottom:1px solid #2b3038}
#bar label{display:flex;align-items:center;gap:6px;color:#aab1bd}
select,button{font:inherit;color:#e7e9ee;background:#262b33;border:1px solid #3a414c;border-radius:6px;padding:5px 9px}
select:hover,button:hover:not(:disabled){background:#2f3540}
select:disabled,button:disabled{opacity:.45}
select:focus-visible,button:focus-visible{outline:2px solid #4c9bff;outline-offset:1px}
#orient{display:flex;border:1px solid #3a414c;border-radius:6px;overflow:hidden}
#orient button{display:flex;align-items:center;border:0;border-radius:0;padding:4px 10px}
#orient button+button{border-left:1px solid #3a414c}
#orient button[aria-pressed=true]{background:#2f6fd6;color:#fff}
#orient svg{width:16px;height:16px;fill:none;stroke:currentColor;stroke-width:1.6}
#size{margin-left:auto;font-variant-numeric:tabular-nums;color:#aab1bd}
#stage{flex:1;min-height:0;overflow:auto;display:flex;align-items:center;justify-content:center;padding:16px;box-sizing:border-box}
#holder{flex:none;position:relative}
#frame{display:block;border:0;background:#fff;border-radius:8px;box-shadow:0 8px 30px rgba(0,0,0,.45);transform-origin:top left}
body.full #stage{display:block;padding:0;overflow:hidden}
body.full #holder{width:100%;height:100%}
body.full #frame{width:100%;height:100%;border-radius:0;box-shadow:none;transform:none}
</style></head><body>
<div id="bar" role="toolbar" aria-label="Device size">
<label>Device <select id="dev"><option value="full">Full Window</option><option value="phone">Phone</option><option value="tablet">Tablet</option><option value="laptop">Laptop</option><option value="desktop">Desktop</option></select></label>
<div id="orient" role="group" aria-label="Orientation"><button id="port" type="button" aria-label="Portrait" title="Portrait" aria-pressed="false"><svg viewBox="0 0 16 16" aria-hidden="true"><rect x="4" y="1.5" width="8" height="13" rx="1.6"/></svg></button><button id="land" type="button" aria-label="Landscape" title="Landscape" aria-pressed="false"><svg viewBox="0 0 16 16" aria-hidden="true"><rect x="1.5" y="4" width="13" height="8" rx="1.6"/></svg></button></div>
<label>Zoom <select id="fit"><option value="fit">Fit</option><option value="100">100%</option></select></label>
<span id="size" aria-live="polite"></span>
</div>
<div id="stage"><div id="holder"><iframe id="frame" title="The lesson" allow="fullscreen; autoplay" allowfullscreen></iframe></div></div>
<script>
(function(){
var D=%DEVICES%;
// The way up each device was last turned to (l or p), kept in Studio's settings so the next preview starts that way too.
var R=%ORIENT%;
var q=new URLSearchParams(location.search);
var $=function(i){return document.getElementById(i)};
// A phone or a tablet starts upright and a laptop or a desktop on its side: which way a device is taller than wide.
function natural(dev){var d=D[dev];return d[0]>d[1]}
function start(dev){return R[dev]==='l'?true:R[dev]==='p'?false:natural(dev)}
function remember(){if(st.dev==='full')return;R[st.dev]=st.land?'l':'p';fetch('__orient?d='+encodeURIComponent(st.dev)+'&o='+R[st.dev],{cache:'no-store'}).catch(function(){})}
function dims(dev,land){var d=D[dev],a=Math.max(d[0],d[1]),b=Math.min(d[0],d[1]);return land?[a,b]:[b,a]}
// With emulation the lesson is served from the other name of this computer, so the browser gives its frame a process of its own that it can set apart.
var EMU=q.get('emulate')==='1';
var LESSON=EMU?'http://localhost:'+location.port+location.pathname.replace(/shell\.html$/,'index.html'):'index.html';
function tell(){return EMU?fetch('__device?d='+encodeURIComponent(st.dev),{cache:'no-store'}).catch(function(){}):Promise.resolve()}
var dev0=D[q.get('device')]?q.get('device'):'full';
var st={dev:dev0,land:q.get('o')==='l'?true:q.get('o')==='p'?false:(dev0==='full'?false:start(dev0)),fit:q.get('fit')==='100'?'100':'fit'};
function apply(){
  var full=st.dev==='full',f=$('frame'),h=$('holder'),s=$('stage');
  document.body.classList.toggle('full',full);
  $('dev').value=st.dev;$('fit').value=st.fit;$('fit').disabled=full;
  $('port').disabled=full;$('land').disabled=full;
  $('port').setAttribute('aria-pressed',String(!full&&!st.land));$('land').setAttribute('aria-pressed',String(!full&&st.land));
  if(full){$('size').textContent='';f.style.cssText='';h.style.cssText='';}
  else{
    var d=dims(st.dev,st.land),w=d[0],t=d[1];
    var k=st.fit==='fit'?Math.min(1,(s.clientWidth-32)/w,(s.clientHeight-32)/t):1;
    if(!(k>0))k=1;
    f.style.width=w+'px';f.style.height=t+'px';f.style.transform='scale('+k+')';
    h.style.width=Math.round(w*k)+'px';h.style.height=Math.round(t*k)+'px';
    $('size').textContent=w+' × '+t+(k<1?'  ·  '+Math.round(k*100)+'%':'');
  }
  try{history.replaceState(null,'','?device='+st.dev+(full?'':'&o='+(st.land?'l':'p'))+(st.fit==='100'?'&fit=100':''))}catch(e){}
}
$('dev').addEventListener('change',function(){st.dev=this.value;st.land=st.dev==='full'?false:start(st.dev);apply();if(EMU)tell().then(function(){try{$('frame').contentWindow.postMessage('bb-reload','*')}catch(e){}})});
$('fit').addEventListener('change',function(){st.fit=this.value;apply()});
$('port').addEventListener('click',function(){st.land=false;apply();remember()});
$('land').addEventListener('click',function(){st.land=true;apply();remember()});
addEventListener('resize',apply);
apply();
// The lesson loads once the browser has been told which device this is (so it starts as a phone, not as a computer that is then changed).
tell().then(function(){$('frame').src=LESSON});
// The window is closing (or reloading): Studio quits the browser it started for it unless the page comes straight back.
addEventListener('pagehide',function(){try{navigator.sendBeacon('__closed','')}catch(e){}});
})();
</script></body></html>"#;

/// The shell with the devices filled in.
fn shell_html() -> String {
    let devices = DEVICES.iter().map(|(k, _, (w, h))| format!("\"{k}\":[{w},{h}]")).collect::<Vec<_>>().join(",");
    let orient = remembered_orientations().iter().filter(|(k, _)| device_size(k).is_some()).map(|(k, land)| format!("\"{k}\":\"{}\"", if *land { 'l' } else { 'p' })).collect::<Vec<_>>().join(",");
    SHELL.replace("%DEVICES%", &format!("{{{devices}}}")).replace("%ORIENT%", &format!("{{{orient}}}"))
}

/// The setting that remembers which way up each device was turned: `tablet:l|phone:p`.
const ORIENT_KEY: &str = "preview_orientations";

/// Reads `tablet:l|phone:p` as (device, on its side).
fn parse_orientations(text: &str) -> Vec<(String, bool)> {
    text.split('|').filter_map(|part| {
        let (k, o) = part.split_once(':')?;
        match o { "l" => Some((k.to_string(), true)), "p" => Some((k.to_string(), false)), _ => None }
    }).collect()
}

fn format_orientations(all: &[(String, bool)]) -> String {
    all.iter().map(|(k, land)| format!("{k}:{}", if *land { 'l' } else { 'p' })).collect::<Vec<_>>().join("|")
}

/// What was remembered, in the setting.
fn remembered_orientations() -> Vec<(String, bool)> { crate::prefs::get_str(ORIENT_KEY).map(|t| parse_orientations(&t)).unwrap_or_default() }

/// The old list with `device` turned `land`ward or upright.
fn with_orientation(mut all: Vec<(String, bool)>, device: &str, land: bool) -> Vec<(String, bool)> {
    all.retain(|(k, _)| k != device);
    all.push((device.to_string(), land));
    all
}

/// Remembers that `device` was turned on its side (or upright), for the next preview.
fn remember_orientation(device: &str, land: bool) {
    if device_size(device).is_none() { return; }
    crate::prefs::set_str(ORIENT_KEY, &format_orientations(&with_orientation(remembered_orientations(), device, land)));
}

/// The value of `key` in the query of a request path (`__orient?d=tablet&o=l`).
fn query_value<'a>(rest: &'a str, key: &str) -> Option<&'a str> {
    let query = rest.split_once('?')?.1.split('#').next()?;
    query.split('&').find_map(|kv| kv.split_once('=').filter(|(k, _)| *k == key).map(|(_, v)| v))
}

// ---- the server ----------------------------------------------------------------------------------------------

fn now_ms() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0) }

/// The page, as it starts: it remembers where it was before a reload (the slide of a slide lesson, how far down a web lesson is) and goes back.
const HEAD: &str = "<script>(function(){try{var k='bb-preview-place',s=sessionStorage.getItem(k);if(s){var p=JSON.parse(s);sessionStorage.removeItem(k);if(typeof p.slide==='number')window.__bbPreviewSlide=p.slide;if(typeof p.y==='number'&&p.y>0)addEventListener('load',function(){setTimeout(function(){scrollTo(0,p.y)},60)})}}catch(e){}})()</script>";

/// The page reloads when the number the server gives it changes, saving its place first.
const RELOAD: &str = "<script>(function(){var v=null;function save(){try{var el=document.getElementById('stage'),n=el&&el.dataset?parseInt(el.dataset.slide,10):NaN;sessionStorage.setItem('bb-preview-place',JSON.stringify({slide:isNaN(n)?null:n,y:window.scrollY||0}))}catch(e){}}addEventListener('message',function(e){if(e.data==='bb-reload'&&e.origin==='http://127.0.0.1:'+location.port){save();location.reload()}});function t(){fetch('__version',{cache:'no-store'}).then(function(r){return r.text()}).then(function(x){if(v===null)v=x;else if(x!==v){save();location.reload()}}).catch(function(){}).then(function(){setTimeout(t,600)})}t()})()</script>";

/// How long since the page last asked, before the window is taken to be closed.
const ALIVE_MS: u64 = 3000;

pub struct Server {
    server: Arc<tiny_http::Server>,
    dir: Arc<Mutex<PathBuf>>,
    pub token: String,
    pub port: u16,
    version: Arc<AtomicU64>,
    seen: Arc<AtomicU64>,
    /// How many times the lesson's page has been asked for (a reload is one more); the tests read it.
    #[cfg_attr(not(test), allow(dead_code))]
    loads: Arc<AtomicU64>,
    /// The browser, window kind, device and emulation it was opened with: a different choice needs a window of its own.
    launch: Mutex<(String, bool, String, bool)>,
    /// Set when the lesson's frame is to act like the device (see `cdp`).
    emu: Option<Arc<crate::cdp::Shared>>,
    /// The profile of the browser Studio started for an app window: that browser is quit when the window closes.
    app: Arc<Mutex<Option<PathBuf>>>,
}

fn mime(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        Some("mp4" | "m4v") => "video/mp4",
        Some("webm") => "video/webm",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("ogg" | "oga") => "audio/ogg",
        Some("m4a") => "audio/mp4",
        Some("vtt") => "text/vtt",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("txt") => "text/plain; charset=utf-8",
        Some("xml") => "application/xml",
        Some("pdf") => "application/pdf",
        _ => "application/octet-stream",
    }
}

/// `%20` and the like in a path; `None` for a path that is not valid.
fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let h = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(h, 16).ok()?);
            i += 3;
        } else { out.push(b[i]); i += 1; }
    }
    String::from_utf8(out).ok()
}

/// The file a request path names inside `dir`, and never one outside it.
pub fn file_in(dir: &Path, rel: &str) -> Option<PathBuf> {
    let rel = percent_decode(rel.split(['?', '#']).next().unwrap_or(""))?;
    if rel.contains('\\') || rel.contains('\0') { return None; }
    let mut p = dir.to_path_buf();
    for part in rel.split('/').filter(|s| !s.is_empty()) {
        if part == ".." || part == "." || part.contains(':') { return None; }
        p.push(part);
    }
    let real = p.canonicalize().ok()?;
    let root = dir.canonicalize().ok()?;
    (real.starts_with(&root) && real.is_file()).then_some(real)
}

/// `bytes=a-b`, `bytes=a-` and `bytes=-n` as a start and an end (inclusive) within a file of `len` bytes.
pub fn parse_range(h: &str, len: u64) -> Option<(u64, u64)> {
    let spec = h.trim().strip_prefix("bytes=")?;
    if spec.contains(',') || len == 0 { return None; }
    let (a, b) = spec.split_once('-')?;
    let (start, end) = if a.is_empty() {
        let n: u64 = b.parse().ok()?;
        (len.saturating_sub(n), len - 1)
    } else {
        let s: u64 = a.parse().ok()?;
        (s, if b.is_empty() { len - 1 } else { b.parse::<u64>().ok()?.min(len - 1) })
    };
    (start <= end && start < len).then_some((start, end))
}

fn respond(rq: tiny_http::Request, status: u16, headers: Vec<(&str, String)>, body: Vec<u8>) {
    let mut r = tiny_http::Response::from_data(body).with_status_code(status);
    for (k, v) in headers { if let Ok(h) = tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()) { r.add_header(h); } }
    let _ = rq.respond(r);
}

impl Server {
    /// Starts serving the files of `dir` at an address of its own. `emu` is shared with whatever sets the browser's frame up as a device.
    pub fn start(dir: &Path, emu: Option<Arc<crate::cdp::Shared>>) -> std::io::Result<Server> {
        let server = Arc::new(tiny_http::Server::http("127.0.0.1:0").map_err(|e| std::io::Error::other(e.to_string()))?);
        let port = server.server_addr().to_ip().map(|a| a.port()).unwrap_or(0);
        // A secret part of every address, from the system's secure random source, so only the window Studio opens finds the lesson.
        let token = brainbend_mcp::new_token().map_err(std::io::Error::other)?;
        let (version, seen, loads) = (Arc::new(AtomicU64::new(1)), Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0)));
        let dir = Arc::new(Mutex::new(dir.to_path_buf()));
        let app: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));
        let shells = Arc::new(AtomicU64::new(0));
        let (srv, d, t, v, s, l, e, a) = (server.clone(), dir.clone(), token.clone(), version.clone(), seen.clone(), loads.clone(), emu.clone(), app.clone());
        std::thread::spawn(move || {
            for rq in srv.incoming_requests() {
                let (d, t, v, s, l, e, a, sh) = (d.clone(), t.clone(), v.clone(), s.clone(), l.clone(), e.clone(), a.clone(), shells.clone());
                std::thread::spawn(move || { let now = d.lock().unwrap_or_else(|x| x.into_inner()).clone(); handle(rq, port, &now, &t, &v, &s, &l, &e, &Window { app: a, shells: sh }) });
            }
        });
        Ok(Server { server, dir, token, port, version, seen, loads, launch: Mutex::new((String::new(), true, String::new(), false)), emu, app })
    }

    #[cfg(test)]
    pub fn url(&self) -> String { format!("http://127.0.0.1:{}/{}/index.html", self.port, self.token) }

    /// The address to open: the page with the device bar, holding the lesson in a frame of the device's size (or filling the window for no device).
    pub fn url_for(&self, device: &str, emulate: bool) -> String {
        let device = if device_size(device).is_some() { device } else { "full" };
        format!("http://127.0.0.1:{}/{}/shell.html?device={device}{}", self.port, self.token, if emulate { "&emulate=1" } else { "" })
    }

    /// The lesson in the folder has changed: a page that is open reloads.
    pub fn changed(&self) { self.version.fetch_add(1, Ordering::SeqCst); }

    /// Whether a page of this server has asked in the last moments, so a window is open.
    pub fn window_open(&self) -> bool { now_ms().saturating_sub(self.seen.load(Ordering::SeqCst)) < ALIVE_MS }

    /// The folder being served now.
    #[cfg(test)]
    pub fn dir(&self) -> PathBuf { self.dir.lock().unwrap_or_else(|e| e.into_inner()).clone() }

    /// Serves a new folder from now on (a lesson written whole beside the old one, so a page never reads half of each).
    pub fn serve(&self, dir: &Path) { *self.dir.lock().unwrap_or_else(|e| e.into_inner()) = dir.to_path_buf(); }

    pub fn stop(&self) {
        if let Some(e) = &self.emu { e.stop.store(true, Ordering::SeqCst); e.changed.notify_all(); }
        self.server.unblock();
    }

    #[cfg(test)]
    pub fn page_loads(&self) -> u64 { self.loads.load(Ordering::SeqCst) }
}

/// The app window's browser, and how many times its page (the shell) has been asked for: a reload asks again, a closed window does not.
struct Window { app: Arc<Mutex<Option<PathBuf>>>, shells: Arc<AtomicU64> }

/// How long after the page says it is going away it must come back to count as a reload rather than a closed window.
const CLOSE_GRACE: Duration = Duration::from_millis(2000);

#[allow(clippy::too_many_arguments)]
fn handle(rq: tiny_http::Request, port: u16, dir: &Path, token: &str, version: &AtomicU64, seen: &AtomicU64, loads: &AtomicU64, emu: &Option<Arc<crate::cdp::Shared>>, win: &Window) {
    // Only requests addressed to this computer: a web page that points a name of its own at 127.0.0.1 sends that name.
    let host = rq.headers().iter().find(|h| h.field.equiv("Host")).map(|h| h.value.as_str().to_string());
    if !host.is_some_and(|h| brainbend_mcp::local_host(&h, port)) { return respond(rq, 403, vec![], b"Forbidden".to_vec()); }
    let url = rq.url().to_string();
    let prefix = format!("/{token}/");
    let Some(rest) = url.strip_prefix(&prefix) else { return respond(rq, 404, vec![], b"Not found".to_vec()) };
    let no_store = ("Cache-Control", "no-store".to_string());
    let path_part = rest.split(['?', '#']).next().unwrap_or("");
    if path_part == "__version" {
        seen.store(now_ms(), Ordering::SeqCst);
        return respond(rq, 200, vec![no_store, ("Content-Type", "text/plain".into())], version.load(Ordering::SeqCst).to_string().into_bytes());
    }
    // The page says which device its frame is, and waits until the browser has been set up as that device (or a moment passes).
    if path_part == "__device" {
        let device = rest.split_once("d=").map(|(_, d)| d.split('&').next().unwrap_or("")).unwrap_or("");
        let device = if device_size(device).is_some() { device } else { "full" };
        let set = emu.as_ref().is_some_and(|e| e.ask(device, Duration::from_millis(3000)));
        return respond(rq, 200, vec![no_store, ("Content-Type", "text/plain".into())], if set { b"set".to_vec() } else { b"not set".to_vec() });
    }
    // The page says it turned the device on its side or upright: it is remembered for the next preview.
    if path_part == "__orient" {
        if let (Some(d), Some(o)) = (query_value(rest, "d"), query_value(rest, "o")) { remember_orientation(d, o == "l"); }
        return respond(rq, 200, vec![no_store, ("Content-Type", "text/plain".into())], b"ok".to_vec());
    }
    // The window is closing or reloading: when the page has not come back a moment later, the browser Studio started for it is quit.
    if path_part == "__closed" {
        respond(rq, 204, vec![no_store], Vec::new());
        let before = win.shells.load(Ordering::SeqCst);
        std::thread::sleep(CLOSE_GRACE);
        if win.shells.load(Ordering::SeqCst) == before {
            if let Some(profile) = win.app.lock().unwrap_or_else(|e| e.into_inner()).take() { quit_browser(&profile); }
        }
        return;
    }
    if path_part == "shell.html" { win.shells.fetch_add(1, Ordering::SeqCst); return respond(rq, 200, vec![no_store, ("Content-Type", "text/html; charset=utf-8".into())], shell_html().into_bytes()); }
    let rel = if path_part.is_empty() { "index.html" } else { path_part };
    let Some(file) = file_in(dir, rel) else { return respond(rq, 404, vec![no_store], b"Not found".to_vec()) };
    let Ok(mut f) = std::fs::File::open(&file) else { return respond(rq, 404, vec![no_store], b"Not found".to_vec()) };
    let mut bytes = Vec::new();
    if f.read_to_end(&mut bytes).is_err() { return respond(rq, 500, vec![no_store], b"Could not read".to_vec()); }
    let kind = mime(&file);
    // The lesson's own page gets the small script that reloads it; nothing else is touched.
    if file.file_name().is_some_and(|n| n == "index.html") && file.parent().and_then(|p| p.canonicalize().ok()) == dir.canonicalize().ok() {
        loads.fetch_add(1, Ordering::SeqCst);
        let mut html = String::from_utf8_lossy(&bytes).into_owned();
        match html.rfind("</body>") { Some(i) => html.insert_str(i, RELOAD), None => html.push_str(RELOAD) }
        match html.find("<head>") { Some(i) => html.insert_str(i + 6, HEAD), None => html.insert_str(0, HEAD) }
        return respond(rq, 200, vec![no_store, ("Content-Type", kind.into())], html.into_bytes());
    }
    let range = rq.headers().iter().find(|h| h.field.equiv("Range")).and_then(|h| parse_range(h.value.as_str(), bytes.len() as u64));
    match range {
        Some((a, b)) => {
            let part = bytes[a as usize..=b as usize].to_vec();
            respond(rq, 206, vec![no_store, ("Content-Type", kind.into()), ("Accept-Ranges", "bytes".into()), ("Content-Range", format!("bytes {a}-{b}/{}", bytes.len()))], part)
        }
        None => respond(rq, 200, vec![no_store, ("Content-Type", kind.into()), ("Accept-Ranges", "bytes".into())], bytes),
    }
}

// ---- previewing --------------------------------------------------------------------------------------------------

static CURRENT: Mutex<Option<Server>> = Mutex::new(None);
static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A new, empty folder to write a lesson into. The few before it are kept (a page may still be reading one); the older ones are removed.
pub fn next_dir() -> PathBuf {
    let root = std::env::temp_dir().join(format!("brainbend-preview-{}", std::process::id()));
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    if n >= 3 { let _ = std::fs::remove_dir_all(root.join(format!("{}", n - 3))); }
    let dir = root.join(format!("{n}"));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// A profile folder for a browser window of its own (so its flags are always the ones asked for, and nothing a window left behind is in it).
/// The few before it are kept; the older ones are removed.
pub fn next_profile() -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let base = std::env::temp_dir();
    if n >= 3 { let _ = std::fs::remove_dir_all(base.join(format!("brainbend-preview-profile-{}-{}", std::process::id(), n - 3))); }
    base.join(format!("brainbend-preview-profile-{}-{n}", std::process::id()))
}

/// Whether a preview window is open: a page of it has asked the server for updates lately.
pub fn window_open() -> bool { CURRENT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.window_open()) }

/// Puts the lesson now in `dir` in front of the window that is open. False when no window is.
pub fn update(dir: &Path) -> bool {
    let cur = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
    match cur.as_ref() {
        Some(s) if s.window_open() => { s.serve(dir); s.changed(); true }
        _ => false,
    }
}

/// The same, but only when the window that is open was opened the way the choices ask for now.
fn update_same_window(dir: &Path, choice: &str, app_window: bool, device: &str, emulate: bool) -> bool {
    let same = CURRENT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| *s.launch.lock().unwrap_or_else(|e| e.into_inner()) == (choice.to_string(), app_window, device.to_string(), emulate));
    same && update(dir)
}

/// Shows the lesson now in `dir`: updates the window that is open, or opens a new one in the browser chosen. With `emulate`, a browser of the
/// Chrome family (opened as an app window) makes the frame of a phone or a tablet act like one. Says what it did.
pub fn show(dir: &Path, size: (u32, u32), choice: &str, app_window: bool, device: &str, emulate: bool) -> String {
    if update_same_window(dir, choice, app_window, device, emulate) { return "Preview updated".into(); }
    let mut cur = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
    // A window to open: a server of its own, so that what the page saved last time (its place, its answers) is not there.
    if let Some(old) = cur.take() { old.stop(); }
    let can_emulate = emulate && app_window && browser_for(choice).is_some_and(|b| b.family == Family::Chromium);
    let shared = can_emulate.then(|| crate::cdp::Shared::new(device));
    let server = match Server::start(dir, shared.clone()) {
        Ok(s) => s,
        Err(e) => return format!("Preview could not start: {e}"),
    };
    *server.launch.lock().unwrap_or_else(|e| e.into_inner()) = (choice.to_string(), app_window, device.to_string(), emulate);
    let profile = next_profile();
    let (mut msg, as_app) = open_window(&server.url_for(device, can_emulate), window_size(size, device), &profile, choice, app_window, can_emulate);
    if as_app { *server.app.lock().unwrap_or_else(|e| e.into_inner()) = Some(profile.clone()); }
    if let (Some(shared), true) = (shared, as_app) {
        let (port, token) = (server.port, server.token.clone());
        std::thread::spawn(move || { let _ = crate::cdp::run(&profile, port, &token, shared); });
        if device_size(device).is_some() && emulate_matters(device) { msg.push_str(", acting like a touch device"); }
    }
    *cur = Some(server);
    msg
}

/// Quits the browser started with the profile `profile`. On macOS a browser stays open with no window (in the Dock) once its last window is
/// closed, so the copy Studio started for an app window is ended here; elsewhere it ends by itself with its last window. Only the browser's
/// main process is asked (its helpers carry `--type=`), and only one started with this profile, never the person's own browser.
pub fn quit_browser(profile: &Path) {
    if !cfg!(target_os = "macos") { return; }
    let flag = format!("--user-data-dir={}", profile.display());
    let Ok(out) = std::process::Command::new("ps").args(["-axww", "-o", "pid=,command="]).output() else { return };
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if let Some(pid) = main_process_of(line, &flag) { let _ = std::process::Command::new("kill").args(["-TERM", &pid.to_string()]).status(); }
    }
}

/// The process id on a `ps` line, when that process is a browser's main process started with `flag` (its exact `--user-data-dir=`).
fn main_process_of(line: &str, flag: &str) -> Option<u32> {
    let (pid, command) = line.trim_start().split_once(' ')?;
    let has_flag = command.split(' ').any(|a| a == flag);
    (has_flag && !command.contains(" --type=")).then(|| pid.parse().ok()).flatten()
}

/// Whether a device is one the browser is made to act like (a phone or a tablet).
fn emulate_matters(device: &str) -> bool { crate::cdp::emulation_for(device).touch_points > 0 }

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests that open real windows share the one server and one profile, so they take turns.
    static ONE_WINDOW_AT_A_TIME: Mutex<()> = Mutex::new(());

    #[test]
    fn only_the_main_process_of_the_browser_with_this_profile_is_quit() {
        let flag = "--user-data-dir=/tmp/brainbend-preview-profile-1-0";
        assert_eq!(main_process_of(" 4211 /Applications/Brave Browser.app/Contents/MacOS/Brave Browser --app=http://x --user-data-dir=/tmp/brainbend-preview-profile-1-0 --no-first-run", flag), Some(4211));
        assert_eq!(main_process_of("4212 /Applications/Brave Browser.app/Contents/Frameworks/Helper --type=renderer --user-data-dir=/tmp/brainbend-preview-profile-1-0", flag), None);
        assert_eq!(main_process_of("4213 /Applications/Brave Browser.app/Contents/MacOS/Brave Browser --user-data-dir=/tmp/brainbend-preview-profile-1-01", flag), None);
        assert_eq!(main_process_of("300 /Applications/Brave Browser.app/Contents/MacOS/Brave Browser", flag), None);
    }

    #[test]
    fn the_chrome_family_gets_an_app_window_and_the_rest_do_not() {
        let chrome = browser_for_bundle("com.google.Chrome").unwrap();
        assert_eq!((chrome.family, chrome.name.as_str()), (Family::Chromium, "Google Chrome"));
        for id in ["com.microsoft.edgemac", "com.brave.Browser", "org.chromium.Chromium", "com.vivaldi.vivaldi", "company.thebrowser.Browser"] {
            assert_eq!(browser_for_bundle(id).unwrap().family, Family::Chromium, "{id}");
        }
        assert_eq!(browser_for_bundle("org.mozilla.firefox").unwrap().family, Family::Other);
        assert_eq!(browser_for_bundle("com.apple.Safari").unwrap().family, Family::Other);
        assert!(browser_for_bundle("com.example.unknown").is_none());
        let (program, args) = app_window_command(&chrome, "http://127.0.0.1:1/x/index.html", Path::new("/tmp/prof"), (1280, 760), false).unwrap();
        assert!(args.contains(&"--app=http://127.0.0.1:1/x/index.html".to_string()) && args.contains(&"--window-size=1280,760".to_string()));
        assert!(args.contains(&"--user-data-dir=/tmp/prof".to_string()) && args.contains(&"--disable-extensions".to_string()));
        if cfg!(target_os = "macos") { assert_eq!(program, "open"); assert_eq!(&args[..4], ["-n", "-a", "Google Chrome", "--args"]); } else { assert_eq!(program, "Google Chrome"); }
        let firefox = browser_for_bundle("org.mozilla.firefox").unwrap();
        assert!(app_window_command(&firefox, "http://x", Path::new("/p"), (1, 1), false).is_none(), "Firefox opens normally");
    }

    #[test]
    fn the_default_browser_is_read_from_what_each_system_says() {
        let json = r#"{"LSHandlers":[{"LSHandlerContentType":"public.html","LSHandlerRoleAll":"com.apple.safari"},{"LSHandlerRoleAll":"com.google.chrome","LSHandlerURLScheme":"https"},{"LSHandlerRoleAll":"com.google.chrome","LSHandlerURLScheme":"http"}]}"#;
        assert_eq!(parse_macos_handler(json).as_deref(), Some("com.google.chrome"));
        assert_eq!(parse_macos_handler(r#"{"LSHandlers":[]}"#), None);
        let reg = "\r\nHKEY_CURRENT_USER\\Software\\...\\UserChoice\r\n    ProgId    REG_SZ    MSEdgeHTM\r\n";
        assert_eq!(parse_reg_progid(reg).as_deref(), Some("MSEdgeHTM"));
        assert_eq!(browser_for_progid("MSEdgeHTM").unwrap().1, Family::Chromium);
        assert_eq!(browser_for_progid("ChromeHTML").unwrap().0, "Google Chrome");
        assert_eq!(browser_for_progid("FirefoxURL-308046B0AF4A39CB").unwrap().1, Family::Other);
        assert!(browser_for_progid("SomethingElse").is_none());
        assert_eq!(browser_for_desktop("google-chrome.desktop\n").unwrap().1, Family::Chromium);
        assert_eq!(browser_for_desktop("firefox.desktop").unwrap().1, Family::Other);
        assert!(browser_for_desktop("epiphany.desktop").is_none());
    }

    #[test]
    fn a_request_names_a_file_inside_the_folder_and_nowhere_else() {
        let dir = std::env::temp_dir().join(format!("bb-preview-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("assets")).unwrap();
        std::fs::write(dir.join("index.html"), "<html><body>hi</body></html>").unwrap();
        std::fs::write(dir.join("assets/a b.txt"), "x").unwrap();
        std::fs::write(dir.parent().unwrap().join(format!("bb-secret-{}", std::process::id())), "secret").unwrap();
        assert!(file_in(&dir, "index.html").is_some());
        assert!(file_in(&dir, "assets/a%20b.txt").is_some(), "a space is read");
        assert!(file_in(&dir, "../bb-secret").is_none());
        assert!(file_in(&dir, "assets/../../x").is_none());
        assert!(file_in(&dir, "%2e%2e/x").is_none());
        assert!(file_in(&dir, "..\\x").is_none());
        assert!(file_in(&dir, "C:/Windows/win.ini").is_none());
        assert!(file_in(&dir, "missing.html").is_none());
        assert!(file_in(&dir, "assets").is_none(), "a folder is not a file");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ranges_are_read_the_way_a_browser_asks_for_them() {
        assert_eq!(parse_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_range("bytes=500-", 1000), Some((500, 999)));
        assert_eq!(parse_range("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=900-5000", 1000), Some((900, 999)), "past the end is the end");
        assert_eq!(parse_range("bytes=1000-", 1000), None);
        assert_eq!(parse_range("bytes=0-1,5-6", 1000), None);
        assert_eq!(parse_range("items=0-1", 1000), None);
    }

    #[test]
    fn the_server_serves_the_lesson_with_a_reload_script_ranges_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("bb-preview-srv-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<html><body>hello</body></html>").unwrap();
        std::fs::write(dir.join("clip.mp4"), (0..=255u8).collect::<Vec<u8>>()).unwrap();
        let s = Server::start(&dir, None).unwrap();
        let base = format!("http://127.0.0.1:{}/{}", s.port, s.token);
        let get = |path: &str| ureq::get(&format!("{base}/{path}")).config().http_status_as_error(false).build().call();
        // The page, with the script that reloads it.
        let mut r = get("index.html").unwrap();
        assert_eq!(r.status().as_u16(), 200);
        assert!(r.headers().get("content-type").unwrap().to_str().unwrap().starts_with("text/html"));
        let body = r.body_mut().read_to_string().unwrap();
        assert!(body.contains("hello") && body.contains("__version") && body.find("<script>").unwrap() < body.find("</body>").unwrap());
        // A file, whole and by range (what a video needs to seek).
        assert_eq!(get("clip.mp4").unwrap().body_mut().read_to_vec().unwrap().len(), 256);
        let r = ureq::get(&format!("{base}/clip.mp4")).header("Range", "bytes=10-19").call().unwrap();
        assert_eq!(r.status().as_u16(), 206);
        assert_eq!(r.headers().get("content-range").unwrap().to_str().unwrap(), "bytes 10-19/256");
        assert_eq!(r.into_body().read_to_vec().unwrap(), (10..=19u8).collect::<Vec<u8>>());
        // Wrong secret, outside the folder and missing all say not found.
        let wrong = ureq::get(&format!("http://127.0.0.1:{}/not-the-token/index.html", s.port)).config().http_status_as_error(false).build().call().unwrap();
        assert_eq!(wrong.status().as_u16(), 404);
        assert!(s.token.len() == 64 && s.token.chars().all(|c| c.is_ascii_hexdigit()), "the secret is 32 random bytes");
        assert_ne!(Server::start(&dir, None).unwrap().token, s.token, "each server has its own secret");
        // A request addressed to another name (a page pointing its own name at this computer) is refused, even with the secret.
        let raw = |host: &str| {
            use std::io::{Read, Write};
            let mut c = std::net::TcpStream::connect(("127.0.0.1", s.port)).unwrap();
            write!(c, "GET /{}/index.html HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n", s.token).unwrap();
            let mut out = String::new();
            c.read_to_string(&mut out).unwrap();
            out.split(' ').nth(1).unwrap_or("").to_string()
        };
        assert_eq!(raw("evil.example"), "403");
        assert_eq!(raw(&format!("evil.example:{}", s.port)), "403");
        assert_eq!(raw(&format!("localhost:{}", s.port)), "200");
        assert_eq!(get("..%2f..%2fetc/passwd").unwrap().status().as_u16(), 404);
        assert_eq!(get("nope.js").unwrap().status().as_u16(), 404);
        // The version moves when the lesson changes, and asking for it is what says a window is open.
        assert!(!s.window_open());
        let v1 = get("__version").unwrap().body_mut().read_to_string().unwrap();
        assert!(s.window_open(), "a page asked");
        s.changed();
        let v2 = get("__version").unwrap().body_mut().read_to_string().unwrap();
        assert_ne!(v1, v2);
        s.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Opens a real window in the default browser, and waits for the page to ask the server for updates (which shows it loaded and ran).
    #[test]
    #[ignore = "opens a browser window"]
    fn a_real_window_opens_and_its_page_runs() {
        let _turn = ONE_WINDOW_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("bb-preview-real-{}", std::process::id()));
        let mut p = brainbend_doc::Project::new("Preview check");
        p.sanitize();
        brainbend_publish_html::export(&p, &dir).unwrap();
        eprintln!("default browser: {:?}", default_browser());
        let said = show(&dir, (1280, 760), "", true, "", false);
        eprintln!("{said}");
        let mut opened = false;
        for _ in 0..60 {
            if CURRENT.lock().unwrap().as_ref().is_some_and(|s| s.window_open()) { opened = true; break; }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        assert!(opened, "the page never asked the server for its version: {said}");
        // Previewing again with the window open only updates it, and the page loads again (a reload).
        let loads = || CURRENT.lock().unwrap().as_ref().map(|s| s.page_loads()).unwrap_or(0);
        let before = loads();
        let mut p2 = p.clone();
        p2.name = "Preview check, edited".into();
        let dir2 = next_dir();
        brainbend_publish_html::export(&p2, &dir2).unwrap();
        assert_eq!(show(&dir2, (1280, 760), "", true, "", false), "Preview updated");
        let mut reloaded = false;
        for _ in 0..40 { if loads() > before { reloaded = true; break; } std::thread::sleep(std::time::Duration::from_millis(250)); }
        assert!(reloaded, "the open window did not reload after the update");
        // Held open for a moment when asked, so the window can be looked at.
        if std::env::var_os("BRAINBEND_HOLD_PREVIEW").is_some() { std::thread::sleep(std::time::Duration::from_secs(8)); }
        if let Some(s) = CURRENT.lock().unwrap().as_ref() { s.stop(); }
        close_this_runs_windows(false);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn serving_a_new_folder_changes_what_is_shown_and_the_page_keeps_its_place_across_the_reload() {
        let root = std::env::temp_dir().join(format!("bb-preview-swap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (a, b) = (root.join("a"), root.join("b"));
        for (d, t) in [(&a, "first"), (&b, "second")] { std::fs::create_dir_all(d).unwrap(); std::fs::write(d.join("index.html"), format!("<html><head></head><body>{t}</body></html>")).unwrap(); }
        let s = Server::start(&a, None).unwrap();
        let page = || ureq::get(&s.url()).call().unwrap().body_mut().read_to_string().unwrap();
        let first = page();
        assert!(first.contains("first") && !first.contains("second"));
        // The head script comes first (it sets where the player starts) and the reload script last (it saves the place).
        assert!(first.find("bb-preview-place").unwrap() < first.find("first").unwrap());
        assert!(first.contains("dataset.slide") && first.contains("sessionStorage.setItem"));
        s.serve(&b);
        s.changed();
        assert!(page().contains("second"));
        assert_eq!(s.dir(), b);
        s.stop();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn each_new_folder_is_empty_and_only_the_last_few_are_kept() {
        let first = next_dir();
        std::fs::write(first.join("old.txt"), "x").unwrap();
        let mut last = first.clone();
        for _ in 0..4 { last = next_dir(); }
        assert!(std::fs::read_dir(&last).unwrap().next().is_none(), "a new folder is empty");
        assert!(!first.exists(), "an old one is removed");
        assert!(last.exists());
        let _ = std::fs::remove_dir_all(last.parent().unwrap());
    }

    #[test]
    fn the_installed_browsers_are_those_whose_places_exist_and_a_choice_falls_back_to_the_default() {
        assert!(installed_with(&|_| false).is_empty());
        let all = installed_with(&|_| true);
        assert!(all.iter().any(|b| b.family == Family::Chromium) && all.iter().any(|b| b.family == Family::Other));
        assert!(all.windows(2).all(|w| w[0].name != w[1].name), "each once");
        // Only Firefox's place exists: only Firefox is found.
        let only_firefox = installed_with(&|p| p.to_string_lossy().to_lowercase().contains("firefox"));
        assert_eq!(only_firefox.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["Firefox"]);
        let chrome = Browser { name: "Google Chrome".into(), family: Family::Chromium, program: "Google Chrome".into() };
        let firefox = Browser { name: "Firefox".into(), family: Family::Other, program: "Firefox".into() };
        let installed = vec![chrome.clone(), firefox.clone()];
        assert_eq!(choose_browser("", &installed, Some(firefox.clone())), Some(firefox.clone()), "no choice: the default");
        assert_eq!(choose_browser("Google Chrome", &installed, Some(firefox.clone())), Some(chrome), "the one chosen");
        assert_eq!(choose_browser("Brave", &installed, Some(firefox.clone())), Some(firefox), "one that is gone: the default");
        let (program, args) = normal_command(&Browser { name: "Safari".into(), family: Family::Other, program: "Safari".into() }, "http://x/");
        if cfg!(target_os = "macos") { assert_eq!((program.as_str(), args), ("open", vec!["-a".to_string(), "Safari".into(), "http://x/".into()])); } else { assert_eq!(args, ["http://x/"]); }
    }

    /// Lists the browsers found here, and opens a window in two of them by name (app windows, closed again afterwards).
    #[test]
    #[ignore = "opens browser windows"]
    fn real_browsers_are_found_and_each_opens_when_chosen() {
        let _turn = ONE_WINDOW_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let names: Vec<&str> = installed_browsers().iter().map(|b| b.name.as_str()).collect();
        eprintln!("installed: {names:?}");
        assert!(!names.is_empty());
        for choice in ["Google Chrome", "Microsoft Edge"] {
            if !names.contains(&choice) { continue; }
            let dir = next_dir();
            let mut p = brainbend_doc::Project::new("Choice check");
            p.sanitize();
            brainbend_publish_html::export(&p, &dir).unwrap();
            let said = show(&dir, (1100, 700), choice, true, "", false);
            eprintln!("{choice}: {said}");
            assert!(said.contains(choice), "{said}");
            let mut opened = false;
            for _ in 0..60 { if window_open() { opened = true; break; } std::thread::sleep(std::time::Duration::from_millis(500)); }
            assert!(opened, "{choice}: the page never asked the server for its version");
            if let Some(s) = CURRENT.lock().unwrap().as_ref() { s.stop(); }
            close_this_runs_windows(false);
            std::thread::sleep(std::time::Duration::from_secs(2));
            *CURRENT.lock().unwrap() = None;
        }
    }

    #[test]
    fn the_way_each_device_was_turned_is_kept_as_a_short_list_and_read_back() {
        assert_eq!(parse_orientations("tablet:l|phone:p"), vec![("tablet".to_string(), true), ("phone".to_string(), false)]);
        assert_eq!(parse_orientations(""), vec![]);
        assert_eq!(parse_orientations("tablet:x|nonsense|laptop:p"), vec![("laptop".to_string(), false)], "what is not understood is left out");
        let all = with_orientation(vec![("tablet".into(), false), ("phone".into(), false)], "tablet", true);
        assert_eq!(format_orientations(&all), "phone:p|tablet:l", "a device has one entry, the newest");
        assert_eq!(parse_orientations(&format_orientations(&all)), all);
        assert_eq!(query_value("__orient?d=tablet&o=l", "o"), Some("l"));
        assert_eq!(query_value("__orient?d=tablet&o=l", "d"), Some("tablet"));
        assert_eq!(query_value("__orient", "d"), None);
        assert_eq!(query_value("__orient?d=tablet", "o"), None);
    }

    #[test]
    fn the_server_gives_a_page_that_holds_the_lesson_in_a_frame_of_the_devices_size() {
        let dir = std::env::temp_dir().join(format!("bb-preview-shell-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<html><body>lesson</body></html>").unwrap();
        let s = Server::start(&dir, None).unwrap();
        assert!(s.url_for("", false).ends_with("/shell.html?device=full") && s.url_for("nonsense", false).ends_with("/shell.html?device=full"), "no device: the whole window, still with the bar");
        let phone = s.url_for("phone", false);
        assert!(phone.contains("/shell.html?device=phone"));
        let base = phone.split("/shell.html").next().unwrap().to_string();
        let page = ureq::get(&format!("{base}/shell.html")).call().unwrap().body_mut().read_to_string().unwrap();
        assert!(page.contains("<iframe id=\"frame\""), "the lesson is the frame");
        assert!(page.contains("$('frame').src=LESSON") && page.contains("'index.html'"), "which loads the lesson once the device is known");
        assert!(page.contains("__device?d=") && page.contains("bb-reload") && page.contains("emulate"), "and asks the server to set the device up when it changes");
        for (key, label, (w, h)) in DEVICES { assert!(page.contains(&format!("\"{key}\":[{w},{h}]")) && page.contains(label), "{label}"); }
        assert!(page.contains("Full Window") && page.contains("Zoom") && !page.contains("%DEVICES%") && !page.contains("%ORIENT%"));
        assert!(page.contains("__orient?d=") && page.contains("function start(dev)"), "the bar reports which way a device is turned, and starts a device the way it was last");
        let reply = ureq::get(&format!("{base}/__orient?d=tablet&o=l")).call().unwrap().body_mut().read_to_string().unwrap();
        assert_eq!(reply, "ok");
        assert!(page.contains("aria-label=\"Portrait\"") && page.contains("aria-label=\"Landscape\"") && page.contains("aria-pressed") && !page.contains("Rotate"), "two buttons that show which way it is, not a Rotate button");
        // The page is the bar and nothing of the lesson: the lesson (with its reload script) is its own page.
        assert!(!page.contains("lesson</body>"));
        s.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_device_sets_the_window_size_with_room_for_the_bar_and_a_whole_window_keeps_its_own() {
        assert_eq!(device_size("phone"), Some((390, 844)));
        assert_eq!((device_size("tablet"), device_size("laptop"), device_size("desktop")), (Some((820, 1180)), Some((1366, 768)), Some((1920, 1080))));
        assert_eq!((device_size(""), device_size("watch")), (None, None));
        assert_eq!(window_size((1280, 760), ""), (1280, 804), "a whole window, with the bar added");
        let (w, h) = window_size((1280, 760), "phone");
        assert!((520..=700).contains(&w) && h > 844 && h <= 1000, "{w} x {h}");
        let (w, h) = window_size((1280, 760), "desktop");
        assert_eq!((w, h), (1500, 1000), "a big screen is kept to what a computer screen holds, and the frame scales to fit");
    }

    /// Takes pictures of the device page in headless Chrome (into BRAINBEND_SHOT_DIR), to look at how each device is framed.
    #[test]
    #[ignore = "runs headless Chrome"]
    fn pictures_of_each_device_in_chrome() {
        let Some(out) = std::env::var_os("BRAINBEND_SHOT_DIR") else { return };
        let chrome = installed_browsers().iter().find(|b| b.name == "Google Chrome").expect("Chrome is installed");
        let program = if cfg!(target_os = "macos") { format!("/Applications/{}.app/Contents/MacOS/{}", chrome.program, chrome.program) } else { chrome.program.clone() };
        let dir = std::env::temp_dir().join(format!("bb-preview-pic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut p = brainbend_doc::Project::new_web_lesson("Device check", brainbend_doc::ProjectKind::WebLesson);
        p.sanitize();
        brainbend_publish_html::export(&p, &dir).unwrap();
        let s = Server::start(&dir, None).unwrap();
        let profile = std::env::temp_dir().join(format!("bb-preview-pic-profile-{}", std::process::id()));
        for (name, query, window) in [("full", "device=full", "1100,760"), ("phone", "device=phone", "560,1000"), ("phone-landscape", "device=phone&o=l", "1100,560"), ("tablet", "device=tablet", "760,1000"), ("tablet-landscape", "device=tablet&o=l", "1200,800"), ("laptop", "device=laptop", "1100,760"), ("desktop-fit", "device=desktop", "1100,760"), ("desktop-portrait", "device=desktop&o=p", "1100,760")] {
            let url = format!("{}?{query}", s.url_for("phone", false).split('?').next().unwrap());
            let file = std::path::Path::new(&out).join(format!("preview-device-{name}.png"));
            let status = std::process::Command::new(&program).args(["--headless=new", "--disable-gpu", "--hide-scrollbars", "--no-first-run", &format!("--user-data-dir={}", profile.display()), &format!("--window-size={window}"), "--virtual-time-budget=4000", &format!("--screenshot={}", file.display()), &url]).output().unwrap();
            assert!(file.exists(), "{name}: no picture ({:?})", String::from_utf8_lossy(&status.stderr));
        }
        s.stop();
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&profile);
    }

    /// A real window opened at a device's size: the lesson in its frame loads and runs, and an update reloads the frame (not the page).
    #[test]
    #[ignore = "opens a browser window"]
    fn a_real_device_window_runs_the_lesson_in_its_frame_and_updates_it() {
        let _turn = ONE_WINDOW_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("bb-preview-real-dev-{}", std::process::id()));
        let mut p = brainbend_doc::Project::new("Device window check");
        p.sanitize();
        brainbend_publish_html::export(&p, &dir).unwrap();
        let said = show(&dir, (1280, 760), "", true, "phone", false);
        eprintln!("{said}");
        let mut opened = false;
        for _ in 0..60 { if window_open() { opened = true; break; } std::thread::sleep(std::time::Duration::from_millis(500)); }
        assert!(opened, "the lesson in the frame never asked for its version: {said}");
        let loads = || CURRENT.lock().unwrap().as_ref().map(|s| s.page_loads()).unwrap_or(0);
        let before = loads();
        let dir2 = next_dir();
        let mut p2 = p.clone();
        p2.name = "Device window check, edited".into();
        brainbend_publish_html::export(&p2, &dir2).unwrap();
        assert_eq!(show(&dir2, (1280, 760), "", true, "phone", false), "Preview updated", "the same device keeps the same window");
        for _ in 0..40 { if loads() > before { break; } std::thread::sleep(std::time::Duration::from_millis(250)); }
        assert!(loads() > before, "the frame did not reload");
        // A different device is a window of its own.
        assert_ne!(show(&dir2, (1280, 760), "", true, "tablet", false), "Preview updated");
        if let Some(s) = CURRENT.lock().unwrap().as_ref() { s.stop(); }
        close_this_runs_windows(false);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_whole_window_preview_is_always_wider_than_it_is_tall() {
        for (name, web, slide) in [("16:9 slides", false, (1920.0, 1080.0)), ("4:3 slides", false, (1024.0, 768.0)), ("square slides", false, (1000.0, 1000.0)), ("portrait slides", false, (1080.0, 1920.0)), ("a web lesson", true, (1920.0, 1080.0)), ("no size", false, (0.0, 0.0))] {
            let (w, h) = whole_window_size(web, slide);
            let (bar_w, bar_h) = window_size((w, h), "");
            assert!(w > h && bar_w > bar_h, "{name}: {w} x {h} (with the bar {bar_w} x {bar_h})");
            assert!(bar_h <= 830, "{name}: it fits a laptop screen ({bar_h} tall)");
        }
        assert_eq!(whole_window_size(false, (1920.0, 1080.0)), (1280, 760), "16:9 slides keep their shape");
    }

    /// Closes the browser windows this test run opened, and only those: their profile folders carry this process's number, so a Studio
    /// that is open at the same time (with a Preview window of its own) is left alone. `polite` lets the browser write what it keeps on closing.
    fn close_this_runs_windows(polite: bool) {
        let pattern = format!("brainbend-preview-profile-{}-", std::process::id());
        let mut cmd = std::process::Command::new("pkill");
        if polite { cmd.arg("-TERM"); }
        let _ = cmd.args(["-f", &pattern]).status();
    }

    /// Opens a real Full Window preview of a web lesson and reads back the size the browser gave the window (from its profile, written when it closes).
    #[test]
    #[ignore = "opens a browser window"]
    fn a_real_full_window_preview_opens_wider_than_it_is_tall() {
        let _turn = ONE_WINDOW_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("bb-preview-size-{}", std::process::id()));
        let mut p = brainbend_doc::Project::new_web_lesson("Size check", brainbend_doc::ProjectKind::WebLesson);
        p.sanitize();
        brainbend_publish_html::export(&p, &dir).unwrap();
        let size = whole_window_size(true, (1920.0, 1080.0));
        eprintln!("{}", show(&dir, size, "", true, "", false));
        let mut up = false;
        for _ in 0..60 { if window_open() { up = true; break; } std::thread::sleep(std::time::Duration::from_millis(500)); }
        assert!(up);
        std::thread::sleep(std::time::Duration::from_secs(2));
        if let Some(s) = CURRENT.lock().unwrap().as_ref() { s.stop(); }
        close_this_runs_windows(true);
        std::thread::sleep(std::time::Duration::from_secs(4));
        // Every window has a profile folder of its own (see `next_profile`): this one is the newest of this run.
        let profile = std::fs::read_dir(std::env::temp_dir()).unwrap().flatten().map(|e| e.path())
            .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(&format!("brainbend-preview-profile-{}-", std::process::id()))))
            .max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok()).expect("the window's profile folder");
        let prefs = std::fs::read_to_string(profile.join("Default/Preferences")).unwrap_or_default();
        let v: serde_json::Value = serde_json::from_str(&prefs).unwrap_or_default();
        let mut found = vec![];
        fn walk(v: &serde_json::Value, found: &mut Vec<(i64, i64)>) {
            if let Some(o) = v.as_object() {
                if let (Some(l), Some(r), Some(t), Some(b)) = (o.get("left"), o.get("right"), o.get("top"), o.get("bottom")) { found.push((r.as_i64().unwrap_or(0) - l.as_i64().unwrap_or(0), b.as_i64().unwrap_or(0) - t.as_i64().unwrap_or(0))); }
                for x in o.values() { walk(x, found); }
            }
        }
        walk(&v["browser"]["app_window_placement"], &mut found);
        eprintln!("asked for {size:?} + bar; the browser gave {found:?}");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(found.iter().any(|(w, h)| w > h), "no recorded window is wider than tall: {found:?}");
    }

    /// With emulation on, a real Chrome window's lesson frame acts like a phone (a touch screen, a mobile user agent) while the page around it
    /// does not, and choosing a computer takes it away again.
    #[test]
    #[ignore = "opens a browser window"]
    fn a_real_phone_frame_acts_like_a_touch_screen_and_a_desktop_frame_does_not() {
        use crate::cdp::Cdp;
        let _turn = ONE_WINDOW_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("bb-preview-emu-{}", std::process::id()));
        let mut p = brainbend_doc::Project::new("Emulation check");
        p.sanitize();
        brainbend_publish_html::export(&p, &dir).unwrap();
        let said = show(&dir, (1280, 760), "Google Chrome", true, "phone", true);
        eprintln!("{said}");
        assert!(said.contains("touch device"), "{said}");
        let mut up = false;
        for _ in 0..80 { if window_open() { up = true; break; } std::thread::sleep(Duration::from_millis(500)); }
        assert!(up, "the lesson never loaded in the frame: {said}");
        // Our own connection to the browser, to look at what each page sees.
        let tmp = std::env::temp_dir();
        let profile = std::fs::read_dir(&tmp).unwrap().flatten().map(|e| e.path()).filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(&format!("brainbend-preview-profile-{}-", std::process::id())))).filter(|p| p.join("DevToolsActivePort").exists()).max_by_key(|p| std::fs::metadata(p.join("DevToolsActivePort")).and_then(|m| m.modified()).ok()).expect("a profile with a control port");
        let (port, path) = crate::cdp::parse_active_port(&std::fs::read_to_string(profile.join("DevToolsActivePort")).unwrap()).unwrap();
        let mut cdp = Cdp::connect(port, &path).unwrap();
        let see = |cdp: &mut Cdp, kind: &str| -> serde_json::Value {
            let t = cdp.call("Target.getTargets", serde_json::json!({}), None).unwrap();
            let target = t["targetInfos"].as_array().unwrap().iter().find(|x| x["type"] == kind && x["url"].as_str().unwrap_or("").contains(if kind == "iframe" { "index.html" } else { "shell.html" })).expect("the target").clone();
            let a = cdp.call("Target.attachToTarget", serde_json::json!({ "targetId": target["targetId"], "flatten": true }), None).unwrap();
            let s = a["sessionId"].as_str().unwrap().to_string();
            let r = cdp.call("Runtime.evaluate", serde_json::json!({ "expression": "JSON.stringify({ua: navigator.userAgent, touch: navigator.maxTouchPoints, coarse: matchMedia('(pointer: coarse)').matches, hoverNone: matchMedia('(hover: none)').matches})", "returnByValue": true }), Some(&s)).unwrap();
            serde_json::from_str(r["result"]["value"].as_str().unwrap()).unwrap()
        };
        let frame = see(&mut cdp, "iframe");
        eprintln!("phone frame: {frame}");
        assert!(frame["ua"].as_str().unwrap().contains("iPhone") && frame["coarse"] == true && frame["hoverNone"] == true && frame["touch"] == 5, "the frame acts like a phone: {frame}");
        let page = see(&mut cdp, "page");
        assert!(page["coarse"] == false && !page["ua"].as_str().unwrap().contains("iPhone"), "the page around it is untouched: {page}");
        // The bar chooses Desktop: the same request the page makes.
        let (server_port, token) = { let c = CURRENT.lock().unwrap(); let s = c.as_ref().unwrap(); (s.port, s.token.clone()) };
        let reply = ureq::get(&format!("http://127.0.0.1:{server_port}/{token}/__device?d=desktop")).call().unwrap().body_mut().read_to_string().unwrap();
        assert_eq!(reply, "set", "the browser was set up as the new device before the answer");
        // The page asks the frame to reload so it starts over as that device.
        let t = cdp.call("Target.getTargets", serde_json::json!({}), None).unwrap();
        let shell = t["targetInfos"].as_array().unwrap().iter().find(|x| x["type"] == "page" && x["url"].as_str().unwrap_or("").contains("shell.html")).unwrap().clone();
        let a = cdp.call("Target.attachToTarget", serde_json::json!({ "targetId": shell["targetId"], "flatten": true }), None).unwrap();
        let s = a["sessionId"].as_str().unwrap().to_string();
        cdp.call("Runtime.evaluate", serde_json::json!({ "expression": "document.getElementById('frame').contentWindow.postMessage('bb-reload','*')" }), Some(&s)).unwrap();
        std::thread::sleep(Duration::from_millis(2500));
        let frame = see(&mut cdp, "iframe");
        eprintln!("desktop frame: {frame}");
        assert!(frame["ua"].as_str().unwrap().contains("Mozilla") && !frame["ua"].as_str().unwrap().contains("iPhone") && frame["coarse"] == false && frame["touch"] == 0, "back to a computer: {frame}");
        if let Some(s) = CURRENT.lock().unwrap().as_ref() { s.stop(); }
        close_this_runs_windows(false);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
