//! What a voice of `ctx.sound` plays: the file as read, and a [`Stream`] that turns it into 16 bit
//! samples a piece at a time, with volume and fade. MP3 is never held decoded.

use crate::wav;
use std::{
    io::Cursor,
    ops::Range,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};
use symphonia::{
    core::{
        codecs::audio::{AudioDecoder, AudioDecoderOptions},
        errors::Error,
        formats::{FormatOptions, FormatReader},
        io::{MediaSourceStream, ReadOnlySource},
    },
    default::{codecs::MpaDecoder, formats::MpaReader},
};

/// No fade asked for.
const NEVER: u64 = u64::MAX;
/// Samples of a WAV file converted at a time; even, so no stereo frame is split.
const WAV_BLOCK: usize = 2048;

enum Data {
    Wav {
        samples: Range<usize>,
        bits: u16,
    },
    /// Where the first MPEG frame starts, after any ID3 tag.
    Mp3 {
        start: usize,
    },
}

/// A sound being played. The player holds the only lasting reference.
pub struct Voice {
    bytes: Arc<[u8]>,
    data: Data,
    channels: u16,
    rate: u32,
    volume: f32,
    stopped: AtomicBool,
    fading: AtomicBool,
    /// Frames the stream is asked to fade out over; it takes the value.
    fade: AtomicU64,
}

impl Voice {
    /// Checks that a WAV or MP3 file, told apart by content, can be played. `volume` is 0 to 1.
    pub fn new(bytes: Vec<u8>, volume: f32) -> Result<Self, &'static str> {
        let bytes: Arc<[u8]> = bytes.into();
        let (data, channels, rate) = if bytes.starts_with(b"RIFF") {
            let wav = wav::parse(&bytes)?;
            let data = Data::Wav {
                samples: wav.data,
                bits: wav.bits,
            };
            (data, wav.channels, wav.rate)
        } else {
            let start = mp3_start(&bytes).ok_or("not a WAV or MP3 file")?;
            let (mut mp3, channels, rate) = Mp3::open(&bytes, start).ok_or("broken MP3 file")?;
            // The first frames of a cut file may refer to data before it, so a few may fail.
            let playable = catch_unwind(AssertUnwindSafe(|| {
                mp3.next(&mut Vec::new(), channels, rate, 4)
            }));
            if !matches!(playable, Ok(true)) {
                return Err("broken MP3 file");
            }
            (Data::Mp3 { start }, channels, rate)
        };
        Ok(Self {
            bytes,
            data,
            channels,
            rate,
            volume,
            stopped: AtomicBool::new(false),
            fading: AtomicBool::new(false),
            fade: AtomicU64::new(NEVER),
        })
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// To be ended at once.
    pub fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    pub(crate) fn fading(&self) -> bool {
        self.fading.load(Ordering::Relaxed)
    }

    /// At once for 0 seconds, else a fade. A longer fade than the one under way changes nothing.
    pub(crate) fn stop(&self, seconds: f64) {
        if seconds > 0.0 {
            let frames = (seconds * f64::from(self.rate)).round().max(1.0) as u64;
            self.fade.fetch_min(frames, Ordering::Relaxed);
            self.fading.store(true, Ordering::Relaxed);
        } else {
            self.stopped.store(true, Ordering::Relaxed);
        }
    }
}

/// Where the MPEG audio starts: at the front, or after ID3v2 tags and their zero padding.
fn mp3_start(bytes: &[u8]) -> Option<usize> {
    let mut at = 0;
    while let Some(header) = bytes.get(at..at + 10).filter(|h| h.starts_with(b"ID3")) {
        // Four 7 bit bytes, so at most 256 MiB: no overflow.
        let size = header[6..]
            .iter()
            .fold(0, |size, &b| size << 7 | usize::from(b & 0x7f));
        let footer = if header[5] & 0x10 != 0 { 10 } else { 0 };
        at += 10 + size + footer;
        at += bytes.get(at..)?.iter().take_while(|&&b| b == 0).count();
    }
    match bytes.get(at..)? {
        [0xff, second, ..] if second & 0xe0 == 0xe0 => Some(at),
        _ => None,
    }
}

struct Mp3 {
    reader: MpaReader<'static>,
    decoder: MpaDecoder,
}

impl Mp3 {
    /// The reader and decoder, with the channels and rate of the first frame.
    fn open(bytes: &Arc<[u8]>, start: usize) -> Option<(Self, u16, u32)> {
        catch_unwind(AssertUnwindSafe(|| {
            let mut source = Cursor::new(bytes.clone());
            source.set_position(start as u64);
            // Not seekable: else the reader guesses a length from the bit rate and cuts there.
            let source = Box::new(ReadOnlySource::new(source));
            let stream = MediaSourceStream::new(source, Default::default());
            let reader = MpaReader::try_new(stream, FormatOptions::default()).ok()?;
            let params = reader.tracks().first()?.codec_params.as_ref()?.audio()?;
            let decoder = MpaDecoder::try_new(params, &AudioDecoderOptions::default()).ok()?;
            let channels = u16::try_from(params.channels.as_ref()?.count()).ok()?;
            let rate = params.sample_rate?;
            Some((Self { reader, decoder }, channels, rate))
        }))
        .ok()?
    }

    /// The next frame's samples, interleaved, into `out`. Frames that do not decode or have
    /// another format are skipped, at most `skips` of them. `false` at the end.
    fn next(&mut self, out: &mut Vec<i16>, channels: u16, rate: u32, skips: usize) -> bool {
        // Every packet consumes bytes of the file, so this ends.
        for _ in 0..=skips {
            let Ok(Some(packet)) = self.reader.next_packet() else {
                return false;
            };
            match self.decoder.decode(&packet) {
                Ok(audio) => {
                    let spec = audio.spec();
                    if spec.rate() == rate
                        && spec.channels().count() == usize::from(channels)
                        && audio.frames() > 0
                    {
                        audio.copy_to_vec_interleaved(out);
                        return true;
                    }
                }
                Err(Error::DecodeError(_)) => {}
                Err(_) => return false,
            }
        }
        false
    }
}

/// The samples of a voice, as far as they have been made.
pub struct Stream {
    voice: Arc<Voice>,
    mp3: Option<Mp3>,
    /// Bytes of a WAV file's data used.
    used: usize,
    block: Vec<i16>,
    at: usize,
    /// The gain falls from `from` to 0 over `total` frames, `left` of which are to come.
    from: f32,
    left: u64,
    total: u64,
}

impl Stream {
    pub fn new(voice: Arc<Voice>) -> Self {
        let mp3 = match voice.data {
            Data::Mp3 { start } => Mp3::open(&voice.bytes, start).map(|(mp3, ..)| mp3),
            Data::Wav { .. } => None,
        };
        Self {
            voice,
            mp3,
            used: 0,
            block: Vec::new(),
            at: 0,
            from: 1.0,
            left: NEVER,
            total: NEVER,
        }
    }

    pub fn voice(&self) -> &Voice {
        &self.voice
    }

    fn gain(&self) -> f32 {
        if self.total == NEVER {
            1.0
        } else {
            (f64::from(self.from) * self.left as f64 / self.total as f64) as f32
        }
    }

    /// Writes whole frames to the start of `out` and returns how many samples. Less than fits
    /// means the sound is over.
    pub fn fill(&mut self, out: &mut [i16]) -> usize {
        let fade = self.voice.fade.swap(NEVER, Ordering::Relaxed);
        if fade < self.left {
            self.from = self.gain();
            (self.left, self.total) = (fade, fade);
        }
        let channels = usize::from(self.voice.channels);
        let mut written = 0;
        for frame in out.chunks_exact_mut(channels) {
            if self.left == 0 || (self.at >= self.block.len() && !self.refill()) {
                break;
            }
            if self.left != NEVER {
                self.left -= 1;
            }
            let gain = self.voice.volume * self.gain();
            let samples = &self.block[self.at..self.at + channels];
            for (out, &sample) in frame.iter_mut().zip(samples) {
                *out = (f32::from(sample) * gain) as i16;
            }
            self.at += channels;
            written += channels;
        }
        written
    }

    fn refill(&mut self) -> bool {
        self.at = 0;
        self.block.clear();
        match &self.voice.data {
            Data::Wav { samples, bits } => {
                let rest = &self.voice.bytes[samples.start + self.used..samples.end];
                let size = usize::from(*bits / 8);
                let rest = &rest[..rest.len().min(WAV_BLOCK * size)];
                self.used += rest.len();
                if *bits == 8 {
                    self.block
                        .extend(rest.iter().map(|&s| (i16::from(s) - 128) << 8));
                } else {
                    let pairs = rest.as_chunks::<2>().0;
                    self.block
                        .extend(pairs.iter().map(|&s| i16::from_le_bytes(s)));
                }
                !rest.is_empty()
            }
            Data::Mp3 { .. } => {
                let (channels, rate) = (self.voice.channels, self.voice.rate);
                let Some(mp3) = &mut self.mp3 else {
                    return false;
                };
                let block = &mut self.block;
                // A panic in the decoder ends this voice only.
                let more = catch_unwind(AssertUnwindSafe(|| {
                    mp3.next(block, channels, rate, usize::MAX - 1)
                }));
                if !matches!(more, Ok(true)) {
                    self.mp3 = None;
                    self.block.clear();
                    return false;
                }
                true
            }
        }
    }
}
