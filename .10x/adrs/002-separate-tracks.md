# ADR-002: Separate tracks are rendered one at a time on the whole song's blocks

**Status:** Accepted
**Date:** 2026-12-30
**Feature:** arrange-a-song

## Context

Files for each track are only useful if they line up and add up to the mix. Rendering a song that holds only one track misses by a wide margin (left over: -7 dBFS at worst in a measurement), because block boundaries come from the notes of all tracks and the shared reverb's drift depends on when it woke up. Today's WAV writer also scales every file by its own peak.

## Decision

Render one pass for each track with every track's notes loaded, so that blocks are cut as in the mix, but sound only the wanted track. Tie the reverb's drift to the frame number. Leave out the click and the limiter. Write 24-bit files with one gain for all of them.

## Alternatives considered

| Alternative | For | Against | Why not |
|---|---|---|---|
| Solo each track through today's render | No engine change | Renders every silent track in full, keeps the limiter, does not add up | Slow and wrong |
| Dry tracks and one file for the reverb | Also adds up | A muted part leaves its reverb behind | Surprising |
| 32-bit float without scaling | Never clips | Not tried in the programs beginners use | An untested format could fail for the people it is for |

## Consequences

**Better:** the files match what is heard in Roadie. Only one track is in memory at a time.
**Worse:** a few minutes for a long, full song, so progress and Cancel are needed. A set that would clip is rendered a second time.
**Risks:** whoever changes how blocks are cut in the live path must change the offline one too. A test compares the sum with the mix.

## Dependencies

Depends on the engine giving the same result for the same input, which `rh-engine/tests/offline.rs` checks.
