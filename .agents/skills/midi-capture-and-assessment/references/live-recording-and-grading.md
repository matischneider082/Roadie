# Live MIDI Recording & Performance Grading Reference

## 1. Live MIDI Recorder State & Handlers

```ts
export function finalizeHeldNotes(
  activeNotes: Map<number, { id: string; pitch: number; startBeat: number }>,
  currentBeatVal: number,
): MusicalNote[] {
  const closed: MusicalNote[] = Array.from(activeNotes.values()).map((n) => ({
    id: n.id,
    pitch: n.pitch,
    velocity: 90,
    startBeat: n.startBeat,
    durationBeats: Math.max(0.25, Math.round((currentBeatVal - n.startBeat) * 100) / 100),
  }))
  activeNotes.clear()
  return closed
}
```

### Count-In Timer with Metronome Click
```ts
const startRecordWithCountIn = () => {
  const [numerator = 4, denominator = 4] = timeSignature
  const beatsPerBar = (numerator * 4) / denominator
  if (!countInEnabled) {
    beginRecordingNow()
    return
  }
  setIsCountIn(true)
  let remaining = beatsPerBar
  setCountInBeat(remaining)
  playMetronomeClick(true) // Downbeat click on beat 1 of count-in

  const intervalMs = (60 / bpm) * 1000
  countInTimerRef.current = setInterval(() => {
    remaining -= 1
    if (remaining > 0) {
      setCountInBeat(remaining)
      playMetronomeClick(false)
    } else {
      clearInterval(countInTimerRef.current!)
      countInTimerRef.current = null
      setIsCountIn(false)
      beginRecordingNow()
    }
  }, intervalMs)
}
```

---

## 2. Deterministic Document vs. Reference Comparison

When grading a recorded `MusicalClip` against a `targetClip` with tolerance:

```ts
export type ReferenceComparisonOptions = {
  timingToleranceBeats?: number
  ignoreVelocity?: boolean
  ignoreNoteOrder?: boolean
}

export function scoreAgainstReferenceClip(
  actualNotes: MusicalNote[],
  targetNotes: MusicalNote[],
  options?: ReferenceComparisonOptions,
): { passed: boolean; score: number; matchedNoteIds: string[]; feedback: string } {
  if (targetNotes.length === 0) {
    return { passed: true, score: 1, matchedNoteIds: [], feedback: 'No target notes required.' }
  }

  const tolerance = options?.timingToleranceBeats ?? 0.25
  const usedActualIds = new Set<string>()
  const matchedNoteIds: string[] = []

  for (const target of targetNotes) {
    const candidate = actualNotes.find(
      (actual) =>
        !usedActualIds.has(actual.id) &&
        actual.pitch === target.pitch &&
        Math.abs(actual.startBeat - target.startBeat) <= tolerance,
    )
    if (candidate) {
      usedActualIds.add(candidate.id)
      matchedNoteIds.push(target.id)
    }
  }

  const score = matchedNoteIds.length / targetNotes.length
  const passed = score === 1
  return {
    passed,
    score,
    matchedNoteIds,
    feedback: passed
      ? 'All target notes matched in pitch and timing!'
      : `Matched ${matchedNoteIds.length} of ${targetNotes.length} target notes.`,
  }
}
```
