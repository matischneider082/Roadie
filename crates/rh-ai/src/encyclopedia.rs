//! Local gear encyclopedia retrieval, preset lockfile lookup, and tone-to-rig matching.

use crate::repro::{self, LockFile, SoundDerivation, SourceRef};
use rh_model::{
    AmpKind, AmpMod, CabKind, Category, CompKind, DirtKind, EchoKind, MicKind, MotionKind, Patch,
    PickupKind, SpaceKind, StringMaterial, VoiceParams,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, sync::OnceLock};

/// Default maximum results returned by [`search_gear`].
const DEFAULT_SEARCH_LIMIT: usize = 15;
/// Hard ceiling on results returned by [`search_gear`] to keep MCP context tight.
const MAX_SEARCH_LIMIT: usize = 30;

// ---------------------------------------------------------------- Embedded Catalog & Lock

/// Common fields shared by every entry in `presets/encyclopedia.json`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BaseEntry {
    pub id: String,
    pub name: String,
    pub era: String,
    pub maker: String,
    pub price_label: String,
    pub color: [f32; 3],
    pub tags: Vec<String>,
    pub stats: BTreeMap<String, u8>,
    pub specs: BTreeMap<String, String>,
    pub history: String,
    pub source: SourceRef,
}

/// Instrument record from `encyclopedia.json`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstrumentEntry {
    #[serde(flatten)]
    pub base: BaseEntry,
    pub family: String,
    pub model: String,
    #[serde(default)]
    pub preset_id: Option<String>,
    #[serde(default)]
    pub instrument_id: Option<String>,
}

/// Amplifier record from `encyclopedia.json`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AmpEntry {
    #[serde(flatten)]
    pub base: BaseEntry,
    pub matched_cab: String,
    pub power_class: String,
    pub mods: BTreeMap<String, String>,
}

/// Cabinet or microphone record from `encyclopedia.json`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GearEntry {
    #[serde(flatten)]
    pub base: BaseEntry,
}

/// Effect pedal/unit record from `encyclopedia.json`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FxEntry {
    #[serde(flatten)]
    pub base: BaseEntry,
    pub group: String,
}

/// Parsed static `presets/encyclopedia.json` catalog.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Encyclopedia {
    pub version: u32,
    pub instruments: Vec<InstrumentEntry>,
    pub amps: Vec<AmpEntry>,
    pub cabs: Vec<GearEntry>,
    pub mics: Vec<GearEntry>,
    pub fx: Vec<FxEntry>,
}

/// Lazily parse and cache the embedded `presets/encyclopedia.json`.
pub fn encyclopedia() -> &'static Encyclopedia {
    static CATALOG: OnceLock<Encyclopedia> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(rh_dsp::presets::encyclopedia_json())
            .expect("embedded encyclopedia.json must be valid")
    })
}

/// Lazily parse and cache the embedded `presets/lock.json`.
pub fn lock_file() -> &'static LockFile {
    static LOCK: OnceLock<LockFile> = OnceLock::new();
    LOCK.get_or_init(|| {
        serde_json::from_str(rh_dsp::presets::lock_json())
            .expect("embedded lock.json must be valid")
    })
}

/// Look up a locked factory derivation by preset id in O(n) over the cached lockfile.
pub fn locked_derivation(id: &str) -> Option<&'static SoundDerivation> {
    lock_file().derivations.iter().find(|d| d.id == id)
}

/// Return one raw JSON array section of `encyclopedia.json` for `roadie://encyclopedia/*` resources.
pub fn encyclopedia_section_json(section: &str) -> Option<String> {
    static RAW: OnceLock<Value> = OnceLock::new();
    let doc = RAW.get_or_init(|| {
        serde_json::from_str(rh_dsp::presets::encyclopedia_json())
            .expect("embedded encyclopedia.json must parse as Value")
    });
    match section {
        "instruments" | "amps" | "cabs" | "mics" | "fx" => {
            serde_json::to_string(&doc[section]).ok()
        }
        _ => None,
    }
}

// ---------------------------------------------------------------- Search Gear

/// Filterable catalog kind for [`search_gear`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GearKind {
    Instrument,
    Amp,
    Cab,
    Mic,
    Fx,
    Profile,
}

impl GearKind {
    /// All wire-format kind names accepted by the MCP tool schema.
    pub const ALL: &'static [&'static str] = &["instrument", "amp", "cab", "mic", "fx", "profile"];

    /// Parse a case-insensitive kind string.
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "instrument" => Some(Self::Instrument),
            "amp" => Some(Self::Amp),
            "cab" => Some(Self::Cab),
            "mic" => Some(Self::Mic),
            "fx" => Some(Self::Fx),
            "profile" => Some(Self::Profile),
            _ => None,
        }
    }

    /// Wire-format lowercase label.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Instrument => "instrument",
            Self::Amp => "amp",
            Self::Cab => "cab",
            Self::Mic => "mic",
            Self::Fx => "fx",
            Self::Profile => "profile",
        }
    }
}

/// Query parameters for [`search_gear`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GearQuery {
    pub kind: Option<GearKind>,
    pub family: Option<String>,
    pub tag: Option<String>,
    pub id: Option<String>,
    pub query: Option<String>,
    pub min_warmth: Option<f32>,
    pub max_brightness_hz: Option<f32>,
    pub min_sustain: Option<f32>,
    pub limit: Option<usize>,
}

/// Indexed searchable record used internally to rank catalog and profile matches deterministically.
struct Candidate {
    kind: GearKind,
    id: String,
    family: Option<String>,
    name_norm: String,
    tags_lower: Vec<String>,
    tags_norm: String,
    text_norm: String,
    warmth: Option<f32>,
    brightness_hz: Option<f32>,
    sustain: Option<f32>,
    payload: Value,
}

/// Search `encyclopedia.json`, locked factory presets, and the player's `my_sounds`.
pub fn search_gear(query: &GearQuery, my_sounds: &[Patch]) -> Value {
    // Normalize free-text query and exact filter tokens once up front.
    let typed = query.query.as_deref().unwrap_or("").trim().to_lowercase();
    let phrase = normalize(&typed);
    let words: Vec<&str> = phrase.split_whitespace().collect();
    let tag_filter = query.tag.as_deref().map(|t| t.trim().to_ascii_lowercase());
    let family_filter = query
        .family
        .as_deref()
        .map(|f| f.trim().to_ascii_lowercase());
    let id_filter = query.id.as_deref().map(str::trim);
    let limit = query
        .limit
        .unwrap_or(DEFAULT_SEARCH_LIMIT)
        .clamp(1, MAX_SEARCH_LIMIT);

    // Gather static catalog hits plus dynamic `my_sounds` profiles in deterministic order.
    let mut all = static_candidates();
    for patch in my_sounds.iter().rev() {
        all.push(profile_candidate_from_patch(patch));
    }

    let mut ranked: Vec<(u8, usize, Value)> = Vec::new();
    for (idx, item) in all.into_iter().enumerate() {
        if let Some(kind) = query.kind {
            if item.kind != kind {
                continue;
            }
        }
        if let Some(want_id) = id_filter {
            if !item.id.eq_ignore_ascii_case(want_id) {
                continue;
            }
        }
        if let Some(ref fam) = family_filter {
            if !family_matches(item.family.as_deref(), fam) {
                continue;
            }
        }
        if let Some(ref tag) = tag_filter {
            if !item.tags_lower.iter().any(|t| t == tag) {
                continue;
            }
        }
        if let Some(min_w) = query.min_warmth {
            if item.warmth.is_none_or(|w| w < min_w) {
                continue;
            }
        }
        if let Some(max_b) = query.max_brightness_hz {
            if item.brightness_hz.is_none_or(|b| b > max_b) {
                continue;
            }
        }
        if let Some(min_s) = query.min_sustain {
            if item.sustain.is_none_or(|s| s < min_s) {
                continue;
            }
        }

        let rank = relevance_rank(&item, &typed, &phrase, &words);
        if rank > 0 {
            ranked.push((rank, idx, item.payload));
        }
    }

    // Higher relevance first; original catalog order breaks ties deterministically.
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let total = ranked.len();
    let results: Vec<Value> = ranked.into_iter().take(limit).map(|(_, _, v)| v).collect();

    let mut out = json!({
        "total": total,
        "returned": results.len(),
        "results": results,
    });
    if total > limit {
        out["note"] = json!(format!(
            "{} more matches. Narrow with kind, family, tag, or query.",
            total - limit
        ));
    } else if total == 0 {
        out["note"] =
            json!("No gear or profiles matched. Broaden the query or relax metric bounds.");
    }
    out
}

/// Rank a candidate against the query: exact id (5) > name prefix (4) > name (3) > tag (2) > text (1).
fn relevance_rank(item: &Candidate, typed: &str, phrase: &str, words: &[&str]) -> u8 {
    if words.is_empty() {
        return 1;
    }
    if item.id.to_ascii_lowercase() == typed {
        return 5;
    }
    if item.name_norm.starts_with(phrase) {
        return 4;
    }
    let mut rank = 3u8;
    for word in words {
        let score = if item.name_norm.contains(word) {
            3
        } else if item.tags_norm.contains(word) {
            2
        } else if item.text_norm.contains(word) {
            1
        } else {
            0
        };
        rank = rank.min(score);
        if rank == 0 {
            return 0;
        }
    }
    rank
}

/// Match instrument family, fx group, or preset category with `keyboard` <-> `keys` aliasing.
fn family_matches(actual: Option<&str>, wanted: &str) -> bool {
    let Some(actual) = actual else {
        return false;
    };
    let a = actual.to_ascii_lowercase();
    a == wanted || (a == "keyboard" && wanted == "keys") || (a == "keys" && wanted == "keyboard")
}

/// Build the full list of static catalog candidates (encyclopedia + locked factory presets).
fn static_candidates() -> Vec<Candidate> {
    let cat = encyclopedia();
    let lock = lock_file();
    let mut out = Vec::with_capacity(
        cat.instruments.len()
            + cat.amps.len()
            + cat.cabs.len()
            + cat.mics.len()
            + cat.fx.len()
            + lock.derivations.len(),
    );

    for inst in &cat.instruments {
        let linked = linked_derivation_for_instrument(inst);
        let mut payload = json!({
            "kind": GearKind::Instrument.as_str(),
            "id": inst.base.id,
            "name": inst.base.name,
            "family": inst.family,
            "model": inst.model,
            "era": inst.base.era,
            "maker": inst.base.maker,
            "priceLabel": inst.base.price_label,
            "tags": inst.base.tags,
            "stats": inst.base.stats,
            "specs": inst.base.specs,
            "history": inst.base.history,
            "source": inst.base.source,
        });
        if let Some(pid) = &inst.preset_id {
            payload["presetId"] = json!(pid);
        }
        if let Some(iid) = &inst.instrument_id {
            payload["instrumentId"] = json!(iid);
        }
        if let Some(d) = linked {
            payload["linkedPresetId"] = json!(d.id);
            payload["configHash"] = json!(d.config_hash);
            payload["metrics"] = json!(d.metrics);
            payload["measuredStats"] = json!(d.stats);
        }
        out.push(make_base_candidate(
            GearKind::Instrument,
            &inst.base,
            Some(inst.family.clone()),
            &[&inst.family, &inst.model],
            linked.map(|d| f32::from(d.stats.warmth)),
            linked.map(|d| d.metrics.brightness_hz),
            linked.map(|d| f32::from(d.stats.sustain)),
            payload,
        ));
    }

    for amp in &cat.amps {
        let payload = json!({
            "kind": GearKind::Amp.as_str(),
            "id": amp.base.id,
            "name": amp.base.name,
            "era": amp.base.era,
            "maker": amp.base.maker,
            "priceLabel": amp.base.price_label,
            "matchedCab": amp.matched_cab,
            "powerClass": amp.power_class,
            "mods": amp.mods,
            "tags": amp.base.tags,
            "stats": amp.base.stats,
            "specs": amp.base.specs,
            "history": amp.base.history,
            "source": amp.base.source,
        });
        out.push(make_base_candidate(
            GearKind::Amp,
            &amp.base,
            None,
            &[&amp.matched_cab, &amp.power_class],
            None,
            None,
            None,
            payload,
        ));
    }

    for (kind, list) in [(GearKind::Cab, &cat.cabs), (GearKind::Mic, &cat.mics)] {
        for entry in list {
            let payload = json!({
                "kind": kind.as_str(),
                "id": entry.base.id,
                "name": entry.base.name,
                "era": entry.base.era,
                "maker": entry.base.maker,
                "priceLabel": entry.base.price_label,
                "tags": entry.base.tags,
                "stats": entry.base.stats,
                "specs": entry.base.specs,
                "history": entry.base.history,
                "source": entry.base.source,
            });
            out.push(make_base_candidate(
                kind,
                &entry.base,
                None,
                &[],
                None,
                None,
                None,
                payload,
            ));
        }
    }

    for fx in &cat.fx {
        let payload = json!({
            "kind": GearKind::Fx.as_str(),
            "id": fx.base.id,
            "name": fx.base.name,
            "group": fx.group,
            "era": fx.base.era,
            "maker": fx.base.maker,
            "priceLabel": fx.base.price_label,
            "tags": fx.base.tags,
            "stats": fx.base.stats,
            "specs": fx.base.specs,
            "history": fx.base.history,
            "source": fx.base.source,
        });
        out.push(make_base_candidate(
            GearKind::Fx,
            &fx.base,
            Some(fx.group.clone()),
            &[&fx.group],
            None,
            None,
            None,
            payload,
        ));
    }

    for d in &lock.derivations {
        out.push(profile_candidate_from_derivation(d));
    }
    out
}

/// Resolve the closest locked factory derivation referenced by an instrument entry.
fn linked_derivation_for_instrument(inst: &InstrumentEntry) -> Option<&'static SoundDerivation> {
    if let Some(pid) = &inst.preset_id {
        if let Some(found) = locked_derivation(pid) {
            return Some(found);
        }
    }
    if let Some(iid) = &inst.instrument_id {
        if let Some(found) = lock_file().derivations.iter().find(|d| {
            d.config
                .layers
                .iter()
                .any(|l| matches!(&l.voice, VoiceParams::Sampled(s) if s.instrument == *iid))
        }) {
            return Some(found);
        }
    }
    None
}

/// Build an indexed [`Candidate`] from an encyclopedia entry and optional linked derivation metrics.
#[allow(clippy::too_many_arguments)]
fn make_base_candidate(
    kind: GearKind,
    base: &BaseEntry,
    family: Option<String>,
    extra_text: &[&str],
    linked_warmth: Option<f32>,
    linked_brightness_hz: Option<f32>,
    linked_sustain: Option<f32>,
    payload: Value,
) -> Candidate {
    let mut parts: Vec<&str> = vec![&base.id, &base.era, &base.maker, &base.history];
    parts.extend_from_slice(extra_text);
    for (k, v) in &base.specs {
        parts.push(k);
        parts.push(v);
    }
    let tags_lower: Vec<String> = base.tags.iter().map(|t| t.to_ascii_lowercase()).collect();
    let warmth = linked_warmth.or_else(|| base.stats.get("warmth").map(|v| f32::from(*v)));
    let sustain = linked_sustain.or_else(|| base.stats.get("sustain").map(|v| f32::from(*v)));
    Candidate {
        kind,
        id: base.id.clone(),
        family,
        name_norm: normalize(&base.name),
        tags_norm: normalize(&tags_lower.join(" ")),
        tags_lower,
        text_norm: normalize(&parts.join(" ")),
        warmth,
        brightness_hz: linked_brightness_hz,
        sustain,
        payload,
    }
}

/// Build an indexed [`Candidate`] for a locked factory preset derivation.
fn profile_candidate_from_derivation(d: &SoundDerivation) -> Candidate {
    let tags = tags_for_patch(&d.config);
    let cat_str = enum_wire(&d.category);
    let rig = rig_summary(&d.config);
    let payload = json!({
        "kind": GearKind::Profile.as_str(),
        "origin": "factory",
        "id": d.id,
        "name": d.name,
        "category": d.category,
        "blurb": d.config.blurb,
        "tags": tags,
        "configHash": d.config_hash,
        "metrics": d.metrics,
        "stats": d.stats,
        "rig": rig,
    });
    let text = format!(
        "{} {} {} {} {}",
        d.id,
        cat_str,
        d.config.blurb,
        tags.join(" "),
        rig
    );
    Candidate {
        kind: GearKind::Profile,
        id: d.id.clone(),
        family: Some(cat_str),
        name_norm: normalize(&d.name),
        tags_norm: normalize(&tags.join(" ")),
        tags_lower: tags,
        text_norm: normalize(&text),
        warmth: Some(f32::from(d.stats.warmth)),
        brightness_hz: Some(d.metrics.brightness_hz),
        sustain: Some(f32::from(d.stats.sustain)),
        payload,
    }
}

/// Build an indexed [`Candidate`] for a user-saved patch from "My sounds" without running DSP.
fn profile_candidate_from_patch(patch: &Patch) -> Candidate {
    let tags = tags_for_patch(patch);
    let cat_str = enum_wire(&patch.category);
    let config_hash = repro::hash_patch(patch);
    let matched_lock = lock_file()
        .derivations
        .iter()
        .find(|d| d.config_hash == config_hash);
    let rig = rig_summary(patch);
    let mut payload = json!({
        "kind": GearKind::Profile.as_str(),
        "origin": "mySounds",
        "id": patch.id,
        "name": patch.name,
        "category": patch.category,
        "blurb": patch.blurb,
        "tags": tags,
        "configHash": config_hash,
        "rig": rig,
    });
    if let Some(d) = matched_lock {
        payload["metrics"] = json!(d.metrics);
        payload["stats"] = json!(d.stats);
    }
    let text = format!(
        "{} {} {} {}",
        patch.id,
        cat_str,
        patch.blurb,
        tags.join(" ")
    );
    Candidate {
        kind: GearKind::Profile,
        id: patch.id.clone(),
        family: Some(cat_str),
        name_norm: normalize(&patch.name),
        tags_norm: normalize(&tags.join(" ")),
        tags_lower: tags,
        text_norm: normalize(&text),
        warmth: matched_lock.map(|d| f32::from(d.stats.warmth)),
        brightness_hz: matched_lock.map(|d| d.metrics.brightness_hz),
        sustain: matched_lock.map(|d| f32::from(d.stats.sustain)),
        payload,
    }
}

// ---------------------------------------------------------------- Tone & Rig Matching

/// Target acoustic metrics and descriptive hints for [`match_tone`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MatchQuery {
    pub brightness_hz: Option<f32>,
    pub decay_secs: Option<f32>,
    pub low_db: Option<f32>,
    pub mid_db: Option<f32>,
    pub high_db: Option<f32>,
    pub attack_ms: Option<f32>,
    pub warmth: Option<f32>,
    pub sustain: Option<f32>,
    pub query: Option<String>,
    pub tags: Vec<String>,
    pub category: Option<Category>,
}

impl MatchQuery {
    /// True when at least one metric, tag, or free-text query is present.
    pub fn has_criteria(&self) -> bool {
        self.brightness_hz.is_some()
            || self.decay_secs.is_some()
            || self.low_db.is_some()
            || self.mid_db.is_some()
            || self.high_db.is_some()
            || self.attack_ms.is_some()
            || self.warmth.is_some()
            || self.sustain.is_some()
            || self.query.as_deref().is_some_and(|q| !q.trim().is_empty())
            || !self.tags.is_empty()
            || self.category.is_some()
    }
}

/// Concrete Paradise/UAFX signal-chain recommendation using exact `rh_model` enums.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RigRecommendation {
    pub amp: AmpKind,
    pub amp_mod: AmpMod,
    pub cab: CabKind,
    pub mic: MicKind,
    pub dirt: DirtKind,
    pub comp: CompKind,
    pub echo_kind: EchoKind,
    pub space_kind: SpaceKind,
    pub pickup: PickupKind,
    pub rationale: String,
}

/// Rank the top 3 locked factory presets and recommend a concrete Paradise/UAFX rig.
pub fn match_tone(query: &MatchQuery) -> Value {
    let lock = lock_file();
    let has_metrics = query.brightness_hz.is_some()
        || query.decay_secs.is_some()
        || query.low_db.is_some()
        || query.mid_db.is_some()
        || query.high_db.is_some()
        || query.attack_ms.is_some()
        || query.warmth.is_some()
        || query.sustain.is_some();

    // Collect deduplicated search tokens from both `query` and `tags`.
    let mut tokens: Vec<String> = Vec::new();
    if let Some(q) = &query.query {
        for word in normalize(q).split_whitespace() {
            if !tokens.iter().any(|t| t == word) {
                tokens.push(word.to_owned());
            }
        }
    }
    for tag in &query.tags {
        for word in normalize(tag).split_whitespace() {
            if !tokens.iter().any(|t| t == word) {
                tokens.push(word.to_owned());
            }
        }
    }
    let has_text = !tokens.is_empty();

    // Score every eligible locked preset by metric similarity and tag/text overlap.
    let mut scored: Vec<(f32, usize, &'static SoundDerivation)> = Vec::new();
    for (idx, d) in lock.derivations.iter().enumerate() {
        if let Some(cat) = query.category {
            if d.category != cat {
                continue;
            }
        }
        let m_sim = if has_metrics {
            metric_similarity(query, d)
        } else {
            1.0
        };
        let t_sim = if has_text {
            text_overlap(&tokens, d)
        } else {
            1.0
        };
        let score = match (has_metrics, has_text) {
            (true, true) => 0.65 * m_sim + 0.35 * t_sim,
            (true, false) => m_sim,
            (false, true) => t_sim,
            (false, false) => 0.5,
        };
        scored.push((score, idx, d));
    }

    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let top: Vec<(f32, &'static SoundDerivation)> =
        scored.into_iter().take(3).map(|(s, _, d)| (s, d)).collect();

    let recommended_rig = recommend_rig(query, &tokens, top.first().map(|(_, d)| *d));
    let presets: Vec<Value> = top
        .iter()
        .map(|(score, d)| {
            json!({
                "id": d.id,
                "name": d.name,
                "category": d.category,
                "blurb": d.config.blurb,
                "score": (score * 100.0).clamp(0.0, 100.0).round() as u8,
                "configHash": d.config_hash,
                "stats": d.stats,
                "metrics": d.metrics,
                "rig": rig_summary(&d.config),
            })
        })
        .collect();

    json!({
        "presets": presets,
        "recommendedRig": recommended_rig,
    })
}

/// Compute `(0, 1]` similarity from weighted normalized error across all provided target metrics.
fn metric_similarity(q: &MatchQuery, d: &SoundDerivation) -> f32 {
    let mut sum_w = 0.0f32;
    let mut sum_err = 0.0f32;
    let mut add = |err: f32, weight: f32| {
        sum_err += err * err * weight;
        sum_w += weight;
    };

    if let Some(target) = q.brightness_hz {
        let ratio = (d.metrics.brightness_hz.max(40.0) / target.max(40.0)).log2();
        add(ratio, 2.0);
    }
    if let Some(target) = q.decay_secs {
        let ratio = ((d.metrics.decay_secs + 0.1) / (target.max(0.0) + 0.1)).log2() / 1.5;
        add(ratio, 1.5);
    }
    if let Some(target) = q.attack_ms {
        let ratio = ((d.metrics.attack_ms + 5.0) / (target.max(0.0) + 5.0)).log2() / 1.5;
        add(ratio, 1.2);
    }
    if let Some(target) = q.warmth {
        add((f32::from(d.stats.warmth) - target) / 25.0, 1.5);
    }
    if let Some(target) = q.sustain {
        add((f32::from(d.stats.sustain) - target) / 25.0, 1.3);
    }
    let (low, mid, high) = three_band_db(&d.metrics.bands);
    if let Some(target) = q.low_db {
        add((low - target) / 10.0, 1.0);
    }
    if let Some(target) = q.mid_db {
        add((mid - target) / 10.0, 1.0);
    }
    if let Some(target) = q.high_db {
        add((high - target) / 10.0, 1.0);
    }

    if sum_w <= 0.0 {
        return 1.0;
    }
    let dist = (sum_err / sum_w).sqrt();
    1.0 / (1.0 + dist)
}

/// Collapse the five `Heard::bands` into Low (<350 Hz), Mid (350..1200 Hz), and High (>1200 Hz) dB.
fn three_band_db(bands: &[f32; 5]) -> (f32, f32, f32) {
    let combine = |a: f32, b: f32| {
        let p = 10.0_f32.powf(a / 10.0) + 10.0_f32.powf(b / 10.0);
        (10.0 * p.max(1e-6).log10()).max(-60.0)
    };
    (
        combine(bands[0], bands[1]),
        bands[2],
        combine(bands[3], bands[4]),
    )
}

/// Fraction of requested query/tag tokens matched by a preset's name, blurb, rig, and catalog tags.
fn text_overlap(tokens: &[String], d: &SoundDerivation) -> f32 {
    if tokens.is_empty() {
        return 1.0;
    }
    let tags = tags_for_patch(&d.config);
    let vocab = normalize(&format!(
        "{} {} {} {} {}",
        d.id,
        d.name,
        d.config.blurb,
        enum_wire(&d.category),
        tags.join(" ")
    ));
    let matched = tokens
        .iter()
        .filter(|tok| vocab.contains(tok.as_str()))
        .count();
    matched as f32 / tokens.len() as f32
}

/// Synthesize a concrete Paradise/UAFX rig from query keywords, metric targets, and top preset.
fn recommend_rig(
    q: &MatchQuery,
    tokens: &[String],
    top: Option<&SoundDerivation>,
) -> RigRecommendation {
    let has = |keys: &[&str]| {
        keys.iter()
            .any(|k| tokens.iter().any(|t| t == k || t.contains(k)))
    };

    // Start from the top matched preset when it already carries a modelled amplifier rig.
    let mut amp = top
        .map(|d| d.config.shape.amp)
        .filter(|a| *a != AmpKind::None)
        .unwrap_or(AmpKind::Tweed);
    let mut amp_mod = top.map_or(AmpMod::Stock, |d| d.config.shape.amp_mod);
    let mut cab = top.map_or(CabKind::Matched, |d| d.config.shape.cab);
    let mut mic = top.map_or(MicKind::Dynamic57, |d| d.config.shape.mic);
    let mut dirt = top.map_or(DirtKind::None, |d| d.config.dirt.kind);
    let mut comp = top.map_or(CompKind::Optical, |d| d.config.shape.comp);
    let mut echo_kind = top.map_or(EchoKind::Tape, |d| d.config.shape.echo_kind);
    let mut space_kind = top.map_or(SpaceKind::Studio, |d| d.config.shape.space_kind);
    let mut pickup = top
        .and_then(|d| patch_pickup(&d.config))
        .filter(|p| *p != PickupKind::Auto)
        .unwrap_or(PickupKind::HumbuckerNeck);
    let mut reasons: Vec<&'static str> = Vec::new();

    // Apply style/lineage overrides when explicit tonal keywords are present.
    if has(&["metal", "djent", "shred", "heavy", "highgain"]) {
        amp = if has(&["sag", "rectifier", "modern"]) {
            AmpKind::Rectifier
        } else {
            AmpKind::Modern
        };
        amp_mod = AmpMod::HotRod;
        cab = CabKind::Cab4x12Scooped;
        mic = MicKind::Dynamic57;
        dirt = DirtKind::Overdrive;
        comp = CompKind::Fet;
        echo_kind = EchoKind::Digital;
        space_kind = SpaceKind::Studio;
        pickup = PickupKind::Active;
        reasons.push("Tight cascaded high-gain head with active pickup and front-end overdrive for palm-mute clarity");
    } else if has(&["doom", "stoner", "sludge", "fuzz"]) {
        amp = AmpKind::Stoner;
        amp_mod = AmpMod::HotRod;
        cab = CabKind::Cab4x12Green;
        mic = MicKind::Ribbon121;
        dirt = DirtKind::Fuzz;
        comp = CompKind::Optical;
        echo_kind = EchoKind::Analog;
        space_kind = SpaceKind::Hall;
        pickup = PickupKind::HumbuckerBridge;
        reasons.push("Dark low-mid valve stack driven by wooly fuzz and a smooth ribbon mic");
    } else if has(&["surf", "spring", "twang", "country", "funk"]) {
        amp = AmpKind::Clean;
        amp_mod = AmpMod::Stock;
        cab = CabKind::Combo2x12Open;
        mic = MicKind::Condenser87;
        dirt = if has(&["country", "twang"]) {
            DirtKind::Transparent
        } else {
            DirtKind::None
        };
        comp = CompKind::Stomp;
        echo_kind = EchoKind::Tape;
        space_kind = if has(&["surf", "spring"]) {
            SpaceKind::Spring
        } else {
            SpaceKind::Studio
        };
        pickup = if has(&["country", "twang"]) {
            PickupKind::SingleCoilBridge
        } else {
            PickupKind::SingleCoilQuack
        };
        reasons.push(
            "High-headroom open 2x12 clean combo with single-coil snap and stomp compression",
        );
    } else if has(&["jangle", "indie", "chime", "british", "vox"]) {
        amp = AmpKind::Chime;
        amp_mod = AmpMod::PreampBoost;
        cab = CabKind::Combo2x12Alnico;
        mic = MicKind::DynamicOffAxis;
        dirt = DirtKind::Boost;
        comp = CompKind::Optical;
        echo_kind = EchoKind::Tape;
        space_kind = SpaceKind::Plate;
        pickup = PickupKind::SingleCoilNeck;
        reasons.push(
            "EL84 chime head into alnico 2x12 speakers for upper-mid sparkle and harmonic bloom",
        );
    } else if has(&["plexi", "rock", "classic", "crunch", "marshall"]) {
        amp = AmpKind::Plexi;
        amp_mod = AmpMod::PreampBoost;
        cab = CabKind::Cab4x12Green;
        mic = MicKind::Blend57121;
        dirt = DirtKind::Overdrive;
        comp = CompKind::Fet;
        echo_kind = EchoKind::Tape;
        space_kind = SpaceKind::Plate;
        pickup = PickupKind::HumbuckerBridge;
        reasons.push(
            "Classic British crunch into a 4x12 greenback cabinet captured with a 57+121 blend",
        );
    } else if has(&["jazz", "hollow", "archtop", "smooth", "warm"]) {
        amp = if has(&["solid", "chorus", "clean"]) {
            AmpKind::JazzSolid
        } else {
            AmpKind::Boutique
        };
        amp_mod = AmpMod::Stock;
        cab = matched_cab_for_amp(amp);
        mic = MicKind::Ribbon121;
        dirt = DirtKind::None;
        comp = CompKind::Optical;
        echo_kind = EchoKind::Analog;
        space_kind = SpaceKind::Studio;
        pickup = PickupKind::HumbuckerNeck;
        reasons
            .push("Neck humbucker into a smooth vocal amp and ribbon mic for rounded jazz warmth");
    } else if has(&["ambient", "shimmer", "pad", "dreamy", "cinematic", "swell"]) {
        amp = AmpKind::Clean;
        amp_mod = AmpMod::Stock;
        cab = CabKind::Combo2x12Open;
        mic = MicKind::RoomMic;
        dirt = DirtKind::Transparent;
        comp = CompKind::Optical;
        echo_kind = EchoKind::Reverse;
        space_kind = SpaceKind::Shimmer;
        pickup = PickupKind::SingleCoilNeck;
        reasons.push(
            "Wide clean platform feeding room mic ambience, reverse echoes, and shimmer tail",
        );
    } else if has(&["acoustic", "nylon", "folk", "fingerstyle"]) {
        amp = AmpKind::Acoustic;
        amp_mod = AmpMod::Stock;
        cab = CabKind::Direct;
        mic = MicKind::Condenser87;
        dirt = DirtKind::None;
        comp = CompKind::Optical;
        echo_kind = EchoKind::Tape;
        space_kind = SpaceKind::Hall;
        pickup = PickupKind::Piezo;
        reasons.push("Full-range acoustic preamp with piezo detail and gentle optical leveling");
    } else if has(&["bass", "motown", "sub", "groove"]) || q.category == Some(Category::Bass) {
        amp = AmpKind::Bass;
        amp_mod = AmpMod::Stock;
        cab = if has(&["warm", "motown", "soul"]) {
            CabKind::Cab1x15Warm
        } else {
            CabKind::Cab4x10Bass
        };
        mic = MicKind::Dynamic57;
        dirt = DirtKind::None;
        comp = CompKind::Optical;
        echo_kind = EchoKind::Tape;
        space_kind = SpaceKind::Studio;
        pickup = PickupKind::P90;
        reasons.push("High-headroom bass stack with optical leveling to lock down the fundamental");
    } else if has(&["blues", "tweed", "roots", "soul"]) {
        amp = AmpKind::Tweed;
        amp_mod = AmpMod::PreampBoost;
        cab = CabKind::Combo1x12Tweed;
        mic = MicKind::Blend57121;
        dirt = DirtKind::Overdrive;
        comp = CompKind::Optical;
        echo_kind = EchoKind::Tape;
        space_kind = SpaceKind::Spring;
        pickup = PickupKind::P90;
        reasons.push("Low-wattage tweed sag pushed by mid-forward overdrive and tape slapback");
    }

    // Refine mic, pickup, and sustain staging from explicit acoustic targets.
    if let Some(hz) = q.brightness_hz {
        if hz >= 1800.0 && mic == MicKind::Ribbon121 {
            mic = MicKind::Condenser87;
            reasons.push("Condenser mic preserves upper-harmonic sparkle above 1.8 kHz");
        } else if hz <= 550.0 {
            mic = MicKind::Ribbon121;
            if pickup == PickupKind::SingleCoilBridge {
                pickup = PickupKind::HumbuckerNeck;
            }
            reasons.push("Ribbon mic softens top-end bite to hit the darker centroid target");
        }
    }
    if q.warmth.is_some_and(|w| w >= 75.0) && mic == MicKind::Dynamic57 {
        mic = MicKind::Blend57121;
        reasons.push("Blended ribbon mic reinforces 120-350 Hz warmth without losing focus");
    }
    if q.decay_secs.is_some_and(|s| s >= 6.0) || q.sustain.is_some_and(|s| s >= 75.0) {
        if amp_mod == AmpMod::Stock {
            amp_mod = AmpMod::PreampBoost;
        }
        if space_kind == SpaceKind::Studio {
            space_kind = SpaceKind::Plate;
        }
        reasons.push("Preamp boost and plate reverb extend sustain and harmonic tail");
    }

    // Always resolve `CabKind::Matched` into a concrete physical cabinet for the recommendation.
    if cab == CabKind::Matched {
        cab = matched_cab_for_amp(amp);
    }
    if reasons.is_empty() {
        reasons
            .push("Matched to the closest locked factory preset's amp, cabinet, and mic voicing");
    }

    RigRecommendation {
        amp,
        amp_mod,
        cab,
        mic,
        dirt,
        comp,
        echo_kind,
        space_kind,
        pickup,
        rationale: format!("{}.", reasons.join(". ")),
    }
}

/// Map each [`AmpKind`] to its concrete matched [`CabKind`] matching `encyclopedia.json`.
fn matched_cab_for_amp(amp: AmpKind) -> CabKind {
    match amp {
        AmpKind::None | AmpKind::Tape | AmpKind::Acoustic => CabKind::Direct,
        AmpKind::Suitcase => CabKind::Suitcase4x12,
        AmpKind::Tweed => CabKind::Combo1x12Tweed,
        AmpKind::Clean | AmpKind::JazzSolid => CabKind::Combo2x12Open,
        AmpKind::Chime => CabKind::Combo2x12Alnico,
        AmpKind::Stack | AmpKind::Plexi | AmpKind::Stoner => CabKind::Cab4x12Green,
        AmpKind::Modern => CabKind::Cab4x12Scooped,
        AmpKind::Bass => CabKind::Cab4x10Bass,
        AmpKind::Radio => CabKind::PocketRadio,
        AmpKind::SmallStudio => CabKind::Combo1x8,
        AmpKind::Boutique => CabKind::Cab2x12Closed,
        AmpKind::California => CabKind::Combo1x12American,
        AmpKind::BritishHigh | AmpKind::Rectifier => CabKind::Cab4x12Vintage,
    }
}

// ---------------------------------------------------------------- Helpers

/// Extract the first plucked pickup choice on a patch, if any.
fn patch_pickup(patch: &Patch) -> Option<PickupKind> {
    patch.layers.iter().find_map(|l| match &l.voice {
        VoiceParams::Plucked(p) => Some(p.pickup),
        _ => None,
    })
}

/// Compact JSON summary of a patch's signal-chain rig fields.
fn rig_summary(patch: &Patch) -> Value {
    let cab = if patch.shape.cab == CabKind::Matched {
        matched_cab_for_amp(patch.shape.amp)
    } else {
        patch.shape.cab
    };
    json!({
        "amp": patch.shape.amp,
        "ampMod": patch.shape.amp_mod,
        "cab": cab,
        "mic": patch.shape.mic,
        "dirt": patch.dirt.kind,
        "comp": patch.shape.comp,
        "echoKind": patch.shape.echo_kind,
        "spaceKind": patch.shape.space_kind,
        "motion": patch.motion,
        "pickup": patch_pickup(patch).unwrap_or(PickupKind::Auto),
    })
}

/// Derive searchable lowercase tags from a patch's category, voices, rig, and matching encyclopedia entries.
fn tags_for_patch(patch: &Patch) -> Vec<String> {
    let cat = encyclopedia();
    let mut tags: Vec<String> = Vec::new();
    let mut push = |tag: &str| {
        let t = tag.trim().to_ascii_lowercase();
        if !t.is_empty() && !tags.iter().any(|x| x == &t) {
            tags.push(t);
        }
    };

    push(&enum_wire(&patch.category));
    if patch.shape.amp != AmpKind::None {
        let amp_id = enum_wire(&patch.shape.amp);
        push(&amp_id);
        if let Some(entry) = cat.amps.iter().find(|a| a.base.id == amp_id) {
            for t in &entry.base.tags {
                push(t);
            }
        }
    }
    if patch.dirt.kind != DirtKind::None {
        let dirt_id = enum_wire(&patch.dirt.kind);
        push(&dirt_id);
        if let Some(entry) = cat
            .fx
            .iter()
            .find(|f| f.group == "dirt" && f.base.id == dirt_id)
        {
            for t in &entry.base.tags {
                push(t);
            }
        }
    }
    if patch.motion != MotionKind::None {
        push(&enum_wire(&patch.motion));
    }
    push(&enum_wire(&patch.shape.space_kind));
    if patch.macros[4] > 0.05 {
        push(&enum_wire(&patch.shape.echo_kind));
    }
    for layer in &patch.layers {
        match &layer.voice {
            VoiceParams::Sampled(s) => {
                push("sampled");
                push(&s.instrument);
            }
            VoiceParams::Plucked(p) => {
                push("plucked");
                push(match p.material {
                    StringMaterial::Nylon => "nylon",
                    StringMaterial::Steel => "steel",
                    StringMaterial::BassFlat => "flatwound",
                    StringMaterial::BassRound => "roundwound",
                });
                if p.pickup != PickupKind::Auto {
                    push(&enum_wire(&p.pickup));
                }
            }
            VoiceParams::Electric(_) => push("electric-piano"),
            VoiceParams::Grand(_) => push("piano"),
            VoiceParams::Organ(_) => push("organ"),
            VoiceParams::Synth(_) => push("synth"),
            VoiceParams::Drums(_) => push("drums"),
            VoiceParams::Live(_) => push("live"),
        }
    }
    tags
}

/// Convert a camelCase-serialized enum into its wire string without quotes.
fn enum_wire<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// Normalize text for tokenization: lowercase, `×` -> `x`, collapse punctuation to spaces.
fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_space = true;
    for ch in text.chars() {
        let c = if ch == '×' {
            'x'
        } else {
            ch.to_ascii_lowercase()
        };
        if c.is_alphanumeric() {
            out.push(c);
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verify encyclopedia and lockfile singletons load cleanly and expose every section.
    #[test]
    fn catalog_sections_and_lock_load() {
        let cat = encyclopedia();
        assert_eq!(cat.version, 1);
        assert!(!cat.instruments.is_empty());
        assert_eq!(cat.amps.len(), 19);
        assert_eq!(cat.cabs.len(), 16);
        assert_eq!(cat.mics.len(), 6);
        assert!(!cat.fx.is_empty());
        for section in ["instruments", "amps", "cabs", "mics", "fx"] {
            assert!(encyclopedia_section_json(section).is_some(), "{section}");
        }
        assert!(encyclopedia_section_json("unknown").is_none());
        assert!(locked_derivation("velvet-room").is_some());
    }

    // Verify search_gear filters by kind, family, tag, id, free-text, metric bounds, and my_sounds.
    #[test]
    fn search_gear_filters_ranks_and_includes_my_sounds() {
        // Exact id ranks first.
        let hit = search_gear(
            &GearQuery {
                query: Some("tweed".into()),
                kind: Some(GearKind::Amp),
                ..Default::default()
            },
            &[],
        );
        assert_eq!(hit["results"][0]["id"], "tweed");

        // `4x12` matches `4×12` cabinets via normalization.
        let cabs = search_gear(
            &GearQuery {
                kind: Some(GearKind::Cab),
                query: Some("4x12 green".into()),
                ..Default::default()
            },
            &[],
        );
        assert_eq!(cabs["results"][0]["id"], "cab4x12Green");

        // Linked instruments carry derivation hashes and metrics.
        let nylon = search_gear(
            &GearQuery {
                kind: Some(GearKind::Instrument),
                id: Some("classical".into()),
                ..Default::default()
            },
            &[],
        );
        assert_eq!(nylon["returned"], 1);
        assert!(nylon["results"][0]["configHash"]
            .as_str()
            .is_some_and(repro::is_sha256_digest));

        // Metric bounds strictly filter returned items.
        let warm_dark = search_gear(
            &GearQuery {
                kind: Some(GearKind::Profile),
                min_warmth: Some(65.0),
                max_brightness_hz: Some(700.0),
                min_sustain: Some(50.0),
                ..Default::default()
            },
            &[],
        );
        let rows = warm_dark["results"].as_array().unwrap();
        assert!(!rows.is_empty());
        for row in rows {
            assert!(row["stats"]["warmth"].as_f64().unwrap() >= 65.0);
            assert!(row["metrics"]["brightnessHz"].as_f64().unwrap() <= 700.0);
            assert!(row["stats"]["sustain"].as_f64().unwrap() >= 50.0);
        }

        // Player's custom sounds are searchable as kind="profile" with origin="mySounds".
        let mut custom = rh_dsp::find_patch("velvet-room").unwrap().clone();
        custom.id = "my-amber-velvet-123456".into();
        custom.name = "Amber Velvet Custom".into();
        let found = search_gear(
            &GearQuery {
                kind: Some(GearKind::Profile),
                query: Some("amber velvet custom".into()),
                ..Default::default()
            },
            &[custom],
        );
        assert_eq!(found["results"][0]["id"], "my-amber-velvet-123456");
        assert_eq!(found["results"][0]["origin"], "mySounds");
    }

    // Verify match_tone ranks 3 locked presets and outputs valid rh_model enum values for the rig.
    #[test]
    fn match_tone_returns_top_three_and_valid_rig() {
        let res = match_tone(&MatchQuery {
            brightness_hz: Some(600.0),
            warmth: Some(85.0),
            decay_secs: Some(5.0),
            tags: vec!["blues".into(), "warm".into()],
            ..Default::default()
        });
        let presets = res["presets"].as_array().unwrap();
        assert_eq!(presets.len(), 3);
        assert!(presets[0]["score"].as_u64().unwrap() >= presets[1]["score"].as_u64().unwrap());
        assert!(presets[1]["score"].as_u64().unwrap() >= presets[2]["score"].as_u64().unwrap());

        // Recommended rig must round-trip cleanly into strongly typed rh_model enums.
        let rig: RigRecommendation =
            serde_json::from_value(res["recommendedRig"].clone()).expect("valid rig enums");
        assert_ne!(
            rig.cab,
            CabKind::Matched,
            "cab must resolve to concrete model"
        );
        assert!(!rig.rationale.is_empty());

        // Metal query recommends a high-gain head and active pickup.
        let metal = match_tone(&MatchQuery {
            query: Some("tight modern metal riff".into()),
            ..Default::default()
        });
        let metal_rig: RigRecommendation =
            serde_json::from_value(metal["recommendedRig"].clone()).unwrap();
        assert!(matches!(
            metal_rig.amp,
            AmpKind::Modern | AmpKind::Rectifier
        ));
        assert_eq!(metal_rig.pickup, PickupKind::Active);
    }
}
