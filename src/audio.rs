use super::{
    midi::{self, Event},
    output::Output,
};
use anyhow::{Context, Result};
use midly::MidiMessage;
use std::sync::Arc;

pub const DEMO: &[u8] = include_bytes!("../assets/Deck the Halls.mid");

struct Note {
    time: f64,
    key: u32,
    velocity: f32,
}

pub struct Song {
    output: Option<Output>,
    events: Arc<[Event]>,
    cursor: f64,
    gain: f32,
    pub title: String,
    pub duration: f64,
    pub bpm: u32,
    pub tracks: u32,
    pub playing: bool,
    pub peaks: Arc<[f32]>,
    notes: Vec<Note>,
    cues: Vec<(f64, u32)>,
}

impl Song {
    pub fn load(title: String, bytes: &[u8]) -> Result<Self> {
        let midi::Score {
            events,
            duration,
            tracks,
            bpm,
        } = midi::parse(bytes)?;
        let notes: Vec<_> = events
            .iter()
            .filter_map(|e| match e.message {
                MidiMessage::NoteOn { key, vel } if vel > 0 => Some(Note {
                    time: e.time,
                    key: key.as_int().into(),
                    velocity: f32::from(vel.as_int()) / 127.,
                }),
                _ => None,
            })
            .collect();
        // Bin note onsets by velocity for the seek bar, independent of the window width.
        let mut bins = [0.0_f32; 512];
        let mut cues = Vec::new();
        let mut next_cue = 0.;
        for n in &notes {
            // Spread the chimney sprites out, even for dense chords.
            if n.time >= next_cue {
                cues.push((n.time, n.key));
                next_cue = n.time + 0.55;
            }
            let i = ((n.time / duration * bins.len() as f64) as usize).min(bins.len() - 1);
            bins[i] += n.velocity;
        }
        let peak = bins.iter().copied().fold(0.01, f32::max);
        let peaks = bins.map(|v| (v / peak).sqrt()).into();
        Ok(Self {
            peaks,
            cues,
            output: None,
            events: events.into(),
            cursor: 0.,
            gain: 1.,
            title,
            duration,
            bpm,
            tracks,
            playing: false,
            notes,
        })
    }

    pub fn play(&mut self) -> Result<()> {
        if self.position() >= self.duration {
            self.seek(0.);
        }
        if self.output.is_none() {
            let output = Output::open(self.events.clone(), self.duration)?;
            output.seek(self.cursor);
            self.output = Some(output);
        }
        self.output
            .as_ref()
            .unwrap()
            .play(self.gain)
            .context("Couldn’t start the audio device.")?;
        self.playing = true;
        Ok(())
    }

    pub fn pause(&mut self) {
        if let Some(output) = &self.output {
            output.pause();
        }
        self.playing = false;
    }

    pub fn device_lost(&mut self) -> bool {
        if self.output.as_ref().is_some_and(Output::failed) {
            self.cursor = self.position();
            self.output = None;
            self.playing = false;
            return true;
        }
        false
    }

    pub fn position(&self) -> f64 {
        self.output.as_ref().map_or(self.cursor, Output::position)
    }

    pub fn seek(&mut self, time: f64) {
        self.cursor = time.clamp(0., self.duration);
        if let Some(output) = &self.output {
            output.seek(self.cursor);
        }
    }

    pub fn volume(&mut self, volume: f32) {
        self.gain = volume.clamp(0., 1.).powi(2);
        if let Some(output) = &self.output {
            output.volume(self.gain);
        }
    }

    pub fn rising_notes(&self, time: f64) -> Vec<(f32, u32)> {
        if !self.playing {
            return Vec::new();
        }
        let end = self.cues.partition_point(|(start, _)| *start <= time);
        self.cues[..end]
            .iter()
            .rev()
            .take_while(|(start, _)| *start > time - 2.4)
            .map(|(start, key)| (((time - start) / 2.4) as f32, *key))
            .collect()
    }

    // One decaying light per pitch class. Use the sequencer clock, so seeking
    // and tempo changes need no special handling in the scene.
    pub fn lights(&self, time: f64) -> [f32; 12] {
        let mut lights = [0.0_f32; 12];
        if self.playing {
            let end = self.notes.partition_point(|n| n.time <= time);
            for note in self.notes[..end]
                .iter()
                .rev()
                .take_while(|n| n.time > time - 0.55)
            {
                let pulse = (1. - (time - note.time) as f32 / 0.55).powi(2);
                let i = note.key as usize % 12;
                lights[i] = lights[i].max(note.velocity.sqrt() * pulse);
            }
        }
        lights
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_demo_tracks_and_timing() {
        let mut song = Song::load("Demo".into(), DEMO).unwrap();
        assert_eq!((song.tracks, song.bpm), (4, 120));
        assert!((song.duration - 64.).abs() < 0.01, "{}", song.duration);
        assert_eq!(song.lights(0.), [0.; 12]);
        song.playing = true;
        assert!(song.lights(0.)[7] > 0.);
        song.seek(23.);
        assert!((song.position() - 23.).abs() < 0.01);
    }

    #[test]
    fn follows_tempo_changes_and_clamps_the_playhead() {
        // Format 0, 96 ticks per beat. One beat at 120 BPM, two at 60 BPM.
        let midi = b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk\0\0\0\x22\
                     \0\xff\x51\x03\x07\xa1\x20\
                     \0\x90\x3c\x50\x60\x80\x3c\0\
                     \0\xff\x51\x03\x0f\x42\x40\
                     \x60\x90\x40\x60\x60\x90\x40\0\
                     \0\xff\x2f\0";
        let mut song = Song::load("Tempo test".into(), midi).unwrap();
        assert_eq!((song.tracks, song.bpm, song.notes.len()), (1, 120, 2));
        assert!((song.notes[1].time - 1.5).abs() < 0.001);
        assert!((song.duration - 2.5).abs() < 0.001);
        song.seek(77.);
        assert!((song.position() - 2.5).abs() < 0.001);
        song.seek(-1.);
        assert_eq!(song.position(), 0.);
    }

    #[test]
    fn rejects_invalid_data() {
        assert!(Song::load(String::new(), b"hello").is_err());
        assert!(
            Song::load(
                String::new(),
                b"MThd\0\0\0\x06\0\x01\0\x01\0\x60MTrk\0\0\0\0"
            )
            .is_err()
        );
    }
}
