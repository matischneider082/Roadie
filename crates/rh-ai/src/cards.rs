//! Generative UI cards (`ui://roadie/*`) for MCP Apps (`io.modelcontextprotocol/ui`),
//! ChatGPT Apps SDK, Antigravity, Roadie Desktop, and Roadie Web.
//!
//! Card payloads carry live rig settings, acoustic telemetry from [`listen::hear`], and sourced
//! historical provenance from [`encyclopedia`]. Rendered HTML widgets are completely self-contained
//! with zero external scripts, stylesheets, or fonts so sandboxed host iframes stay CSP-safe.

use crate::{encyclopedia, listen, reply};
use rh_model::{
    AmpKind, CabKind, CompKind, DirtKind, EchoKind, MicKind, MotionKind, Patch, SpaceKind, TrackId,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

// ---------------------------------------------------------------- constants

/// Official MCP Apps MIME type indicating a sandboxed HTML widget template.
pub const MCP_APP_MIME: &str = "text/html;profile=mcp-app";
/// Interactive amplifier head card template URI.
pub const AMP_CARD_URI: &str = "ui://roadie/amp-card";
/// Interactive stompbox pedal card template URI.
pub const PEDAL_CARD_URI: &str = "ui://roadie/pedal-card";
/// Interactive full signal-chain pedalboard rig card template URI.
pub const RIG_CARD_URI: &str = "ui://roadie/rig-card";
/// Ordered template URIs advertised by `resources/list`.
pub const CARD_URIS: [(&str, &str, &str); 3] = [
    (
        AMP_CARD_URI,
        "Roadie Amp Card",
        "Interactive amplifier head faceplate card with AmpMod, cab/mic, tone stack, provenance, and live audition.",
    ),
    (
        PEDAL_CARD_URI,
        "Roadie Pedal Card",
        "Interactive die-cast stompbox pedal card with bypass footswitch, type selector, amount/tone knobs, and provenance.",
    ),
    (
        RIG_CARD_URI,
        "Roadie Rig Card",
        "Interactive full signal-chain pedalboard card with bypass switches, amp header, 6 macro knobs, and A/B ideas.",
    ),
];

// ---------------------------------------------------------------- card schema types

/// Top-level generative UI card surface kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CardKind {
    Amp,
    Pedal,
    Rig,
}

impl CardKind {
    /// Return the `ui://` MCP Apps resource URI corresponding to this card kind.
    pub fn uri(self) -> &'static str {
        match self {
            Self::Amp => AMP_CARD_URI,
            Self::Pedal => PEDAL_CARD_URI,
            Self::Rig => RIG_CARD_URI,
        }
    }

    /// Parse a case-insensitive card kind string from MCP tool arguments.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "amp" | "head" => Some(Self::Amp),
            "pedal" | "stomp" | "fx" => Some(Self::Pedal),
            "rig" | "board" | "pedalboard" => Some(Self::Rig),
            _ => None,
        }
    }
}

/// Addressable stompbox slot on the Roadie pedalboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PedalSlot {
    Gate,
    Comp,
    Dirt,
    Motion,
    Echo,
    Space,
}

impl PedalSlot {
    /// Parse a case-insensitive pedal slot name from MCP tool arguments.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "gate" => Some(Self::Gate),
            "comp" | "leveler" | "compressor" => Some(Self::Comp),
            "dirt" | "drive" | "overdrive" | "fuzz" | "distortion" => Some(Self::Dirt),
            "motion" | "mod" | "modulation" => Some(Self::Motion),
            "echo" | "delay" => Some(Self::Echo),
            "space" | "reverb" | "room" => Some(Self::Space),
            _ => None,
        }
    }
}

/// Historical provenance excerpt attached to an amp or pedal card.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GearProvenance {
    pub id: String,
    pub name: String,
    pub era: String,
    pub maker: String,
    pub history: String,
    pub source_label: String,
    pub source_url: String,
}

/// Amplifier faceplate state serialized inside generative cards.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AmpCardData {
    pub head: String,
    pub name: String,
    pub bypassed: bool,
    pub amp_mod: String,
    pub cab: String,
    pub mic: String,
    pub drive: u8,
    pub tone: u8,
    pub low: i8,
    pub mid: i8,
    pub mid_hz: u16,
    pub high: i8,
    pub room: u8,
    pub width: u8,
    pub provenance: Option<GearProvenance>,
}

/// Single stompbox pedal slot state serialized inside generative cards.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PedalCardData {
    pub slot: PedalSlot,
    pub label: String,
    pub kind: String,
    pub active: bool,
    pub bypassed: bool,
    pub amount: u8,
    pub tone: u8,
    pub pre_echo: bool,
    pub provenance: Option<GearProvenance>,
}

/// Six macro knob positions normalized to integer 0..=100 values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MacroData {
    pub tone: u8,
    pub drive: u8,
    pub motion: u8,
    pub space: u8,
    pub echo: u8,
    pub sustain: u8,
}

/// Measured acoustic summary derived from [`listen::hear`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardStats {
    pub brightness_hz: u32,
    pub warmth: u8,
    pub sustain: u8,
    pub loudness_lufs: f32,
}

/// Complete generative UI card payload rendered in MCP Apps and AG-UI clients.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerativeCard {
    pub kind: CardKind,
    pub ui_uri: String,
    pub title: String,
    pub subtitle: String,
    pub patch_id: String,
    pub patch_name: String,
    pub category: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_id: Option<TrackId>,
    pub amp: AmpCardData,
    pub pedals: Vec<PedalCardData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_pedal: Option<PedalSlot>,
    pub macros: MacroData,
    pub stats: CardStats,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provenance: Option<GearProvenance>,
    pub sound: Value,
}

// ---------------------------------------------------------------- card & snapshot builders

/// Build a canonical [`GenerativeCard`] with live settings, acoustic measurements, and history.
pub fn build_card(
    kind: CardKind,
    patch: &Patch,
    track_id: Option<TrackId>,
    pedal: Option<PedalSlot>,
) -> GenerativeCard {
    let sound = reply::write_sound(patch);
    let shape = &patch.shape;
    let macros = MacroData {
        tone: pct(patch.macros[0]),
        drive: pct(patch.macros[1]),
        motion: pct(patch.macros[2]),
        space: pct(patch.macros[3]),
        echo: pct(patch.macros[4]),
        sustain: pct(patch.macros[5]),
    };
    let head_id = enum_id(&shape.amp);
    let amp_prov = find_amp_provenance(&head_id);
    let amp_name = amp_prov
        .as_ref()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| title_case(&head_id));
    let amp = AmpCardData {
        head: head_id,
        name: amp_name.clone(),
        bypassed: patch.bypass.amp,
        amp_mod: enum_id(&shape.amp_mod),
        cab: enum_id(&shape.cab),
        mic: enum_id(&shape.mic),
        drive: macros.drive,
        tone: macros.tone,
        low: signed_pct(shape.low),
        mid: signed_pct(shape.mid),
        mid_hz: shape.mid_hz.round().clamp(200.0, 5000.0) as u16,
        high: signed_pct(shape.high),
        room: pct(shape.room),
        width: pct(shape.width),
        provenance: amp_prov.clone(),
    };
    let pedals = vec![
        PedalCardData {
            slot: PedalSlot::Gate,
            label: "Gate".into(),
            kind: "gate".into(),
            active: shape.gate > 0.01,
            bypassed: false,
            amount: pct(shape.gate),
            tone: 50,
            pre_echo: false,
            provenance: None,
        },
        PedalCardData {
            slot: PedalSlot::Comp,
            label: "Leveller".into(),
            kind: enum_id(&shape.comp),
            active: shape.squash > 0.01 && !patch.bypass.leveler,
            bypassed: patch.bypass.leveler,
            amount: pct(shape.squash),
            tone: 50,
            pre_echo: false,
            provenance: find_fx_provenance(&enum_id(&shape.comp)),
        },
        PedalCardData {
            slot: PedalSlot::Dirt,
            label: "Dirt".into(),
            kind: enum_id(&patch.dirt.kind),
            active: patch.dirt.kind != DirtKind::None && !patch.bypass.dirt,
            bypassed: patch.bypass.dirt,
            amount: pct(patch.dirt.amount),
            tone: pct(patch.dirt.tone),
            pre_echo: false,
            provenance: find_fx_provenance(&enum_id(&patch.dirt.kind)),
        },
        PedalCardData {
            slot: PedalSlot::Motion,
            label: "Motion".into(),
            kind: enum_id(&patch.motion),
            active: patch.motion != MotionKind::None && macros.motion > 0 && !patch.bypass.motion,
            bypassed: patch.bypass.motion,
            amount: macros.motion,
            tone: 50,
            pre_echo: false,
            provenance: find_fx_provenance(&enum_id(&patch.motion)),
        },
        PedalCardData {
            slot: PedalSlot::Echo,
            label: "Echo".into(),
            kind: enum_id(&shape.echo_kind),
            active: macros.echo > 0 && !patch.bypass.echo,
            bypassed: patch.bypass.echo,
            amount: macros.echo,
            tone: 50,
            pre_echo: shape.pre_echo,
            provenance: find_fx_provenance(&enum_id(&shape.echo_kind)),
        },
        PedalCardData {
            slot: PedalSlot::Space,
            label: "Space".into(),
            kind: enum_id(&shape.space_kind),
            active: (macros.space > 0 || shape.room > 0.01) && !patch.bypass.space,
            bypassed: patch.bypass.space,
            amount: macros.space,
            tone: pct(shape.room),
            pre_echo: shape.pre_echo,
            provenance: find_fx_provenance(&enum_id(&shape.space_kind)),
        },
    ];
    let heard = listen::hear(patch);
    let stats = CardStats {
        brightness_hz: heard.brightness_hz.round().clamp(20.0, 20_000.0) as u32,
        warmth: pct(heard.warmth),
        sustain: ((heard.decay_secs / 6.0).clamp(0.0, 1.0) * 100.0).round() as u8,
        loudness_lufs: (heard.loudness * 10.0).round() / 10.0,
    };
    let active_pedal = match kind {
        CardKind::Pedal => Some(pedal.unwrap_or_else(|| pick_interesting_pedal(&pedals))),
        _ => pedal,
    };
    let provenance = match kind {
        CardKind::Amp => amp_prov,
        CardKind::Pedal => active_pedal
            .and_then(|slot| pedals.iter().find(|p| p.slot == slot))
            .and_then(|p| p.provenance.clone()),
        CardKind::Rig => amp_prov,
    };
    let (title, subtitle) = match kind {
        CardKind::Amp => (
            amp_name,
            format!(
                "{} • {} / {}",
                patch.name,
                title_case(&amp.cab),
                title_case(&amp.mic)
            ),
        ),
        CardKind::Pedal => {
            let slot = active_pedal.unwrap_or(PedalSlot::Dirt);
            let p = pedals.iter().find(|item| item.slot == slot).unwrap();
            (
                format!("{} — {}", p.label, title_case(&p.kind)),
                patch.name.clone(),
            )
        }
        CardKind::Rig => (
            patch.name.clone(),
            format!(
                "{} • {} active pedals",
                amp_name,
                pedals.iter().filter(|p| p.active).count()
            ),
        ),
    };
    GenerativeCard {
        kind,
        ui_uri: kind.uri().into(),
        title,
        subtitle,
        patch_id: patch.id.clone(),
        patch_name: patch.name.clone(),
        category: enum_id(&patch.category),
        track_id,
        amp,
        pedals,
        active_pedal,
        macros,
        stats,
        provenance,
        sound,
    }
}

/// Build the flat canonical rig state object emitted in AG-UI `STATE_SNAPSHOT` and diffed by `STATE_DELTA`.
pub fn rig_snapshot(patch: &Patch, track_id: Option<TrackId>) -> Value {
    let mut bypassed = Vec::new();
    if patch.bypass.leveler {
        bypassed.push("leveler");
    }
    if patch.bypass.dirt {
        bypassed.push("dirt");
    }
    if patch.bypass.amp {
        bypassed.push("amp");
    }
    if patch.bypass.motion {
        bypassed.push("motion");
    }
    if patch.bypass.echo {
        bypassed.push("echo");
    }
    if patch.bypass.space {
        bypassed.push("space");
    }
    json!({
        "trackId": track_id,
        "patchId": patch.id,
        "name": patch.name,
        "category": enum_id(&patch.category),
        "amp": {
            "head": enum_id(&patch.shape.amp),
            "mod": enum_id(&patch.shape.amp_mod),
            "cab": enum_id(&patch.shape.cab),
            "mic": enum_id(&patch.shape.mic),
            "low": signed_pct(patch.shape.low),
            "mid": signed_pct(patch.shape.mid),
            "midHz": patch.shape.mid_hz.round() as u16,
            "high": signed_pct(patch.shape.high),
            "room": pct(patch.shape.room),
            "width": pct(patch.shape.width),
        },
        "dirt": {
            "kind": enum_id(&patch.dirt.kind),
            "amount": pct(patch.dirt.amount),
            "tone": pct(patch.dirt.tone),
        },
        "comp": {
            "kind": enum_id(&patch.shape.comp),
            "squash": pct(patch.shape.squash),
        },
        "motion": {
            "kind": enum_id(&patch.motion),
        },
        "echo": {
            "kind": enum_id(&patch.shape.echo_kind),
            "preEcho": patch.shape.pre_echo,
        },
        "space": {
            "kind": enum_id(&patch.shape.space_kind),
        },
        "gate": pct(patch.shape.gate),
        "macros": {
            "tone": pct(patch.macros[0]),
            "drive": pct(patch.macros[1]),
            "motion": pct(patch.macros[2]),
            "space": pct(patch.macros[3]),
            "echo": pct(patch.macros[4]),
            "sustain": pct(patch.macros[5]),
        },
        "bypass": bypassed,
    })
}

/// Select the most musically distinctive active pedal slot when none is specified explicitly.
fn pick_interesting_pedal(pedals: &[PedalCardData]) -> PedalSlot {
    for candidate in [
        PedalSlot::Dirt,
        PedalSlot::Motion,
        PedalSlot::Echo,
        PedalSlot::Space,
        PedalSlot::Comp,
        PedalSlot::Gate,
    ] {
        if pedals.iter().any(|p| p.slot == candidate && p.active) {
            return candidate;
        }
    }
    PedalSlot::Dirt
}

/// Convert a 0..=1 float to an integer percentage 0..=100.
fn pct(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 100.0).round() as u8
}

/// Convert a -1..=1 float to a signed integer percentage -100..=100.
fn signed_pct(value: f32) -> i8 {
    (value.clamp(-1.0, 1.0) * 100.0).round() as i8
}

/// Extract a serde enum's camelCase string name without duplicating match arms.
fn enum_id<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| "none".into())
}

/// Turn a camelCase enum identifier into a concise display label.
fn title_case(id: &str) -> String {
    let mut out = String::with_capacity(id.len() + 4);
    for (i, ch) in id.chars().enumerate() {
        if i == 0 {
            out.extend(ch.to_uppercase());
        } else if ch.is_uppercase() {
            out.push(' ');
            out.push(ch);
        } else {
            out.push(ch);
        }
    }
    out
}

/// Look up historical provenance for an amp head ID in `encyclopedia.json`.
fn find_amp_provenance(id: &str) -> Option<GearProvenance> {
    let entry = encyclopedia::encyclopedia()
        .amps
        .iter()
        .find(|a| a.base.id == id)?;
    Some(GearProvenance {
        id: entry.base.id.clone(),
        name: entry.base.name.clone(),
        era: entry.base.era.clone(),
        maker: entry.base.maker.clone(),
        history: entry.base.history.clone(),
        source_label: entry.base.source.label.clone(),
        source_url: entry.base.source.url.clone(),
    })
}

/// Look up historical provenance for an effect pedal ID in `encyclopedia.json`.
fn find_fx_provenance(id: &str) -> Option<GearProvenance> {
    if id == "none" || id == "gate" {
        return None;
    }
    let entry = encyclopedia::encyclopedia()
        .fx
        .iter()
        .find(|f| f.base.id == id)?;
    Some(GearProvenance {
        id: entry.base.id.clone(),
        name: entry.base.name.clone(),
        era: entry.base.era.clone(),
        maker: entry.base.maker.clone(),
        history: entry.base.history.clone(),
        source_label: entry.base.source.label.clone(),
        source_url: entry.base.source.url.clone(),
    })
}

/// List every cabinet enum value in camelCase for the self-contained widget selectors.
pub fn cab_ids() -> Vec<String> {
    [
        CabKind::Matched,
        CabKind::Direct,
        CabKind::Combo1x8,
        CabKind::Combo1x12Tweed,
        CabKind::Combo1x12American,
        CabKind::Combo2x12Open,
        CabKind::Combo2x12Alnico,
        CabKind::Cab2x12Closed,
        CabKind::Cab4x12Green,
        CabKind::Cab4x12Vintage,
        CabKind::Cab4x12Scooped,
        CabKind::Cab1x15Warm,
        CabKind::Cab4x10Bass,
        CabKind::Cab8x10Fridge,
        CabKind::Suitcase4x12,
        CabKind::PocketRadio,
    ]
    .iter()
    .map(enum_id)
    .collect()
}

/// List every microphone enum value in camelCase for widget selectors.
pub fn mic_ids() -> Vec<String> {
    [
        MicKind::Dynamic57,
        MicKind::DynamicOffAxis,
        MicKind::Ribbon121,
        MicKind::Condenser87,
        MicKind::Blend57121,
        MicKind::RoomMic,
    ]
    .iter()
    .map(enum_id)
    .collect()
}

/// List every amp head ID in camelCase for widget selectors.
pub fn amp_ids() -> Vec<String> {
    [
        AmpKind::None,
        AmpKind::Suitcase,
        AmpKind::Tweed,
        AmpKind::Clean,
        AmpKind::Chime,
        AmpKind::Stack,
        AmpKind::Modern,
        AmpKind::Bass,
        AmpKind::Tape,
        AmpKind::Radio,
        AmpKind::SmallStudio,
        AmpKind::Plexi,
        AmpKind::Boutique,
        AmpKind::JazzSolid,
        AmpKind::California,
        AmpKind::BritishHigh,
        AmpKind::Rectifier,
        AmpKind::Stoner,
        AmpKind::Acoustic,
    ]
    .iter()
    .map(enum_id)
    .collect()
}

/// Return options for a given pedal slot so widget dropdowns remain accurate.
fn pedal_kind_options() -> Value {
    let list = |items: Vec<String>| Value::Array(items.into_iter().map(Value::String).collect());
    json!({
        "gate": ["gate"],
        "comp": list([CompKind::Optical, CompKind::Fet, CompKind::Stomp].iter().map(enum_id).collect()),
        "dirt": list([DirtKind::None, DirtKind::Overdrive, DirtKind::Distortion, DirtKind::Fuzz, DirtKind::Boost, DirtKind::Transparent, DirtKind::Rodent, DirtKind::OctaveFuzz].iter().map(enum_id).collect()),
        "motion": list([MotionKind::None, MotionKind::Tremolo, MotionKind::AutoPan, MotionKind::Chorus, MotionKind::Rotary, MotionKind::Phaser, MotionKind::Flanger, MotionKind::Wah, MotionKind::Vibrato, MotionKind::MicroPitch].iter().map(enum_id).collect()),
        "echo": list([EchoKind::Tape, EchoKind::Analog, EchoKind::Digital, EchoKind::Reverse].iter().map(enum_id).collect()),
        "space": list([SpaceKind::Studio, SpaceKind::Spring, SpaceKind::Plate, SpaceKind::Hall, SpaceKind::Shimmer].iter().map(enum_id).collect()),
    })
}

// ---------------------------------------------------------------- self-contained MCP Apps HTML

/// Render the self-contained, zero-CDN interactive MCP Apps HTML widget for `uri`.
pub fn render_card_html(uri: &str) -> Option<String> {
    let mode = match uri {
        AMP_CARD_URI => "amp",
        PEDAL_CARD_URI => "pedal",
        RIG_CARD_URI => "rig",
        _ => return None,
    };
    let title = match mode {
        "amp" => "Roadie Amp Card",
        "pedal" => "Roadie Pedal Card",
        _ => "Roadie Rig Card",
    };
    let catalog = json!({
        "amps": amp_ids(),
        "cabs": cab_ids(),
        "mics": mic_ids(),
        "pedals": pedal_kind_options(),
    });
    let catalog_json = serde_json::to_string(&catalog).unwrap_or_else(|_| "{}".into());
    Some(
        WIDGET_TEMPLATE
            .replace("__ROADIE_TITLE__", title)
            .replace("__ROADIE_MODE__", mode)
            .replace("__ROADIE_CATALOG__", &catalog_json),
    )
}

/// Self-contained studio hardware widget supporting MCP Apps JSON-RPC, ChatGPT Apps SDK, and Antigravity preview.
const WIDGET_TEMPLATE: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>__ROADIE_TITLE__</title>
<style>
:root{
  --bg:#151311;--tolex:#1f1c18;--plate:#29241f;--trim:#463d33;--ink:#f4ede3;--dim:#aba090;
  --amber:#e6a85c;--cyan:#66c2cf;--red:#e06252;--green:#7bc47f;--accent:#e6a85c;
  --font:-apple-system,BlinkMacSystemFont,'Segoe UI',system-ui,sans-serif;
  --mono:ui-monospace,SFMono-Regular,Menlo,monospace;
}
*{box-sizing:border-box}
body{margin:0;padding:12px;background:transparent;color:var(--ink);font-family:var(--font);-webkit-font-smoothing:antialiased}
.shell{border-radius:16px;border:1px solid var(--trim);background:
  radial-gradient(120% 80% at 15% 0%,rgba(255,255,255,.06),transparent 60%),
  linear-gradient(180deg,var(--tolex),var(--bg));box-shadow:0 16px 36px rgba(0,0,0,.45),inset 0 1px 0 rgba(255,255,255,.08);overflow:hidden}
.head{display:flex;align-items:center;justify-content:space-between;gap:12px;padding:14px 16px;background:
  linear-gradient(180deg,var(--plate),var(--tolex));border-bottom:1px solid var(--trim)}
.title-wrap{min-width:0}
.kicker{display:flex;align-items:center;gap:8px;font:600 10px/1 var(--mono);letter-spacing:.14em;text-transform:uppercase;color:var(--dim)}
.jewel{width:10px;height:10px;border-radius:50%;background:var(--accent);box-shadow:0 0 10px var(--accent),inset 0 1px 2px rgba(255,255,255,.6)}
.jewel.off{background:#3a352f;box-shadow:inset 0 1px 2px rgba(0,0,0,.7)}
.title{margin:4px 0 0;font-size:18px;font-weight:700;letter-spacing:-.01em;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.sub{margin:2px 0 0;font-size:12px;color:var(--dim);white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.body{padding:14px 16px;display:flex;flex-direction:column;gap:14px}
.faceplate{border-radius:12px;padding:14px;border:1px solid rgba(255,255,255,.12);background:
  repeating-linear-gradient(90deg,rgba(255,255,255,.018) 0 2px,transparent 2px 5px),
  linear-gradient(180deg,rgba(255,255,255,.06),rgba(0,0,0,.22));background-color:var(--accent-bg,#2c251d)}
.stomp{border-radius:14px;padding:16px;border:2px solid rgba(255,255,255,.15);background:
  linear-gradient(160deg,rgba(255,255,255,.09),rgba(0,0,0,.28));background-color:var(--stomp-bg,#3c261f)}
.knobs{display:grid;grid-template-columns:repeat(auto-fit,minmax(66px,1fr));gap:10px}
.knob{display:flex;flex-direction:column;align-items:center;gap:4px;user-select:none;touch-action:none}
.knob button{position:relative;width:54px;height:54px;border-radius:50%;border:0;padding:0;background:transparent;cursor:ns-resize}
.knob button:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
.knob-label{font:600 10px/1 var(--mono);letter-spacing:.08em;text-transform:uppercase;color:var(--dim)}
.knob-val{font:600 11px/1 var(--mono);color:var(--ink)}
.row{display:flex;flex-wrap:wrap;gap:8px;align-items:center}
.seg{display:inline-flex;border:1px solid var(--trim);border-radius:9px;overflow:hidden;background:rgba(0,0,0,.28)}
.seg button{min-height:36px;padding:0 10px;border:0;background:transparent;color:var(--dim);font:600 12px/1 var(--font);cursor:pointer}
.seg button[aria-pressed='true']{background:var(--accent);color:#141210}
select{min-height:38px;padding:0 10px;border-radius:8px;border:1px solid var(--trim);background:#171512;color:var(--ink);font:500 12px/1 var(--font);flex:1;min-width:120px}
.field{display:flex;flex-direction:column;gap:4px;flex:1;min-width:120px}
.field span{font:600 10px/1 var(--mono);letter-spacing:.1em;text-transform:uppercase;color:var(--dim)}
.chain{display:grid;grid-template-columns:repeat(auto-fit,minmax(92px,1fr));gap:8px}
.mini{display:flex;flex-direction:column;align-items:flex-start;gap:4px;padding:10px;min-height:56px;border-radius:10px;border:1px solid var(--trim);background:#1a1815;color:var(--ink);cursor:pointer;text-align:left}
.mini.on{border-color:var(--accent);background:rgba(230,168,92,.11)}
.mini .m-top{width:100%;display:flex;justify-content:space-between;align-items:center;font:600 10px/1 var(--mono);letter-spacing:.08em;text-transform:uppercase;color:var(--dim)}
.mini .m-kind{font:600 12px/1.2 var(--font);color:var(--ink)}
.footswitch{min-height:48px;width:100%;border-radius:12px;border:1px solid rgba(255,255,255,.22);background:
  radial-gradient(circle at 50% 35%,#6f6961,#2e2a25);color:var(--ink);font:700 12px/1 var(--mono);letter-spacing:.12em;text-transform:uppercase;cursor:pointer;display:flex;align-items:center;justify-content:center;gap:8px}
.metrics{display:grid;grid-template-columns:repeat(3,1fr);gap:8px}
.metric{padding:8px 10px;border-radius:9px;background:rgba(0,0,0,.28);border:1px solid rgba(255,255,255,.07)}
.metric b{display:block;font:700 14px/1.2 var(--mono);color:var(--ink)}
.metric span{font:600 10px/1 var(--mono);letter-spacing:.08em;text-transform:uppercase;color:var(--dim)}
.plaque{padding:9px 11px;border-radius:9px;background:rgba(0,0,0,.24);border-left:2px solid var(--accent);font-size:12px;line-height:1.4;color:var(--dim)}
.plaque strong{color:var(--ink)}
.plaque a{color:var(--cyan);text-decoration:none}
.actions{display:flex;flex-wrap:wrap;gap:8px;padding:12px 16px;border-top:1px solid var(--trim);background:rgba(0,0,0,.24)}
.btn{min-height:40px;padding:0 14px;border-radius:9px;border:1px solid var(--trim);background:#25211d;color:var(--ink);font:600 13px/1 var(--font);cursor:pointer}
.btn.primary{background:var(--accent);border-color:var(--accent);color:#141210}
.btn:hover{filter:brightness(1.08)}
.status{margin-left:auto;align-self:center;font:500 11px/1 var(--mono);color:var(--dim)}
.tabs{display:flex;flex-wrap:wrap;gap:6px}
.tab{min-height:34px;padding:0 10px;border-radius:999px;border:1px solid var(--trim);background:transparent;color:var(--dim);font:600 12px/1 var(--font);cursor:pointer}
.tab[aria-pressed='true']{background:rgba(230,168,92,.18);border-color:var(--accent);color:var(--ink)}
</style>
</head>
<body>
<div class="shell" id="app"></div>
<script>
(() => {
  'use strict';
  const MODE = '__ROADIE_MODE__';
  const CATALOG = __ROADIE_CATALOG__;
  const AMP_TINTS = {
    tweed:['#3e2d18','#e8a948'], clean:['#1b242c','#8ac3d4'], chime:['#2d1d24','#e49d62'],
    stack:['#241d17','#e6b252'], plexi:['#362814','#f0be5e'], modern:['#191d22','#78b8cc'],
    rectifier:['#291717','#df6252'], boutique:['#2f271e','#e7c694'], jazzSolid:['#162230','#6da7d9'],
    california:['#2c2219','#ebb061'], britishHigh:['#241819','#df7c5b'], stoner:['#242318','#c9b658'],
    suitcase:['#1d1b18','#d8b58a'], bass:['#1b1f1c','#81b88a'], tape:['#2a221c','#d79c6d'],
    acoustic:['#2c231a','#d8aa72'], smallStudio:['#332418','#e2a55e'], radio:['#272320','#b9aa96'],
    none:['#201e1b','#66c2cf']
  };
  const SLOT_TINTS = {
    gate:'#2b2b2e', comp:'#1e3240', dirt:'#47211a', motion:'#223438', echo:'#332b1c', space:'#23203d'
  };
  let rpcId = 1;
  let state = null;
  let selectedPedal = 'dirt';
  let statusText = 'Ready';
  let ideas = [];
  let ideaIdx = 0;

  function el(tag, attrs, ...children) {
    const node = document.createElement(tag);
    if (attrs) for (const [k, v] of Object.entries(attrs)) {
      if (v == null || v === false) continue;
      if (k === 'class') node.className = v;
      else if (k === 'style') node.style.cssText = v;
      else if (k.startsWith('on')) node.addEventListener(k.slice(2), v);
      else node.setAttribute(k, v === true ? '' : String(v));
    }
    for (const c of children) {
      if (c == null || c === false) continue;
      node.appendChild(typeof c === 'string' || typeof c === 'number' ? document.createTextNode(String(c)) : c);
    }
    return node;
  }

  function labelize(s) {
    return String(s || 'none').replace(/([A-Z])/g, ' $1').replace(/^./, c => c.toUpperCase());
  }

  function hostCall(tool, args) {
    statusText = 'Sending ' + tool + '...';
    render();
    // 1. ChatGPT Apps SDK bridge when mounted inside ChatGPT
    if (window.openai && typeof window.openai.callTool === 'function') {
      Promise.resolve(window.openai.callTool(tool, args)).then(() => {
        statusText = 'Updated';
        render();
      }).catch(() => { statusText = 'Offline'; render(); });
      return;
    }
    // 2. MCP Apps JSON-RPC over postMessage (Claude, Antigravity, VS Code, etc.)
    if (window.parent && window.parent !== window) {
      window.parent.postMessage({
        jsonrpc: '2.0', id: rpcId++, method: 'tools/call',
        params: { name: tool, arguments: args || {} }
      }, '*');
      window.parent.postMessage({ type: 'roadie:card-action', tool, args: args || {} }, '*');
      statusText = 'Sent';
    } else {
      statusText = 'Preview';
    }
    render();
  }

  function notifySize() {
    if (window.parent && window.parent !== window) {
      const h = Math.ceil(document.body.getBoundingClientRect().height) + 8;
      window.parent.postMessage({
        jsonrpc: '2.0', method: 'ui/notifications/size-changed', params: { height: h }
      }, '*');
    }
  }

  function sendChange(change) {
    if (!state) return;
    const args = { change };
    if (state.trackId != null) args.track = state.trackId;
    hostCall('change_sound', args);
  }

  function knob(label, value, min, max, resetVal, onCommit) {
    const clamped = Math.max(min, Math.min(max, Number(value) || 0));
    const norm = (clamped - min) / Math.max(1, max - min);
    const angle = -135 + norm * 270;
    const ns = 'http://www.w3.org/2000/svg';
    const svg = document.createElementNS(ns, 'svg');
    svg.setAttribute('viewBox', '0 0 54 54');
    svg.setAttribute('width', '54');
    svg.setAttribute('height', '54');
    const arcBg = document.createElementNS(ns, 'circle');
    arcBg.setAttribute('cx', '27'); arcBg.setAttribute('cy', '27'); arcBg.setAttribute('r', '23');
    arcBg.setAttribute('fill', '#141210'); arcBg.setAttribute('stroke', 'rgba(255,255,255,0.16)');
    arcBg.setAttribute('stroke-width', '2.5');
    const cap = document.createElementNS(ns, 'circle');
    cap.setAttribute('cx', '27'); cap.setAttribute('cy', '27'); cap.setAttribute('r', '17');
    cap.setAttribute('fill', '#2d2822'); cap.setAttribute('stroke', 'rgba(255,255,255,0.22)');
    cap.setAttribute('stroke-width', '1.5');
    const ptr = document.createElementNS(ns, 'line');
    ptr.setAttribute('x1', '27'); ptr.setAttribute('y1', '27');
    ptr.setAttribute('x2', '27'); ptr.setAttribute('y2', '12');
    ptr.setAttribute('stroke', 'var(--accent)'); ptr.setAttribute('stroke-width', '3');
    ptr.setAttribute('stroke-linecap', 'round');
    ptr.setAttribute('transform', 'rotate(' + angle + ' 27 27)');
    svg.appendChild(arcBg); svg.appendChild(cap); svg.appendChild(ptr);

    let dragStartY = 0; let dragStartVal = clamped;
    const btn = el('button', {
      type: 'button', role: 'slider', 'aria-label': label,
      'aria-valuemin': min, 'aria-valuemax': max, 'aria-valuenow': clamped,
      onpointerdown: (e) => {
        dragStartY = e.clientY; dragStartVal = clamped;
        btn.setPointerCapture(e.pointerId);
      },
      onpointermove: (e) => {
        if (!btn.hasPointerCapture(e.pointerId)) return;
        const delta = Math.round(((dragStartY - e.clientY) / 110) * (max - min));
        const next = Math.max(min, Math.min(max, dragStartVal + delta));
        ptr.setAttribute('transform', 'rotate(' + (-135 + ((next - min) / (max - min)) * 270) + ' 27 27)');
        valNode.textContent = String(next);
        btn.setAttribute('aria-valuenow', String(next));
      },
      onpointerup: (e) => {
        if (!btn.hasPointerCapture(e.pointerId)) return;
        btn.releasePointerCapture(e.pointerId);
        const delta = Math.round(((dragStartY - e.clientY) / 110) * (max - min));
        onCommit(Math.max(min, Math.min(max, dragStartVal + delta)));
      },
      ondblclick: () => onCommit(resetVal),
      onkeydown: (e) => {
        const step = e.shiftKey ? 10 : 5;
        if (e.key === 'ArrowUp' || e.key === 'ArrowRight') { e.preventDefault(); onCommit(Math.min(max, clamped + step)); }
        if (e.key === 'ArrowDown' || e.key === 'ArrowLeft') { e.preventDefault(); onCommit(Math.max(min, clamped - step)); }
      }
    }, svg);
    const valNode = el('span', { class: 'knob-val' }, String(clamped));
    return el('div', { class: 'knob' }, btn, el('span', { class: 'knob-label' }, label), valNode);
  }

  function renderProvenance(prov) {
    if (!prov || !prov.history) return null;
    const link = /^https:\/\//.test(prov.sourceUrl || '')
      ? el('a', { href: prov.sourceUrl, target: '_blank', rel: 'noopener noreferrer' }, prov.sourceLabel || 'Source')
      : null;
    return el('div', { class: 'plaque' },
      el('strong', null, prov.name + ' (' + (prov.era || 'classic') + ') — '),
      prov.history,
      link ? ' ' : '',
      link
    );
  }

  function renderMetrics(stats) {
    if (!stats) return null;
    return el('div', { class: 'metrics' },
      el('div', { class: 'metric' }, el('b', null, stats.brightnessHz + ' Hz'), el('span', null, 'Brightness')),
      el('div', { class: 'metric' }, el('b', null, stats.warmth + '%'), el('span', null, 'Warmth')),
      el('div', { class: 'metric' }, el('b', null, stats.sustain + '%'), el('span', null, 'Sustain'))
    );
  }

  function renderAmpBody(card) {
    const amp = card.amp || {};
    const mods = [['stock', 'Stock'], ['preampBoost', 'Boost'], ['hotRod', 'Hot Rod']];
    const modSeg = el('div', { class: 'seg', role: 'group', 'aria-label': 'Circuit mod' },
      ...mods.map(([id, name]) => el('button', {
        type: 'button', 'aria-pressed': String(amp.ampMod === id),
        onclick: () => { amp.ampMod = id; sendChange({ shape: { ampMod: id } }); }
      }, name))
    );
    const cabSel = el('select', {
      'aria-label': 'Cabinet',
      onchange: (e) => { amp.cab = e.target.value; sendChange({ shape: { cab: e.target.value } }); }
    }, ...(CATALOG.cabs || []).map(id => el('option', { value: id, selected: id === amp.cab }, labelize(id))));
    const micSel = el('select', {
      'aria-label': 'Microphone',
      onchange: (e) => { amp.mic = e.target.value; sendChange({ shape: { mic: e.target.value } }); }
    }, ...(CATALOG.mics || []).map(id => el('option', { value: id, selected: id === amp.mic }, labelize(id))));

    return el('div', { class: 'faceplate' },
      el('div', { class: 'knobs' },
        knob('Drive', amp.drive, 0, 100, 35, v => { amp.drive = v; sendChange({ macros: { drive: v } }); }),
        knob('Tone', amp.tone, 0, 100, 50, v => { amp.tone = v; sendChange({ macros: { tone: v } }); }),
        knob('Low', amp.low, -100, 100, 0, v => { amp.low = v; sendChange({ shape: { low: v } }); }),
        knob('Mid', amp.mid, -100, 100, 0, v => { amp.mid = v; sendChange({ shape: { mid: v } }); }),
        knob('High', amp.high, -100, 100, 0, v => { amp.high = v; sendChange({ shape: { high: v } }); }),
        knob('Room', amp.room, 0, 100, 25, v => { amp.room = v; sendChange({ shape: { room: v } }); })
      ),
      el('div', { class: 'row', style: 'margin-top:14px' },
        el('div', { class: 'field' }, el('span', null, 'Amp mod'), modSeg),
        el('div', { class: 'field' }, el('span', null, 'Cabinet'), cabSel),
        el('div', { class: 'field' }, el('span', null, 'Mic'), micSel)
      )
    );
  }

  function renderPedalBody(card) {
    const list = card.pedals || [];
    const current = list.find(p => p.slot === selectedPedal) || list[0];
    if (!current) return null;
    const tint = SLOT_TINTS[current.slot] || '#2c251d';
    const slots = el('div', { class: 'tabs', role: 'tablist', 'aria-label': 'Pedal slots' },
      ...list.map(p => el('button', {
        type: 'button', class: 'tab', 'aria-pressed': String(p.slot === current.slot),
        onclick: () => { selectedPedal = p.slot; render(); }
      }, p.label))
    );
    const kindOptions = (CATALOG.pedals && CATALOG.pedals[current.slot]) || [current.kind];
    const kindSel = current.slot !== 'gate' ? el('select', {
      'aria-label': current.label + ' model',
      onchange: (e) => {
        current.kind = e.target.value;
        const patch = {};
        if (current.slot === 'dirt') patch.dirt = { kind: e.target.value };
        else if (current.slot === 'motion') patch.motion = e.target.value;
        else if (current.slot === 'comp') patch.shape = { comp: e.target.value };
        else if (current.slot === 'echo') patch.shape = { echoKind: e.target.value };
        else if (current.slot === 'space') patch.shape = { spaceKind: e.target.value };
        sendChange(patch);
      }
    }, ...kindOptions.map(id => el('option', { value: id, selected: id === current.kind }, labelize(id)))) : null;

    const toggleBypass = () => {
      current.bypassed = !current.bypassed;
      current.active = !current.bypassed;
      const bypass = list.filter(p => p.bypassed && p.slot !== 'gate').map(p => p.slot === 'comp' ? 'leveler' : p.slot);
      if (card.amp && card.amp.bypassed) bypass.push('amp');
      sendChange({ bypass });
    };

    const setAmount = (v) => {
      current.amount = v;
      if (current.slot === 'dirt') sendChange({ dirt: { amount: v } });
      else if (current.slot === 'comp') sendChange({ shape: { squash: v } });
      else if (current.slot === 'gate') sendChange({ shape: { gate: v } });
      else sendChange({ macros: { [current.slot]: v } });
    };

    return el('div', { class: 'body', style: 'padding:0;gap:12px' },
      slots,
      el('div', { class: 'stomp', style: '--stomp-bg:' + tint },
        el('div', { class: 'row', style: 'justify-content:space-between;margin-bottom:12px' },
          el('div', { class: 'kicker' }, el('span', { class: 'jewel' + (current.active ? '' : ' off') }), current.label + ' • ' + labelize(current.kind)),
          kindSel
        ),
        el('div', { class: 'knobs' },
          knob(current.slot === 'comp' ? 'Squash' : 'Amount', current.amount, 0, 100, 45, setAmount),
          current.slot === 'dirt' ? knob('Tone', current.tone, 0, 100, 50, v => { current.tone = v; sendChange({ dirt: { tone: v } }); }) : null,
          current.slot === 'space' ? knob('Room', current.tone, 0, 100, 25, v => { current.tone = v; sendChange({ shape: { room: v } }); }) : null
        ),
        (current.slot === 'echo' || current.slot === 'space') ? el('div', { class: 'row', style: 'margin-top:10px' },
          el('button', {
            type: 'button', class: 'btn', 'aria-pressed': String(!!current.preEcho),
            onclick: () => { current.preEcho = !current.preEcho; sendChange({ shape: { preEcho: current.preEcho } }); }
          }, current.preEcho ? 'Pre-Amp: ON' : 'Post-Amp (Normal)')
        ) : null,
        el('div', { style: 'margin-top:14px' },
          el('button', { type: 'button', class: 'footswitch', onclick: toggleBypass },
            el('span', { class: 'jewel' + (current.active ? '' : ' off') }),
            current.bypassed ? 'Bypassed — Tap to Engage' : 'Engaged — Tap to Bypass'
          )
        )
      ),
      renderProvenance(current.provenance)
    );
  }

  function renderRigBody(card) {
    const list = card.pedals || [];
    const chain = el('div', { class: 'chain' },
      ...list.map(p => el('button', {
        type: 'button', class: 'mini' + (p.active ? ' on' : ''),
        onclick: () => {
          p.bypassed = !p.bypassed; p.active = !p.bypassed;
          const bypass = list.filter(x => x.bypassed && x.slot !== 'gate').map(x => x.slot === 'comp' ? 'leveler' : x.slot);
          if (card.amp && card.amp.bypassed) bypass.push('amp');
          sendChange({ bypass });
        }
      },
        el('div', { class: 'm-top' }, el('span', null, p.label), el('span', { class: 'jewel' + (p.active ? '' : ' off') })),
        el('span', { class: 'm-kind' }, labelize(p.kind))
      ))
    );
    const m = card.macros || {};
    const macroKnobs = el('div', { class: 'knobs' },
      ...['tone','drive','motion','space','echo','sustain'].map(k =>
        knob(labelize(k), m[k] || 0, 0, 100, k === 'tone' || k === 'sustain' ? 50 : 0, v => {
          m[k] = v; sendChange({ macros: { [k]: v } });
        })
      )
    );
    return el('div', { class: 'body', style: 'padding:0;gap:12px' },
      chain,
      el('div', { class: 'faceplate' }, macroKnobs)
    );
  }

  function render() {
    const root = document.getElementById('app');
    root.textContent = '';
    const card = state || {
      kind: MODE, title: '__ROADIE_TITLE__', subtitle: 'Waiting for Roadie rig state...',
      amp: { head: 'plexi', ampMod: 'stock', cab: 'cab4x12Green', mic: 'dynamic57', drive: 45, tone: 55, low: 0, mid: 10, high: 0, room: 25 },
      pedals: [
        { slot: 'dirt', label: 'Dirt', kind: 'overdrive', active: true, bypassed: false, amount: 40, tone: 50 },
        { slot: 'echo', label: 'Echo', kind: 'tape', active: false, bypassed: false, amount: 0, tone: 50 },
        { slot: 'space', label: 'Space', kind: 'plate', active: true, bypassed: false, amount: 25, tone: 30 }
      ],
      macros: { tone: 55, drive: 45, motion: 0, space: 25, echo: 0, sustain: 55 }
    };
    const [bg, accent] = AMP_TINTS[(card.amp && card.amp.head) || 'plexi'] || AMP_TINTS.plexi;
    document.documentElement.style.setProperty('--accent-bg', bg);
    document.documentElement.style.setProperty('--accent', accent);

    const viewMode = card.kind || MODE;
    const tabs = ideas.length > 1 ? el('div', { class: 'tabs' },
      ...ideas.map((item, idx) => el('button', {
        type: 'button', class: 'tab', 'aria-pressed': String(idx === ideaIdx),
        onclick: () => { ideaIdx = idx; state = item; render(); }
      }, item.patchName || ('Idea ' + (idx + 1))))
    ) : null;

    let mainBody = null;
    if (viewMode === 'amp') mainBody = renderAmpBody(card);
    else if (viewMode === 'pedal') mainBody = renderPedalBody(card);
    else mainBody = renderRigBody(card);

    const shell = el('div', { class: 'shell' },
      el('div', { class: 'head' },
        el('div', { class: 'title-wrap' },
          el('div', { class: 'kicker' },
            el('span', { class: 'jewel' + (card.amp && card.amp.bypassed ? ' off' : '') }),
            'Roadie • ' + viewMode.toUpperCase()
          ),
          el('h1', { class: 'title' }, card.title || 'Roadie Gear'),
          el('p', { class: 'sub' }, card.subtitle || '')
        )
      ),
      el('div', { class: 'body' },
        tabs,
        mainBody,
        viewMode !== 'pedal' ? renderMetrics(card.stats) : null,
        viewMode !== 'pedal' ? renderProvenance(card.provenance) : null
      ),
      el('div', { class: 'actions' },
        el('button', { type: 'button', class: 'btn primary', onclick: () => hostCall('play_phrase', card.trackId != null ? { track: card.trackId } : {}) }, 'Audition'),
        el('button', { type: 'button', class: 'btn', onclick: () => hostCall('save_sound', card.trackId != null ? { track: card.trackId } : {}) }, 'Keep'),
        el('button', { type: 'button', class: 'btn', onclick: () => hostCall('undo', {}) }, 'Undo'),
        el('span', { class: 'status' }, statusText)
      )
    );
    root.appendChild(shell);
    requestAnimationFrame(notifySize);
  }

  function ingest(payload) {
    if (!payload) return;
    if (payload.structuredContent) payload = payload.structuredContent;
    if (typeof payload === 'string') {
      try { payload = JSON.parse(payload); } catch { return; }
    }
    if (payload && payload.content && Array.isArray(payload.content) && payload.content[0] && payload.content[0].text) {
      try { payload = JSON.parse(payload.content[0].text); } catch { /* keep wrapper */ }
    }
    if (Array.isArray(payload)) {
      ideas = payload; ideaIdx = 0; state = ideas[0] || null;
    } else if (payload && payload.amp && payload.pedals) {
      state = payload;
      if (payload.activePedal) selectedPedal = payload.activePedal;
      statusText = 'Live';
    }
    render();
  }

  window.addEventListener('message', (event) => {
    const msg = event.data;
    if (!msg || typeof msg !== 'object') return;
    if (msg.method === 'ui/notifications/tool-result' || msg.method === 'ui/notifications/tool-input') {
      ingest(msg.params);
    } else if (msg.type === 'roadie:card-state') {
      ingest(msg.card);
    }
  });

  if (window.__ROADIE_CARD__) ingest(window.__ROADIE_CARD__);
  else if (window.openai && window.openai.toolOutput) ingest(window.openai.toolOutput);
  else render();

  // Announce MCP Apps capability to parent host (Claude, Antigravity, VS Code, etc.).
  if (window.parent && window.parent !== window) {
    window.parent.postMessage({
      jsonrpc: '2.0', id: rpcId++, method: 'ui/initialize',
      params: { protocolVersion: '2026-01-26', appInfo: { name: 'roadie-card', version: '1.0.0' }, appCapabilities: {} }
    }, '*');
    window.parent.postMessage({ jsonrpc: '2.0', method: 'ui/notifications/initialized', params: {} }, '*');
  }
})();
</script>
</body>
</html>
"#;

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_amp_pedal_and_rig_cards_with_provenance_and_metrics() {
        let mut patch = rh_dsp::factory_patches()[0].clone();
        patch.shape.amp = AmpKind::Plexi;
        patch.dirt.kind = DirtKind::Overdrive;
        patch.dirt.amount = 0.55;
        let amp_card = build_card(CardKind::Amp, &patch, Some(1), None);
        assert_eq!(amp_card.ui_uri, AMP_CARD_URI);
        assert_eq!(amp_card.amp.head, "plexi");
        assert!(amp_card.provenance.is_some());
        assert!(amp_card.stats.brightness_hz > 0);

        let pedal_card = build_card(CardKind::Pedal, &patch, Some(1), Some(PedalSlot::Dirt));
        assert_eq!(pedal_card.ui_uri, PEDAL_CARD_URI);
        assert_eq!(pedal_card.active_pedal, Some(PedalSlot::Dirt));
        assert!(pedal_card
            .pedals
            .iter()
            .any(|p| p.slot == PedalSlot::Dirt && p.active));

        let rig_card = build_card(CardKind::Rig, &patch, Some(1), None);
        assert_eq!(rig_card.ui_uri, RIG_CARD_URI);
        assert_eq!(rig_card.pedals.len(), 6);
    }

    #[test]
    fn rendered_html_widgets_are_self_contained_and_speak_mcp_apps() {
        for (uri, _, _) in CARD_URIS {
            let html = render_card_html(uri).expect("card template must render");
            assert!(html.contains("ui/initialize"), "{uri}");
            assert!(html.contains("tools/call"), "{uri}");
            assert!(html.contains("ui/notifications/tool-result"), "{uri}");
            assert!(html.contains("window.openai"), "{uri}");
            assert!(
                !html.contains("<script src="),
                "{uri} must not load external scripts"
            );
            assert!(
                !html.contains("<link "),
                "{uri} must not load external stylesheets"
            );
            assert!(
                !html.contains("innerHTML"),
                "{uri} must avoid unsafe innerHTML"
            );
        }
        assert!(render_card_html("ui://roadie/unknown").is_none());
    }
}
