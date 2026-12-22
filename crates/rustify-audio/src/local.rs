//! Local audio file decoding/probing (MP3, AAC/M4A, FLAC, Ogg Vorbis, WAV)
//! using Symphonia. Used for local-files playback and scanning.

use crate::growing::{GrowingAudio, GrowingReader};
use crate::ogg::DecodedAudio;
use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions};
use symphonia::core::errors::{Error as SymError, SeekErrorKind};
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

fn extension_of(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub fn decode_file(path: &Path) -> Result<DecodedAudio, String> {
    StreamDecoder::file(path)?.decode_all()
}

/// Decodes an in-memory audio file. `ext` is a format hint such as `mp3`,
/// `m4a`, `flac`, `ogg`, `wav`.
pub fn decode_file_bytes(data: Vec<u8>, ext: &str) -> Result<DecodedAudio, String> {
    StreamDecoder::open(Box::new(Cursor::new(data)), ext)?.decode_all()
}

struct AudioBytes(Arc<Vec<u8>>, std::ops::Range<usize>);

impl AsRef<[u8]> for AudioBytes {
    fn as_ref(&self) -> &[u8] {
        &self.0[self.1.clone()]
    }
}

/// Keeps only the current decoded packet. The first is decoded synchronously
/// so the output starts with a known rate, channel count and valid audio.
pub struct StreamDecoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track: u32,
    start_ts: u64,
    packet_ts: u64,
    time_base: Option<symphonia::core::units::TimeBase>,
    packet: Option<SampleBuffer<f32>>,
    skip: usize,
    pub(crate) rate: u32,
    pub(crate) channels: usize,
    pub(crate) duration_ms: u64,
    /// The download being played, and whether the open reader can seek in it.
    growing: Option<(Arc<GrowingAudio>, bool)>,
}

impl StreamDecoder {
    pub fn file(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
        Self::open(Box::new(file), &extension_of(path))
    }

    pub fn cached(file: File) -> Result<Self, String> {
        Self::container(Box::new(file))
    }

    /// Plays a download from its start while the rest is still arriving.
    /// Blocks until the first packet can be decoded.
    pub fn growing(audio: Arc<GrowingAudio>) -> Result<Self, String> {
        let source = GrowingReader::new(&audio);
        let seekable = source.is_seekable();
        let mut stream = Self::container(Box::new(source))?;
        stream.growing = Some((audio, seekable));
        Ok(stream)
    }

    fn container(source: Box<dyn MediaSource>) -> Result<Self, String> {
        let mut source = MediaSourceStream::new(source, Default::default());
        let mut header = [0; 27];
        source.read_exact(&mut header).map_err(|e| e.to_string())?;
        if header.starts_with(b"fLaC") {
            source.rewind().map_err(|e| e.to_string())?;
            return Self::probe(source, "flac");
        }
        // Skip any leading Ogg metadata pages without reading the whole episode.
        let mut offset = 0;
        while header.starts_with(b"OggS") {
            let mut lacing = [0u8; 255];
            let segments = &mut lacing[..header[26] as usize];
            source.read_exact(segments).map_err(|e| e.to_string())?;
            let body = segments.iter().map(|&n| n as u64).sum::<u64>();
            let mut magic = [0; 7];
            if body >= 7 {
                source.read_exact(&mut magic).map_err(|e| e.to_string())?;
                if &magic == b"\x01vorbis" {
                    source
                        .seek(SeekFrom::Start(offset))
                        .map_err(|e| e.to_string())?;
                    return Self::probe(source, "ogg");
                }
            }
            offset += 27 + segments.len() as u64 + body;
            source
                .seek(SeekFrom::Start(offset))
                .map_err(|e| e.to_string())?;
            source.read_exact(&mut header).map_err(|e| e.to_string())?;
        }
        Err("unrecognized cached audio".into())
    }

    pub fn audio(data: Arc<Vec<u8>>) -> Result<Self, String> {
        let (range, ext) = if data.starts_with(b"fLaC") {
            (0..data.len(), "flac")
        } else {
            let (start, end) = crate::ogg::ogg_stream_bounds(&data)?;
            (start..end, "ogg")
        };
        Self::open(Box::new(Cursor::new(AudioBytes(data, range))), ext)
    }

    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    fn open(source: Box<dyn MediaSource>, ext: &str) -> Result<Self, String> {
        Self::probe(MediaSourceStream::new(source, Default::default()), ext)
    }

    fn probe(mss: MediaSourceStream, ext: &str) -> Result<Self, String> {
        let mut hint = Hint::new();
        if !ext.is_empty() {
            hint.with_extension(ext);
        }
        let format_opts = FormatOptions {
            enable_gapless: true,
            ..Default::default()
        };
        let probed = symphonia::default::get_probe()
            .format(&hint, mss, &format_opts, &MetadataOptions::default())
            .map_err(|e| format!("probe: {e}"))?;
        let format = probed.format;
        let track = format
            .default_track()
            .ok_or_else(|| "no audio track in file".to_string())?;
        let track_id = track.id;
        let codec_params = track.codec_params.clone();
        let decoder = symphonia::default::get_codecs()
            .make(&codec_params, &DecoderOptions::default())
            .map_err(|e| format!("codec: {e}"))?;
        let mut stream = Self {
            format,
            decoder,
            track: track_id,
            start_ts: codec_params.start_ts,
            packet_ts: 0,
            time_base: codec_params.time_base,
            packet: None,
            skip: 0,
            rate: 0,
            channels: 0,
            duration_ms: 0,
            growing: None,
        };
        if !stream.advance()? {
            return Err("decoded zero audio samples".into());
        }
        stream.duration_ms =
            codec_params.n_frames.unwrap_or(0).saturating_mul(1000) / stream.rate as u64;
        Ok(stream)
    }

    pub(crate) fn samples(&self) -> &[f32] {
        self.packet
            .as_ref()
            .map_or(&[], |buf| &buf.samples()[self.skip..])
    }

    pub(crate) fn seek(&mut self, frame: u64) -> Result<bool, String> {
        // Let codecs with overlap (Vorbis, MP3) rebuild their history before
        // the requested frame. Discard the preroll, including the packet prefix.
        let start = frame.saturating_sub(self.rate as u64 / 10);
        let (num, den) = self.time_base.map_or((1, 1), |tb| {
            (tb.numer as u64 * self.rate as u64, tb.denom as u64)
        });
        let ts = self.start_ts + start.saturating_mul(den) / num;
        // A reader opened during the download only moves forward. Start over:
        // with a seekable one if everything has arrived by now, otherwise skip
        // ahead from the start as the bytes come in.
        if let Some((audio, false)) = &self.growing {
            let (rate, channels, duration_ms) = (self.rate, self.channels, self.duration_ms);
            let next = Self::growing(audio.clone())?;
            if (next.rate, next.channels) != (rate, channels) {
                return Err("invalid or changing audio format".into());
            }
            *self = next;
            self.duration_ms = self.duration_ms.max(duration_ms);
            // The first packet is already decoded and out of the reader's
            // reach, so positions close to it are found by decoding on.
            if start < self.rate as u64 {
                while !self.skip_to(frame, num, den) {
                    if !self.advance()? {
                        return Ok(false);
                    }
                }
                return Ok(true);
            }
        }
        match self.format.seek(
            SeekMode::Accurate,
            SeekTo::TimeStamp {
                ts,
                track_id: self.track,
            },
        ) {
            Ok(_) => {}
            // Past the last sample: the track is over, not broken.
            Err(SymError::SeekError(SeekErrorKind::OutOfRange)) => return Ok(false),
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                return Ok(false)
            }
            Err(e) => return Err(format!("seek: {e}")),
        }
        self.decoder.reset();
        while self.advance()? {
            if self.skip_to(frame, num, den) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Drops the samples before `frame` from the current packet. False if the
    /// packet ends before it.
    fn skip_to(&mut self, frame: u64, num: u64, den: u64) -> bool {
        // A preroll packet can decode to zero frames (notably Vorbis).
        let packet_frame = self
            .packet_ts
            .saturating_sub(self.start_ts)
            .saturating_mul(num)
            / den;
        let skip = frame.saturating_sub(packet_frame);
        let count = (self.samples().len() / self.channels) as u64;
        if skip < count {
            self.skip = skip as usize * self.channels;
        }
        skip < count
    }

    pub(crate) fn advance(&mut self) -> Result<bool, String> {
        self.skip = 0;
        loop {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    return Ok(false)
                }
                Err(SymError::ResetRequired) => return Ok(false),
                Err(e) => return Err(format!("packet: {e}")),
            };
            if packet.track_id() != self.track {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(decoded) => {
                    let spec = *decoded.spec();
                    let channels = spec.channels.count();
                    if spec.rate == 0
                        || channels == 0
                        || (self.rate != 0 && (spec.rate != self.rate || channels != self.channels))
                    {
                        return Err("invalid or changing audio format".into());
                    }
                    self.rate = spec.rate;
                    self.channels = channels;
                    if decoded.frames() == 0 {
                        continue;
                    }
                    if self
                        .packet
                        .as_ref()
                        .is_none_or(|b| b.capacity() < decoded.frames() * channels)
                    {
                        self.packet = Some(SampleBuffer::new(decoded.capacity() as u64, spec));
                    }
                    let buf = self.packet.as_mut().unwrap();
                    buf.copy_interleaved_ref(decoded);
                    self.packet_ts = packet.ts();
                    return Ok(true);
                }
                Err(SymError::DecodeError(_)) => continue,
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    return Ok(false)
                }
                Err(e) => return Err(format!("decode: {e}")),
            }
        }
    }

    fn decode_all(mut self) -> Result<DecodedAudio, String> {
        let mut samples = self.samples().to_vec();
        while self.advance()? {
            samples.extend_from_slice(self.samples());
        }
        Ok(DecodedAudio {
            sample_rate: self.rate,
            channels: self.channels as u16,
            samples,
        })
    }
}

/// Cheaply probes a local audio file for its duration in milliseconds.
pub fn probe_duration_ms(path: &Path) -> Option<u64> {
    let file = File::open(path).ok()?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    let ext = extension_of(path);
    if !ext.is_empty() {
        hint.with_extension(&ext);
    }
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .ok()?;
    let track = probed.format.default_track()?;
    let cp = &track.codec_params;
    let rate = cp.sample_rate? as u64;
    let frames = cp.n_frames?;
    if rate == 0 || frames == 0 {
        None
    } else {
        Some(frames.saturating_mul(1000) / rate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav() -> Vec<u8> {
        let mut bytes = b"RIFF".to_vec();
        bytes.extend(32036u32.to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16u32.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(8000u32.to_le_bytes());
        bytes.extend(16000u32.to_le_bytes());
        bytes.extend(2u16.to_le_bytes());
        bytes.extend(16u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(32000u32.to_le_bytes());
        for sample in 0i16..16000 {
            bytes.extend(sample.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn packet_seek_and_rewind_after_eof() {
        let mut stream = StreamDecoder::open(Box::new(Cursor::new(wav())), "wav").unwrap();
        assert_eq!(stream.duration_ms, 2000);
        assert!(stream.samples().len() < 16000);
        for frame in [12345, 80, 15999, 0] {
            assert!(stream.seek(frame).unwrap());
            assert_eq!(stream.samples()[0], frame as f32 / 32768.);
            if frame == 15999 {
                assert_eq!(stream.samples().len(), 1);
                assert!(!stream.advance().unwrap());
            }
        }
    }

    #[test]
    fn full_decode_preserves_packet_boundaries() {
        let audio = decode_file_bytes(wav(), "wav").unwrap();
        assert_eq!(audio.samples.len(), 16000);
        for (i, sample) in audio.samples.iter().enumerate() {
            assert_eq!(*sample, i as f32 / 32768.);
        }
    }

    const SWEEP_OGG: &[u8] = include_bytes!("../testdata/sweep.ogg");
    const SWEEP_FLAC: &[u8] = include_bytes!("../testdata/sweep.flac");

    fn rest(stream: &mut StreamDecoder) -> Vec<f32> {
        let mut out = stream.samples().to_vec();
        while stream.advance().unwrap() {
            out.extend_from_slice(stream.samples());
        }
        out
    }

    fn close(a: &[f32], b: &[f32]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4)
    }

    /// A download that delivers half of the file and then waits for a signal.
    fn half_arrived(data: &'static [u8]) -> (Arc<GrowingAudio>, std::sync::mpsc::Sender<()>) {
        let audio = GrowingAudio::in_memory();
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let (first, second) = data.split_at(data.len() / 2);
        audio.push(first).unwrap();
        let writer = audio.clone();
        std::thread::spawn(move || {
            let _ = wait.recv();
            for part in second.chunks(4096) {
                writer.push(part).unwrap();
            }
            writer.finish();
        });
        (audio, go)
    }

    #[test]
    fn growing_audio_starts_early_and_matches_the_full_file() {
        for data in [SWEEP_OGG, SWEEP_FLAC] {
            let whole = rest(&mut StreamDecoder::audio(Arc::new(data.to_vec())).unwrap());
            let (audio, go) = half_arrived(data);
            // Opens and decodes although half of the file is still missing.
            let mut stream = StreamDecoder::growing(audio.clone()).unwrap();
            assert!(audio.is_running());
            go.send(()).unwrap();
            let mut got = rest(&mut stream);
            // The end trim is only known once the last page is there, so a
            // streamed Vorbis track can keep a little of its padding.
            assert!(got.len() >= whole.len() && got.len() - whole.len() < 4096 * 2);
            got.truncate(whole.len());
            assert!(close(&got, &whole));
        }
    }

    #[test]
    fn growing_audio_seeks_during_and_after_the_download() {
        for data in [SWEEP_OGG, SWEEP_FLAC] {
            let mut full = StreamDecoder::audio(Arc::new(data.to_vec())).unwrap();
            let whole = rest(&mut StreamDecoder::audio(Arc::new(data.to_vec())).unwrap());
            let rate = full.rate as u64;
            let (audio, go) = half_arrived(data);
            let mut stream = StreamDecoder::growing(audio.clone()).unwrap();
            let mut check = |stream: &mut StreamDecoder, frame: u64| {
                for s in [&mut full, stream] {
                    assert!(s.seek(frame).unwrap());
                    let at = frame as usize * s.channels;
                    let n = s.samples().len();
                    assert!(n > 0 && close(s.samples(), &whole[at..at + n]), "{frame}");
                }
            };
            // Forward, back and to the start within the half that arrived.
            for frame in [rate * 2, rate / 2, 0, rate * 3 / 2, 0, 1] {
                check(&mut stream, frame);
                assert!(audio.is_running());
            }
            // Into the missing half: waits for it instead of failing.
            go.send(()).unwrap();
            check(&mut stream, rate * 5);
            while audio.is_running() {
                std::thread::yield_now();
            }
            for frame in [rate * 4, rate] {
                check(&mut stream, frame);
            }
            assert!(!stream.seek(rate * 600).unwrap());
            assert!(stream.seek(0).unwrap());
        }
    }

    #[test]
    fn interrupted_download_is_an_error_not_the_end_of_the_track() {
        let audio = GrowingAudio::in_memory();
        audio.push(&SWEEP_OGG[..SWEEP_OGG.len() / 2]).unwrap();
        let mut stream = StreamDecoder::growing(audio.clone()).unwrap();
        audio.fail("connection lost");
        let err = loop {
            match stream.advance() {
                Ok(true) => {}
                Ok(false) => panic!("reported a normal end"),
                Err(e) => break e,
            }
        };
        assert!(err.contains("connection lost"), "{err}");
    }

    #[test]
    #[ignore = "requires synthetic FLAC and Vorbis fixtures in RUSTIFY_RAM_DIR"]
    fn cached_streams() {
        let dir = std::path::PathBuf::from(std::env::var("RUSTIFY_RAM_DIR").unwrap());
        for name in ["normal", "large", "vorbis", "prefixed"] {
            let path = dir.join(format!("{name}.ogg"));
            let mut stream = StreamDecoder::cached(File::open(&path).unwrap()).unwrap();
            let first = stream.samples().to_vec();
            assert!(first.iter().any(|s| s.abs() > 0.01));
            let rate = stream.rate as u64;
            let end = rate * if name == "large" { 420 } else { 240 };
            for frame in [rate * 115, rate * 2, end - rate / 3] {
                assert!(stream.seek(frame).unwrap(), "{name} seek to {frame}");
                assert!(stream.samples().iter().any(|s| s.abs() > 0.01));
            }
            let mut remaining = stream.samples().len();
            while stream.advance().unwrap() {
                remaining += stream.samples().len();
            }
            let remaining = (remaining / stream.channels) as u64;
            eprintln!("{name} tail: {remaining} of {}", rate / 3);
            assert_eq!(remaining, rate / 3);
            assert!(stream.seek(0).unwrap(), "{name} rewind");
            assert_eq!(stream.samples().len(), first.len());
            assert!(
                first
                    .iter()
                    .zip(stream.samples())
                    .all(|(a, b)| (a - b).abs() < 1e-5),
                "{name} rewind samples"
            );
        }
    }

    #[test]
    #[ignore = "requires 5s stereo 44.1 kHz fixtures in RUSTIFY_RAM_DIR"]
    fn local_streams() {
        let dir = std::path::PathBuf::from(std::env::var("RUSTIFY_RAM_DIR").unwrap());
        for ext in ["wav", "flac", "ogg", "mp3", "m4a", "aac"] {
            let path = dir.join(format!("local.{ext}"));
            let mut reader = StreamDecoder::file(&path).unwrap();
            assert_eq!((reader.rate, reader.channels), (44100, 2));
            for frame in [132300, 0] {
                assert!(reader.seek(frame).unwrap(), "{ext} at {frame}");
                let mut count = reader.samples().len();
                while reader.advance().unwrap() {
                    count += reader.samples().len();
                }
                eprintln!("{ext} at {frame}: {} frames", count / 2);
                assert!((count as u64 / 2).abs_diff(220500 - frame) < 2500);
            }
        }
    }
}
