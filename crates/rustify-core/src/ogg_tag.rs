//! Pure-Rust Ogg Vorbis comment and cover-art (`METADATA_BLOCK_PICTURE`) tagger.
//!
//! Rewrites only the Vorbis comment header packet (`0x03 "vorbis"`), updates
//! page sequence numbers and Ogg CRC-32 checksums, and keeps the identification,
//! setup, and audio pages intact.

use base64::Engine;

#[derive(Clone, Debug, Default)]
pub struct CoverArt {
    pub mime: String,
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

impl CoverArt {
    /// Builds a [`CoverArt`] from raw image bytes by inspecting magic bytes and
    /// dimensions (JPEG/PNG/WebP).
    pub fn from_bytes(data: Vec<u8>) -> Option<Self> {
        if data.is_empty() {
            return None;
        }
        let (mime, width, height) = detect_image_info(&data)?;
        Some(Self {
            mime: mime.to_string(),
            data,
            width,
            height,
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct ExportMetadata {
    pub title: String,
    pub artists: Vec<String>,
    pub artist_names: String,
    pub album: String,
    pub album_artist: String,
    pub track_number: u32,
    pub track_total: u32,
    pub disc_number: u32,
    pub disc_total: u32,
    pub date: String,
    pub label: String,
    pub copyright: String,
    pub cover: Option<CoverArt>,
}

/// Rewrites the Vorbis comment header packet in `data` with `meta`.
///
/// Strips any leading non-Vorbis Spotify metadata page and trailing padding via
/// [`crate::downloads::playable_ogg`]. Returns the original playable slice as a
/// `Vec<u8>` if the stream is not a valid Ogg Vorbis file.
pub fn tag_ogg_vorbis(data: &[u8], meta: &ExportMetadata) -> Vec<u8> {
    let data = crate::downloads::playable_ogg(data);
    let pages = parse_ogg_pages(data);
    if pages.len() < 2 {
        return data.to_vec();
    }
    let serial = pages[0].serial;

    // Identify the logical packet sequence at the start of the stream:
    // packet 0 = identification (0x01 "vorbis")
    // packet 1 = comment (0x03 "vorbis")
    // packet 2 = setup (0x05 "vorbis")
    let mut header_packets: Vec<Vec<u8>> = Vec::new();
    let mut current: Vec<u8> = Vec::new();
    let mut comment_idx: Option<usize> = None;
    let mut end_page_idx = 0usize;
    let mut trailing_on_page: Vec<u8> = Vec::new();

    for (pi, page) in pages.iter().enumerate() {
        let mut offset = 0usize;
        let mut seg_idx = 0usize;
        while seg_idx < page.segments.len() {
            let lace = page.segments[seg_idx] as usize;
            let end = offset + lace;
            if end > page.body.len() {
                return data.to_vec();
            }
            current.extend_from_slice(&page.body[offset..end]);
            offset = end;
            seg_idx += 1;
            if lace < 255 {
                let pkt = std::mem::take(&mut current);
                if pkt.len() >= 7 && pkt[0] == 3 && &pkt[1..7] == b"vorbis" {
                    comment_idx = Some(header_packets.len());
                }
                header_packets.push(pkt);
                if comment_idx.is_some() && header_packets.len() >= 3 {
                    // Save any further complete packets sharing this page.
                    trailing_on_page.extend_from_slice(&page.body[offset..]);
                    end_page_idx = pi + 1;
                    break;
                }
                if comment_idx.is_some() && seg_idx == page.segments.len() {
                    // Comment ended cleanly at the boundary of this page; setup
                    // header starts on the next page.
                    end_page_idx = pi + 1;
                    break;
                }
            }
        }
        if end_page_idx != 0 {
            break;
        }
        if comment_idx.is_some() && header_packets.len() >= 2 && current.is_empty() {
            end_page_idx = pi + 1;
            break;
        }
    }

    let Some(ci) = comment_idx else {
        return data.to_vec();
    };
    if ci == 0 || end_page_idx == 0 {
        return data.to_vec();
    }

    let vendor = read_vendor(&header_packets[ci]).unwrap_or_else(|| "rustify".to_string());
    header_packets[ci] = build_comment_packet(&vendor, meta);

    let mut out = Vec::with_capacity(data.len() + meta.cover.as_ref().map_or(0, |c| c.data.len() * 4 / 3 + 256));
    let mut seq = 0u32;

    // Packet 0 (identification header) must occupy its own first page with BOS flag (0x02).
    let id_pages = build_ogg_pages(&header_packets[0], serial, &mut seq, 0x02, 0);
    out.extend_from_slice(&id_pages);

    // Remaining header packets (comment + optional setup if it shared the page).
    let mut rest_packets: Vec<&[u8]> = header_packets[1..].iter().map(Vec::as_slice).collect();
    if !trailing_on_page.is_empty() {
        rest_packets.push(&trailing_on_page);
    }
    let header_rest = build_ogg_pages_multi(&rest_packets, serial, &mut seq, 0);
    out.extend_from_slice(&header_rest);

    // Copy all remaining pages verbatim, updating sequence numbers and CRCs.
    for page in &pages[end_page_idx..] {
        let mut raw = data[page.start..page.end].to_vec();
        raw[18..22].copy_from_slice(&seq.to_le_bytes());
        raw[22..26].fill(0);
        let crc = ogg_crc32(&raw);
        raw[22..26].copy_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&raw);
        seq = seq.wrapping_add(1);
    }

    out
}

fn read_vendor(comment_pkt: &[u8]) -> Option<String> {
    if comment_pkt.len() < 11 || comment_pkt[0] != 3 || &comment_pkt[1..7] != b"vorbis" {
        return None;
    }
    let len = u32::from_le_bytes(comment_pkt[7..11].try_into().ok()?) as usize;
    let end = 11usize.checked_add(len)?;
    let s = std::str::from_utf8(comment_pkt.get(11..end)?).ok()?;
    Some(s.to_string())
}

pub(crate) fn build_comment_packet(vendor: &str, meta: &ExportMetadata) -> Vec<u8> {
    let mut comments: Vec<(String, String)> = Vec::new();
    let mut push = |key: &str, val: &str| {
        let v = val.trim();
        if !v.is_empty() {
            comments.push((key.to_string(), v.to_string()));
        }
    };

    push("TITLE", &meta.title);

    let non_empty_artists: Vec<&str> = meta
        .artists
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if !non_empty_artists.is_empty() {
        for a in non_empty_artists {
            push("ARTIST", a);
        }
    } else {
        push("ARTIST", &meta.artist_names);
    }

    push("ALBUM", &meta.album);
    push("ALBUMARTIST", &meta.album_artist);

    if meta.track_number > 0 {
        push("TRACKNUMBER", &meta.track_number.to_string());
    }
    if meta.track_total > 0 {
        push("TRACKTOTAL", &meta.track_total.to_string());
    }
    if meta.disc_number > 0 {
        push("DISCNUMBER", &meta.disc_number.to_string());
    }
    if meta.disc_total > 0 {
        push("DISCTOTAL", &meta.disc_total.to_string());
    }

    if !meta.date.trim().is_empty() {
        let date = meta.date.trim();
        push("DATE", date);
        if date.len() >= 4 && date.as_bytes()[..4].iter().all(|b| b.is_ascii_digit()) {
            push("YEAR", &date[..4]);
        }
    }

    push("LABEL", &meta.label);
    push("COPYRIGHT", &meta.copyright);

    if let Some(cover) = meta.cover.as_ref().filter(|c| !c.data.is_empty()) {
        let block = build_flac_picture_block(cover);
        let encoded = base64::engine::general_purpose::STANDARD.encode(block);
        comments.push(("METADATA_BLOCK_PICTURE".to_string(), encoded));
    }

    let mut pkt = Vec::new();
    pkt.push(3);
    pkt.extend_from_slice(b"vorbis");
    let vb = vendor.as_bytes();
    pkt.extend_from_slice(&(vb.len() as u32).to_le_bytes());
    pkt.extend_from_slice(vb);
    pkt.extend_from_slice(&(comments.len() as u32).to_le_bytes());
    for (k, v) in comments {
        let entry = format!("{k}={v}");
        let eb = entry.as_bytes();
        pkt.extend_from_slice(&(eb.len() as u32).to_le_bytes());
        pkt.extend_from_slice(eb);
    }
    pkt.push(1); // framing bit
    pkt
}

/// Encodes a FLAC `METADATA_BLOCK_PICTURE` payload (type 3 = Front Cover).
pub(crate) fn build_flac_picture_block(cover: &CoverArt) -> Vec<u8> {
    let mime = cover.mime.as_bytes();
    let desc = b"Cover (front)";
    let mut out = Vec::with_capacity(32 + mime.len() + desc.len() + cover.data.len());
    out.extend_from_slice(&3u32.to_be_bytes()); // picture type: Front Cover
    out.extend_from_slice(&(mime.len() as u32).to_be_bytes());
    out.extend_from_slice(mime);
    out.extend_from_slice(&(desc.len() as u32).to_be_bytes());
    out.extend_from_slice(desc);
    out.extend_from_slice(&cover.width.to_be_bytes());
    out.extend_from_slice(&cover.height.to_be_bytes());
    out.extend_from_slice(&24u32.to_be_bytes()); // color depth
    out.extend_from_slice(&0u32.to_be_bytes()); // indexed colors
    out.extend_from_slice(&(cover.data.len() as u32).to_be_bytes());
    out.extend_from_slice(&cover.data);
    out
}

struct OggPage<'a> {
    start: usize,
    end: usize,
    serial: u32,
    segments: &'a [u8],
    body: &'a [u8],
}

fn parse_ogg_pages(data: &[u8]) -> Vec<OggPage<'_>> {
    let mut pages = Vec::new();
    let mut off = 0usize;
    while off + 27 <= data.len() && &data[off..off + 4] == b"OggS" {
        let nseg = data[off + 26] as usize;
        let seg_start = off + 27;
        let body_start = seg_start + nseg;
        if body_start > data.len() {
            break;
        }
        let segments = &data[seg_start..body_start];
        let body_len: usize = segments.iter().map(|&b| b as usize).sum();
        let end = body_start + body_len;
        if end > data.len() {
            break;
        }
        let serial = u32::from_le_bytes(data[off + 14..off + 18].try_into().unwrap_or([0; 4]));
        pages.push(OggPage {
            start: off,
            end,
            serial,
            segments,
            body: &data[body_start..end],
        });
        off = end;
    }
    pages
}

fn build_ogg_pages(packet: &[u8], serial: u32, seq: &mut u32, first_flags: u8, granule: u64) -> Vec<u8> {
    let mut out = Vec::new();
    let mut segs: Vec<u8> = Vec::new();
    let mut remaining = packet.len();
    loop {
        let take = remaining.min(255);
        segs.push(take as u8);
        remaining -= take;
        if take < 255 {
            break;
        }
    }

    let mut seg_off = 0usize;
    let mut body_off = 0usize;
    let mut first = true;
    while seg_off < segs.len() {
        let seg_end = (seg_off + 255).min(segs.len());
        let page_segs = &segs[seg_off..seg_end];
        let body_len: usize = page_segs.iter().map(|&b| b as usize).sum();
        let page_body = &packet[body_off..body_off + body_len];
        let flags = if first { first_flags } else { 0x01 };
        let g = if seg_end == segs.len() { granule } else { u64::MAX };
        emit_ogg_page(&mut out, flags, g, serial, *seq, page_segs, page_body);
        *seq = seq.wrapping_add(1);
        seg_off = seg_end;
        body_off += body_len;
        first = false;
    }
    out
}

fn build_ogg_pages_multi(packets: &[&[u8]], serial: u32, seq: &mut u32, granule: u64) -> Vec<u8> {
    let mut out = Vec::new();
    let mut segs: Vec<u8> = Vec::new();
    let mut body: Vec<u8> = Vec::new();
    for pkt in packets {
        body.extend_from_slice(pkt);
        let mut remaining = pkt.len();
        loop {
            let take = remaining.min(255);
            segs.push(take as u8);
            remaining -= take;
            if take < 255 {
                break;
            }
        }
    }

    let mut seg_off = 0usize;
    let mut body_off = 0usize;
    let mut continued = false;
    while seg_off < segs.len() {
        let seg_end = (seg_off + 255).min(segs.len());
        let page_segs = &segs[seg_off..seg_end];
        let body_len: usize = page_segs.iter().map(|&b| b as usize).sum();
        let page_body = &body[body_off..body_off + body_len];
        let flags = if continued { 0x01 } else { 0x00 };
        let finishes_packet = page_segs.last().is_some_and(|&s| s < 255);
        let g = if seg_end == segs.len() {
            granule
        } else if finishes_packet {
            0
        } else {
            u64::MAX
        };
        emit_ogg_page(&mut out, flags, g, serial, *seq, page_segs, page_body);
        *seq = seq.wrapping_add(1);
        continued = !finishes_packet;
        seg_off = seg_end;
        body_off += body_len;
    }
    out
}

pub(crate) fn emit_ogg_page(
    out: &mut Vec<u8>,
    flags: u8,
    granule: u64,
    serial: u32,
    seq: u32,
    segments: &[u8],
    body: &[u8],
) {
    let start = out.len();
    out.extend_from_slice(b"OggS");
    out.push(0); // version
    out.push(flags);
    out.extend_from_slice(&granule.to_le_bytes());
    out.extend_from_slice(&serial.to_le_bytes());
    out.extend_from_slice(&seq.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // CRC placeholder
    out.push(segments.len() as u8);
    out.extend_from_slice(segments);
    out.extend_from_slice(body);
    let crc = ogg_crc32(&out[start..]);
    out[start + 22..start + 26].copy_from_slice(&crc.to_le_bytes());
}

/// Standard Ogg CRC-32 (polynomial `0x04C11DB7`, init 0, non-reflected).
pub fn ogg_crc32(data: &[u8]) -> u32 {
    let mut crc = 0u32;
    for &byte in data {
        crc ^= u32::from(byte) << 24;
        for _ in 0..8 {
            if (crc & 0x8000_0000) != 0 {
                crc = (crc << 1) ^ 0x04C1_1DB7;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

fn detect_image_info(data: &[u8]) -> Option<(&'static str, u32, u32)> {
    if data.len() >= 24 && &data[..8] == b"\x89PNG\r\n\x1a\n" && &data[12..16] == b"IHDR" {
        let w = u32::from_be_bytes(data[16..20].try_into().ok()?);
        let h = u32::from_be_bytes(data[20..24].try_into().ok()?);
        return Some(("image/png", w, h));
    }
    if data.len() >= 4 && data[0] == 0xFF && data[1] == 0xD8 {
        let (w, h) = jpeg_dimensions(data).unwrap_or((0, 0));
        return Some(("image/jpeg", w, h));
    }
    if data.len() >= 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        return Some(("image/webp", 0, 0));
    }
    None
}

fn jpeg_dimensions(data: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2usize;
    while i + 9 < data.len() {
        if data[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = data[i + 1];
        if marker == 0xFF {
            i += 1;
            continue;
        }
        if matches!(marker, 0xC0 | 0xC1 | 0xC2) {
            let h = u16::from_be_bytes(data[i + 5..i + 7].try_into().ok()?);
            let w = u16::from_be_bytes(data[i + 7..i + 9].try_into().ok()?);
            return Some((u32::from(w), u32::from(h)));
        }
        if i + 4 > data.len() {
            return None;
        }
        let len = u16::from_be_bytes(data[i + 2..i + 4].try_into().ok()?) as usize;
        if len < 2 {
            return None;
        }
        i += 2 + len;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_vorbis_ogg() -> Vec<u8> {
        let mut out = Vec::new();
        let mut seq = 0u32;
        let id = [1, b'v', b'o', b'r', b'b', b'i', b's', 0, 0, 0, 0];
        let mut comment = vec![3, b'v', b'o', b'r', b'b', b'i', b's'];
        comment.extend_from_slice(&4u32.to_le_bytes());
        comment.extend_from_slice(b"test");
        comment.extend_from_slice(&0u32.to_le_bytes());
        comment.push(1);
        let setup = [5, b'v', b'o', b'r', b'b', b'i', b's', 42];
        let audio = [0xAA, 0xBB, 0xCC, 0xDD];

        out.extend_from_slice(&build_ogg_pages(&id, 0x1234, &mut seq, 0x02, 0));
        out.extend_from_slice(&build_ogg_pages(&comment, 0x1234, &mut seq, 0x00, 0));
        out.extend_from_slice(&build_ogg_pages(&setup, 0x1234, &mut seq, 0x00, 0));
        out.extend_from_slice(&build_ogg_pages(&audio, 0x1234, &mut seq, 0x04, 1024));
        out
    }

    #[test]
    fn rewrites_comments_with_cover_and_preserves_audio() {
        let input = synthetic_vorbis_ogg();
        let meta = ExportMetadata {
            title: "Nightcall".into(),
            artists: vec!["Kavinsky".into()],
            album: "OutRun".into(),
            album_artist: "Kavinsky".into(),
            track_number: 3,
            track_total: 13,
            disc_number: 1,
            disc_total: 1,
            date: "2013".into(),
            label: "Record Makers".into(),
            copyright: "2013 Record Makers".into(),
            cover: Some(CoverArt {
                mime: "image/jpeg".into(),
                data: vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 4],
                width: 640,
                height: 640,
            }),
            ..Default::default()
        };
        let tagged = tag_ogg_vorbis(&input, &meta);
        let pages = parse_ogg_pages(&tagged);
        assert!(pages.len() >= 4);

        // Verify CRC on every output page.
        for (i, p) in pages.iter().enumerate() {
            let mut raw = tagged[p.start..p.end].to_vec();
            let stored = u32::from_le_bytes(raw[22..26].try_into().unwrap());
            let seq = u32::from_le_bytes(raw[18..22].try_into().unwrap());
            assert_eq!(seq, i as u32);
            raw[22..26].fill(0);
            assert_eq!(stored, ogg_crc32(&raw));
        }

        // Verify metadata strings appear in the comment packet.
        let as_str = String::from_utf8_lossy(&tagged);
        assert!(as_str.contains("TITLE=Nightcall"));
        assert!(as_str.contains("ARTIST=Kavinsky"));
        assert!(as_str.contains("ALBUM=OutRun"));
        assert!(as_str.contains("ALBUMARTIST=Kavinsky"));
        assert!(as_str.contains("TRACKNUMBER=3"));
        assert!(as_str.contains("TRACKTOTAL=13"));
        assert!(as_str.contains("DATE=2013"));
        assert!(as_str.contains("YEAR=2013"));
        assert!(as_str.contains("LABEL=Record Makers"));
        assert!(as_str.contains("COPYRIGHT=2013 Record Makers"));
        assert!(as_str.contains("METADATA_BLOCK_PICTURE="));

        // Audio page preserved.
        assert_eq!(pages.last().unwrap().body, &[0xAA, 0xBB, 0xCC, 0xDD]);
    }
}
