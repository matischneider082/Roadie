# Release checklist

What to tick off before a version of Roadie goes out, and what has to be true of the places where it is published. [Make a release](make-a-release.md) explains the single steps.

## Every version of the app

- [ ] `main` is green, **CodeQL** and **Audit** too, and the version in `Cargo.toml` is the new one.
- [ ] Try the desktop app with a real guitar on each system you have: play, record, save, close, open again.
- [ ] Open a song from the version before, in both apps.
- [ ] Take the pictures of the guide again, if a screen or a name has changed: `node site/tools/pictures.mjs`.
- [ ] What the README, the guide and the front page say about macOS, Linux, live sessions and real guitars is still true.
- [ ] Tag it: `git tag v0.2.0`, then `git push origin v0.2.0`. **Release** tests, builds and makes a draft. It stops when the instrument packs have not been released.
- [ ] Never add files built on your own computer. `node scripts/package.mjs` is for trying out how the download will look.
- [ ] Download each archive from the draft and check it with `gh attestation verify <file> --repo OWNER/Roadie`, replacing `OWNER` with the repository owner. Open it on a computer that has never had Rust on it.
- [ ] Rewrite the notes for people who play: what is new, what is better, what to look out for.
- [ ] Publish. Then see that "latest release" leads to it.
- [ ] Bring the website up to this version: the links to the three files with their sizes, and the marks under everything that the download does not have. [After it is published](make-a-release.md#after-it-is-published) says where they stand.

If a version is bad, do not delete it. Publish a better one and say so in the notes of the old one. If it is dangerous, also publish a security advisory.

## Instrument packs

They are too large for the repository, so they are files of a release of their own. This part is for a version with new or changed recordings.

- [ ] Every recipe has a licence from the person who made the recording: CC0, public domain or CC BY. Where that is not certain, ask, and keep the answer.
- [ ] Build all packs, check them with `rh-pack check`, and write the catalogue and the credits with `rh-pack list`.
- [ ] Read `assets/instruments/CREDITS.md`. Every CC BY recording needs its author, a link, the licence with a link, and the note that it was changed. The app shows the same list.
- [ ] Write the list that the workflows check the packs against:

```
node scripts/instrument-sums.mjs instruments-2
node scripts/verify-instruments.mjs
```

- [ ] Use an unused tag in both commands. Keep the new manifest, catalogue and credits together for review. Wait for the packs to be available before merging them.
- [ ] Make the release with all packs. **Not as the latest release**, or people who want the app land there:

```
gh release create instruments-2 assets/instruments/*.rhpack assets/instruments/CREDITS.md assets/instruments/SHA256SUMS --latest=false --title "Recorded instruments 2" --notes-file assets/instruments/CREDITS.md
```

- [ ] New or changed packs get a new number. Packs of an older app stay where they are.
- [ ] Run **Pages** again. The website may have at most 1 GB, and GitHub asks to stay below 100 GB of traffic a month. A listener who opens every sound fetches all packs once.

## The website

Every change on `main` starts the workflow **Pages**, which publishes the website and the browser app there. It does not update getroadie.cloud or getroadie.studio. They have deployments of their own, and these points are for them.

- [ ] Run `node site/build.mjs --cloud`. Check the documentation directory and the separate redirect file together, and keep the redirect file outside the public directory.
- [ ] Look for personal information in the rendered guide and in the search results.
- [ ] Check the download links from the public website, and run the `git clone` of [Build from source](build-from-source.md) as it stands there.
- [ ] Check every Play link. It must open the root of `https://getroadie.studio/` directly. Hold publication if the studio is unavailable.
- [ ] Test the two old cloud paths `/play` and `/play/`. They must not pass on a query or fragment.
- [ ] Keep old origins accessible for export, without promoting them as alternatives.
- [ ] In a disposable browser profile, create a song and immediately make another. Simulate a storage failure both before and during the first save. The first song should stay open. Restore storage, retry and verify both songs after a reload.
- [ ] Start a recording during a save, and check that the new song does not replace the take.
- [ ] Before publishing or rolling back a player, test with disposable browser data at the same origin. Reopen an ordinary song, change its sound and check that it saves in place. Repeat with a newer song format and with a damaged file as the last song: press **Next sound**, wait for autosave and reopen the player. Each original record and its contents have to be unchanged, and the edit has to have an entry of its own.
- [ ] Keep the last compatible player available. Never clear a user's site data.
- [ ] Try the browser app at its public address: a guitar, a sound, a recording, and opening it without internet.
- [ ] Choose a sound there whose recording is published, such as **Skyline Grand**, and wait until it has loaded. The line under its name must not speak of a stand-in.

## Names

- [ ] Anthropic, Claude, Jamstik, Rockstar Games, Grand Theft Auto and the names of songs and artists appear only to say what Roadie works with or what a sound goes with. Where they do, the page says that none of them made or approved it.
- [ ] The README, the guide and the website say that this app is not connected with Band Industries, whose tuners are called Roadie as well.
- [ ] No logos, artwork, screenshots, music, lyrics or tabs of theirs: not in the app, on the website, in the social picture or in the release notes.
- [ ] No names of theirs in our own names: sounds, files, topics and the short description of the repository.

## Repository settings

These have to stay as they are. Only people with admin rights can see or change them. The names are those GitHub used when this was written.

**General**

- Features: Issues on. Wikis and Projects off, unless somebody looks after them.
- Pull requests: only "Allow squash merging". "Automatically delete head branches" on.
- Releases: "Enable release immutability" on. A published version can then never be changed, only followed by a better one.

**Rules, Rulesets**, one for the default branch, enforcement Active:

- Restrict deletions. Block force pushes. Require linear history.
- Require a pull request before merging. With a single maintainer leave the number of approvals at 0, or nothing can be merged.
- Require status checks: **All tests** and **New packages**. GitHub offers them after they have run once.
- Require code scanning results: CodeQL.

A second ruleset for tags `v*` and `instruments-*`:

- Restrict creations, updates and deletions to admins, because a tag starts a release.

**Actions, General**

- Allow GitHub's own actions and `Swatinem/rust-cache@*`, and nothing else.
- Require actions to be pinned to a full-length commit SHA.
- Workflow permissions: read only. Do not let Actions create or approve pull requests.
- Require approval for the workflows of outside contributors: at least for everybody who is new here.

**Advanced Security**

- Private vulnerability reporting on. `SECURITY.md` and the issue forms lead there. The Security tab then offers "Report a vulnerability". Look at it with a second account, or signed out.
- Dependency graph, Dependabot alerts and Dependabot security updates on. The dependency review needs the first one.
- Secret scanning on, with push protection.
- CodeQL: "Default setup" off. [`.github/workflows/codeql.yml`](../../.github/workflows/codeql.yml) runs it, and the two exclude each other.

**Pages**

- Source: GitHub Actions.
- Enforce HTTPS on. Guitars and microphones only work on a safe page.
- Environments, `github-pages`: only the default branch may publish.

**Issues, Labels**

- The label `sound` is there, because the form for missing sounds uses it. `bug` and `enhancement` come with GitHub.

**One address for one app.** Every project under the same `<name>.github.io` shares one storage in the browser. Any other page there could read a remembered key and the songs, and could swap files the app keeps for use without internet. So the player has an address of its own. Publish nothing under the name of the repository's account that you do not trust as much as Roadie, now or later.
