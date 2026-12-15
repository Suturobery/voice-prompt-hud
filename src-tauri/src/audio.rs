use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::io::Cursor;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

enum AudioCmd {
    Start(Sender<Result<(), String>>),
    Stop(Sender<Result<Vec<u8>, String>>),
}

pub struct AudioRecorder {
    tx: Mutex<Sender<AudioCmd>>,
}

impl AudioRecorder {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<AudioCmd>();

        thread::spawn(move || {
            let mut active_stream: Option<cpal::Stream> = None;
            let mut sample_rate: u32 = 16_000;
            let samples: Arc<Mutex<Vec<i16>>> = Arc::new(Mutex::new(Vec::new()));

            while let Ok(cmd) = rx.recv() {
                match cmd {
                    AudioCmd::Start(reply) => {
                        if active_stream.is_some() {
                            let _ = reply.send(Ok(()));
                            continue;
                        }

                        if let Ok(mut buf) = samples.lock() {
                            buf.clear();
                        }

                        match build_input_stream(Arc::clone(&samples)) {
                            Ok((stream, rate)) => {
                                if let Err(e) = stream.play() {
                                    let _ = reply.send(Err(format!("Failed to start mic: {e}")));
                                } else {
                                    sample_rate = rate;
                                    active_stream = Some(stream);
                                    let _ = reply.send(Ok(()));
                                }
                            }
                            Err(e) => {
                                let _ = reply.send(Err(e));
                            }
                        }
                    }
                    AudioCmd::Stop(reply) => {
                        active_stream = None;

                        let pcm_data = match samples.lock() {
                            Ok(mut buf) => std::mem::take(&mut *buf),
                            Err(_) => {
                                let _ = reply.send(Err("Audio buffer lock poisoned".into()));
                                continue;
                            }
                        };

                        if pcm_data.is_empty() {
                            let _ = reply.send(Err("No audio captured. Check your microphone.".into()));
                            continue;
                        }

                        let trimmed = trim_silence(&pcm_data, sample_rate);
                        let (downsampled, out_rate) = downsample_to_16k(trimmed, sample_rate);
                        let _ = reply.send(encode_wav_bytes(&downsampled, out_rate));
                    }
                }
            }
        });

        Self { tx: Mutex::new(tx) }
    }

    pub fn start(&self) -> Result<(), String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .lock()
            .map_err(|_| "Audio thread lock failed".to_string())?
            .send(AudioCmd::Start(reply_tx))
            .map_err(|_| "Audio thread disconnected".to_string())?;

        reply_rx
            .recv()
            .map_err(|_| "No response from audio thread".to_string())?
    }

    pub fn stop(&self) -> Result<Vec<u8>, String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .lock()
            .map_err(|_| "Audio thread lock failed".to_string())?
            .send(AudioCmd::Stop(reply_tx))
            .map_err(|_| "Audio thread disconnected".to_string())?;

        reply_rx
            .recv()
            .map_err(|_| "No response from audio thread".to_string())?
    }
}

fn build_input_stream(samples: Arc<Mutex<Vec<i16>>>) -> Result<(cpal::Stream, u32), String> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| "No default microphone detected".to_string())?;

    let config = device
        .default_input_config()
        .map_err(|e| format!("Failed to read mic config: {e}"))?;

    let channels = config.channels() as usize;
    let sample_rate = config.sample_rate().0;
    let sample_format = config.sample_format();
    let stream_config: cpal::StreamConfig = config.into();
    let err_fn = |err| eprintln!("Audio stream error: {err}");

    let stream = match sample_format {
        cpal::SampleFormat::F32 => device.build_input_stream(
            &stream_config,
            move |data: &[f32], _| {
                if let Ok(mut buf) = samples.lock() {
                    for frame in data.chunks(channels) {
                        let mono = (frame.iter().copied().sum::<f32>() / channels as f32)
                            .clamp(-1.0, 1.0);
                        buf.push((mono * i16::MAX as f32) as i16);
                    }
                }
            },
            err_fn,
            None,
        ),
        cpal::SampleFormat::I16 => device.build_input_stream(
            &stream_config,
            move |data: &[i16], _| {
                if let Ok(mut buf) = samples.lock() {
                    for frame in data.chunks(channels) {
                        let sum: i32 = frame.iter().map(|&s| s as i32).sum();
                        buf.push((sum / channels as i32) as i16);
                    }
                }
            },
            err_fn,
            None,
        ),
        cpal::SampleFormat::I32 => device.build_input_stream(
            &stream_config,
            move |data: &[i32], _| {
                if let Ok(mut buf) = samples.lock() {
                    for frame in data.chunks(channels) {
                        let sum: i64 = frame.iter().map(|&s| (s >> 16) as i64).sum();
                        buf.push((sum / channels as i64) as i16);
                    }
                }
            },
            err_fn,
            None,
        ),
        cpal::SampleFormat::U16 => device.build_input_stream(
            &stream_config,
            move |data: &[u16], _| {
                if let Ok(mut buf) = samples.lock() {
                    for frame in data.chunks(channels) {
                        let sum: i32 = frame.iter().map(|&s| s as i32 - 32768).sum();
                        buf.push((sum / channels as i32) as i16);
                    }
                }
            },
            err_fn,
            None,
        ),
        other => return Err(format!("Unsupported mic format: {other:?}")),
    }
    .map_err(|e| format!("Could not build input stream: {e}"))?;

    Ok((stream, sample_rate))
}

fn trim_silence(samples: &[i16], sample_rate: u32) -> &[i16] {
    const THRESHOLD: i16 = 200;
    let pad = (sample_rate / 2) as usize;

    let first = samples.iter().position(|&s| s.saturating_abs() > THRESHOLD);
    let last = samples.iter().rposition(|&s| s.saturating_abs() > THRESHOLD);

    match (first, last) {
        (Some(start), Some(end)) if start <= end => {
            let s = start.saturating_sub(pad);
            let e = (end + pad).min(samples.len());
            &samples[s..e]
        }
        _ => samples,
    }
}

fn downsample_to_16k(samples: &[i16], input_rate: u32) -> (Vec<i16>, u32) {
    if input_rate <= 16_000 || samples.is_empty() {
        return (samples.to_vec(), input_rate);
    }
    let ratio = input_rate as f64 / 16_000.0;
    let out_len = ((samples.len() as f64) / ratio).floor() as usize;
    let mut out = Vec::with_capacity(out_len);

    for i in 0..out_len {
        let src_pos = i as f64 * ratio;
        let idx = src_pos.floor() as usize;
        let frac = src_pos - idx as f64;
        let s0 = samples[idx] as f64;
        let s1 = samples.get(idx + 1).copied().unwrap_or(samples[idx]) as f64;
        out.push((s0 + (s1 - s0) * frac).round() as i16);
    }
    (out, 16_000)
}

fn encode_wav_bytes(samples: &[i16], sample_rate: u32) -> Result<Vec<u8>, String> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = hound::WavWriter::new(&mut cursor, spec)
            .map_err(|e| format!("WAV writer init failed: {e}"))?;

        for &sample in samples {
            writer
                .write_sample(sample)
                .map_err(|e| format!("WAV write failed: {e}"))?;
        }
        writer
            .finalize()
            .map_err(|e| format!("WAV finalize failed: {e}"))?;
    }

    Ok(cursor.into_inner())
}
