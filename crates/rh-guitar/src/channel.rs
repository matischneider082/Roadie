//! Per-channel MIDI state, and what a channel means in each mode: its string and bend range.

use crate::detect::{Layout, NARROW};
use crate::midi::ParamState;
use rh_model::{GuitarMode, InputConfig, STRINGS};

/// The channel (0-based) that speaks for all strings in MPE, and for the guitar as a whole.
pub(crate) const MANAGER: u8 = 0;

/// State of one MIDI channel that outlives its notes.
#[derive(Clone, Copy)]
pub(crate) struct Channel {
    pub bend: i16,
    pub params: ParamState,
    /// RPN 0 bend range, and how many notes had been played when it arrived.
    pub range: Option<(f32, u32)>,
    /// Keys whose note was rejected: their release must be swallowed too.
    pub muted: u128,
    /// The newest note is a rejected one, so bends and envelopes are its own.
    pub muffled: bool,
}

impl Channel {
    pub const NEW: Self = Self {
        bend: 0,
        params: ParamState::new(),
        range: None,
        muted: 0,
        muffled: false,
    };
}

/// The string (1..=6) that owns a channel, in modes where each string has its own.
pub(crate) fn string_of(layout: Layout, config: &InputConfig, channel: u8) -> Option<u8> {
    let first = match layout.mode {
        GuitarMode::Single => return None,
        GuitarMode::Multi => config.first_channel - 1,
        GuitarMode::Mpe => 1,
    };
    let place = channel
        .checked_sub(first)
        .filter(|place| usize::from(*place) < STRINGS)?;
    Some(if layout.high_first {
        place + 1
    } else {
        STRINGS as u8 - place
    })
}

/// Where a channel's bend, and in MPE the manager's, puts a note, in semitones.
pub(crate) fn bend_of(
    channels: &[Channel; 16],
    config: &InputConfig,
    layout: Layout,
    channel: u8,
) -> f32 {
    let raw = channels[usize::from(channel)].bend;
    let own = semitones(raw, range_of(channels, config, layout, channel));
    if layout.mode == GuitarMode::Mpe && string_of(layout, config, channel).is_some() {
        let all = channels[usize::from(MANAGER)];
        let range = all.range.map_or(NARROW, |(semis, _)| semis);
        own + semitones(all.bend, range)
    } else {
        own
    }
}

fn semitones(raw: i16, range: f32) -> f32 {
    // The wheel has one step less upward; both ends must reach the full range.
    let full = if raw > 0 { 8191.0 } else { 8192.0 };
    f32::from(raw) / full * range
}

/// The configured range, else what the guitar said with RPN 0, else what its bends look like.
pub(crate) fn range_of(
    channels: &[Channel; 16],
    config: &InputConfig,
    layout: Layout,
    channel: u8,
) -> f32 {
    let chosen = config
        .bend_range
        .filter(|semis| (0.0..=96.0).contains(semis));
    let told = |channel: u8| channels[usize::from(channel)].range.map(|(semis, _)| semis);
    let is_string = string_of(layout, config, channel).is_some();
    // In modes I and II the guitar gives its range on the first channel only and means all of them.
    let told = told(channel).or_else(|| match layout.mode {
        GuitarMode::Mpe => None,
        _ => told(MANAGER),
    });
    let default = if is_string { layout.bend_range } else { NARROW };
    chosen.or(told).unwrap_or(default)
}
