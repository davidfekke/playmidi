//! Synthesize on the audio device's sample clock. No platform MIDI service is required.
use super::midi::Event;
use anyhow::{Context, Result, bail};
use cpal::{
    FromSample, SampleFormat, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use midly::MidiMessage;
use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};
use std::sync::{
    Arc, LazyLock, Mutex,
    atomic::{AtomicBool, Ordering::Relaxed},
};

static BANK: LazyLock<Arc<SoundFont>> = LazyLock::new(|| {
    let mut bytes = include_bytes!("../assets/GeneralUser-GS.sf2").as_slice();
    Arc::new(SoundFont::new(&mut bytes).expect("embedded GeneralUser GS instrument bank"))
});

pub struct Output {
    stream: cpal::Stream,
    renderer: Arc<Mutex<Renderer>>,
    failed: Arc<AtomicBool>,
}

impl Output {
    pub fn open(events: Arc<[Event]>, duration: f64) -> Result<Self> {
        let device = cpal::default_host()
            .default_output_device()
            .context("No audio output device found.")?;
        let config = device.default_output_config()?;
        let renderer = Arc::new(Mutex::new(Renderer::new(
            events,
            duration,
            config.sample_rate(),
        )?));
        let failed = Arc::new(AtomicBool::new(false));
        let stream = match config.sample_format() {
            SampleFormat::F32 => stream::<f32>,
            SampleFormat::F64 => stream::<f64>,
            SampleFormat::I8 => stream::<i8>,
            SampleFormat::I16 => stream::<i16>,
            SampleFormat::I24 => stream::<cpal::I24>,
            SampleFormat::I32 => stream::<i32>,
            SampleFormat::I64 => stream::<i64>,
            SampleFormat::U8 => stream::<u8>,
            SampleFormat::U16 => stream::<u16>,
            SampleFormat::U32 => stream::<u32>,
            SampleFormat::U64 => stream::<u64>,
            format => bail!("Unsupported device sample format {format}."),
        }(&device, config.into(), renderer.clone(), failed.clone())?;
        Ok(Self {
            stream,
            renderer,
            failed,
        })
    }

    pub fn play(&self, gain: f32) -> Result<()> {
        self.stream.play()?;
        let mut audio = self.renderer.lock().unwrap();
        audio.gain = gain;
        audio.active = true;
        Ok(())
    }

    pub fn pause(&self) {
        self.renderer.lock().unwrap().active = false;
        // Some backends cannot suspend a stream. The callback also honors active.
        let _ = self.stream.pause();
    }

    pub fn failed(&self) -> bool {
        self.failed.load(Relaxed)
    }

    pub fn position(&self) -> f64 {
        self.renderer.lock().unwrap().position()
    }

    pub fn seek(&self, time: f64) {
        self.renderer.lock().unwrap().seek(time);
    }

    pub fn volume(&self, gain: f32) {
        self.renderer.lock().unwrap().gain = gain;
    }
}

fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    renderer: Arc<Mutex<Renderer>>,
    failed: Arc<AtomicBool>,
) -> Result<cpal::Stream> {
    let channels = usize::from(config.channels);
    Ok(device.build_output_stream(
        config,
        move |samples: &mut [T], _| {
            // Never block the device thread while the user is rebuilding state on seek.
            if let Ok(mut audio) = renderer.try_lock() {
                audio.render(samples, channels);
            } else {
                samples.fill(T::EQUILIBRIUM);
            }
        },
        move |err| {
            use cpal::ErrorKind::*;
            if !matches!(err.kind(), Xrun | RealtimeDenied | DeviceChanged) {
                failed.store(true, Relaxed);
            }
        },
        None,
    )?)
}

struct Renderer {
    synth: Synthesizer,
    events: Arc<[Event]>,
    next: usize,
    frame: u64,
    end: u64,
    rate: f64,
    gain: f32,
    active: bool,
}

impl Renderer {
    fn new(events: Arc<[Event]>, duration: f64, rate: u32) -> Result<Self> {
        let mut settings = SynthesizerSettings::new(rate as i32);
        settings.maximum_polyphony = 128;
        let rate = f64::from(rate);
        Ok(Self {
            synth: Synthesizer::new(&BANK, &settings)?,
            events,
            next: 0,
            frame: 0,
            end: (duration * rate).ceil() as u64,
            rate,
            gain: 1.,
            active: false,
        })
    }

    fn position(&self) -> f64 {
        self.frame as f64 / self.rate
    }

    fn send(synth: &mut Synthesizer, event: Event) {
        let channel = i32::from(event.channel);
        match event.message {
            MidiMessage::NoteOn { key, vel } => {
                synth.note_on(channel, key.as_int().into(), vel.as_int().into())
            }
            MidiMessage::NoteOff { key, .. } => synth.note_off(channel, key.as_int().into()),
            MidiMessage::ProgramChange { program } => {
                synth.process_midi_message(channel, 0xc0, program.as_int().into(), 0)
            }
            MidiMessage::Controller { controller, value } => synth.process_midi_message(
                channel,
                0xb0,
                controller.as_int().into(),
                value.as_int().into(),
            ),
            MidiMessage::PitchBend { bend } => {
                let value = i32::from(bend.0.as_int());
                synth.process_midi_message(channel, 0xe0, value & 127, value >> 7);
            }
            _ => {}
        }
    }

    fn seek(&mut self, time: f64) {
        self.frame = ((time * self.rate).round() as u64).min(self.end);
        self.synth.reset();
        self.next = self.events.partition_point(|e| e.time < time);
        // Restore controllers and programs without rendering the whole song. Resume
        // held keys, but don't retrigger old percussion hits on channel 10.
        let mut held = [[0_u8; 128]; 16];
        for &event in &self.events[..self.next] {
            let keys = &mut held[event.channel as usize];
            match event.message {
                MidiMessage::NoteOn { key, vel } => keys[key.as_int() as usize] = vel.as_int(),
                MidiMessage::NoteOff { key, .. } => keys[key.as_int() as usize] = 0,
                MidiMessage::Controller { controller, .. }
                    if matches!(controller.as_int(), 120 | 123) =>
                {
                    keys.fill(0)
                }
                _ => Self::send(&mut self.synth, event),
            }
        }
        for (channel, keys) in held.iter().enumerate() {
            if channel == 9 {
                continue;
            }
            for (key, &velocity) in keys.iter().enumerate() {
                if velocity > 0 {
                    self.synth
                        .note_on(channel as i32, key as i32, velocity.into());
                }
            }
        }
    }

    fn render<T: SizedSample + FromSample<f32>>(&mut self, samples: &mut [T], channels: usize) {
        samples.fill(T::EQUILIBRIUM);
        if !self.active {
            return;
        }
        let mut left = [0.; 256];
        let mut right = [0.; 256];
        let mut offset = 0;
        while offset < samples.len() && self.frame < self.end {
            let mut until = self.end;
            while let Some(&event) = self.events.get(self.next) {
                let frame = (event.time * self.rate).round() as u64;
                if frame > self.frame {
                    until = frame.min(self.end);
                    break;
                }
                Self::send(&mut self.synth, event);
                self.next += 1;
            }
            let count = left
                .len()
                .min((samples.len() - offset) / channels)
                .min((until - self.frame) as usize);
            if count == 0 {
                break;
            }
            self.synth.render(&mut left[..count], &mut right[..count]);
            for i in 0..count {
                let l = left[i] * self.gain;
                let r = right[i] * self.gain;
                if channels == 1 {
                    samples[offset] = T::from_sample(((l + r) * 0.5).clamp(-1., 1.));
                } else {
                    samples[offset] = T::from_sample(l.clamp(-1., 1.));
                    samples[offset + 1] = T::from_sample(r.clamp(-1., 1.));
                }
                offset += channels;
            }
            self.frame += count as u64;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{audio::DEMO, midi};
    use super::*;

    fn demo(rate: u32) -> Renderer {
        let song = midi::parse(DEMO).unwrap();
        Renderer::new(song.events.into(), song.duration, rate).unwrap()
    }

    #[test]
    fn synthesizes_stereo_and_honors_pause_and_mute_without_hardware() {
        let mut audio = demo(48_000);
        let mut buffer = vec![0_f32; 48_000];
        audio.active = true;
        audio.render(&mut buffer, 2);
        assert_eq!(audio.position(), 0.5);
        for channel in 0..2 {
            assert!(
                buffer
                    .iter()
                    .skip(channel)
                    .step_by(2)
                    .any(|v| v.abs() > 0.001)
            );
        }
        audio.active = false;
        audio.render(&mut buffer, 2);
        assert_eq!(audio.position(), 0.5);
        assert!(buffer.iter().all(|&v| v == 0.));
        audio.active = true;
        audio.gain = 0.;
        audio.render(&mut buffer, 2);
        assert_eq!(audio.position(), 1.);
        assert!(buffer.iter().all(|&v| v == 0.));
    }

    #[test]
    fn seek_restores_held_notes_and_stops_at_the_last_frame() {
        let mut audio = demo(44_100);
        let mut mono = [0_i16; 2205];
        audio.active = true;
        audio.seek(0.1);
        audio.render(&mut mono, 1);
        assert!(mono.iter().any(|&v| v != 0));
        assert_eq!(audio.position(), 0.15);
        audio.seek(63.99);
        audio.render(&mut mono, 1);
        assert_eq!(audio.position(), 64.);
        assert!(mono[441..].iter().all(|&v| v == 0));
        audio.seek(0.);
        audio.render(&mut mono, 1);
        assert_eq!(audio.position(), 0.05);
    }
}
