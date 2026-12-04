//! How long a video or audio file lasts, read from the file's own header, so that Try It can run a clip's clock (play to the end, cue points,
//! seeking) without decoding any sound or picture. It understands what Studio accepts: MP4/M4A/M4V, WebM, MP3, WAV and Ogg. A file it cannot read
//! has no length, which is not an error: the clip plays but never reaches its end.

/// The length of a media file in milliseconds, when its header says.
pub fn duration_ms(bytes: &[u8]) -> Option<u64> {
    if bytes.len() < 12 { return None; }
    if &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" { return wav(bytes); }
    if &bytes[0..4] == b"OggS" { return ogg(bytes); }
    if bytes[0..4] == [0x1A, 0x45, 0xDF, 0xA3] { return webm(bytes); }
    if &bytes[4..8] == b"ftyp" || mp4_like(bytes) { return mp4(bytes); }
    mp3(bytes)
}

fn be32(b: &[u8], at: usize) -> Option<u32> { Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?)) }
fn be64(b: &[u8], at: usize) -> Option<u64> { Some(u64::from_be_bytes(b.get(at..at + 8)?.try_into().ok()?)) }
fn le32(b: &[u8], at: usize) -> Option<u32> { Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?)) }
fn le64(b: &[u8], at: usize) -> Option<u64> { Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?)) }
fn le16(b: &[u8], at: usize) -> Option<u16> { Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?)) }

fn mp4_like(b: &[u8]) -> bool { matches!(b.get(4..8), Some(t) if t == b"moov" || t == b"mdat" || t == b"free" || t == b"wide") }

/// The boxes of an MP4 (or QuickTime) file at one level: type, and the bytes inside.
fn mp4_boxes(b: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut out = vec![];
    let mut at = 0usize;
    while at + 8 <= b.len() {
        let size = be32(b, at).unwrap_or(0) as u64;
        let kind: [u8; 4] = b[at + 4..at + 8].try_into().unwrap();
        let (head, len) = match size { 1 => (16usize, be64(b, at + 8).unwrap_or(0)), 0 => (8, (b.len() - at) as u64), n => (8, n) };
        if len < head as u64 || at as u64 + len > b.len() as u64 {
            // A box that claims to run past the end (a truncated file): take what is there.
            if len >= head as u64 { out.push((kind, &b[(at + head).min(b.len())..])); }
            break;
        }
        out.push((kind, &b[at + head..at + len as usize]));
        at += len as usize;
    }
    out
}

fn mp4(b: &[u8]) -> Option<u64> {
    let moov = mp4_boxes(b).into_iter().find(|(k, _)| k == b"moov")?.1;
    let mvhd = mp4_boxes(moov).into_iter().find(|(k, _)| k == b"mvhd")?.1;
    let (scale, dur) = if *mvhd.first()? == 1 { (be32(mvhd, 20)?, be64(mvhd, 24)?) } else { (be32(mvhd, 12)?, be32(mvhd, 16)? as u64) };
    if scale == 0 { return None; }
    Some(dur * 1000 / scale as u64)
}

fn wav(b: &[u8]) -> Option<u64> {
    let mut at = 12usize;
    let mut byte_rate = 0u32;
    while at + 8 <= b.len() {
        let id = &b[at..at + 4];
        let size = le32(b, at + 4)? as usize;
        if id == b"fmt " { byte_rate = le32(b, at + 8 + 8)?; }
        if id == b"data" {
            if byte_rate == 0 { return None; }
            // A streamed file may not know its size: the rest of the file is the sound.
            let n = if size == 0xFFFF_FFFF || at + 8 + size > b.len() { b.len() - at - 8 } else { size };
            return Some(n as u64 * 1000 / byte_rate as u64);
        }
        at += 8 + size + (size & 1);
    }
    None
}

fn ogg(b: &[u8]) -> Option<u64> {
    // The first page holds the stream's identification; the last page's granule position is how many samples there are.
    let first_len = 27 + *b.get(26)? as usize;
    let seg_total: usize = b.get(27..first_len)?.iter().map(|n| *n as usize).sum();
    let packet = b.get(first_len..first_len + seg_total)?;
    let (rate, skip) = if packet.starts_with(b"\x01vorbis") { (le32(packet, 12)? as u64, 0u64) }
        else if packet.starts_with(b"OpusHead") { (48000u64, le16(packet, 10)? as u64) } else { return None };
    if rate == 0 { return None; }
    let last = b.windows(4).rposition(|w| w == b"OggS")?;
    let granule = le64(b, last + 6)?;
    if granule == u64::MAX || granule < skip { return None; }
    Some((granule - skip) * 1000 / rate)
}

/// An EBML variable-length number: its length, and its value with the length marker kept (an element id) or removed (a size).
fn vint(b: &[u8], at: usize, keep_marker: bool) -> Option<(usize, u64)> {
    let first = *b.get(at)?;
    let len = first.leading_zeros() as usize + 1;
    if len > 8 { return None; }
    let mut v = if keep_marker { first as u64 } else { (first as u64) & ((1u64 << (8 - len)) - 1) };
    for i in 1..len { v = (v << 8) | *b.get(at + i)? as u64; }
    Some((len, v))
}

/// The elements at one level of an EBML file: id, and the bytes inside (a size of "unknown" runs to the end).
fn ebml(b: &[u8]) -> Vec<(u64, &[u8])> {
    let mut out = vec![];
    let mut at = 0usize;
    while at < b.len() {
        let Some((il, id)) = vint(b, at, true) else { break };
        let Some((sl, size)) = vint(b, at + il, false) else { break };
        let start = at + il + sl;
        let unknown = size == (1u64 << (7 * sl)) - 1;
        let end = if unknown { b.len() } else { (start as u64 + size).min(b.len() as u64) as usize };
        if start > b.len() { break; }
        out.push((id, &b[start..end]));
        at = end;
    }
    out
}

fn webm(b: &[u8]) -> Option<u64> {
    let segment = ebml(b).into_iter().find(|(id, _)| *id == 0x18538067)?.1;
    let info = ebml(segment).into_iter().find(|(id, _)| *id == 0x1549A966)?.1;
    let items = ebml(info);
    let scale = items.iter().find(|(id, _)| *id == 0x2AD7B1).map(|(_, d)| d.iter().fold(0u64, |a, x| (a << 8) | *x as u64)).unwrap_or(1_000_000);
    let d = items.iter().find(|(id, _)| *id == 0x4489)?.1;
    let units = match d.len() { 4 => f32::from_be_bytes(d.try_into().ok()?) as f64, 8 => f64::from_be_bytes(d.try_into().ok()?), _ => return None };
    if !units.is_finite() || units < 0.0 { return None; }
    Some((units * scale as f64 / 1_000_000.0) as u64)
}

fn mp3(b: &[u8]) -> Option<u64> {
    let mut at = 0usize;
    if b.starts_with(b"ID3") { at = 10 + (((b[6] as usize) << 21) | ((b[7] as usize) << 14) | ((b[8] as usize) << 7) | b[9] as usize); }
    // The first frame header.
    while at + 4 <= b.len() && !(b[at] == 0xFF && b[at + 1] & 0xE0 == 0xE0) { at += 1; }
    let h = b.get(at..at + 4)?;
    let version = (h[1] >> 3) & 3;   // 3 = MPEG1, 2 = MPEG2, 0 = MPEG2.5
    let layer = (h[1] >> 1) & 3;     // 1 = Layer III
    if version == 1 || layer != 1 { return None; }
    let br_index = (h[2] >> 4) as usize;
    let sr_index = ((h[2] >> 2) & 3) as usize;
    if br_index == 0 || br_index == 15 || sr_index == 3 { return None; }
    const BR1: [u32; 16] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0];
    const BR2: [u32; 16] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0];
    let bitrate = if version == 3 { BR1[br_index] } else { BR2[br_index] } as u64 * 1000;
    let rate = [[11025u64, 12000, 8000], [0, 0, 0], [22050, 24000, 16000], [44100, 48000, 32000]][version as usize][sr_index];
    let spf: u64 = if version == 3 { 1152 } else { 576 };
    let mono = (h[3] >> 6) == 3;
    // A VBR file says how many frames it has.
    let side = match (version == 3, mono) { (true, false) => 32, (true, true) => 17, (false, false) => 17, (false, true) => 9 };
    if let Some(tag) = b.get(at + 4 + side..at + 4 + side + 8) {
        if &tag[0..4] == b"Xing" || &tag[0..4] == b"Info" {
            if tag[7] & 1 == 1 {
                if let Some(frames) = be32(b, at + 4 + side + 8) { return Some(frames as u64 * spf * 1000 / rate); }
            }
        }
    }
    // Otherwise a steady bitrate: the length is the size over it.
    Some((b.len() - at) as u64 * 8 * 1000 / bitrate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wav_files_length_comes_from_its_byte_rate_and_data_size() {
        let mut w = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        w.extend(16u32.to_le_bytes());
        w.extend([1, 0, 1, 0]);                       // PCM, mono
        w.extend(8000u32.to_le_bytes());              // 8000 Hz
        w.extend(16000u32.to_le_bytes());             // 16000 bytes a second
        w.extend([2, 0, 16, 0]);
        w.extend(b"data");
        w.extend(48000u32.to_le_bytes());             // three seconds
        w.extend(vec![0u8; 48000]);
        assert_eq!(duration_ms(&w), Some(3000));
    }

    #[test]
    fn an_mp4s_length_comes_from_its_movie_header() {
        let mut mvhd = vec![0u8, 0, 0, 0];            // version 0 and flags
        mvhd.extend([0; 8]);                          // creation and modification
        mvhd.extend(1000u32.to_be_bytes());           // a thousand ticks a second
        mvhd.extend(12_500u32.to_be_bytes());         // 12.5 seconds
        mvhd.extend(vec![0u8; 80]);
        let mut moov = ((mvhd.len() + 8) as u32).to_be_bytes().to_vec();
        moov.extend(b"mvhd");
        moov.extend(&mvhd);
        let mut f = 24u32.to_be_bytes().to_vec();
        f.extend(b"ftypisom");
        f.extend([0; 12]);
        f.extend(((moov.len() + 8) as u32).to_be_bytes());
        f.extend(b"moov");
        f.extend(moov);
        assert_eq!(duration_ms(&f), Some(12_500));
    }

    #[test]
    fn a_steady_bitrate_mp3_is_measured_by_its_size_and_a_vbr_one_by_its_frame_count() {
        // MPEG1 Layer III, 128 kbit/s, 44.1 kHz, stereo: FF FB 90 00.
        let mut m = vec![0xFF, 0xFB, 0x90, 0x00];
        m.extend(vec![0u8; 16_000 - 4]);              // 16,000 bytes at 16,000 bytes a second
        assert_eq!(duration_ms(&m), Some(1000));
        // The same header with an Xing tag that says 100 frames of 1152 samples.
        let mut v = vec![0xFF, 0xFB, 0x90, 0x00];
        v.extend(vec![0u8; 32]);
        v.extend(b"Xing");
        v.extend([0, 0, 0, 1]);
        v.extend(100u32.to_be_bytes());
        v.extend(vec![0u8; 200]);
        assert_eq!(duration_ms(&v), Some(100 * 1152 * 1000 / 44100));
        // An ID3 tag in front is skipped.
        let mut t = b"ID3\x03\x00\x00\x00\x00\x00\x05".to_vec();
        t.extend([0; 5]);
        t.extend(&m);
        assert_eq!(duration_ms(&t), Some(1000));
    }

    #[test]
    fn a_webm_length_is_its_duration_times_its_timecode_scale() {
        // Segment > Info > TimecodeScale (1 ms) and Duration (4.5 s as a float).
        let mut info = vec![0x2A, 0xD7, 0xB1, 0x83, 0x0F, 0x42, 0x40];
        info.extend([0x44, 0x89, 0x84]);
        info.extend(4500.0f32.to_be_bytes());
        let mut seg = vec![0x15, 0x49, 0xA9, 0x66, 0x80 | info.len() as u8];
        seg.extend(&info);
        let mut f = vec![0x1A, 0x45, 0xDF, 0xA3, 0x80];   // an empty EBML header
        f.extend([0x18, 0x53, 0x80, 0x67, 0x80 | seg.len() as u8]);
        f.extend(&seg);
        assert_eq!(duration_ms(&f), Some(4500));
    }

    #[test]
    fn an_ogg_vorbis_length_is_the_last_granule_position_over_the_sample_rate() {
        let mut page = b"OggS\0\x02".to_vec();
        page.extend([0u8; 8]);                        // granule
        page.extend([0u8; 12]);                       // serial, sequence, checksum
        let mut id = b"\x01vorbis".to_vec();
        id.extend([0; 4]);                            // version
        id.push(2);                                   // channels
        id.extend(44100u32.to_le_bytes());
        id.extend([0u8; 12]);
        page.push(1);
        page.push(id.len() as u8);
        page.extend(&id);
        let mut last = b"OggS\0\x04".to_vec();
        last.extend((44100u64 * 7).to_le_bytes());    // seven seconds
        last.extend([0u8; 12]);
        last.push(0);
        page.extend(last);
        assert_eq!(duration_ms(&page), Some(7000));
    }

    #[test]
    fn what_cannot_be_read_has_no_length() {
        assert_eq!(duration_ms(b"not a media file at all"), None);
        assert_eq!(duration_ms(&[]), None);
        assert_eq!(duration_ms(&[0u8; 64]), None);
    }

    /// Checks the reader against real files, with their true lengths from ffprobe (BRAINBEND_MEDIA_DIR holds them; see the names below).
    #[test]
    #[ignore = "needs real media files"]
    fn real_files_are_read_to_within_a_frame_of_their_true_length() {
        let Some(dir) = std::env::var_os("BRAINBEND_MEDIA_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        for (name, truth) in [("cbr.mp3", 3700u64), ("vbr.mp3", 3700), ("v.ogg", 3700), ("o.ogg", 3706), ("v.webm", 3708), ("v.mp4", 3700), ("Glass.m4a", 1706), ("Glass.wav", 1650)] {
            let got = duration_ms(&std::fs::read(dir.join(name)).unwrap_or_else(|_| panic!("{name} is missing"))).unwrap_or_else(|| panic!("{name} has no length"));
            // A frame of an MP3 is 26 ms, an AAC one about 23 ms.
            assert!(got.abs_diff(truth) <= 40, "{name}: read {got} ms, true {truth} ms");
        }
    }
}
