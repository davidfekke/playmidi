//! Merge tracks before converting ticks so every channel uses the same tempo map.
use anyhow::{Context, Result, ensure};
use midly::{Format, MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};

#[derive(Clone, Copy)]
pub struct Event {
    pub time: f64,
    pub channel: u8,
    pub message: MidiMessage,
}

pub struct Score {
    pub events: Vec<Event>,
    pub duration: f64,
    pub bpm: u32,
    pub tracks: u32,
}

pub fn parse(bytes: &[u8]) -> Result<Score> {
    let smf = Smf::parse(bytes).context("Couldn’t read the MIDI data.")?;
    ensure!(
        smf.header.format != Format::Sequential,
        "Choose a format 0 or 1 MIDI file."
    );
    let mut tracks = 0;
    let mut merged = Vec::new();
    for track in smf.tracks {
        let mut has_notes = false;
        let mut tick = 0_u64;
        for event in track {
            tick += u64::from(event.delta.as_int());
            if let TrackEventKind::Midi {
                message: MidiMessage::NoteOn { vel, .. },
                ..
            } = event.kind
            {
                has_notes |= vel > 0;
            }
            merged.push((tick, event.kind));
        }
        tracks += u32::from(has_notes);
    }
    // Preserve file order for simultaneous program, controller and note events.
    merged.sort_by_key(|(tick, _)| *tick);
    let mut events = Vec::new();
    let mut last_tick = 0;
    let mut duration = 0.;
    let mut micros_per_beat = 500_000;
    let mut bpm = 120;
    for (tick, kind) in merged {
        let seconds_per_tick = match smf.header.timing {
            Timing::Metrical(ppq) => f64::from(micros_per_beat) / (1e6 * f64::from(ppq.as_int())),
            Timing::Timecode(fps, ticks) => 1. / (f64::from(fps.as_f32()) * f64::from(ticks)),
        };
        duration += (tick - last_tick) as f64 * seconds_per_tick;
        last_tick = tick;
        match kind {
            TrackEventKind::Meta(MetaMessage::Tempo(tempo)) if tempo > 0 => {
                micros_per_beat = tempo.as_int();
                if tick == 0 {
                    bpm = (60e6 / f64::from(micros_per_beat)).round() as u32;
                }
            }
            TrackEventKind::Midi { channel, message } => events.push(Event {
                time: duration,
                channel: channel.as_int(),
                message,
            }),
            _ => {}
        }
    }
    ensure!(
        duration.is_finite() && duration > 0. && tracks > 0,
        "No playable notes in this file."
    );
    Ok(Score {
        events,
        duration,
        bpm,
        tracks,
    })
}
