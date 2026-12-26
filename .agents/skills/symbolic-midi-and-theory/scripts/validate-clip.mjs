#!/usr/bin/env node
/*
Copyright 2026 Google LLC

Licensed under the Apache License, Version 2.0 (the "License");
you may not use this file except in compliance with the License.
You may obtain a copy of the License at

    https://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software
distributed under the License is distributed on an "AS IS" BASIS,
WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
See the License for the specific language governing permissions and
limitations under the License.
*/

/**
 * Black-box validator for MusicalClip and AgentRevision JSON payloads.
 * Usage:
 *   node validate-clip.mjs --help
 *   node validate-clip.mjs path/to/clip.json
 *   cat clip.json | node validate-clip.mjs -
 */

import fs from 'node:fs'

const MIN_MIDI_PITCH = 0
const MAX_MIDI_PITCH = 127
const MIN_MIDI_VELOCITY = 1
const MAX_MIDI_VELOCITY = 127
const MIN_MIDI_CHANNEL = 0
const MAX_MIDI_CHANNEL = 15
const MIN_BPM = 20
const MAX_BPM = 300
const MAX_NOTE_COUNT = 4096
const MAX_CLIP_BEATS = 1024

function printHelp() {
  console.log(`Usage: validate-clip.mjs <file.json | ->

Validates a MusicalClip JSON object (or an AgentRevision containing { revisedClip }).

Options:
  -h, --help    Show this help message and exit

Exit codes:
  0   Valid MusicalClip
  1   Validation errors found or invalid JSON`)
}

const args = process.argv.slice(2)
if (args.length === 0 || args.includes('-h') || args.includes('--help')) {
  printHelp()
  process.exit(0)
}

const inputPath = args[0]
let raw = ''
try {
  raw = inputPath === '-' ? fs.readFileSync(0, 'utf8') : fs.readFileSync(inputPath, 'utf8')
} catch (err) {
  console.error(`Error reading input: ${err.message}`)
  process.exit(1)
}

let parsed
try {
  parsed = JSON.parse(raw)
} catch (err) {
  console.error(`Invalid JSON: ${err.message}`)
  process.exit(1)
}

const clip = parsed?.revisedClip ?? parsed?.clip ?? parsed
const issues = []

const isFiniteNumber = (v) => typeof v === 'number' && Number.isFinite(v)

if (!clip || typeof clip !== 'object') {
  issues.push({ path: 'root', message: 'Input must be a MusicalClip object.' })
} else {
  if (!clip.id || typeof clip.id !== 'string') {
    issues.push({ path: 'id', message: 'Clip id is required.' })
  }
  if (!clip.name || typeof clip.name !== 'string') {
    issues.push({ path: 'name', message: 'Clip name is required.' })
  }
  if (!Number.isInteger(clip.bpm) || clip.bpm < MIN_BPM || clip.bpm > MAX_BPM) {
    issues.push({ path: 'bpm', message: `BPM must be an integer from ${MIN_BPM} to ${MAX_BPM}.` })
  }
  if (
    !Array.isArray(clip.timeSignature) ||
    clip.timeSignature.length !== 2 ||
    !Number.isInteger(clip.timeSignature[0]) ||
    clip.timeSignature[0] <= 0 ||
    !Number.isInteger(clip.timeSignature[1]) ||
    clip.timeSignature[1] <= 0
  ) {
    issues.push({
      path: 'timeSignature',
      message: 'timeSignature must be [beatsPerBar, beatUnit] with positive integers.',
    })
  }
  if (!Array.isArray(clip.notes)) {
    issues.push({ path: 'notes', message: 'notes must be an array.' })
  } else {
    if (clip.notes.length > MAX_NOTE_COUNT) {
      issues.push({ path: 'notes', message: `Clip cannot exceed ${MAX_NOTE_COUNT} notes.` })
    }
    let maxBeat = 0
    clip.notes.forEach((note, index) => {
      const p = `notes[${index}]`
      if (!note || typeof note !== 'object' || Array.isArray(note)) {
        issues.push({ path: p, message: 'Note must be an object.' })
        return
      }
      if (!note.id || typeof note.id !== 'string') {
        issues.push({ path: `${p}.id`, message: 'Note id is required.' })
      }
      if (!Number.isInteger(note.pitch) || note.pitch < MIN_MIDI_PITCH || note.pitch > MAX_MIDI_PITCH) {
        issues.push({ path: `${p}.pitch`, message: 'Pitch must be an integer 0..127.' })
      }
      if (
        !Number.isInteger(note.velocity) ||
        note.velocity < MIN_MIDI_VELOCITY ||
        note.velocity > MAX_MIDI_VELOCITY
      ) {
        issues.push({ path: `${p}.velocity`, message: 'Velocity must be an integer 1..127.' })
      }
      if (
        note.channel !== undefined &&
        (!Number.isInteger(note.channel) ||
          note.channel < MIN_MIDI_CHANNEL ||
          note.channel > MAX_MIDI_CHANNEL)
      ) {
        issues.push({ path: `${p}.channel`, message: 'Channel must be an integer 0..15.' })
      }
      if (!isFiniteNumber(note.startBeat) || note.startBeat < 0) {
        issues.push({ path: `${p}.startBeat`, message: 'startBeat must be >= 0.' })
      }
      if (!isFiniteNumber(note.durationBeats) || note.durationBeats <= 0) {
        issues.push({ path: `${p}.durationBeats`, message: 'durationBeats must be > 0.' })
      }
      if (isFiniteNumber(note.startBeat) && isFiniteNumber(note.durationBeats)) {
        maxBeat = Math.max(maxBeat, note.startBeat + note.durationBeats)
      }
    })
    if (maxBeat > MAX_CLIP_BEATS) {
      issues.push({ path: 'notes', message: `Clip length (${maxBeat} beats) exceeds ${MAX_CLIP_BEATS}.` })
    }
  }
}

if (issues.length > 0) {
  console.error(JSON.stringify({ valid: false, issues }, null, 2))
  process.exit(1)
}

const lengthBeats = clip.notes.reduce((m, n) => Math.max(m, n.startBeat + n.durationBeats), 0)
console.log(
  JSON.stringify(
    {
      valid: true,
      id: clip.id,
      name: clip.name,
      bpm: clip.bpm,
      timeSignature: clip.timeSignature,
      noteCount: clip.notes.length,
      lengthBeats,
    },
    null,
    2,
  ),
)
