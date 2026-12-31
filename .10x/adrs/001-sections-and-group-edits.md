# ADR-001: Sections are marks in time, and group edits are single actions

**Status:** Accepted
**Date:** 2026-12-30
**Feature:** arrange-a-song

## Context

Roadie stays notes only and should be the easiest place to arrange a whole song. Every edit works on one block today, there is no clipboard, and a song does not know where its chorus is. Regions on a track never overlap, one Action is one Undo step, and both apps must stay free of musical logic. Older builds drop fields they do not know and refuse higher version numbers.

## Decision

1. New Actions take a chosen set (`Chosen`): some regions, or one section. The session carries each out as one step.
2. The clipboard holds content and lives in the session.
3. A section is a point with a name in `Project.sections`. A command on a section acts on a slice of time across all tracks and makes or closes room.
4. `PROJECT_VERSION` stays 1 and `sections` has a default.
5. New Actions are for the host only in live sessions.

## Alternatives considered

| Alternative | For | Against | Why not |
|---|---|---|---|
| A batch of existing Actions | No new edit code | Moving one block cuts into the next before that has moved | Loses notes |
| A section as a list of blocks | Simple | A drum block through the whole song is copied whole or not at all | Wrong in the commonest case |
| Sections with a start and an end | Can express gaps | Overlaps, gaps and nesting each need rules and handles | More to learn |
| Clipboard as ids in each app | Small | Ids are gone after Cut | Cut and Paste would not work |
| Song version 2 when sections are used | Older builds never lose marks | Older builds refuse the song, and the browser app can then overwrite it | Risks the music to protect the labels |

## Consequences

**Better:** repeating a chorus is a few taps, both apps behave alike, and other edits can use `Chosen` later.
**Worse:** saving in an older build drops the marks. Two landing rules (blocks replace, sections make room) have to be explained on the button.
**Risks:** cutting looped blocks with ringing notes is intricate, so it is covered by random tests. The screens are written twice.

## Dependencies

Depends on `regions.rs` for cutting and on snapshots for Undo. Limits later work on automation and tempo changes, which will also have to move with time.
