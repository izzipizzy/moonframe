//! Hands-free listening on the default microphone, until each pause.
//!
//! The device callback only downmixes and passes samples on over a bounded
//! channel, dropping them when the worker falls behind, so it never waits.
//! The worker owns the stream, resamples, runs each 20 ms frame through the
//! [`Vad`], and reports levels and finished utterances.

use {
    super::{
        CaptureError,
        vad::{FRAME, RATE, Resampler, Vad, VadStep, loudness, rms},
    },
    cpal::{
        ErrorKind, FromSample, Sample, SampleFormat, SizedSample, StreamConfig,
        traits::{DeviceTrait, HostTrait, StreamTrait},
    },
    moonframe_voice_core::Wav,
    std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
            mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel},
        },
        time::Duration,
    },
};

/// Device callbacks waiting for the worker; about two seconds at 10 ms.
const BACKLOG: usize = 200;
/// A level report every other frame: 25 a second.
const LEVEL_EVERY: usize = 2;
/// How long the worker waits for samples before looking at its controls.
const WAIT: Duration = Duration::from_millis(50);

/// What the listener heard.
#[derive(Debug)]
pub enum Heard {
    /// The input level, from 0 (silence) to 1, about 25 times a second.
    Level(f32),
    /// Speech started: an utterance is under way.
    Speaking,
    /// A pause, or [`Listener::send_now`], after speech: what was said, at
    /// 16 kHz.
    Utterance(Wav),
    /// The microphone could not be opened or stopped working; the listener
    /// has ended.
    Failed(String),
}

struct Control {
    stop: AtomicBool,
    send_now: AtomicBool,
}

/// Listens until dropped or stopped. The stream closes on the worker
/// shortly after, and nothing is reported once `stop` returns.
pub struct Listener {
    control: Arc<Control>,
}

impl Listener {
    /// Starts listening on the default microphone. `events` runs on the
    /// listener's thread: hand what it hears to the app's own and wake its
    /// window. Opening the device happens there too, so a missing device or
    /// a refused permission arrives as [`Heard::Failed`].
    pub fn start(events: impl Fn(Heard) + Send + 'static) -> Result<Self, CaptureError> {
        let control = Arc::new(Control {
            stop: AtomicBool::new(false),
            send_now: AtomicBool::new(false),
        });
        let worker = Arc::clone(&control);
        std::thread::Builder::new()
            .name("speech-listen".into())
            .spawn(move || {
                let report = |heard: Heard| {
                    if !worker.stop.load(Ordering::Acquire) {
                        events(heard);
                    }
                };
                if let Err(error) = listen(&worker, &report) {
                    report(Heard::Failed(error.to_string()));
                }
            })?;
        Ok(Self { control })
    }

    /// Ends the utterance under way now, without waiting for a pause.
    pub fn send_now(&self) {
        self.control.send_now.store(true, Ordering::Release);
    }

    pub fn stop(&self) {
        self.control.stop.store(true, Ordering::Release);
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop();
    }
}

enum Input {
    Samples(Vec<f32>),
    Failed(cpal::Error),
}

fn listen(control: &Control, report: &dyn Fn(Heard)) -> Result<(), CaptureError> {
    let device = cpal::default_host()
        .default_input_device()
        .ok_or(CaptureError::NoDevice)?;
    let supported = device.default_input_config().map_err(|error| {
        CaptureError::Device(format!("Could not read the microphone's format: {error}"))
    })?;
    let config = supported.config();
    let (sender, input) = sync_channel(BACKLOG);
    let stream = match supported.sample_format() {
        SampleFormat::F32 => open::<f32>(&device, &config, sender),
        SampleFormat::F64 => open::<f64>(&device, &config, sender),
        SampleFormat::I8 => open::<i8>(&device, &config, sender),
        SampleFormat::I16 => open::<i16>(&device, &config, sender),
        SampleFormat::I32 => open::<i32>(&device, &config, sender),
        SampleFormat::U8 => open::<u8>(&device, &config, sender),
        SampleFormat::U16 => open::<u16>(&device, &config, sender),
        SampleFormat::U32 => open::<u32>(&device, &config, sender),
        other => {
            return Err(CaptureError::Device(format!(
                "The microphone's format {other} isn't supported"
            )));
        },
    }?;
    stream.play().map_err(|error| {
        CaptureError::Device(format!("Could not start the microphone: {error}"))
    })?;
    let result = run(control, &input, config.sample_rate, report);
    drop(stream);
    result
}

fn open<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    sender: SyncSender<Input>,
) -> Result<cpal::Stream, CaptureError>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels).max(1);
    let failures = sender.clone();
    device
        .build_input_stream::<T, _, _>(
            *config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                // A full channel means the worker is behind: drop this block
                // rather than wait on the audio thread.
                if let Err(TrySendError::Full(_)) =
                    sender.try_send(Input::Samples(downmix(data, channels)))
                {
                    tracing::trace!(target: "moonframe::speech", "listener dropped a block");
                }
            },
            move |error: cpal::Error| {
                if error.kind() != ErrorKind::Xrun {
                    let _ = failures.try_send(Input::Failed(error));
                }
            },
            None,
        )
        .map_err(|error| CaptureError::Device(format!("Could not open the microphone: {error}")))
}

fn downmix<T>(data: &[T], channels: usize) -> Vec<f32>
where
    T: Sample,
    f32: FromSample<T>,
{
    data.chunks(channels)
        .map(|frame| {
            frame
                .iter()
                .map(|sample| sample.to_sample::<f32>())
                .sum::<f32>()
                / frame.len() as f32
        })
        .collect()
}

fn run(
    control: &Control,
    input: &Receiver<Input>,
    rate: u32,
    report: &dyn Fn(Heard),
) -> Result<(), CaptureError> {
    let mut resampler = Resampler::new(rate, RATE);
    let mut vad = Vad::default();
    let mut pending: Vec<f32> = Vec::new();
    let mut frames = 0usize;
    let mut level = 0f32;
    let send = |samples: Vec<f32>| report(Heard::Utterance(Wav::from_f32(RATE, &samples)));
    while !control.stop.load(Ordering::Acquire) {
        if control.send_now.swap(false, Ordering::AcqRel)
            && let Some(samples) = vad.end_now()
        {
            send(samples);
        }
        let samples = match input.recv_timeout(WAIT) {
            Ok(Input::Samples(samples)) => samples,
            Ok(Input::Failed(error)) => {
                return Err(CaptureError::Device(format!(
                    "The microphone stopped: {error}"
                )));
            },
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        resampler.push(&samples, &mut pending);
        let whole = pending.len() / FRAME * FRAME;
        for frame in pending[..whole].as_chunks::<FRAME>().0 {
            let frame_level = rms(frame);
            level = level.max(frame_level);
            frames += 1;
            if frames.is_multiple_of(LEVEL_EVERY) {
                report(Heard::Level(loudness(level)));
                level = 0.0;
            }
            match vad.frame(frame, frame_level) {
                Some(VadStep::Speaking) => report(Heard::Speaking),
                Some(VadStep::Ended(samples)) => send(samples),
                None => {},
            }
        }
        pending.drain(..whole);
    }
    Ok(())
}
