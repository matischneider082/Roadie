import { exporter, importer, Settings } from '@coderline/alphatab/core';
import { describe, expect, it } from 'vitest';
import { readMidi, validateScore, MAX_SCORE_BYTES } from '../src/core/practiceImport';
import { readNotation, checkZip } from '../src/core/notationImport';

// A newly authored one-note exercise, not a transcription.
const midi = (events: number[], division = 480) => new Uint8Array([
  77,84,104,100,0,0,0,6,0,0,0,1,division >> 8, division & 255,
  77,84,114,107,0,0,0,events.length,...events,
]);
const events = [0,0xc0,25,0,0x90,64,90,0x83,0x60,0x80,64,0,0,0xff,0x2f,0];

describe('local practice import', () => {
  it('reads a MIDI note with scaled timing and an instrument category', () => {
    const score = readMidi(midi(events), 'Exercise');
    expect(score.parts[0]).toMatchObject({ category: 'guitar', notes: [{ start: 0, len: 960, key: 64, vel: 90, string: 0 }] });
    expect(score.tempo).toBe(120);
  });
  it('rejects truncated, oversized and SMPTE MIDI', () => {
    expect(() => readMidi(midi(events).slice(0,-1),'Truncated')).toThrow();
    expect(() => readMidi(new Uint8Array(MAX_SCORE_BYTES + 1),'Huge')).toThrow();
    expect(() => readMidi(midi(events, 0x8000),'SMPTE')).toThrow();
  });
  it('rejects out of bounds notes and unsupported archives', () => {
    const score = readMidi(midi(events),'Exercise');
    score.parts[0]!.notes[0]!.key = 128;
    expect(() => validateScore(score)).toThrow();
    expect(() => checkZip(new Uint8Array([80,75]))).toThrow(/archive/i);
  });
  it('round-trips an original one-note Guitar Pro 7 exercise', () => {
    const settings = new Settings();
    const original = importer.ScoreLoader.loadAlphaTex('\\title "Exercise" . 0.1.4', settings);
    const bytes = new exporter.Gp7Exporter().export(original, settings);
    const score = readNotation(bytes, 'Exercise');
    expect(score.parts[0]?.notes[0]).toMatchObject({ start: 0, key: 64 });
  });
  it('imports a locally authored one-note MusicXML exercise', () => {
    const xml = '<?xml version="1.0" encoding="UTF-8"?><score-partwise version="3.1"><part-list><score-part id="P1"><part-name>Exercise</part-name></score-part></part-list><part id="P1"><measure number="1"><attributes><divisions>1</divisions><key><fifths>0</fifths></key><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes><note><pitch><step>E</step><octave>4</octave></pitch><duration>1</duration><type>quarter</type></note></measure></part></score-partwise>';
    const score = readNotation(new TextEncoder().encode(xml),'Exercise');
    expect(score.parts[0]?.notes[0]).toMatchObject({ start: 0, key: 64 });
    expect(score.parts[0]?.notes[0]?.len).toBeGreaterThan(0);
  });
});
