//! `ctx.sound`: one `waveOut` device per voice, all on one thread, fed with a few short buffers in
//! turn. Also compiled into `examples/overlay.rs`, so it uses nothing of the crate.

use sea_script::{Stream, Voice};
use std::{
    ptr::null_mut,
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError},
    },
    time::Duration,
};
use windows_sys::Win32::Media::Audio::{
    CALLBACK_NULL, HWAVEOUT, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, WHDR_DONE,
    waveOutClose, waveOutOpen, waveOutPrepareHeader, waveOutReset, waveOutUnprepareHeader,
    waveOutWrite,
};

const HEADER_SIZE: u32 = size_of::<WAVEHDR>() as u32;
/// Buffers per voice, 50 ms each.
const BUFFERS: usize = 4;

/// Plays what arrives until every sender is gone. Sleeps while nothing plays.
pub fn run(voices: Receiver<Arc<Voice>>, log: impl Fn(&str)) {
    let mut playing: Vec<Playing> = Vec::new();
    let mut failed = false;
    let mut fail = |error: u32| {
        if !failed {
            log(&format!("sound: waveOut error {error}"));
            failed = true;
        }
    };
    loop {
        let next = if playing.is_empty() {
            voices.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            voices.recv_timeout(Duration::from_millis(10))
        };
        match next {
            Ok(voice) if !voice.stopped() => match Playing::start(voice) {
                Ok(voice) => playing.push(voice),
                Err(error) => fail(error),
            },
            Err(RecvTimeoutError::Disconnected) => break,
            _ => {}
        }
        playing.retain_mut(|voice| {
            voice.feed().unwrap_or_else(|error| {
                fail(error);
                false
            })
        });
    }
}

/// One buffer of a device. Both allocations are owned here and freed by `Playing::drop`.
struct Buffer {
    header: *mut WAVEHDR,
    samples: *mut [i16],
    /// Written to the device and not seen done.
    queued: bool,
}

/// One voice on its device, stopped and closed on drop.
struct Playing {
    device: HWAVEOUT,
    buffers: Vec<Buffer>,
    /// The buffer to fill next: they play in turn.
    next: usize,
    /// The stream has no more samples.
    ended: bool,
    stream: Stream,
}

impl Playing {
    fn start(voice: Arc<Voice>) -> Result<Self, u32> {
        let (channels, rate) = (voice.channels(), voice.rate());
        let block = channels * 2;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: channels,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate * u32::from(block),
            nBlockAlign: block,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut device = null_mut();
        // SAFETY: a valid format and output; no callback.
        let result = unsafe { waveOutOpen(&mut device, WAVE_MAPPER, &format, 0, 0, CALLBACK_NULL) };
        if result != 0 {
            return Err(result);
        }
        let mut playing = Self {
            device,
            buffers: Vec::with_capacity(BUFFERS),
            next: 0,
            ended: false,
            stream: Stream::new(voice),
        };
        let length = (rate / 20) as usize * usize::from(channels);
        for _ in 0..BUFFERS {
            let samples = Box::into_raw(vec![0i16; length].into_boxed_slice());
            let header = Box::into_raw(Box::new(WAVEHDR {
                lpData: samples.cast(),
                // At most 192 kHz stereo: 38,400 bytes.
                dwBufferLength: (length * 2) as u32,
                ..Default::default()
            }));
            playing.buffers.push(Buffer {
                header,
                samples,
                queued: false,
            });
            // SAFETY: the header and its samples live until `drop` has reset the device.
            let result = unsafe { waveOutPrepareHeader(device, header, HEADER_SIZE) };
            if result != 0 {
                return Err(result);
            }
        }
        Ok(playing)
    }

    /// Refills the buffers the device is done with. `false` when the voice is over.
    fn feed(&mut self) -> Result<bool, u32> {
        if self.stream.voice().stopped() {
            return Ok(false);
        }
        while !self.ended {
            let buffer = &mut self.buffers[self.next];
            if buffer.queued {
                // SAFETY: our header. Volatile: the driver's thread sets the flag.
                let flags = unsafe { std::ptr::read_volatile(&raw const (*buffer.header).dwFlags) };
                if flags & WHDR_DONE == 0 {
                    break;
                }
                buffer.queued = false;
            }
            // SAFETY: the buffer is not queued (never written, or done), so only we use it.
            let count = self.stream.fill(unsafe { &mut *buffer.samples });
            self.ended = count < buffer.samples.len();
            if count == 0 {
                break;
            }
            // SAFETY: as above; the length is no more than what was prepared.
            let result = unsafe {
                (*buffer.header).dwBufferLength = (count * 2) as u32;
                waveOutWrite(self.device, buffer.header, HEADER_SIZE)
            };
            if result != 0 {
                return Err(result);
            }
            buffer.queued = true;
            self.next = (self.next + 1) % BUFFERS;
        }
        // Over when the last samples have played.
        let playing = !self.ended
            || self.buffers.iter().any(|buffer| {
                // SAFETY: as above.
                buffer.queued
                    && unsafe { std::ptr::read_volatile(&raw const (*buffer.header).dwFlags) }
                        & WHDR_DONE
                        == 0
            });
        Ok(playing)
    }
}

impl Drop for Playing {
    fn drop(&mut self) {
        // SAFETY: after the reset the driver is done with every header and its samples, which are
        // freed once each, after the device is closed.
        unsafe {
            waveOutReset(self.device);
            for buffer in &self.buffers {
                waveOutUnprepareHeader(self.device, buffer.header, HEADER_SIZE);
            }
            waveOutClose(self.device);
            for buffer in &self.buffers {
                drop(Box::from_raw(buffer.header));
                drop(Box::from_raw(buffer.samples));
            }
        }
    }
}
