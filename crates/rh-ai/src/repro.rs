//! Content-addressed declarative sound derivations (`roadie-derivation/v1`), zero-dependency
//! SHA-256 and canonical JSON, reproducible metric lockfile verification, and import validation.

use crate::listen::{self, Heard};
use rh_model::{Category, Patch, NEUTRAL_MACROS};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fmt::Write as _;

/// Wire format identifier for reproducible sound derivations.
pub const DERIVATION_FORMAT: &str = "roadie-derivation/v1";
/// Reference MIDI test phrase identifier matching [`listen::phrase`].
pub const STIMULUS_ID: &str = "roadie-ref-v1";
/// Sample rate in Hz used by [`listen::phrase`] for locked derivations.
pub const DERIVATION_SAMPLE_RATE: u32 = 32_000;
/// Maximum accepted serialized byte size for imported profiles (512 KiB).
pub const MAX_IMPORT_BYTES: usize = 512 * 1024;
/// Maximum allowed length for a source reference label.
const MAX_SOURCE_LABEL: usize = 160;
/// Maximum allowed length for a source reference URL.
const MAX_SOURCE_URL: usize = 2048;

// ---------------------------------------------------------------- SHA-256 (FIPS 180-4)

/// Initial SHA-256 hash state words from FIPS 180-4 Section 5.3.3.
const SHA256_H0: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

/// SHA-256 round constants from FIPS 180-4 Section 4.2.2.
const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// Compute a FIPS 180-4 SHA-256 digest without external crate dependencies.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    // Accumulate full 64-byte blocks before constructing the final padded block(s).
    let mut state = SHA256_H0;
    let (blocks, rem) = data.as_chunks::<64>();
    for block in blocks {
        compress_block(&mut state, block);
    }

    // Pad with 0x80, zero bytes, and the 64-bit big-endian bit length.
    let mut tail = [0u8; 128];
    tail[..rem.len()].copy_from_slice(rem);
    tail[rem.len()] = 0x80;
    let total_len = if rem.len() < 56 { 64 } else { 128 };
    let bit_len = (data.len() as u64).wrapping_mul(8);
    tail[total_len - 8..total_len].copy_from_slice(&bit_len.to_be_bytes());
    let (tail_blocks, _) = tail[..total_len].as_chunks::<64>();
    for block in tail_blocks {
        compress_block(&mut state, block);
    }

    // Serialize the eight state words into 32 big-endian bytes.
    let mut out = [0u8; 32];
    let (words, _) = out.as_chunks_mut::<4>();
    for (word, slot) in state.iter().zip(words) {
        *slot = word.to_be_bytes();
    }
    out
}

/// Run one 64-round SHA-256 compression over a 64-byte block.
fn compress_block(state: &mut [u32; 8], block: &[u8; 64]) {
    // Expand the 16 input words into the 64-word message schedule.
    let mut w = [0u32; 64];
    let (words, _) = block.as_chunks::<4>();
    for (i, bytes) in words.iter().enumerate() {
        w[i] = u32::from_be_bytes(*bytes);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }

    // Mix working variables through 64 rounds and add back to the running state.
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let t1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(SHA256_K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);

        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }

    for (slot, delta) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *slot = slot.wrapping_add(delta);
    }
}

/// Format a SHA-256 digest as 64 lowercase hexadecimal characters.
pub fn sha256_hex(data: &[u8]) -> String {
    let digest = sha256(data);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

// ---------------------------------------------------------------- Canonical JSON & Hashing

/// Serialize any JSON value deterministically with sorted keys, no whitespace, and JS-identical numbers.
pub fn canonical_json(value: &Value) -> String {
    let mut out = String::new();
    write_canonical(value, &mut out);
    out
}

/// Recursively append canonical JSON matching ECMAScript `JSON.stringify` / RFC 8785 key and number rules.
fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => write_canonical_number(n, out),
        Value::String(s) => {
            // serde_json escapes strings per RFC 8259 identically to JS JSON.stringify.
            out.push_str(&serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()));
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            // Sort keys by UTF-16 code units so ordering matches JS `Object.keys().sort()` and RFC 8785.
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by(|(a, _), (b, _)| a.encode_utf16().cmp(b.encode_utf16()));
            out.push('{');
            for (i, (k, v)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(k).unwrap_or_else(|_| "\"\"".into()));
                out.push(':');
                write_canonical(v, out);
            }
            out.push('}');
        }
    }
}

/// Format a JSON number identically to JS `JSON.stringify` (`-0` -> `0`, whole floats without `.0`).
fn write_canonical_number(n: &serde_json::Number, out: &mut String) {
    if let Some(i) = n.as_i64() {
        let _ = write!(out, "{i}");
        return;
    }
    if let Some(u) = n.as_u64() {
        let _ = write!(out, "{u}");
        return;
    }
    let Some(f) = n.as_f64() else {
        out.push_str("null");
        return;
    };
    write_js_float(f, out);
}

/// Format an `f64` using ECMAScript `Number::toString` / RFC 8785 decimal rules.
fn write_js_float(f: f64, out: &mut String) {
    // Reject non-finite values defensively and collapse `-0.0` to `0`.
    if !f.is_finite() {
        out.push_str("null");
        return;
    }
    if f == 0.0 {
        out.push('0');
        return;
    }
    let abs = if f < 0.0 {
        out.push('-');
        -f
    } else {
        f
    };

    // Rust's `{:e}` emits shortest round-trip significand digits and base-10 exponent.
    let sci = format!("{abs:e}");
    let (mantissa, exp_str) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp_str.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let k = digits.len() as i32;
    let n = exp + 1;

    if k <= n && n <= 21 {
        out.push_str(&digits);
        for _ in 0..(n - k) {
            out.push('0');
        }
    } else if 0 < n && n <= 21 {
        let split = n as usize;
        out.push_str(&digits[..split]);
        out.push('.');
        out.push_str(&digits[split..]);
    } else if -6 < n && n <= 0 {
        out.push_str("0.");
        for _ in 0..(-n) {
            out.push('0');
        }
        out.push_str(&digits);
    } else {
        out.push_str(&digits[..1]);
        if digits.len() > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        if exp >= 0 {
            out.push('+');
        }
        let _ = write!(out, "{exp}");
    }
}

/// Compute a content-addressed `sha256:<64-lowercase-hex>` digest of any JSON value.
pub fn hash_value(value: &Value) -> String {
    format!("sha256:{}", sha256_hex(canonical_json(value).as_bytes()))
}

/// Convert a typed Rust struct to `Value` via JSON text so `f32` fields keep shortest decimal digits.
pub fn to_json_value<T: Serialize>(value: &T) -> Result<Value, String> {
    // Going through JSON text avoids `f32 as f64` noise (e.g. `0.33f32` -> `0.33000001311302185`),
    // ensuring Rust hashes match JS `JSON.parse` + `canonicalJson` byte-for-byte.
    let text =
        serde_json::to_string(value).map_err(|e| format!("Could not serialize JSON: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("Could not normalize JSON value: {e}"))
}

/// Compute the canonical `sha256:...` digest of a [`Patch`].
pub fn hash_patch(patch: &Patch) -> String {
    let value = to_json_value(patch).expect("Patch always serializes to finite JSON");
    hash_value(&value)
}

/// Compute the canonical `sha256:...` digest of [`Heard`] measurements.
pub fn hash_heard(metrics: &Heard) -> String {
    let value = to_json_value(metrics).expect("Heard always serializes to finite JSON");
    hash_value(&value)
}

/// Check that a digest string has the exact `sha256:<64-lowercase-hex>` shape.
pub fn is_sha256_digest(text: &str) -> bool {
    let Some(hex) = text.strip_prefix("sha256:") else {
        return false;
    };
    hex.len() == 64
        && hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

// ---------------------------------------------------------------- Derivation Data Model

/// Five 0..=100 perceptual summary stats derived deterministically from [`Heard`] metrics.
///
/// Exact formulas (all clamped to `0.0..=100.0` then rounded to integer, matching JS `Math.round`):
/// - `output`: `0` when `peakDb < -50`, else `clamp(((loudness + 42) * 100) / 36, 0, 100)`
/// - `sustain`: `clamp(((log10(clamp(decaySecs, 0.1, 30)) + 1) * 100) / (log10(30) + 1), 0, 100)`
/// - `brightness`: `clamp(((log10(clamp(brightnessHz, 120, 6000)) - log10(120)) * 100) / (log10(6000) - log10(120)), 0, 100)`
/// - `attack`: `clamp((1 - (log10(clamp(attackMs, 2, 500)) - log10(2)) / (log10(500) - log10(2))) * 100, 0, 100)`
/// - `warmth`: `clamp(warmth + 0.5 * lowEnd, 0, 100)`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundStats {
    pub output: u8,
    pub sustain: u8,
    pub brightness: u8,
    pub attack: u8,
    pub warmth: u8,
}

/// Attribution link attached to an encyclopedia entry or imported sound derivation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceRef {
    pub label: String,
    pub url: String,
}

/// Content-addressed declarative sound profile pairing exact [`Patch`] config with measured [`Heard`] metrics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundDerivation {
    pub format: String,
    pub id: String,
    pub name: String,
    pub category: Category,
    pub stimulus: String,
    pub sample_rate: u32,
    pub config_hash: String,
    pub metrics_hash: String,
    pub config: Patch,
    pub metrics: Heard,
    pub stats: SoundStats,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<SourceRef>,
}

/// Reproducible lockfile covering every factory preset in catalog order (`presets/lock.json`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockFile {
    pub version: u32,
    pub stimulus: String,
    pub sample_rate: u32,
    pub derivations: Vec<SoundDerivation>,
}

/// Single metric comparison inside a [`DriftReport`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriftMetric {
    pub field: String,
    pub claimed: f32,
    pub actual: f32,
    pub delta: f32,
    pub limit: f32,
    pub ok: bool,
}

/// Result of comparing claimed [`Heard`] metrics against freshly rendered audio (`nix build --check` style).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriftReport {
    pub passed: bool,
    pub summary: String,
    pub checks: Vec<DriftMetric>,
}

/// Checked, sanitized sound profile ready for levelling, saving, and optional equipping.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportedProfile {
    pub patch: Patch,
    pub claimed_metrics: Option<Heard>,
    pub claimed_config_hash: Option<String>,
    pub source: Option<SourceRef>,
    pub was_derivation: bool,
}

/// Compute deterministic 0..=100 [`SoundStats`] from [`Heard`] metrics for Rust/TS parity.
pub fn stats_from_heard(heard: &Heard) -> SoundStats {
    // Normalize f32 tenths to exact f64 decimals so Rust matches JS JSON-parsed numbers on .5 ties.
    let tenth = |x: f32| (f64::from(x) * 10.0).round() / 10.0;
    // Helper clamps to 0..=100 before rounding so Rust and JS Math.round agree on ties.
    let pct = |x: f64| -> u8 {
        if x.is_finite() {
            x.clamp(0.0, 100.0).round() as u8
        } else {
            0
        }
    };
    let output = if heard.silent() || !heard.loudness.is_finite() {
        0
    } else {
        pct(((tenth(heard.loudness) + 42.0) * 100.0) / 36.0)
    };
    let decay = tenth(heard.decay_secs).clamp(0.1, 30.0);
    let sustain = pct(((decay.log10() + 1.0) * 100.0) / (30.0_f64.log10() + 1.0));
    let bright_hz = f64::from(heard.brightness_hz).clamp(120.0, 6000.0);
    let brightness = pct(((bright_hz.log10() - 120.0_f64.log10()) * 100.0)
        / (6000.0_f64.log10() - 120.0_f64.log10()));
    let atk_ms = f64::from(heard.attack_ms).clamp(2.0, 500.0);
    let attack = pct((1.0
        - (atk_ms.log10() - 2.0_f64.log10()) / (500.0_f64.log10() - 2.0_f64.log10()))
        * 100.0);
    let warmth = pct(f64::from(heard.warmth) + 0.5 * f64::from(heard.low_end));
    SoundStats {
        output,
        sustain,
        brightness,
        attack,
        warmth,
    }
}

/// Render `patch` with [`listen::hear`] and build its content-addressed [`SoundDerivation`].
pub fn derive(patch: &Patch) -> SoundDerivation {
    derive_with_source(patch, None)
}

/// Render `patch` with [`listen::hear`] and attach an optional [`SourceRef`].
pub fn derive_with_source(patch: &Patch, source: Option<SourceRef>) -> SoundDerivation {
    let metrics = listen::hear(patch);
    let config_hash = hash_patch(patch);
    let metrics_hash = hash_heard(&metrics);
    let stats = stats_from_heard(&metrics);
    SoundDerivation {
        format: DERIVATION_FORMAT.into(),
        id: patch.id.clone(),
        name: patch.name.clone(),
        category: patch.category,
        stimulus: STIMULUS_ID.into(),
        sample_rate: DERIVATION_SAMPLE_RATE,
        config_hash,
        metrics_hash,
        config: patch.clone(),
        metrics,
        stats,
        source,
    }
}

// ---------------------------------------------------------------- Verification & Drift

/// Validate that a source attribution URL uses strictly `http://` or `https://` with a valid host.
pub fn validate_http_url(url: &str) -> Result<(), String> {
    if url.chars().any(char::is_control) {
        return Err("source.url must not contain spaces or control characters.".into());
    }
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_SOURCE_URL {
        return Err("source.url must be a non-empty http:// or https:// URL.".into());
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err("source.url must not contain spaces or control characters.".into());
    }
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .ok_or_else(|| "source.url must start with http:// or https://.".to_string())?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') || authority.starts_with('.') {
        return Err("source.url must include a valid host name.".into());
    }
    Ok(())
}

/// Validate an optional [`SourceRef`] label and URL at the trust boundary and return trimmed values.
fn validate_source(source: &SourceRef) -> Result<SourceRef, String> {
    if source.label.chars().any(char::is_control) {
        return Err("source.label must not contain control characters.".into());
    }
    let label = source.label.trim();
    if label.is_empty() || label.chars().count() > MAX_SOURCE_LABEL {
        return Err(format!(
            "source.label must be 1 to {MAX_SOURCE_LABEL} characters."
        ));
    }
    validate_http_url(&source.url)?;
    Ok(SourceRef {
        label: label.to_owned(),
        url: source.url.trim().to_owned(),
    })
}

/// Check that every field of [`Heard`] is finite and within physical bounds.
fn validate_heard_bounds(h: &Heard) -> Result<(), String> {
    let check = |name: &str, v: f32, lo: f32, hi: f32| -> Result<(), String> {
        if v.is_finite() && (lo..=hi).contains(&v) {
            Ok(())
        } else {
            Err(format!("metrics.{name} must be finite within {lo}..={hi}."))
        }
    };
    check("loudness", h.loudness, -120.0, 24.0)?;
    check("peakDb", h.peak_db, -120.0, 24.0)?;
    check("attackMs", h.attack_ms, 0.0, 30_000.0)?;
    check("decaySecs", h.decay_secs, 0.0, 60.0)?;
    check("releaseSecs", h.release_secs, 0.0, 60.0)?;
    check("brightnessHz", h.brightness_hz, 0.0, 24_000.0)?;
    check("lateBrightnessHz", h.late_brightness_hz, 0.0, 24_000.0)?;
    for (i, band) in h.bands.iter().enumerate() {
        check(&format!("bands[{i}]"), *band, -120.0, 24.0)?;
    }
    check("warmth", h.warmth, 0.0, 100.0)?;
    check("noise", h.noise, 0.0, 100.0)?;
    check("lowEnd", h.low_end, 0.0, 100.0)?;
    check("width", h.width, 0.0, 100.0)?;
    check("movementHz", h.movement_hz, 0.0, 100.0)?;
    check("movementDb", h.movement_db, 0.0, 120.0)?;
    check("dynamicsDb", h.dynamics_db, -120.0, 120.0)?;
    Ok(())
}

/// Check that [`SoundStats`] fields stay within 0..=100.
fn validate_stats_bounds(stats: &SoundStats) -> Result<(), String> {
    for (name, val) in [
        ("output", stats.output),
        ("sustain", stats.sustain),
        ("brightness", stats.brightness),
        ("attack", stats.attack),
        ("warmth", stats.warmth),
    ] {
        if val > 100 {
            return Err(format!("stats.{name} must be between 0 and 100."));
        }
    }
    Ok(())
}

/// Verify format tag, content hashes, bounded fields, and optional source URL of a [`SoundDerivation`].
pub fn verify_derivation(d: &SoundDerivation) -> Result<(), String> {
    if d.format != DERIVATION_FORMAT {
        return Err(format!(
            "Unsupported derivation format {:?}; expected {DERIVATION_FORMAT:?}.",
            d.format
        ));
    }
    if d.stimulus.trim().is_empty() {
        return Err("Derivation stimulus must not be empty.".into());
    }
    if !(8_000..=192_000).contains(&d.sample_rate) {
        return Err(format!(
            "Derivation sampleRate {} is outside 8000..=192000.",
            d.sample_rate
        ));
    }
    if d.config.layers.is_empty() || d.config.layers.len() > 2 {
        return Err("Derivation config must have 1 or 2 layers.".into());
    }
    if !is_sha256_digest(&d.config_hash) {
        return Err("Derivation configHash must be a sha256:<64-hex> digest.".into());
    }
    if !is_sha256_digest(&d.metrics_hash) {
        return Err("Derivation metricsHash must be a sha256:<64-hex> digest.".into());
    }
    // Check config and metrics serialization before comparing hashes so non-finite floats fail cleanly.
    let config_value = to_json_value(&d.config)?;
    if json_has_null(&config_value) {
        return Err("Derivation config contains non-finite numbers.".into());
    }
    let expected_config = hash_value(&config_value);
    if d.config_hash != expected_config {
        return Err(format!(
            "configHash mismatch: claimed {}, computed {expected_config}.",
            d.config_hash
        ));
    }
    validate_heard_bounds(&d.metrics)?;
    let expected_metrics = hash_heard(&d.metrics);
    if d.metrics_hash != expected_metrics {
        return Err(format!(
            "metricsHash mismatch: claimed {}, computed {expected_metrics}.",
            d.metrics_hash
        ));
    }
    validate_stats_bounds(&d.stats)?;
    if let Some(source) = &d.source {
        validate_source(source)?;
    }
    Ok(())
}

/// Detect null slots produced when non-finite floats serialize to JSON.
fn json_has_null(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Array(items) => items.iter().any(json_has_null),
        Value::Object(map) => map.values().any(json_has_null),
        _ => false,
    }
}

/// Compare claimed and rendered [`Heard`] measurements and report pass/drift per key metric.
pub fn check_drift(claimed: &Heard, actual: &Heard) -> DriftReport {
    // Round deltas to 2 decimals for clean human and agent diagnostics.
    let round2 = |x: f32| (x * 100.0).round() / 100.0;
    let specs: [(&str, f32, f32, f32, &str); 5] = [
        ("loudness", claimed.loudness, actual.loudness, 0.1, " dB"),
        ("peakDb", claimed.peak_db, actual.peak_db, 0.1, " dB"),
        ("attackMs", claimed.attack_ms, actual.attack_ms, 5.0, " ms"),
        (
            "decaySecs",
            claimed.decay_secs,
            actual.decay_secs,
            (claimed.decay_secs.abs() * 0.05).max(0.15),
            " s",
        ),
        (
            "brightnessHz",
            claimed.brightness_hz,
            actual.brightness_hz,
            (claimed.brightness_hz.abs() * 0.02).max(15.0),
            " Hz",
        ),
    ];

    let mut checks = Vec::with_capacity(specs.len());
    let mut drifted = Vec::new();
    for (field, c, a, limit, unit) in specs {
        let delta = round2(a - c);
        let ok = c.is_finite() && a.is_finite() && (a - c).abs() <= limit;
        if !ok {
            drifted.push(format!("{field} ({delta:+.2}{unit})"));
        }
        checks.push(DriftMetric {
            field: field.into(),
            claimed: c,
            actual: a,
            delta,
            limit: round2(limit),
            ok,
        });
    }
    let passed = drifted.is_empty();
    let summary = if passed {
        "passed: all 5 core metrics reproduced within tolerance".into()
    } else {
        format!("drift detected in {}", drifted.join(", "))
    };
    DriftReport {
        passed,
        summary,
        checks,
    }
}

// ---------------------------------------------------------------- Import Trust Boundary

/// Validate and sanitize an untrusted `roadie-derivation/v1` or plain `.rhsound.json` object.
pub fn parse_import_profile(value: &Value) -> Result<ImportedProfile, String> {
    // Enforce the 512 KiB serialized cap before walking or deserializing nested fields.
    let serialized = serde_json::to_string(value)
        .map_err(|e| format!("Profile could not be serialized: {e}"))?;
    if serialized.len() > MAX_IMPORT_BYTES {
        return Err(format!(
            "Profile is {} bytes, exceeding the {MAX_IMPORT_BYTES}-byte limit.",
            serialized.len()
        ));
    }
    let Some(obj) = value.as_object() else {
        return Err("profile must be a JSON object.".into());
    };

    // Validate optional `source` up front regardless of whether this is a derivation or plain sound.
    let source = match obj.get("source") {
        None | Some(Value::Null) => None,
        Some(raw) => {
            let src: SourceRef = serde_json::from_value(raw.clone())
                .map_err(|e| format!("source must be {{label, url}}: {e}"))?;
            Some(validate_source(&src)?)
        }
    };

    // Distinguish `roadie-derivation/v1` wrappers (Rust `format`/`config` or Web `schema`/`patch`) from plain sounds.
    let is_derivation =
        obj.contains_key("format") || obj.contains_key("config") || obj.contains_key("schema");
    if is_derivation {
        parse_derivation_import(obj, source)
    } else {
        parse_plain_sound_import(value, obj, source)
    }
}

/// Validate a `roadie-derivation/v1` import (both Rust `format`/`config` and Web `schema`/`patch` envelopes).
fn parse_derivation_import(
    obj: &serde_json::Map<String, Value>,
    source: Option<SourceRef>,
) -> Result<ImportedProfile, String> {
    // Require an explicit matching version tag on both wire envelopes so untagged objects cannot skip checks.
    let web_envelope = obj.contains_key("schema") && !obj.contains_key("format");
    if web_envelope {
        match obj.get("schema").and_then(Value::as_str) {
            Some(DERIVATION_FORMAT) => {}
            Some(other) => {
                return Err(format!(
                    "Unsupported profile schema {other:?}; expected {DERIVATION_FORMAT:?}."
                ));
            }
            None => return Err(format!("schema must be {DERIVATION_FORMAT:?}.")),
        }
    } else {
        match obj.get("format").and_then(Value::as_str) {
            Some(DERIVATION_FORMAT) => {}
            Some(other) => {
                return Err(format!(
                    "Unsupported profile format {other:?}; expected {DERIVATION_FORMAT:?}."
                ));
            }
            None => return Err(format!("format must be {DERIVATION_FORMAT:?}.")),
        }
    }

    let raw_config = if web_envelope {
        obj.get("patch")
            .or_else(|| obj.get("config"))
            .ok_or_else(|| "Derivation profile is missing its patch object.".to_string())?
    } else {
        obj.get("config")
            .ok_or_else(|| "Derivation profile is missing its config object.".to_string())?
    };
    let mut patch = decode_patch_value(raw_config)?;

    // Verify `configHash` against the pre-sanitized patch so tampering is never hidden.
    let claimed_config_hash = match obj.get("configHash") {
        None | Some(Value::Null) => None,
        Some(Value::String(h)) => {
            if !is_sha256_digest(h) {
                return Err("configHash must be a sha256:<64-hex> digest.".into());
            }
            let actual_hash = hash_patch(&patch);
            if *h != actual_hash {
                return Err(format!(
                    "configHash mismatch: claimed {h}, computed {actual_hash}."
                ));
            }
            Some(h.clone())
        }
        Some(_) => return Err("configHash must be a sha256:<64-hex> string.".into()),
    };

    // Validate optional claimed metrics and metricsHash when provided.
    let claimed_metrics = match obj.get("metrics") {
        None | Some(Value::Null) => None,
        Some(raw_metrics) => {
            let metrics: Heard = serde_json::from_value(raw_metrics.clone())
                .map_err(|e| format!("Invalid metrics object: {e}"))?;
            validate_heard_bounds(&metrics)?;
            Some(metrics)
        }
    };
    if let Some(raw_mh) = obj.get("metricsHash").filter(|v| !v.is_null()) {
        let mh = raw_mh
            .as_str()
            .ok_or_else(|| "metricsHash must be a sha256:<64-hex> string.".to_string())?;
        if !is_sha256_digest(mh) {
            return Err("metricsHash must be a sha256:<64-hex> digest.".into());
        }
        let Some(metrics) = &claimed_metrics else {
            return Err("metricsHash was supplied without a metrics object.".into());
        };
        let actual_mh = hash_heard(metrics);
        if mh != actual_mh {
            return Err(format!(
                "metricsHash mismatch: claimed {mh}, computed {actual_mh}."
            ));
        }
    }
    if let Some(raw_stats) = obj.get("stats").filter(|v| !v.is_null()) {
        let stats: SoundStats = serde_json::from_value(raw_stats.clone())
            .map_err(|e| format!("Invalid stats object: {e}"))?;
        validate_stats_bounds(&stats)?;
    }

    if patch.name.trim().is_empty() {
        if let Some(name) = obj.get("name").and_then(Value::as_str) {
            patch.name = name.to_owned();
        }
    }
    let patch = rh_session::sanitize(patch);
    Ok(ImportedProfile {
        patch,
        claimed_metrics,
        claimed_config_hash,
        source,
        was_derivation: true,
    })
}

/// Validate a plain `Patch` or `.rhsound.json` `{ "version": 1, "sounds": [Patch] }` import.
fn parse_plain_sound_import(
    value: &Value,
    obj: &serde_json::Map<String, Value>,
    source: Option<SourceRef>,
) -> Result<ImportedProfile, String> {
    let target = if obj.contains_key("layers") {
        value
    } else if let Some(list) = obj.get("sounds").and_then(Value::as_array) {
        match list.as_slice() {
            [only] => only,
            [] => return Err("The sounds list is empty.".into()),
            many => {
                return Err(format!(
                    "This object holds {} sounds; pass one sound or roadie-derivation/v1 profile.",
                    many.len()
                ))
            }
        }
    } else {
        return Err(
            "profile must be a roadie-derivation/v1 object (with config) or a sound object (with layers)."
                .into(),
        );
    };
    let patch = rh_session::sanitize(decode_patch_value(target)?);
    Ok(ImportedProfile {
        patch,
        claimed_metrics: None,
        claimed_config_hash: None,
        source,
        was_derivation: false,
    })
}

/// Deserialize a raw JSON sound object into a [`Patch`], filling standard defaults for omitted fields.
fn decode_patch_value(raw: &Value) -> Result<Patch, String> {
    let Some(given) = raw.as_object() else {
        return Err("Sound config must be a JSON object.".into());
    };
    let mut whole = json!({
        "id": "",
        "name": "",
        "category": "keys",
        "blurb": "",
        "motion": "none",
        "macros": NEUTRAL_MACROS,
        "play": {},
        "gainDb": 0.0,
    });
    if let Some(map) = whole.as_object_mut() {
        for (k, v) in given {
            map.insert(k.clone(), v.clone());
        }
    }
    let layers = whole
        .get_mut("layers")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "Sound config must include a non-empty layers array.".to_string())?;
    if layers.is_empty() || layers.len() > 2 {
        return Err("Sound config must have 1 or 2 layers.".into());
    }
    for layer in layers.iter_mut() {
        let Some(src) = layer.as_object() else {
            return Err("Each layer must be an object with a voice.".into());
        };
        let mut full = json!({ "level": 1.0, "transpose": 0, "pan": 0.0 });
        if let Some(map) = full.as_object_mut() {
            for (k, v) in src {
                map.insert(k.clone(), v.clone());
            }
        }
        *layer = full;
    }
    serde_json::from_value(whole).map_err(|e| format!("Invalid sound config: {e}"))
}

/// Compact JSON schema document published at `roadie://profiles/schema`.
pub fn profile_schema() -> Value {
    json!({
        "format": DERIVATION_FORMAT,
        "stimulus": STIMULUS_ID,
        "sampleRate": DERIVATION_SAMPLE_RATE,
        "maxImportBytes": MAX_IMPORT_BYTES,
        "canonicalJson": {
            "keyOrder": "UTF-16 code unit lexicographical sort (matches JS Object.keys().sort() and RFC 8785)",
            "whitespace": "none",
            "numbers": "ECMAScript JSON.stringify finite formatting (-0 normalized to 0, whole floats without .0)",
            "digest": "sha256:<64-lowercase-hex>"
        },
        "fields": {
            "format": "Literal string \"roadie-derivation/v1\"",
            "id": "Preset or saved sound slug",
            "name": "Human-readable sound name",
            "category": "keys | organ | guitar | bass | pads | leads | drums",
            "stimulus": "Deterministic reference phrase id (\"roadie-ref-v1\")",
            "sampleRate": "Measurement sample rate in Hz (32000 for roadie-ref-v1)",
            "configHash": "sha256 of canonical_json(config)",
            "metricsHash": "sha256 of canonical_json(metrics)",
            "config": "Full Roadie Patch JSON object (rh_model::Patch)",
            "metrics": "Measured Heard acoustic metrics from roadie-ref-v1",
            "stats": "Deterministic 0..=100 perceptual summary stats derived from metrics",
            "source": "Optional attribution { label, url } with http:// or https:// URL only"
        },
        "metrics": {
            "loudness": "Integrated loudness in LUFS",
            "peakDb": "Maximum sample peak in dBFS",
            "attackMs": "Attack rise time in milliseconds",
            "decaySecs": "Time in seconds for a held note to fall 20 dB (30.0 = infinite sustain)",
            "releaseSecs": "Time in seconds to fade 30 dB after note-off",
            "brightnessHz": "Early spectral centroid in Hz",
            "lateBrightnessHz": "Spectral centroid 1 second into the held note in Hz",
            "bands": "Relative energy in dB across [<120, 120..350, 350..1200, 1200..5000, >5000] Hz",
            "warmth": "Percentage (0..=100) of energy in 120..350 Hz",
            "noise": "Inharmonic breath/hiss index (0..=100)",
            "lowEnd": "Percentage (0..=100) of energy below 120 Hz",
            "width": "Stereo side-to-total energy index (0..=100)",
            "movementHz": "Dominant amplitude modulation frequency in Hz (0 when still)",
            "movementDb": "Dominant amplitude modulation depth in dB (0 when still)",
            "dynamicsDb": "RMS difference in dB between hard (vel 120) and soft (vel 36) notes"
        },
        "statsFormulas": {
            "rounding": "Clamp to [0, 100] first, then round half away from zero / JS Math.round",
            "output": "peakDb < -50 ? 0 : round(clamp(((loudness + 42) * 100) / 36, 0, 100))",
            "sustain": "round(clamp(((log10(clamp(decaySecs, 0.1, 30)) + 1) * 100) / (log10(30) + 1), 0, 100))",
            "brightness": "round(clamp(((log10(clamp(brightnessHz, 120, 6000)) - log10(120)) * 100) / (log10(6000) - log10(120)), 0, 100))",
            "attack": "round(clamp((1 - (log10(clamp(attackMs, 2, 500)) - log10(2)) / (log10(500) - log10(2))) * 100, 0, 100))",
            "warmth": "round(clamp(warmth + 0.5 * lowEnd, 0, 100))"
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    // Verify FIPS 180-4 SHA-256 against official NIST test vectors and multi-block inputs.
    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // 56-byte input exercises the 2-block padding boundary.
        let fifty_six = [b'a'; 56];
        assert_eq!(
            sha256_hex(&fifty_six),
            "b35439a4ac6f0948b6d6f9e3c6af0f5f590ce20f1bde7090ef7970686ec6738a"
        );
    }

    // Verify key sorting, whitespace removal, and JS-identical float formatting in canonical JSON.
    #[test]
    fn canonical_json_sorts_keys_and_matches_js_numbers() {
        let a =
            json!({"z": 1.0, "a": -0.0, "m": {"b": [0.33, 1e-6, 1e-7, 1e20, 1e21], "a": -60.0}});
        let b = json!({"m": {"a": -60, "b": [0.33, 0.000001, 1e-7, 100000000000000000000.0, 1e21]}, "a": 0, "z": 1});
        assert_eq!(canonical_json(&a), canonical_json(&b));
        assert_eq!(
            canonical_json(&a),
            r#"{"a":0,"m":{"a":-60,"b":[0.33,0.000001,1e-7,100000000000000000000,1e+21]},"z":1}"#
        );
        assert_eq!(hash_value(&a), hash_value(&b));
        assert!(is_sha256_digest(&hash_value(&a)));
    }

    // Verify derivation creation, round-trip verification, tamper detection, and source URL rules.
    #[test]
    fn derive_verify_and_drift_detection() {
        let patch = rh_dsp::find_patch("velvet-room").unwrap();
        let d = derive_with_source(
            patch,
            Some(SourceRef {
                label: "Roadie Factory".into(),
                url: "https://example.com/presets/velvet-room".into(),
            }),
        );
        verify_derivation(&d).unwrap();

        // Raw JSON round-trip must produce the exact same configHash and metricsHash.
        let raw: Value = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(hash_value(&raw["config"]), d.config_hash);
        assert_eq!(hash_value(&raw["metrics"]), d.metrics_hash);

        // Tampering with config or metrics fails verification.
        let mut tampered_cfg = d.clone();
        tampered_cfg.config.gain_db += 1.0;
        assert!(verify_derivation(&tampered_cfg)
            .unwrap_err()
            .contains("configHash"));

        let mut tampered_metrics = d.clone();
        tampered_metrics.metrics.brightness_hz += 50.0;
        assert!(verify_derivation(&tampered_metrics)
            .unwrap_err()
            .contains("metricsHash"));

        // Non-http(s) URLs are rejected at verification.
        for bad in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "data:text/plain,hi",
            "http://bad host/x",
            "https://user@example.com/x",
        ] {
            let mut bad_src = d.clone();
            bad_src.source = Some(SourceRef {
                label: "Bad".into(),
                url: bad.into(),
            });
            assert!(verify_derivation(&bad_src).is_err(), "{bad}");
        }

        // Drift check passes on identical metrics and flags large deviations clearly.
        let ok = check_drift(&d.metrics, &d.metrics);
        assert!(ok.passed && ok.summary.contains("passed"));
        let mut drifted = d.metrics;
        drifted.loudness += 2.5;
        drifted.brightness_hz += 300.0;
        let report = check_drift(&d.metrics, &drifted);
        assert!(
            !report.passed
                && report.summary.contains("loudness")
                && report.summary.contains("brightnessHz"),
            "{}",
            report.summary
        );
    }

    // Verify import parsing accepts derivations and .rhsound.json while rejecting unsafe inputs.
    #[test]
    fn import_trust_boundary_validation() {
        let patch = rh_dsp::find_patch("copper-attic").unwrap();
        let d = derive(patch);
        let d_val = serde_json::to_value(&d).unwrap();
        let imported = parse_import_profile(&d_val).unwrap();
        assert!(imported.was_derivation);
        assert_eq!(imported.patch, *patch);
        assert_eq!(imported.claimed_metrics, Some(d.metrics));

        // Plain Patch and `.rhsound.json` wrapper both import cleanly.
        let plain_val = serde_json::to_value(patch).unwrap();
        let plain = parse_import_profile(&plain_val).unwrap();
        assert!(!plain.was_derivation && plain.patch == *patch);
        let wrapped = parse_import_profile(&json!({"version": 1, "sounds": [plain_val]})).unwrap();
        assert_eq!(wrapped.patch, *patch);

        // Hash mismatch, bad URL, wrong format, and >512 KB payloads are rejected.
        let mut bad_hash = d_val.clone();
        bad_hash["configHash"] = json!(format!("sha256:{}", "0".repeat(64)));
        assert!(parse_import_profile(&bad_hash)
            .unwrap_err()
            .contains("configHash"));

        let mut bad_url = d_val.clone();
        bad_url["source"] = json!({"label": "XSS", "url": "javascript:alert(1)"});
        assert!(parse_import_profile(&bad_url)
            .unwrap_err()
            .contains("http://"));

        let mut bad_fmt = d_val.clone();
        bad_fmt["format"] = json!("roadie-derivation/v99");
        assert!(parse_import_profile(&bad_fmt)
            .unwrap_err()
            .contains("Unsupported"));

        let mut huge = d_val;
        huge["config"]["blurb"] = json!("x".repeat(MAX_IMPORT_BYTES + 100));
        assert!(parse_import_profile(&huge)
            .unwrap_err()
            .contains("exceeding"));
    }

    // Generate compact `crates/rh-dsp/presets/lock.json` covering 100% of factory presets.
    #[test]
    #[ignore]
    fn write_preset_lock() {
        let derivations: Vec<SoundDerivation> = rh_dsp::presets::factory_patches()
            .iter()
            .map(derive)
            .collect();
        let lock = LockFile {
            version: 1,
            stimulus: STIMULUS_ID.into(),
            sample_rate: DERIVATION_SAMPLE_RATE,
            derivations,
        };
        let compact = serde_json::to_string(&lock).expect("lockfile serializes");
        assert!(
            compact.len() < 1_000_000,
            "lock.json must stay under 1 MB, got {} bytes",
            compact.len()
        );
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rh-dsp/presets/lock.json");
        std::fs::write(&path, &compact).expect("write lock.json");
        println!(
            "wrote {} derivations ({} bytes) to {}",
            lock.derivations.len(),
            compact.len(),
            path.display()
        );
    }

    // Verify embedded `lock.json` covers 100% of factory presets with exact hashes and configs.
    #[test]
    fn preset_lock_matches_all_factory_patches() {
        let raw_text = rh_dsp::presets::lock_json();
        assert!(
            raw_text.len() < 1_000_000,
            "lock.json is {} bytes",
            raw_text.len()
        );
        let lock: LockFile = serde_json::from_str(raw_text).expect("valid lock.json");
        let raw_json: Value = serde_json::from_str(raw_text).expect("valid lock JSON");
        let patches = rh_dsp::presets::factory_patches();
        assert_eq!(lock.version, 1);
        assert_eq!(lock.stimulus, STIMULUS_ID);
        assert_eq!(lock.sample_rate, DERIVATION_SAMPLE_RATE);
        assert_eq!(lock.derivations.len(), patches.len());

        for ((i, d), patch) in lock.derivations.iter().enumerate().zip(patches.iter()) {
            assert_eq!(d.id, patch.id, "index {i}");
            assert_eq!(d.config, *patch, "config drift on {}", patch.id);
            verify_derivation(d).unwrap_or_else(|e| panic!("{}: {e}", patch.id));
            // Confirm raw JSON values match typed hashes for cross-language JS/TS parity.
            let raw_d = &raw_json["derivations"][i];
            assert_eq!(
                hash_value(&raw_d["config"]),
                d.config_hash,
                "raw configHash parity on {}",
                patch.id
            );
            assert_eq!(
                hash_value(&raw_d["metrics"]),
                d.metrics_hash,
                "raw metricsHash parity on {}",
                patch.id
            );
            assert_eq!(
                d.stats,
                stats_from_heard(&d.metrics),
                "stats on {}",
                patch.id
            );
        }
    }

    // Re-render a cross-family preset subset and verify deterministic metric reproduction.
    #[test]
    fn preset_lock_reproduces_cross_family_metrics() {
        let lock: LockFile =
            serde_json::from_str(rh_dsp::presets::lock_json()).expect("valid lock.json");
        let subset = [
            "velvet-room",       // keys
            "sunday-organ",      // organ
            "steel-front-porch", // guitar
            "copper-attic",      // Paradise amp rig
            "flatwound",         // bass
            "studio-kit",        // drums
            "warm-analog-pad",   // synth pad
        ];
        for id in subset {
            let locked = lock
                .derivations
                .iter()
                .find(|d| d.id == id)
                .unwrap_or_else(|| panic!("missing {id} in lock.json"));
            let patch = rh_dsp::find_patch(id).unwrap();
            let actual = listen::hear(patch);
            let loud_diff = (actual.loudness - locked.metrics.loudness).abs();
            let bright_rel = (actual.brightness_hz - locked.metrics.brightness_hz).abs()
                / locked.metrics.brightness_hz.max(1.0);
            assert!(
                loud_diff <= 0.05,
                "{id}: loudness drifted by {loud_diff:.3} dB"
            );
            assert!(
                bright_rel <= 0.01,
                "{id}: brightness drifted by {:.2}%",
                bright_rel * 100.0
            );
            let drift = check_drift(&locked.metrics, &actual);
            assert!(drift.passed, "{id}: {}", drift.summary);
        }
    }

    // Verify Web ProfileStudio envelopes round-trip, untagged configs fail, and control chars are rejected.
    #[test]
    fn parse_import_accepts_web_schema_and_hardens_source() {
        let patch = rh_dsp::find_patch("copper-attic").unwrap().clone();
        let hash = hash_patch(&patch);
        let web_envelope = json!({
            "schema": DERIVATION_FORMAT,
            "name": "Web Measured Rig",
            "patch": patch,
            "configHash": hash,
            "source": { "label": "  Studio Note  ", "url": " https://example.com/rig " },
        });
        let imported = parse_import_profile(&web_envelope).expect("web schema accepted");
        assert!(imported.was_derivation);
        assert_eq!(imported.claimed_config_hash.as_deref(), Some(hash.as_str()));
        let src = imported.source.expect("trimmed source kept");
        assert_eq!(src.label, "Studio Note");
        assert_eq!(src.url, "https://example.com/rig");

        let untagged = json!({ "config": patch });
        assert!(parse_import_profile(&untagged).is_err());

        for bad_source in [
            json!({ "label": "\nSpoofed\r\n", "url": "https://example.com" }),
            json!({ "label": "Ok", "url": "\nhttps://example.com\r\n" }),
        ] {
            let bad = json!({ "format": DERIVATION_FORMAT, "config": patch, "source": bad_source });
            assert!(parse_import_profile(&bad).is_err(), "reject {bad_source}");
        }
    }
}
