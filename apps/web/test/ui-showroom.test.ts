import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { SessionCore } from '../src/core/session';
import { Core } from '../src/core/wasm';
import { renderAudition } from '../src/ui/showroom/audition';
import { buildGuitar, MAT } from '../src/ui/showroom/geometry';
import { GUITARS, guitarPatch } from '../src/ui/showroom/guitars';
import { CAMERAS, cameraPose } from '../src/ui/showroom/renderer';
import { coreModule } from './support/core';

// Keep an independent list to catch catalogue rows paired with the wrong pickup or signal chain.
const sounds = [
  ['singleCut', 'humbuckerBridge', 'plexi', 'cab4x12Green', 'blend57121'],
  ['doubleCut', 'singleCoilQuack', 'clean', 'combo2x12Open', 'dynamic57'],
  ['slabSingleCut', 'singleCoilBridge', 'tweed', 'combo1x12Tweed', 'dynamic57'],
  ['semiHollow', 'humbuckerNeck', 'boutique', 'cab2x12Closed', 'condenser87'],
  ['junior', 'p90', 'smallStudio', 'combo1x8', 'ribbon121'],
  ['superCut', 'active', 'rectifier', 'cab4x12Vintage', 'dynamic57'],
  ['archtop', 'humbuckerNeck', 'jazzSolid', 'combo2x12Open', 'ribbon121'],
  ['dreadnought', 'auto', 'acoustic', 'direct', 'condenser87'],
  ['classical', 'piezo', 'acoustic', 'direct', 'condenser87'],
  ['studioBass', 'auto', 'bass', 'cab4x10Bass', 'dynamic57'],
];

// Real factory patches exercise both voice conversion and Rust's strict amp enum decoder.
const session = new SessionCore(coreModule);
const stock = session.catalog().patches.find((p) => p.category === 'guitar')!;

describe('studio guitar collection', () => {
  it('has ten distinct, fully specified instruments and bounded sRGB materials', () => {
    expect(GUITARS.map(({ id, voice, rig }) => [id, voice.pickup, rig.amp, rig.cab, rig.mic])).toEqual(sounds);
    expect(new Set(GUITARS.map(({ id }) => id)).size).toBe(10);
    for (const guitar of GUITARS) {
      expect(guitar.priceLabel).toMatch(/^Est\. \$[\d,]+$/);
      expect(Object.keys(guitar.stats)).toEqual(['Output', 'Sustain', 'Brightness', 'Attack', 'Warmth']);
      expect(Object.values(guitar.stats).every((v) => Number.isFinite(v) && v >= 0 && v <= 100)).toBe(true);
      expect(Object.values(guitar.specs).every(Boolean)).toBe(true);
      expect(new Set(guitar.finishes.map(({ name }) => name)).size).toBeGreaterThanOrEqual(2);
      for (const f of guitar.finishes) {
        // Check every reflectance channel and surface response before it reaches a shader.
        const colors = [f.body, f.edge, f.neck, f.fretboard, f.pickguard, f.hardware];
        expect(colors.every((rgb) => rgb.length === 3)).toBe(true);
        expect(
          [...colors.flat(), f.clearcoat, f.metalness, f.roughness].every((v) => Number.isFinite(v) && v >= 0 && v <= 1),
        ).toBe(true);
      }
    }
  });

  it('constructs independent, indexed silhouettes with complete attributes and tuned wire gauges', () => {
    // Compare body extents separately from headstock height and machine heads.
    const bounds = new Set<string>();
    for (const { id } of GUITARS) {
      // Verify all attribute buffers against the same vertex count.
      const mesh = buildGuitar(id),
        vertices = mesh.materials.length;
      expect(mesh.positions.length).toBe(vertices * 3);
      expect(mesh.normals.length).toBe(vertices * 3);
      expect(mesh.uvs.length).toBe(vertices * 2);
      expect(mesh.indices.length).toBeGreaterThan(3000);
      expect(mesh.indices.length % 3).toBe(0);
      expect(mesh.indices.every((v) => v < vertices)).toBe(true);
      expect(mesh.positions.every(Number.isFinite)).toBe(true);
      expect(mesh.uvs.every(Number.isFinite)).toBe(true);
      expect(mesh.materials.includes(MAT.wire)).toBe(true);
      expect(mesh.materials.every((m) => Object.values<number>(MAT).includes(m))).toBe(true);
      // Check every normal while reporting a single worst deviation per model.
      let worstError = 0;
      for (let i = 0; i < mesh.normals.length; i += 3) {
        worstError = Math.max(
          worstError,
          Math.abs(1 - Math.hypot(mesh.normals[i]!, mesh.normals[i + 1]!, mesh.normals[i + 2]!)),
        );
      }
      expect(worstError, id).toBeLessThan(0.00001);
      // Use body-only bounds so different neck lengths cannot mask reused silhouettes.
      const body = mesh.parts[0]!.outline,
        xs = body.map(([x]) => x),
        ys = body.map(([, y]) => y);
      bounds.add([Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)].map((n) => n.toFixed(2)).join(','));
      expect(mesh.strings).toHaveLength(id === 'studioBass' ? 4 : 6);
      expect(mesh.frets).toBe(id === 'studioBass' ? 20 : id === 'superCut' ? 24 : 22);
      expect(
        mesh.strings.every(
          ({ radius, to }, i) => radius > 0 && to[1] === mesh.nut && (!i || mesh.strings[i - 1]!.radius > radius),
        ),
      ).toBe(true);
    }
    expect(bounds.size).toBe(10);
  });

  it('changes only the primary voice unless a matched rig was requested and decodes on the installed core', () => {
    // A second, panned layer and bypassed amp must survive guitar-only edits.
    const patch = {
      ...stock,
      layers: [{ ...stock.layers[0]!, pan: 0.31, transpose: 2 }, stock.layers[0]!],
      bypass: { ...stock.bypass, amp: true },
    };
    const original = structuredClone(patch);
    for (const guitar of GUITARS) {
      // Confirm a voice swap keeps all unrelated sound settings.
      const changed = guitarPatch(patch, guitar);
      expect(changed).toEqual({
        ...patch,
        layers: [{ ...patch.layers[0], voice: { type: 'plucked', ...guitar.voice } }, patch.layers[1]],
      });
      expect(changed.layers[0]!.voice).toMatchObject({ pickup: guitar.voice.pickup, palmMute: guitar.voice.palmMute });
      // Check the matched rig separately against the installed core.
      const matched = guitarPatch(patch, guitar, true);
      expect(matched.bypass).toEqual({ ...patch.bypass, amp: false });
      expect(matched.shape).toMatchObject({
        ...patch.shape,
        amp: expect.any(String),
        cab: guitar.rig.cab,
        mic: guitar.rig.mic,
      });
      expect(session.sanitize(matched).layers[0]!.voice.type).toBe('plucked');
      // A core that supplies cabinet fields can accept the full set of extended amp variants.
      const extended = { ...patch, shape: { ...patch.shape, ...GUITARS[1]!.rig, amp: patch.shape.amp } };
      expect(guitarPatch(extended, guitar, true).shape).toEqual({ ...patch.shape, ...guitar.rig });
    }
    expect(patch).toEqual(original);
  });

  it('renders an audible, bounded preview without touching the open session', () => {
    // Keep a reference snapshot to detect accidental session edits.
    const before = session.projectJson();
    for (const guitar of GUITARS) {
      // Render real PCM to catch silent or non-finite voices.
      const [left, right] = renderAudition(new Core(coreModule), guitarPatch(stock, guitar, true), 24000, 120);
      const samples = left.map((n, i) => (n + right[i]!) / 2);
      expect(samples.every(Number.isFinite), guitar.id).toBe(true);
      expect(
        samples.some((n) => Math.abs(n) > 0.001),
        guitar.id,
      ).toBe(true);
      expect(Math.abs(samples.at(-1)!)).toBeLessThan(0.001);
    }
    expect(session.projectJson()).toBe(before);
  });

  it('frames the two detail stops closer than the full guitar at portrait and landscape sizes', () => {
    expect(CAMERAS.map(({ label }) => label)).toEqual(['Full body', 'Pickups', 'Headstock']);
    for (const nut of [5.62, 7.72])
      for (const aspect of [0.48, 1, 1.85]) {
        // Compare framing using the same instrument and screen dimensions.
        const full = cameraPose('full', nut, aspect),
          pickups = cameraPose('pickups', nut, aspect),
          head = cameraPose('headstock', nut, aspect);
        expect(full.span).toBeGreaterThan(Math.max(pickups.span, head.span));
        expect(Math.abs(pickups.y)).toBeLessThan(0.25);
        expect(head.y).toBeGreaterThan(nut);
        expect(full.y).toBeGreaterThan(pickups.y);
        expect(full.y).toBeLessThan(nut);
      }
  });

  it('uses only declared tokens and keeps recording colours out of the showroom', () => {
    // Read the shipped styles together with the shared design tokens.
    const folder = join(import.meta.dirname, '../src/ui/showroom');
    const tokens = ['../tokens.css', '../App.css'].map((name) => readFileSync(join(folder, name), 'utf8')).join('\n');
    for (const file of readdirSync(folder).filter((name) => /\.(css|tsx?)$/.test(name))) {
      // Scan every new source file, including the shader strings.
      const source = readFileSync(join(folder, file), 'utf8');
      expect(source, file).not.toMatch(/#[0-9a-f]{6}\b|--record\b|palette\.record\b/i);
      if (!file.endsWith('.css')) continue;
      // Allow local tokens alongside those declared by the studio.
      const known = new Set([...(tokens + source).matchAll(/(--[a-z0-9-]+)\s*:/g)].map((match) => match[1]));
      for (const [, token] of source.matchAll(/var\((--[a-z0-9-]+)/g)) expect(known.has(token), token).toBe(true);
    }
  });
});
