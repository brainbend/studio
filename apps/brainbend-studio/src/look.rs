//! Pictures of a web lesson for an AI tool that wants to look at its own work.
//!
//! The lesson is published to a temporary folder and a Chromium-family browser (Chrome, Edge or Brave) takes a picture of it in
//! headless mode, which opens no window. The picture is cropped where the page ends, so a short section is not a tall blank image.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// The most time a picture may take.
const TIMEOUT: Duration = Duration::from_secs(20);
static COUNT: AtomicU64 = AtomicU64::new(0);

/// The Chromium-family browsers to try, best first: Chrome and Edge make a picture reliably in headless mode, Brave has been seen
/// to hang without making one, so it comes last whether or not it is the default.
fn browsers() -> Vec<crate::preview::Browser> {
    use crate::preview::Family;
    let mut all: Vec<crate::preview::Browser> = crate::preview::installed_browsers().iter().filter(|b| b.family == Family::Chromium).cloned().collect();
    if let Some(d) = crate::preview::default_browser_cached().filter(|b| b.family == Family::Chromium && !all.iter().any(|a| a.name == b.name)) { all.push(d.clone()); }
    all.sort_by_key(|b| b.name.contains("Brave"));
    all
}

/// The program that runs `b` itself (on macOS the program inside the application, since `open` would not wait for it).
fn program_of(b: &crate::preview::Browser) -> String {
    if !cfg!(target_os = "macos") { return b.program.clone(); }
    let inside = |root: PathBuf| root.join(format!("{}.app/Contents/MacOS/{}", b.program, b.program));
    let mut roots = vec![PathBuf::from("/Applications")];
    if let Some(home) = std::env::var_os("HOME") { roots.push(PathBuf::from(home).join("Applications")); }
    roots.into_iter().map(inside).find(|p| p.exists()).unwrap_or_else(|| PathBuf::from(&b.program)).to_string_lossy().into_owned()
}

/// The picture of `url` in a window `width` by `height`, as PNG bytes, cropped where the page's own content ends.
pub fn shot(url: &str, width: u32, height: u32) -> Result<Vec<u8>, String> {
    let candidates = browsers();
    if candidates.is_empty() { return Err("No Chrome, Edge or Brave was found. Looking at a web lesson needs one of them installed.".into()); }
    let mut last = String::new();
    for b in candidates {
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let tmp = std::env::temp_dir().join(format!("brainbend-look-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
        let file = tmp.join("page.png");
        let result = run(&program_of(&b), url, width, height, &tmp.join("profile"), &file).and_then(|()| std::fs::read(&file).map_err(|e| format!("{} made no picture: {e}", b.name)));
        let _ = std::fs::remove_dir_all(&tmp);
        match result {
            Ok(png) => return Ok(trim(&png).unwrap_or(png)),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn run(program: &str, url: &str, width: u32, height: u32, profile: &Path, file: &Path) -> Result<(), String> {
    let mut child = std::process::Command::new(program)
        .args(["--headless=new", "--disable-gpu", "--hide-scrollbars", "--no-first-run", "--no-default-browser-check", "--virtual-time-budget=4000"])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(format!("--window-size={width},{height}"))
        .arg(format!("--screenshot={}", file.display()))
        .arg(url)
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
        .spawn().map_err(|e| format!("Could not start the browser: {e}"))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return Ok(()),
            Ok(None) if start.elapsed() > TIMEOUT => { let _ = child.kill(); let _ = child.wait(); return Err("The browser took too long to make the picture.".into()); }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// `png` cut off below the last row that holds anything but the page's background (the color of its bottom left pixel), with a margin.
pub fn trim(png: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory(png).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 { return None; }
    let bg = *img.get_pixel(0, h - 1);
    let differs = |p: &image::Rgba<u8>| (0..3).any(|i| (p[i] as i32 - bg[i] as i32).abs() > 6);
    let last = (0..h).rev().find(|&y| (0..w).any(|x| differs(img.get_pixel(x, y))))?;
    let keep = (last + 32).min(h).max(600.min(h));
    if keep >= h { return None; }
    let cut = image::imageops::crop_imm(&img, 0, 0, w, keep).to_image();
    let mut out = std::io::Cursor::new(Vec::new());
    cut.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32, ink_rows: std::ops::Range<u32>) -> Vec<u8> {
        let mut img = image::RgbaImage::from_pixel(w, h, image::Rgba([255, 255, 255, 255]));
        for y in ink_rows { for x in 10..40 { img.put_pixel(x, y, image::Rgba([0, 0, 0, 255])); } }
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn a_picture_is_cut_off_below_the_last_of_its_content() {
        let cut = trim(&png(100, 3000, 100..1000)).expect("blank space below is cut");
        let h = image::load_from_memory(&cut).unwrap().height();
        assert_eq!(h, 1031, "the last row of content (999) plus a margin of 32");
        assert!(trim(&png(100, 700, 100..690)).is_none(), "a page that fills the picture is left as it is");
        let short = image::load_from_memory(&trim(&png(100, 3000, 10..50)).unwrap()).unwrap().height();
        assert_eq!(short, 600, "a short page is not made tiny");
    }
}
