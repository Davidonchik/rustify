//! Pure-Rust audio export converter supporting Ogg (lossless stream copy),
//! FLAC (lossless pure-Rust encoder with `VORBIS_COMMENT` + `PICTURE`), and
//! WAV (16/24-bit PCM with RIFF `LIST INFO` and embedded ID3v2.3 tags + cover).

use crate::ogg_tag::{
    build_comment_packet, build_flac_picture_block, emit_ogg_page, CoverArt, ExportMetadata,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportFormat {
    #[default]
    Ogg,
    Mp3,
    Aac,
    Opus,
    Flac,
    Wav,
    Alac,
    Aiff,
    Caf,
    Au,
}

impl ExportFormat {
    pub const ALL: [Self; 10] = [
        Self::Ogg,
        Self::Mp3,
        Self::Aac,
        Self::Opus,
        Self::Flac,
        Self::Wav,
        Self::Alac,
        Self::Aiff,
        Self::Caf,
        Self::Au,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::Ogg => 0,
            Self::Mp3 => 1,
            Self::Aac => 2,
            Self::Opus => 3,
            Self::Flac => 4,
            Self::Wav => 5,
            Self::Alac => 6,
            Self::Aiff => 7,
            Self::Caf => 8,
            Self::Au => 9,
        }
    }

    pub fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Mp3,
            2 => Self::Aac,
            3 => Self::Opus,
            4 => Self::Flac,
            5 => Self::Wav,
            6 => Self::Alac,
            7 => Self::Aiff,
            8 => Self::Caf,
            9 => Self::Au,
            _ => Self::Ogg,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ogg => "Ogg Vorbis (Original)",
            Self::Mp3 => "MP3",
            Self::Aac => "AAC (ADTS)",
            Self::Opus => "Opus (Ogg Opus)",
            Self::Flac => "FLAC (Lossless)",
            Self::Wav => "WAV (Uncompressed PCM)",
            Self::Alac => "M4A / ALAC (Apple Lossless)",
            Self::Aiff => "AIFF (Apple Uncompressed)",
            Self::Caf => "CAF (Core Audio Format)",
            Self::Au => "AU (Sun/NeXT PCM)",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            Self::Ogg => "Keeps the original Spotify stream with full tags and cover art.",
            Self::Mp3 => "Pure-Rust MP3 with complete ID3v2.3 tags and embedded cover art.",
            Self::Aac => "Pure-Rust AAC-LC (ADTS) with ID3v2.3 tags and embedded cover art.",
            Self::Opus => "Pure-Rust Ogg Opus (48 kHz) with OpusTags and embedded cover art.",
            Self::Flac => "Lossless pure-Rust FLAC with full tags and cover art.",
            Self::Wav => "Uncompressed PCM WAV with RIFF INFO and ID3v2.3 tags + cover art.",
            Self::Alac => "Apple Lossless in M4A with iTunes metadata and embedded cover art.",
            Self::Aiff => "Big-endian PCM AIFF with native chunks and ID3v2.3 tags + cover art.",
            Self::Caf => "Apple Core Audio Format with info dictionary metadata.",
            Self::Au => "Classic Sun/NeXT big-endian PCM with metadata annotation header.",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Ogg => "ogg",
            Self::Mp3 => "mp3",
            Self::Aac => "aac",
            Self::Opus => "opus",
            Self::Flac => "flac",
            Self::Wav => "wav",
            Self::Alac => "m4a",
            Self::Aiff => "aiff",
            Self::Caf => "caf",
            Self::Au => "au",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportSampleRate {
    #[default]
    Original,
    Hz44100,
    Hz48000,
    Hz96000,
}

impl ExportSampleRate {
    pub const ALL: [Self; 4] = [Self::Original, Self::Hz44100, Self::Hz48000, Self::Hz96000];

    pub fn index(self) -> usize {
        match self {
            Self::Original => 0,
            Self::Hz44100 => 1,
            Self::Hz48000 => 2,
            Self::Hz96000 => 3,
        }
    }

    pub fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Hz44100,
            2 => Self::Hz48000,
            3 => Self::Hz96000,
            _ => Self::Original,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Original => "Original",
            Self::Hz44100 => "44.1 kHz",
            Self::Hz48000 => "48 kHz",
            Self::Hz96000 => "96 kHz",
        }
    }

    pub fn hz(self) -> Option<u32> {
        match self {
            Self::Original => None,
            Self::Hz44100 => Some(44_100),
            Self::Hz48000 => Some(48_000),
            Self::Hz96000 => Some(96_000),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportBitDepth {
    #[default]
    Bit16,
    Bit24,
}

impl ExportBitDepth {
    pub const ALL: [Self; 2] = [Self::Bit16, Self::Bit24];

    pub fn index(self) -> usize {
        match self {
            Self::Bit16 => 0,
            Self::Bit24 => 1,
        }
    }

    pub fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Bit24,
            _ => Self::Bit16,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Bit16 => "16-bit",
            Self::Bit24 => "24-bit",
        }
    }

    pub fn bits(self) -> u16 {
        match self {
            Self::Bit16 => 16,
            Self::Bit24 => 24,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportBitrate {
    Kbps128,
    Kbps192,
    Kbps256,
    #[default]
    Kbps320,
}

impl ExportBitrate {
    pub const ALL: [Self; 4] = [Self::Kbps128, Self::Kbps192, Self::Kbps256, Self::Kbps320];

    pub fn index(self) -> usize {
        match self {
            Self::Kbps128 => 0,
            Self::Kbps192 => 1,
            Self::Kbps256 => 2,
            Self::Kbps320 => 3,
        }
    }

    pub fn from_index(index: usize) -> Self {
        match index {
            0 => Self::Kbps128,
            1 => Self::Kbps192,
            2 => Self::Kbps256,
            _ => Self::Kbps320,
        }
    }

    pub fn kbps(self) -> u32 {
        match self {
            Self::Kbps128 => 128,
            Self::Kbps192 => 192,
            Self::Kbps256 => 256,
            Self::Kbps320 => 320,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Kbps128 => "128 kbps",
            Self::Kbps192 => "192 kbps",
            Self::Kbps256 => "256 kbps",
            Self::Kbps320 => "320 kbps",
        }
    }
}

/// Converts a playable Spotify audio stream to the requested export format with
/// complete metadata and embedded cover art.
pub fn convert_for_export(
    source: &[u8],
    meta: &ExportMetadata,
    format: ExportFormat,
    sample_rate: ExportSampleRate,
    bit_depth: ExportBitDepth,
    bitrate: ExportBitrate,
) -> Result<Vec<u8>, String> {
    if format == ExportFormat::Ogg {
        return Ok(crate::ogg_tag::tag_ogg_vorbis(source, meta));
    }
    let decoded = rustify_audio::decode_audio(source)?;
    let channels = decoded.channels.max(1) as usize;
    let src_rate = decoded.sample_rate.max(1);
    let target_rate = sample_rate.hz().unwrap_or(src_rate);
    let samples = if target_rate != src_rate {
        resample_cubic(&decoded.samples, channels, src_rate, target_rate)
    } else {
        decoded.samples
    };
    let bits = bit_depth.bits();
    let kbps = bitrate.kbps();
    match format {
        ExportFormat::Ogg => unreachable!(),
        ExportFormat::Mp3 => encode_mp3(&samples, target_rate, channels as u8, kbps, meta),
        ExportFormat::Aac => encode_aac(&samples, target_rate, channels as u16, kbps, meta),
        ExportFormat::Opus => encode_opus(&samples, target_rate, channels, kbps, meta),
        ExportFormat::Flac => encode_flac(&samples, target_rate, channels as u8, bits, meta),
        ExportFormat::Wav => Ok(encode_wav(&samples, target_rate, channels as u16, bits, meta)),
        ExportFormat::Alac => encode_alac_m4a(&samples, target_rate, channels as u8, bits, meta),
        ExportFormat::Aiff => Ok(encode_aiff(&samples, target_rate, channels as u16, bits, meta)),
        ExportFormat::Caf => Ok(encode_caf(&samples, target_rate, channels as u16, bits, meta)),
        ExportFormat::Au => Ok(encode_au(&samples, target_rate, channels as u16, bits, meta)),
    }
}

/// Cubic Catmull-Rom resampler for interleaved `f32` PCM.
fn resample_cubic(input: &[f32], channels: usize, src_rate: u32, dst_rate: u32) -> Vec<f32> {
    let src_frames = input.len() / channels;
    if src_frames == 0 || src_rate == dst_rate {
        return input.to_vec();
    }
    let ratio = dst_rate as f64 / src_rate as f64;
    let dst_frames = ((src_frames as f64 * ratio).round() as usize).max(1);
    let mut out = Vec::with_capacity(dst_frames * channels);
    let get = |frame: isize, ch: usize| -> f32 {
        let f = frame.clamp(0, src_frames as isize - 1) as usize;
        input[f * channels + ch]
    };
    for i in 0..dst_frames {
        let pos = i as f64 / ratio;
        let base = pos.floor() as isize;
        let t = (pos - base as f64) as f32;
        let t2 = t * t;
        let t3 = t2 * t;
        for ch in 0..channels {
            let p0 = get(base - 1, ch);
            let p1 = get(base, ch);
            let p2 = get(base + 1, ch);
            let p3 = get(base + 2, ch);
            let v = 0.5
                * ((2.0 * p1)
                    + (-p0 + p2) * t
                    + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
                    + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3);
            out.push(v.clamp(-1.0, 1.0));
        }
    }
    out
}

fn float_to_pcm_i32(sample: f32, bits: u16) -> i32 {
    let s = sample.clamp(-1.0, 1.0) as f64;
    if bits == 24 {
        let max = 8_388_607.0;
        (s * max).round().clamp(-8_388_608.0, max) as i32
    } else {
        let max = 32_767.0;
        (s * max).round().clamp(-32_768.0, max) as i32
    }
}

// ---------------------------------------------------------------------------
// FLAC encoder (valid STREAMINFO + VORBIS_COMMENT + PICTURE + VERBATIM/CONSTANT frames)

fn encode_flac(
    samples: &[f32],
    sample_rate: u32,
    channels: u8,
    bits: u16,
    meta: &ExportMetadata,
) -> Result<Vec<u8>, String> {
    if channels == 0 || channels > 8 {
        return Err("unsupported channel count for FLAC".into());
    }
    const BLOCK_SIZE: usize = 4096;
    let total_frames = (samples.len() / channels as usize) as u64;
    let min_block = (total_frames.min(BLOCK_SIZE as u64)) as u16;
    let max_block = min_block.max(BLOCK_SIZE.min(total_frames.max(1) as usize) as u16);

    let mut out = Vec::with_capacity(samples.len() * (bits as usize / 8) + 4096);
    out.extend_from_slice(b"fLaC");

    // Metadata block 0: STREAMINFO (34 bytes).
    let mut streaminfo = [0u8; 34];
    streaminfo[0..2].copy_from_slice(&min_block.to_be_bytes());
    streaminfo[2..4].copy_from_slice(&max_block.to_be_bytes());
    // min/max frame size left 0 (unknown)
    let sr_ch_bps_ts: u64 = ((sample_rate as u64 & 0xFFFFF) << 44)
        | (((channels as u64 - 1) & 0x7) << 41)
        | (((bits as u64 - 1) & 0x1F) << 36)
        | (total_frames & 0x000F_FFFF_FFFF);
    streaminfo[10..18].copy_from_slice(&sr_ch_bps_ts.to_be_bytes());
    // MD5 left 0 (optional per FLAC spec)

    // Metadata block 4: VORBIS_COMMENT (strip 7-byte "vorbis" packet header and trailing framing bit).
    let full_comment = build_comment_packet("rustify", meta);
    let vorbis_comment = &full_comment[7..full_comment.len() - 1];

    // Metadata block 6: PICTURE (optional).
    let picture = meta
        .cover
        .as_ref()
        .filter(|c| !c.data.is_empty())
        .map(build_flac_picture_block);

    write_flac_metadata_block(&mut out, 0, false, &streaminfo);
    write_flac_metadata_block(&mut out, 4, picture.is_none(), vorbis_comment);
    if let Some(ref pic) = picture {
        write_flac_metadata_block(&mut out, 6, true, pic);
    }

    // Encode audio frames.
    let ch_count = channels as usize;
    let mut frame_num = 0u64;
    let mut pos = 0usize;
    let total_usize = samples.len() / ch_count;
    while pos < total_usize {
        let count = (total_usize - pos).min(BLOCK_SIZE);
        encode_flac_frame(
            &mut out,
            &samples[pos * ch_count..(pos + count) * ch_count],
            count,
            sample_rate,
            channels,
            bits,
            frame_num,
        );
        pos += count;
        frame_num += 1;
    }

    Ok(out)
}

fn write_flac_metadata_block(out: &mut Vec<u8>, kind: u8, is_last: bool, payload: &[u8]) {
    let header = kind | if is_last { 0x80 } else { 0x00 };
    out.push(header);
    let len = payload.len() as u32;
    out.push(((len >> 16) & 0xFF) as u8);
    out.push(((len >> 8) & 0xFF) as u8);
    out.push((len & 0xFF) as u8);
    out.extend_from_slice(payload);
}

fn encode_flac_frame(
    out: &mut Vec<u8>,
    interleaved: &[f32],
    block_size: usize,
    sample_rate: u32,
    channels: u8,
    bits: u16,
    frame_num: u64,
) {
    let frame_start = out.len();
    let mut bw = BitWriter::new();
    // Sync code (14 bits: 0x3FFE), reserved (1 bit: 0), blocking strategy (1 bit: 0 = fixed).
    bw.write_bits(0x3FFE, 14);
    bw.write_bits(0, 1);
    bw.write_bits(0, 1);

    let (bs_code, bs_extra) = match block_size {
        192 => (1, None),
        576 => (2, None),
        1152 => (3, None),
        2304 => (4, None),
        4608 => (5, None),
        256 => (8, None),
        512 => (9, None),
        1024 => (10, None),
        2048 => (11, None),
        4096 => (12, None),
        8192 => (13, None),
        16384 => (14, None),
        32768 => (15, None),
        n if n <= 256 => (6, Some((n - 1, 8))),
        n => (7, Some((n - 1, 16))),
    };
    bw.write_bits(bs_code, 4);

    let (sr_code, sr_extra) = match sample_rate {
        88_200 => (1, None),
        176_400 => (2, None),
        192_000 => (3, None),
        8_000 => (4, None),
        16_000 => (5, None),
        22_050 => (6, None),
        24_000 => (7, None),
        32_000 => (8, None),
        44_100 => (9, None),
        48_000 => (10, None),
        96_000 => (11, None),
        sr if sr % 1000 == 0 && sr / 1000 <= 255 => (12, Some((sr / 1000, 8))),
        sr if sr <= 65_535 => (13, Some((sr, 16))),
        sr if sr % 10 == 0 && sr / 10 <= 65_535 => (14, Some((sr / 10, 16))),
        _ => (0, None), // get from STREAMINFO
    };
    bw.write_bits(sr_code, 4);
    bw.write_bits((channels - 1) as u64, 4);
    let bps_code = match bits {
        8 => 1,
        12 => 2,
        16 => 4,
        20 => 5,
        24 => 6,
        _ => 0,
    };
    bw.write_bits(bps_code, 3);
    bw.write_bits(0, 1); // reserved

    // UTF-8 coded frame number.
    write_utf8_u64(&mut bw, frame_num);

    if let Some((val, nbits)) = bs_extra {
        bw.write_bits(val as u64, nbits);
    }
    if let Some((val, nbits)) = sr_extra {
        bw.write_bits(val as u64, nbits);
    }

    // CRC-8 over header bytes so far.
    let header_bytes = bw.bytes.clone();
    let crc8 = flac_crc8(&header_bytes);
    bw.write_bits(crc8 as u64, 8);

    // Subframes (CONSTANT when all samples identical, otherwise VERBATIM).
    let ch_count = channels as usize;
    for ch in 0..ch_count {
        let first = float_to_pcm_i32(interleaved[ch], bits);
        let constant = (1..block_size).all(|i| float_to_pcm_i32(interleaved[i * ch_count + ch], bits) == first);
        if constant {
            bw.write_bits(0, 1); // zero padding
            bw.write_bits(0, 6); // CONSTANT subframe
            bw.write_bits(0, 1); // no wasted bits
            bw.write_signed(first, bits);
        } else {
            bw.write_bits(0, 1); // zero padding
            bw.write_bits(1, 6); // VERBATIM subframe
            bw.write_bits(0, 1); // no wasted bits
            for i in 0..block_size {
                let s = float_to_pcm_i32(interleaved[i * ch_count + ch], bits);
                bw.write_signed(s, bits);
            }
        }
    }

    bw.align_byte();
    out.extend_from_slice(&bw.bytes);

    // CRC-16 footer over entire frame.
    let crc16 = flac_crc16(&out[frame_start..]);
    out.extend_from_slice(&crc16.to_be_bytes());
}

fn write_utf8_u64(bw: &mut BitWriter, v: u64) {
    if v < 0x80 {
        bw.write_bits(v, 8);
    } else if v < 0x800 {
        bw.write_bits(0xC0 | (v >> 6), 8);
        bw.write_bits(0x80 | (v & 0x3F), 8);
    } else if v < 0x10000 {
        bw.write_bits(0xE0 | (v >> 12), 8);
        bw.write_bits(0x80 | ((v >> 6) & 0x3F), 8);
        bw.write_bits(0x80 | (v & 0x3F), 8);
    } else if v < 0x200000 {
        bw.write_bits(0xF0 | (v >> 18), 8);
        bw.write_bits(0x80 | ((v >> 12) & 0x3F), 8);
        bw.write_bits(0x80 | ((v >> 6) & 0x3F), 8);
        bw.write_bits(0x80 | (v & 0x3F), 8);
    } else {
        bw.write_bits(0xF8 | (v >> 24), 8);
        bw.write_bits(0x80 | ((v >> 18) & 0x3F), 8);
        bw.write_bits(0x80 | ((v >> 12) & 0x3F), 8);
        bw.write_bits(0x80 | ((v >> 6) & 0x3F), 8);
        bw.write_bits(0x80 | (v & 0x3F), 8);
    }
}

struct BitWriter {
    bytes: Vec<u8>,
    acc: u64,
    bits: u32,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            acc: 0,
            bits: 0,
        }
    }

    fn write_bits(&mut self, value: u64, count: u32) {
        let mask = if count == 64 { u64::MAX } else { (1u64 << count) - 1 };
        self.acc = (self.acc << count) | (value & mask);
        self.bits += count;
        while self.bits >= 8 {
            self.bits -= 8;
            self.bytes.push((self.acc >> self.bits) as u8);
        }
    }

    fn write_signed(&mut self, value: i32, bits: u16) {
        let mask = (1u64 << bits) - 1;
        self.write_bits((value as i64 as u64) & mask, bits as u32);
    }

    fn align_byte(&mut self) {
        if self.bits > 0 {
            let pad = 8 - self.bits;
            self.write_bits(0, pad);
        }
    }
}

fn flac_crc8(data: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &b in data {
        crc ^= b;
        for _ in 0..8 {
            if (crc & 0x80) != 0 {
                crc = (crc << 1) ^ 0x07;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

fn flac_crc16(data: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &b in data {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ 0x8005;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

// ---------------------------------------------------------------------------
// WAV encoder (PCM + RIFF LIST INFO + embedded ID3v2.3 chunk with cover art)

fn encode_wav(
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
    bits: u16,
    meta: &ExportMetadata,
) -> Vec<u8> {
    let bytes_per_sample = (bits / 8) as u32;
    let block_align = channels as u16 * (bits / 8);
    let byte_rate = sample_rate * block_align as u32;
    let data_len = (samples.len() as u32).saturating_mul(bytes_per_sample);

    let list_info = build_riff_list_info(meta);
    let id3 = build_id3v23(meta);

    let mut out = Vec::with_capacity(44 + data_len as usize + list_info.len() + id3.len() + 32);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&0u32.to_le_bytes()); // size placeholder
    out.extend_from_slice(b"WAVE");

    // fmt chunk (PCM = 1)
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());

    // data chunk
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    if bits == 24 {
        for &s in samples {
            let v = float_to_pcm_i32(s, 24).to_le_bytes();
            out.extend_from_slice(&v[..3]);
        }
    } else {
        for &s in samples {
            let v = float_to_pcm_i32(s, 16) as i16;
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    if data_len % 2 == 1 {
        out.push(0);
    }

    if !list_info.is_empty() {
        out.extend_from_slice(&list_info);
    }
    if !id3.is_empty() {
        out.extend_from_slice(b"id3 ");
        out.extend_from_slice(&(id3.len() as u32).to_le_bytes());
        out.extend_from_slice(&id3);
        if id3.len() % 2 == 1 {
            out.push(0);
        }
    }

    let riff_size = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&riff_size.to_le_bytes());
    out
}

fn build_riff_list_info(meta: &ExportMetadata) -> Vec<u8> {
    let mut inner = Vec::new();
    let mut push = |tag: &[u8; 4], val: &str| {
        let v = val.trim();
        if v.is_empty() {
            return;
        }
        let mut bytes = v.as_bytes().to_vec();
        bytes.push(0);
        inner.extend_from_slice(tag);
        inner.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        inner.extend_from_slice(&bytes);
        if bytes.len() % 2 == 1 {
            inner.push(0);
        }
    };
    let artist = if !meta.artist_names.trim().is_empty() {
        meta.artist_names.clone()
    } else {
        meta.artists.join(", ")
    };
    push(b"INAM", &meta.title);
    push(b"IART", &artist);
    push(b"IPRD", &meta.album);
    push(b"ICRD", &meta.date);
    if meta.track_number > 0 {
        push(b"ITRK", &meta.track_number.to_string());
    }
    push(b"ICOP", &meta.copyright);

    if inner.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(12 + inner.len());
    out.extend_from_slice(b"LIST");
    out.extend_from_slice(&((4 + inner.len()) as u32).to_le_bytes());
    out.extend_from_slice(b"INFO");
    out.extend_from_slice(&inner);
    out
}

fn build_id3v23(meta: &ExportMetadata) -> Vec<u8> {
    let mut frames = Vec::new();
    let mut push_text = |id: &[u8; 4], val: &str| {
        let v = val.trim();
        if v.is_empty() {
            return;
        }
        // UTF-16LE with BOM (encoding byte 0x01) for full Unicode support in ID3v2.3.
        let mut payload = vec![0x01, 0xFF, 0xFE];
        for unit in v.encode_utf16() {
            payload.extend_from_slice(&unit.to_le_bytes());
        }
        frames.extend_from_slice(id);
        frames.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        frames.extend_from_slice(&[0, 0]);
        frames.extend_from_slice(&payload);
    };

    let artist = if !meta.artist_names.trim().is_empty() {
        meta.artist_names.clone()
    } else {
        meta.artists.join(", ")
    };
    push_text(b"TIT2", &meta.title);
    push_text(b"TPE1", &artist);
    push_text(b"TALB", &meta.album);
    push_text(b"TPE2", &meta.album_artist);
    if meta.track_number > 0 {
        let trck = if meta.track_total > 0 {
            format!("{}/{}", meta.track_number, meta.track_total)
        } else {
            meta.track_number.to_string()
        };
        push_text(b"TRCK", &trck);
    }
    if meta.disc_number > 0 {
        let tpos = if meta.disc_total > 0 {
            format!("{}/{}", meta.disc_number, meta.disc_total)
        } else {
            meta.disc_number.to_string()
        };
        push_text(b"TPOS", &tpos);
    }
    if meta.date.len() >= 4 && meta.date.as_bytes()[..4].iter().all(|b| b.is_ascii_digit()) {
        push_text(b"TYER", &meta.date[..4]);
    }
    push_text(b"TPUB", &meta.label);
    push_text(b"TCOP", &meta.copyright);

    if let Some(cover) = meta.cover.as_ref().filter(|c| !c.data.is_empty()) {
        push_id3_apic(&mut frames, cover);
    }

    if frames.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(10 + frames.len());
    out.extend_from_slice(b"ID3");
    out.extend_from_slice(&[3, 0, 0]); // ID3v2.3, no flags
    out.extend_from_slice(&synchsafe(frames.len() as u32));
    out.extend_from_slice(&frames);
    out
}

fn push_id3_apic(out: &mut Vec<u8>, cover: &CoverArt) {
    let mut payload = Vec::with_capacity(cover.mime.len() + cover.data.len() + 4);
    payload.push(0x00); // ISO-8859-1 for MIME + empty description
    payload.extend_from_slice(cover.mime.as_bytes());
    payload.push(0x00);
    payload.push(0x03); // Front Cover
    payload.push(0x00); // empty description
    payload.extend_from_slice(&cover.data);
    out.extend_from_slice(b"APIC");
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&payload);
}

fn synchsafe(v: u32) -> [u8; 4] {
    [
        ((v >> 21) & 0x7F) as u8,
        ((v >> 14) & 0x7F) as u8,
        ((v >> 7) & 0x7F) as u8,
        (v & 0x7F) as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_meta() -> ExportMetadata {
        ExportMetadata {
            title: "Nightcall".into(),
            artists: vec!["Kavinsky".into()],
            artist_names: "Kavinsky".into(),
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
        }
    }

    #[test]
    fn flac_roundtrips_through_decoder_with_metadata() {
        let samples: Vec<f32> = (0..5000)
            .flat_map(|i| {
                let s = ((i as f32 * 0.05).sin()) * 0.5;
                [s, -s]
            })
            .collect();
        let encoded = encode_flac(&samples, 44_100, 2, 16, &test_meta()).unwrap();
        assert!(encoded.starts_with(b"fLaC"));
        let decoded = rustify_audio::decode_flac(&encoded).unwrap();
        assert_eq!(decoded.sample_rate, 44_100);
        assert_eq!(decoded.channels, 2);
        assert_eq!(decoded.samples.len(), samples.len());
    }

    #[test]
    fn wav_contains_riff_info_and_id3_cover() {
        let samples = vec![0.0f32, 0.25, -0.25, 0.5, -0.5, 0.0];
        let wav = encode_wav(&samples, 48_000, 2, 24, &test_meta());
        assert!(wav.starts_with(b"RIFF"));
        assert_eq!(&wav[8..12], b"WAVE");
        assert!(wav.windows(4).any(|w| w == b"LIST"));
        assert!(wav.windows(4).any(|w| w == b"id3 "));
        assert!(wav.windows(4).any(|w| w == b"APIC"));
    }

    #[test]
    fn cubic_resampler_scales_length() {
        let input = vec![0.0f32; 4410 * 2];
        let out = resample_cubic(&input, 2, 44_100, 48_000);
        assert_eq!(out.len(), 4800 * 2);
    }

    #[test]
    fn aiff_caf_au_and_alac_containers_are_valid() {
        let samples: Vec<f32> = (0..1000)
            .flat_map(|i| {
                let s = (i as f32 * 0.05).sin() * 0.4;
                [s, -s]
            })
            .collect();
        let meta = test_meta();

        let aiff = encode_aiff(&samples, 44_100, 2, 16, &meta);
        assert!(aiff.starts_with(b"FORM"));
        assert_eq!(&aiff[8..12], b"AIFF");
        assert!(aiff.windows(4).any(|w| w == b"ID3 "));
        assert!(aiff.windows(4).any(|w| w == b"APIC"));

        let caf = encode_caf(&samples, 48_000, 2, 24, &meta);
        assert!(caf.starts_with(b"caff"));
        assert!(caf.windows(4).any(|w| w == b"desc"));
        assert!(caf.windows(4).any(|w| w == b"info"));
        assert!(caf.windows(4).any(|w| w == b"data"));

        let au = encode_au(&samples, 44_100, 2, 16, &meta);
        assert!(au.starts_with(b".snd"));
        let au_str = String::from_utf8_lossy(&au);
        assert!(au_str.contains("Title: Nightcall"));

        let m4a = encode_alac_m4a(&samples, 44_100, 2, 16, &meta).unwrap();
        assert_eq!(&m4a[4..8], b"ftyp");
        assert!(m4a.windows(4).any(|w| w == b"moov"));
        assert!(m4a.windows(4).any(|w| w == b"alac"));
        assert!(m4a.windows(4).any(|w| w == b"ilst"));
        assert!(m4a.windows(4).any(|w| w == b"covr"));
        assert!(m4a.windows(4).any(|w| w == b"mdat"));
    }

    #[test]
    fn mp3_aac_and_opus_encode_with_metadata() {
        let samples: Vec<f32> = (0..4800)
            .flat_map(|i| {
                let s = (i as f32 * 0.04).sin() * 0.4;
                [s, -s]
            })
            .collect();
        let meta = test_meta();

        // MP3: ID3v2.3 + APIC + roundtrip decode via symphonia.
        let mp3 = encode_mp3(&samples, 44_100, 2, 192, &meta).unwrap();
        assert!(mp3.starts_with(b"ID3"));
        assert!(mp3.windows(4).any(|w| w == b"APIC"));
        let mp3_dec = rustify_audio::decode_file_bytes(mp3, "mp3").unwrap();
        assert_eq!(mp3_dec.channels, 2);
        assert_eq!(mp3_dec.sample_rate, 44_100);
        assert!(!mp3_dec.samples.is_empty());

        // AAC: ID3v2.3 + APIC + ADTS syncword + roundtrip decode via rusty_aac.
        let aac = encode_aac(&samples, 44_100, 2, 192, &meta).unwrap();
        assert!(aac.starts_with(b"ID3"));
        assert!(aac.windows(4).any(|w| w == b"APIC"));
        let id3_size = id3v2_total_len(&aac);
        let adts_slice = &aac[id3_size..];
        assert!(rusty_aac::is_adts(adts_slice));
        let mut aac_dec = rusty_aac::AacDecoder::new();
        let mut aac_off = 0usize;
        let mut aac_samples = 0usize;
        while aac_off + 7 <= adts_slice.len() {
            let hdr = rusty_aac::parse_adts(&adts_slice[aac_off..]).unwrap();
            let frame_end = (aac_off + hdr.frame_length).min(adts_slice.len());
            if let Ok(decoded) = aac_dec.decode(&adts_slice[aac_off..frame_end], None) {
                aac_samples += decoded.samples.len();
            }
            aac_off = frame_end;
        }
        assert!(aac_samples > 0);

        // Opus: valid Ogg Opus header + OpusTags + cover art + roundtrip decode via rusty-opus.
        let opus = encode_opus(&samples, 44_100, 2, 128, &meta).unwrap();
        assert!(opus.starts_with(b"OggS"));
        assert!(opus.windows(8).any(|w| w == b"OpusHead"));
        assert!(opus.windows(8).any(|w| w == b"OpusTags"));
        let opus_str = String::from_utf8_lossy(&opus);
        assert!(opus_str.contains("METADATA_BLOCK_PICTURE="));
        let mut opus_dec = rusty_opus::OpusDecoder::new(48_000, 2).unwrap();
        let mut out_pcm = vec![0.0f32; 960 * 2];
        let mut decoded_frames = 0usize;
        let mut off = 0usize;
        let mut page_idx = 0usize;
        while off + 27 <= opus.len() && &opus[off..off + 4] == b"OggS" {
            let nseg = opus[off + 26] as usize;
            let body_start = off + 27 + nseg;
            let body_len: usize = opus[off + 27..body_start].iter().map(|&b| b as usize).sum();
            let body = &opus[body_start..body_start + body_len];
            if page_idx >= 2 && !body.starts_with(b"Opus") && !body.is_empty() {
                if let Ok(n) = opus_dec.decode(body, 960, &mut out_pcm) {
                    decoded_frames += n;
                }
            }
            off = body_start + body_len;
            page_idx += 1;
        }
        assert!(decoded_frames > 0);

        // WAV: roundtrip decode via symphonia.
        let wav = encode_wav(&samples, 44_100, 2, 16, &meta);
        let wav_dec = rustify_audio::decode_file_bytes(wav, "wav").unwrap();
        assert_eq!(wav_dec.sample_rate, 44_100);
        assert_eq!(wav_dec.channels, 2);
        assert_eq!(wav_dec.samples.len(), samples.len());
    }
}

#[cfg(test)]
fn id3v2_total_len(data: &[u8]) -> usize {
    if data.len() < 10 || &data[..3] != b"ID3" {
        return 0;
    }
    let size = ((data[6] as usize & 0x7F) << 21)
        | ((data[7] as usize & 0x7F) << 14)
        | ((data[8] as usize & 0x7F) << 7)
        | (data[9] as usize & 0x7F);
    10 + size
}

// ---------------------------------------------------------------------------
// MP3 encoder (pure-Rust shine-rs + prepended ID3v2.3 tags & cover art)

fn encode_mp3(
    samples: &[f32],
    sample_rate: u32,
    channels: u8,
    bitrate_kbps: u32,
    meta: &ExportMetadata,
) -> Result<Vec<u8>, String> {
    let ch = channels.clamp(1, 2);
    let target_sr = if shine_rs::mp3_encoder::SUPPORTED_SAMPLE_RATES.contains(&sample_rate) {
        sample_rate
    } else {
        44_100
    };
    let pcm_f32 = if target_sr != sample_rate {
        resample_cubic(samples, ch as usize, sample_rate, target_sr)
    } else {
        samples.to_vec()
    };
    let mode = if ch == 1 {
        shine_rs::mp3_encoder::StereoMode::Mono
    } else {
        shine_rs::mp3_encoder::StereoMode::JointStereo
    };
    let cfg = shine_rs::Mp3EncoderConfig::new()
        .sample_rate(target_sr)
        .bitrate(bitrate_kbps)
        .channels(ch)
        .stereo_mode(mode);
    let mut enc = shine_rs::Mp3Encoder::new(cfg).map_err(|e| format!("mp3 init failed: {e}"))?;

    let mut out = build_id3v23(meta);
    // Stream in fixed chunks so RAM stays flat regardless of track length.
    const CHUNK_FRAMES: usize = 1152 * 4;
    let chunk_len = CHUNK_FRAMES * ch as usize;
    let mut pcm_i16 = Vec::with_capacity(chunk_len);
    for slice in pcm_f32.chunks(chunk_len) {
        pcm_i16.clear();
        pcm_i16.extend(slice.iter().map(|&s| float_to_pcm_i32(s, 16) as i16));
        let frames = enc
            .encode_interleaved(&pcm_i16)
            .map_err(|e| format!("mp3 encode failed: {e}"))?;
        for f in frames {
            out.extend_from_slice(&f);
        }
    }
    let tail = enc.finish().map_err(|e| format!("mp3 finish failed: {e}"))?;
    out.extend_from_slice(&tail);
    Ok(out)
}

// ---------------------------------------------------------------------------
// AAC-LC encoder (pure-Rust rusty_aac streaming mode + ADTS + ID3v2.3 & cover)

fn encode_aac(
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
    bitrate_kbps: u32,
    meta: &ExportMetadata,
) -> Result<Vec<u8>, String> {
    let ch = channels.clamp(1, 2);
    let target_sr = if rusty_aac::sf_index_for_rate(sample_rate).is_some() {
        sample_rate
    } else {
        44_100
    };
    let pcm = if target_sr != sample_rate {
        resample_cubic(samples, ch as usize, sample_rate, target_sr)
    } else {
        samples.to_vec()
    };

    let cfg = rusty_aac::encode::AacEncoderConfig {
        bitrate_bps: bitrate_kbps * 1000,
        ..Default::default()
    };
    let mut enc = rusty_aac::encode::AacEncoder::new(cfg);
    // Streaming mode keeps memory constant at a few frames for any track length.
    enc.set_streaming(true);

    let mut out = build_id3v23(meta);
    let drain = |enc: &mut rusty_aac::encode::AacEncoder, out: &mut Vec<u8>| {
        while let Ok(pkt) = enc.next_packet() {
            if pkt.data.is_empty() {
                continue;
            }
            let hdr = rusty_aac::AdtsHeader {
                object_type: 2, // AAC-LC (profile 1 + 1)
                sample_rate: target_sr,
                channels: ch,
                frame_length: 7 + pkt.data.len(),
                header_len: 7,
            };
            out.extend_from_slice(&rusty_aac::encode::write_adts_header(&hdr));
            out.extend_from_slice(&pkt.data);
        }
    };

    const CHUNK_FRAMES: usize = 1024 * 4;
    for chunk in pcm.chunks(CHUNK_FRAMES * ch as usize) {
        enc.push_pcm(chunk, ch, target_sr)
            .map_err(|e| format!("aac encode failed: {e}"))?;
        drain(&mut enc, &mut out);
    }
    enc.finish();
    drain(&mut enc, &mut out);
    Ok(out)
}

// ---------------------------------------------------------------------------
// Ogg Opus encoder (pure-Rust rusty-opus at 48 kHz + OpusTags + cover art)

fn encode_opus(
    samples: &[f32],
    sample_rate: u32,
    channels: usize,
    bitrate_kbps: u32,
    meta: &ExportMetadata,
) -> Result<Vec<u8>, String> {
    let ch = channels.clamp(1, 2);
    const OPUS_RATE: u32 = 48_000;
    const FRAME_SIZE: usize = 960; // 20 ms at 48 kHz
    const PRE_SKIP: u16 = 312;

    let pcm = if sample_rate != OPUS_RATE {
        resample_cubic(samples, ch, sample_rate, OPUS_RATE)
    } else {
        samples.to_vec()
    };

    let mut enc = rusty_opus::OpusEncoder::new(OPUS_RATE as i32, ch, rusty_opus::Application::Audio)
        .map_err(|e| format!("opus init failed: {e:?}"))?;
    enc.bitrate_bps = (bitrate_kbps * 1000) as i32;
    enc.complexity = 9;

    let serial = 0x5255_5354u32; // "RUST"
    let mut seq = 0u32;
    let mut out = Vec::with_capacity(pcm.len() / 2 + 4096);

    // Packet 0: OpusHead (BOS page)
    let mut head = Vec::with_capacity(19);
    head.extend_from_slice(b"OpusHead");
    head.push(1); // version
    head.push(ch as u8);
    head.extend_from_slice(&PRE_SKIP.to_le_bytes());
    head.extend_from_slice(&sample_rate.to_le_bytes());
    head.extend_from_slice(&0i16.to_le_bytes()); // output gain
    head.push(0); // channel mapping family 0
    write_single_ogg_packet(&mut out, &head, serial, &mut seq, 0x02, 0);

    // Packet 1: OpusTags (reuse Vorbis comment builder, swap 7-byte header for "OpusTags")
    let vorbis_comment = build_comment_packet("rustify-opus", meta);
    let mut tags = Vec::with_capacity(vorbis_comment.len() + 1);
    tags.extend_from_slice(b"OpusTags");
    tags.extend_from_slice(&vorbis_comment[7..vorbis_comment.len() - 1]);
    write_single_ogg_packet(&mut out, &tags, serial, &mut seq, 0x00, 0);

    // Audio packets (20 ms frames), fixed buffers for zero per-frame allocations.
    let total_frames = pcm.len() / ch;
    let frame_samples = FRAME_SIZE * ch;
    let mut frame_buf = vec![0.0f32; frame_samples];
    let mut packet_buf = vec![0u8; 4000];
    let mut granule = PRE_SKIP as u64;
    let mut pos = 0usize;
    while pos < total_frames {
        let take_frames = (total_frames - pos).min(FRAME_SIZE);
        let take_samples = take_frames * ch;
        frame_buf[..take_samples].copy_from_slice(&pcm[pos * ch..pos * ch + take_samples]);
        if take_samples < frame_samples {
            frame_buf[take_samples..].fill(0.0);
        }
        let n = enc
            .encode(&frame_buf, FRAME_SIZE, &mut packet_buf)
            .map_err(|e| format!("opus encode failed: {e:?}"))?;
        pos += take_frames;
        granule += take_frames as u64;
        let flags = if pos >= total_frames { 0x04 } else { 0x00 }; // EOS on last page
        write_single_ogg_packet(&mut out, &packet_buf[..n], serial, &mut seq, flags, granule);
    }

    Ok(out)
}

fn write_single_ogg_packet(
    out: &mut Vec<u8>,
    packet: &[u8],
    serial: u32,
    seq: &mut u32,
    first_flags: u8,
    granule: u64,
) {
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
        let last = seg_end == segs.len();
        let flags = match (first, last) {
            (true, true) => first_flags,
            (true, false) => first_flags & !0x04,
            (false, true) => 0x01 | (first_flags & 0x04),
            (false, false) => 0x01,
        };
        let g = if last { granule } else { u64::MAX };
        emit_ogg_page(out, flags, g, serial, *seq, page_segs, &packet[body_off..body_off + body_len]);
        *seq = seq.wrapping_add(1);
        seg_off = seg_end;
        body_off += body_len;
        first = false;
    }
}

// ---------------------------------------------------------------------------
// AIFF encoder (big-endian PCM + NAME/AUTH/(c) + embedded ID3v2.3 chunk)

fn encode_aiff(
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
    bits: u16,
    meta: &ExportMetadata,
) -> Vec<u8> {
    let bytes_per_sample = (bits / 8) as u32;
    let num_frames = (samples.len() / channels.max(1) as usize) as u32;
    let pcm_len = samples.len() as u32 * bytes_per_sample;
    let id3 = build_id3v23(meta);

    let mut out = Vec::with_capacity(64 + pcm_len as usize + id3.len() + 128);
    out.extend_from_slice(b"FORM");
    out.extend_from_slice(&0u32.to_be_bytes()); // size placeholder
    out.extend_from_slice(b"AIFF");

    // COMM chunk (18 bytes)
    out.extend_from_slice(b"COMM");
    out.extend_from_slice(&18u32.to_be_bytes());
    out.extend_from_slice(&channels.to_be_bytes());
    out.extend_from_slice(&num_frames.to_be_bytes());
    out.extend_from_slice(&bits.to_be_bytes());
    out.extend_from_slice(&f64_to_ext80(sample_rate as f64));

    // Native AIFF text chunks
    let artist = if !meta.artist_names.trim().is_empty() {
        meta.artist_names.clone()
    } else {
        meta.artists.join(", ")
    };
    push_aiff_text(&mut out, b"NAME", &meta.title);
    push_aiff_text(&mut out, b"AUTH", &artist);
    push_aiff_text(&mut out, b"(c) ", &meta.copyright);

    // SSND chunk
    out.extend_from_slice(b"SSND");
    out.extend_from_slice(&(8 + pcm_len).to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes()); // offset
    out.extend_from_slice(&0u32.to_be_bytes()); // blockSize
    if bits == 24 {
        for &s in samples {
            let v = float_to_pcm_i32(s, 24).to_be_bytes();
            out.extend_from_slice(&v[1..4]);
        }
    } else {
        for &s in samples {
            let v = float_to_pcm_i32(s, 16) as i16;
            out.extend_from_slice(&v.to_be_bytes());
        }
    }
    if pcm_len % 2 == 1 {
        out.push(0);
    }

    // Embedded ID3v2.3 chunk (full tags + APIC cover art)
    if !id3.is_empty() {
        out.extend_from_slice(b"ID3 ");
        out.extend_from_slice(&(id3.len() as u32).to_be_bytes());
        out.extend_from_slice(&id3);
        if id3.len() % 2 == 1 {
            out.push(0);
        }
    }

    let form_size = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&form_size.to_be_bytes());
    out
}

fn push_aiff_text(out: &mut Vec<u8>, id: &[u8; 4], val: &str) {
    let v = val.trim();
    if v.is_empty() {
        return;
    }
    let bytes = v.as_bytes();
    out.extend_from_slice(id);
    out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    out.extend_from_slice(bytes);
    if bytes.len() % 2 == 1 {
        out.push(0);
    }
}

/// Converts a positive finite `f64` to IEEE 754 80-bit extended float (AIFF sample rate).
fn f64_to_ext80(val: f64) -> [u8; 10] {
    if !(val > 0.0) {
        return [0u8; 10];
    }
    let bits = val.to_bits();
    let exp_f64 = ((bits >> 52) & 0x7FF) as i32 - 1023;
    let mant_f64 = (bits & 0x000F_FFFF_FFFF_FFFF) | 0x0010_0000_0000_0000;
    let exp_ext = (exp_f64 + 16383) as u16;
    let mant_ext = (mant_f64 as u64) << 11;
    let mut out = [0u8; 10];
    out[0..2].copy_from_slice(&exp_ext.to_be_bytes());
    out[2..10].copy_from_slice(&mant_ext.to_be_bytes());
    out
}

// ---------------------------------------------------------------------------
// CAF encoder (Apple Core Audio Format, big-endian PCM + info chunk)

fn encode_caf(
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
    bits: u16,
    meta: &ExportMetadata,
) -> Vec<u8> {
    let bytes_per_sample = (bits / 8) as u32;
    let bytes_per_packet = channels as u32 * bytes_per_sample;
    let pcm_len = (samples.len() as u64).saturating_mul(bytes_per_sample as u64);

    let mut out = Vec::with_capacity(128 + pcm_len as usize);
    // File header
    out.extend_from_slice(b"caff");
    out.extend_from_slice(&1u16.to_be_bytes()); // version
    out.extend_from_slice(&0u16.to_be_bytes()); // flags

    // desc chunk (32 bytes)
    out.extend_from_slice(b"desc");
    out.extend_from_slice(&32i64.to_be_bytes());
    out.extend_from_slice(&(sample_rate as f64).to_be_bytes());
    out.extend_from_slice(b"lpcm");
    out.extend_from_slice(&0u32.to_be_bytes()); // flags: big-endian signed integer
    out.extend_from_slice(&bytes_per_packet.to_be_bytes());
    out.extend_from_slice(&1u32.to_be_bytes()); // frames per packet
    out.extend_from_slice(&(channels as u32).to_be_bytes());
    out.extend_from_slice(&(bits as u32).to_be_bytes());

    // info chunk (key/value metadata dictionary)
    let mut info_pairs: Vec<(&str, String)> = Vec::new();
    let artist = if !meta.artist_names.trim().is_empty() {
        meta.artist_names.clone()
    } else {
        meta.artists.join(", ")
    };
    let mut push = |k: &'static str, v: &str| {
        if !v.trim().is_empty() {
            info_pairs.push((k, v.trim().to_string()));
        }
    };
    push("title", &meta.title);
    push("artist", &artist);
    push("album", &meta.album);
    push("album artist", &meta.album_artist);
    if meta.track_number > 0 {
        let t = if meta.track_total > 0 {
            format!("{}/{}", meta.track_number, meta.track_total)
        } else {
            meta.track_number.to_string()
        };
        push("track number", &t);
    }
    if meta.disc_number > 0 {
        push("disc number", &meta.disc_number.to_string());
    }
    push("year", &meta.date);
    push("publisher", &meta.label);
    push("copyright", &meta.copyright);

    if !info_pairs.is_empty() {
        let mut info = Vec::new();
        info.extend_from_slice(&(info_pairs.len() as u32).to_be_bytes());
        for (k, v) in info_pairs {
            info.extend_from_slice(k.as_bytes());
            info.push(0);
            info.extend_from_slice(v.as_bytes());
            info.push(0);
        }
        out.extend_from_slice(b"info");
        out.extend_from_slice(&(info.len() as i64).to_be_bytes());
        out.extend_from_slice(&info);
    }

    // data chunk
    out.extend_from_slice(b"data");
    out.extend_from_slice(&((4 + pcm_len) as i64).to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes()); // edit count
    if bits == 24 {
        for &s in samples {
            let v = float_to_pcm_i32(s, 24).to_be_bytes();
            out.extend_from_slice(&v[1..4]);
        }
    } else {
        for &s in samples {
            let v = float_to_pcm_i32(s, 16) as i16;
            out.extend_from_slice(&v.to_be_bytes());
        }
    }
    out
}

// ---------------------------------------------------------------------------
// AU encoder (Sun/NeXT big-endian PCM with text annotation header)

fn encode_au(
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
    bits: u16,
    meta: &ExportMetadata,
) -> Vec<u8> {
    let bytes_per_sample = (bits / 8) as u32;
    let data_len = (samples.len() as u32).saturating_mul(bytes_per_sample);
    let encoding: u32 = if bits == 24 { 4 } else { 3 }; // 3 = 16-bit PCM, 4 = 24-bit PCM

    let artist = if !meta.artist_names.trim().is_empty() {
        meta.artist_names.clone()
    } else {
        meta.artists.join(", ")
    };
    let mut ann = String::new();
    if !meta.title.trim().is_empty() {
        ann.push_str(&format!("Title: {}\n", meta.title.trim()));
    }
    if !artist.trim().is_empty() {
        ann.push_str(&format!("Artist: {}\n", artist.trim()));
    }
    if !meta.album.trim().is_empty() {
        ann.push_str(&format!("Album: {}\n", meta.album.trim()));
    }
    if meta.track_number > 0 {
        ann.push_str(&format!("Track: {}\n", meta.track_number));
    }
    if !meta.date.trim().is_empty() {
        ann.push_str(&format!("Date: {}\n", meta.date.trim()));
    }
    if !meta.copyright.trim().is_empty() {
        ann.push_str(&format!("Copyright: {}\n", meta.copyright.trim()));
    }
    let mut ann_bytes = ann.into_bytes();
    while ann_bytes.len() < 8 || ann_bytes.len() % 8 != 0 {
        ann_bytes.push(0);
    }

    let data_offset = 24 + ann_bytes.len() as u32;
    let mut out = Vec::with_capacity(data_offset as usize + data_len as usize);
    out.extend_from_slice(b".snd");
    out.extend_from_slice(&data_offset.to_be_bytes());
    out.extend_from_slice(&data_len.to_be_bytes());
    out.extend_from_slice(&encoding.to_be_bytes());
    out.extend_from_slice(&sample_rate.to_be_bytes());
    out.extend_from_slice(&(channels as u32).to_be_bytes());
    out.extend_from_slice(&ann_bytes);
    if bits == 24 {
        for &s in samples {
            let v = float_to_pcm_i32(s, 24).to_be_bytes();
            out.extend_from_slice(&v[1..4]);
        }
    } else {
        for &s in samples {
            let v = float_to_pcm_i32(s, 16) as i16;
            out.extend_from_slice(&v.to_be_bytes());
        }
    }
    out
}

// ---------------------------------------------------------------------------
// ALAC in M4A (ISO BMFF container + iTunes metadata + cover art + raw ALAC frames)

fn encode_alac_m4a(
    samples: &[f32],
    sample_rate: u32,
    channels: u8,
    bits: u16,
    meta: &ExportMetadata,
) -> Result<Vec<u8>, String> {
    if channels != 1 && channels != 2 {
        return Err("ALAC export supports mono and stereo audio".into());
    }
    const FRAME_LENGTH: usize = 4096;
    let ch_count = channels as usize;
    let total_frames = samples.len() / ch_count;
    if total_frames == 0 {
        return Err("no audio samples to export".into());
    }

    // Build ALAC raw-PCM packets (uncompressed = 1, valid per Apple ALAC spec).
    let mut mdat_payload = Vec::new();
    let mut packet_sizes: Vec<u32> = Vec::new();
    let mut frame_counts: Vec<u32> = Vec::new();
    let mut max_frame_bytes = 0u32;

    let mut pos = 0usize;
    while pos < total_frames {
        let count = (total_frames - pos).min(FRAME_LENGTH);
        let mut bw = BitWriter::new();
        // Element tag: SCE (0) for mono, CPE (1) for stereo.
        let tag = if channels == 2 { 1 } else { 0 };
        bw.write_bits(tag, 3);
        bw.write_bits(0, 4); // element instance tag
        bw.write_bits(0, 12); // unused
        let has_size = count != FRAME_LENGTH;
        bw.write_bits(has_size as u64, 1);
        bw.write_bits(0, 2); // unused / shift = 0
        bw.write_bits(1, 1); // is_uncompressed = 1 (verbatim raw PCM)
        if has_size {
            bw.write_bits(count as u64, 32);
        }
        for i in 0..count {
            for ch in 0..ch_count {
                let s = float_to_pcm_i32(samples[(pos + i) * ch_count + ch], bits);
                bw.write_signed(s, bits);
            }
        }
        bw.write_bits(7, 3); // ID_END
        bw.align_byte();

        let len = bw.bytes.len() as u32;
        max_frame_bytes = max_frame_bytes.max(len);
        packet_sizes.push(len);
        frame_counts.push(count as u32);
        mdat_payload.extend_from_slice(&bw.bytes);
        pos += count;
    }

    // ftyp box
    let mut ftyp = Vec::new();
    ftyp.extend_from_slice(b"M4A ");
    ftyp.extend_from_slice(&0u32.to_be_bytes());
    ftyp.extend_from_slice(b"M4A mp42isom");
    let ftyp_box = mp4_box(b"ftyp", &ftyp);

    // Build moov twice so stco chunk offset points accurately to mdat payload.
    let build_moov = |mdat_data_offset: u32| -> Vec<u8> {
        let mvhd = build_mvhd(sample_rate, total_frames as u64);
        let tkhd = build_tkhd(sample_rate, total_frames as u64);
        let mdhd = build_mdhd(sample_rate, total_frames as u64);
        let hdlr = build_hdlr(b"soun", "SoundHandler");
        let smhd = mp4_fullbox(b"smhd", 0, 0, &[0u8; 4]);
        let dinf = mp4_box(
            b"dinf",
            &mp4_fullbox(
                b"dref",
                0,
                0,
                &[0, 0, 0, 1]
                    .into_iter()
                    .chain(mp4_fullbox(b"url ", 0, 1, &[]))
                    .collect::<Vec<u8>>(),
            ),
        );
        let alac_cfg = build_alac_config(FRAME_LENGTH as u32, bits as u8, channels, max_frame_bytes, sample_rate);
        let mut alac_entry = Vec::new();
        alac_entry.extend_from_slice(&[0u8; 6]); // reserved
        alac_entry.extend_from_slice(&1u16.to_be_bytes()); // data ref index
        alac_entry.extend_from_slice(&[0u8; 8]); // reserved
        alac_entry.extend_from_slice(&(channels as u16).to_be_bytes());
        alac_entry.extend_from_slice(&bits.to_be_bytes());
        alac_entry.extend_from_slice(&[0u8; 4]); // reserved
        alac_entry.extend_from_slice(&(sample_rate.min(u16::MAX as u32) as u16).to_be_bytes());
        alac_entry.extend_from_slice(&0u16.to_be_bytes());
        alac_entry.extend_from_slice(&mp4_fullbox(b"alac", 0, 0, &alac_cfg));
        let stsd = mp4_fullbox(
            b"stsd",
            0,
            0,
            &1u32
                .to_be_bytes()
                .into_iter()
                .chain(mp4_box(b"alac", &alac_entry))
                .collect::<Vec<u8>>(),
        );
        let stts = build_stts(&frame_counts);
        let stsc = mp4_fullbox(
            b"stsc",
            0,
            0,
            &[
                1u32.to_be_bytes(),
                1u32.to_be_bytes(),
                (packet_sizes.len() as u32).to_be_bytes(),
                1u32.to_be_bytes(),
            ]
            .concat(),
        );
        let mut stsz_body = Vec::with_capacity(8 + packet_sizes.len() * 4);
        stsz_body.extend_from_slice(&0u32.to_be_bytes());
        stsz_body.extend_from_slice(&(packet_sizes.len() as u32).to_be_bytes());
        for sz in &packet_sizes {
            stsz_body.extend_from_slice(&sz.to_be_bytes());
        }
        let stsz = mp4_fullbox(b"stsz", 0, 0, &stsz_body);
        let stco = mp4_fullbox(
            b"stco",
            0,
            0,
            &[1u32.to_be_bytes(), mdat_data_offset.to_be_bytes()].concat(),
        );
        let stbl = mp4_box(b"stbl", &[stsd, stts, stsc, stsz, stco].concat());
        let minf = mp4_box(b"minf", &[smhd, dinf, stbl].concat());
        let mdia = mp4_box(b"mdia", &[mdhd, hdlr, minf].concat());
        let trak = mp4_box(b"trak", &[tkhd, mdia].concat());
        let udta = build_itunes_udta(meta);
        mp4_box(b"moov", &[mvhd, trak, udta].concat())
    };

    let moov_est = build_moov(0);
    let mdat_data_offset = (ftyp_box.len() + moov_est.len() + 8) as u32;
    let moov_box = build_moov(mdat_data_offset);
    let mdat_box = mp4_box(b"mdat", &mdat_payload);

    let mut out = Vec::with_capacity(ftyp_box.len() + moov_box.len() + mdat_box.len());
    out.extend_from_slice(&ftyp_box);
    out.extend_from_slice(&moov_box);
    out.extend_from_slice(&mdat_box);
    Ok(out)
}

fn mp4_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(&((8 + payload.len()) as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    out
}

fn mp4_fullbox(kind: &[u8; 4], version: u8, flags: u32, payload: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(4 + payload.len());
    body.push(version);
    body.push(((flags >> 16) & 0xFF) as u8);
    body.push(((flags >> 8) & 0xFF) as u8);
    body.push((flags & 0xFF) as u8);
    body.extend_from_slice(payload);
    mp4_box(kind, &body)
}

fn build_mvhd(timescale: u32, duration: u64) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&0u32.to_be_bytes()); // created
    b.extend_from_slice(&0u32.to_be_bytes()); // modified
    b.extend_from_slice(&timescale.to_be_bytes());
    b.extend_from_slice(&(duration as u32).to_be_bytes());
    b.extend_from_slice(&0x0001_0000u32.to_be_bytes()); // rate 1.0
    b.extend_from_slice(&0x0100u16.to_be_bytes()); // volume 1.0
    b.extend_from_slice(&[0u8; 10]); // reserved
    let matrix: [u32; 9] = [0x0001_0000, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000];
    for m in matrix {
        b.extend_from_slice(&m.to_be_bytes());
    }
    b.extend_from_slice(&[0u8; 24]); // pre-defined
    b.extend_from_slice(&2u32.to_be_bytes()); // next track ID
    mp4_fullbox(b"mvhd", 0, 0, &b)
}

fn build_tkhd(timescale: u32, duration: u64) -> Vec<u8> {
    let _ = timescale;
    let mut b = Vec::new();
    b.extend_from_slice(&0u32.to_be_bytes()); // created
    b.extend_from_slice(&0u32.to_be_bytes()); // modified
    b.extend_from_slice(&1u32.to_be_bytes()); // track ID
    b.extend_from_slice(&0u32.to_be_bytes()); // reserved
    b.extend_from_slice(&(duration as u32).to_be_bytes());
    b.extend_from_slice(&[0u8; 8]); // reserved
    b.extend_from_slice(&0u16.to_be_bytes()); // layer
    b.extend_from_slice(&0u16.to_be_bytes()); // alternate group
    b.extend_from_slice(&0x0100u16.to_be_bytes()); // volume
    b.extend_from_slice(&0u16.to_be_bytes()); // reserved
    let matrix: [u32; 9] = [0x0001_0000, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000];
    for m in matrix {
        b.extend_from_slice(&m.to_be_bytes());
    }
    b.extend_from_slice(&0u32.to_be_bytes()); // width
    b.extend_from_slice(&0u32.to_be_bytes()); // height
    mp4_fullbox(b"tkhd", 0, 3, &b) // enabled | in_movie
}

fn build_mdhd(timescale: u32, duration: u64) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&0u32.to_be_bytes());
    b.extend_from_slice(&0u32.to_be_bytes());
    b.extend_from_slice(&timescale.to_be_bytes());
    b.extend_from_slice(&(duration as u32).to_be_bytes());
    b.extend_from_slice(&0x55C4u16.to_be_bytes()); // "und"
    b.extend_from_slice(&0u16.to_be_bytes());
    mp4_fullbox(b"mdhd", 0, 0, &b)
}

fn build_hdlr(handler_type: &[u8; 4], name: &str) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&0u32.to_be_bytes());
    b.extend_from_slice(handler_type);
    b.extend_from_slice(&[0u8; 12]);
    b.extend_from_slice(name.as_bytes());
    b.push(0);
    mp4_fullbox(b"hdlr", 0, 0, &b)
}

fn build_alac_config(
    frame_length: u32,
    bit_depth: u8,
    channels: u8,
    max_frame_bytes: u32,
    sample_rate: u32,
) -> Vec<u8> {
    let mut c = Vec::with_capacity(24);
    c.extend_from_slice(&frame_length.to_be_bytes());
    c.push(0); // compatible version
    c.push(bit_depth);
    c.push(40); // pb
    c.push(10); // mb
    c.push(14); // kb
    c.push(channels);
    c.extend_from_slice(&255u16.to_be_bytes()); // maxRun
    c.extend_from_slice(&max_frame_bytes.to_be_bytes());
    c.extend_from_slice(&(sample_rate * channels as u32 * bit_depth as u32).to_be_bytes()); // avgBitRate
    c.extend_from_slice(&sample_rate.to_be_bytes());
    c
}

fn build_stts(frame_counts: &[u32]) -> Vec<u8> {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for &c in frame_counts {
        if let Some(last) = runs.last_mut().filter(|(_, d)| *d == c) {
            last.0 += 1;
        } else {
            runs.push((1, c));
        }
    }
    let mut b = Vec::with_capacity(4 + runs.len() * 8);
    b.extend_from_slice(&(runs.len() as u32).to_be_bytes());
    for (n, d) in runs {
        b.extend_from_slice(&n.to_be_bytes());
        b.extend_from_slice(&d.to_be_bytes());
    }
    mp4_fullbox(b"stts", 0, 0, &b)
}

fn build_itunes_udta(meta: &ExportMetadata) -> Vec<u8> {
    let mut ilst = Vec::new();
    let artist = if !meta.artist_names.trim().is_empty() {
        meta.artist_names.clone()
    } else {
        meta.artists.join(", ")
    };
    push_ilst_text(&mut ilst, b"\xa9nam", &meta.title);
    push_ilst_text(&mut ilst, b"\xa9ART", &artist);
    push_ilst_text(&mut ilst, b"\xa9alb", &meta.album);
    push_ilst_text(&mut ilst, b"aART", &meta.album_artist);
    push_ilst_text(&mut ilst, b"\xa9day", &meta.date);
    push_ilst_text(&mut ilst, b"cprt", &meta.copyright);
    if meta.track_number > 0 {
        let mut v = [0u8; 8];
        v[2..4].copy_from_slice(&(meta.track_number as u16).to_be_bytes());
        v[4..6].copy_from_slice(&(meta.track_total as u16).to_be_bytes());
        ilst.extend_from_slice(&mp4_box(b"trkn", &mp4_fullbox(b"data", 0, 0, &[&[0u8; 4], &v[..]].concat())));
    }
    if meta.disc_number > 0 {
        let mut v = [0u8; 6];
        v[2..4].copy_from_slice(&(meta.disc_number as u16).to_be_bytes());
        v[4..6].copy_from_slice(&(meta.disc_total as u16).to_be_bytes());
        ilst.extend_from_slice(&mp4_box(b"disk", &mp4_fullbox(b"data", 0, 0, &[&[0u8; 4], &v[..]].concat())));
    }
    if let Some(cover) = meta.cover.as_ref().filter(|c| !c.data.is_empty()) {
        let flag = if cover.mime == "image/png" { 14 } else { 13 };
        let mut data_payload = vec![0u8; 4]; // locale
        data_payload.extend_from_slice(&cover.data);
        ilst.extend_from_slice(&mp4_box(b"covr", &mp4_fullbox(b"data", 0, flag, &data_payload)));
    }
    let hdlr = build_hdlr(b"mdir", "");
    let meta_box = mp4_fullbox(b"meta", 0, 0, &[hdlr, mp4_box(b"ilst", &ilst)].concat());
    mp4_box(b"udta", &meta_box)
}

fn push_ilst_text(out: &mut Vec<u8>, atom: &[u8; 4], val: &str) {
    let v = val.trim();
    if v.is_empty() {
        return;
    }
    let mut data_payload = vec![0u8; 4]; // locale
    data_payload.extend_from_slice(v.as_bytes());
    out.extend_from_slice(&mp4_box(atom, &mp4_fullbox(b"data", 0, 1, &data_payload)));
}
