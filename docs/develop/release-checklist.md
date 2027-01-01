# Release checklist

What to do before Roadie is public, and before each version. Tick the boxes from the top: some steps only make sense after the ones before them. [Make a release](make-a-release.md) explains the single steps.

## 1. Before the first commit

Everything in a public repository stays public for good, even if a later commit removes it.

- [ ] Use GitHub's no-reply address. It is on GitHub under Settings, Emails, after switching on "Keep my email addresses private". It has the form `<number>+<name>@users.noreply.github.com`. In the project folder:

```
git config --local user.name "<your GitHub name>"
git config --local user.email "<the no-reply address>"
```

- [ ] On the same page, switch on "Block command line pushes that expose my email".
- [ ] Commits also show your time zone. If you do not want that, commit with `TZ=UTC git commit` in Git Bash.
- [ ] Look for private things. Put your full name and the name of your Wi-Fi into `OWN_NAMES` first, separated by a semicolon. It must exit with 0 findings:

```
node .github/scripts/nothing-private.mjs
```

- [ ] Every licence text is there: `node scripts/licences.mjs --check` must exit with 0 findings as well.
- [ ] On Windows, mark the scripts as runnable, after `git add -A`:

```
git update-index --chmod=+x start-desktop-app.sh start-web-app.sh "Start desktop app.command" "Start web app.command"
git update-index --chmod=+x .github/scripts/fetch-instruments.sh
```

- [ ] Start with a single first commit. Older copies of the project do not belong in the history.
- [ ] After committing, look through the commits as well, and who they say made them:

```
node .github/scripts/nothing-private.mjs --commits
```

## 2. A private rehearsal

- [ ] Make the repository on GitHub as **private** and push to it. Only you see it, and the workflow called Test runs. The website, CodeQL and the review of new packages wait until it is public, because GitHub offers them free of charge only then.
- [ ] Test is green on Windows, macOS and Linux. Minutes on private repositories are counted, and those on macOS ten times, so do not push every small thing.
- [ ] Read the front page as somebody who has never heard of Roadie.
- [ ] Change the visibility to **public**: Settings, General, at the bottom. From here on everybody can read the code, all commits, and the logs of what ran before.

## 3. Repository settings

They are for people with admin rights. The names are those GitHub used when this was written.

**General**

- [ ] Features: Issues on. Wikis and Projects off, unless somebody looks after them.
- [ ] Pull requests: only "Allow squash merging". "Automatically delete head branches" on.
- [ ] Releases: "Enable release immutability" on. A published version can then never be changed, only followed by a better one.

**Rules, Rulesets**, one for the default branch, enforcement Active:

- [ ] Restrict deletions. Block force pushes. Require linear history.
- [ ] Require a pull request before merging. With a single maintainer leave the number of approvals at 0, or nothing can be merged.
- [ ] Require status checks: **All tests** and **New packages**. GitHub offers them after they have run once.
- [ ] Require code scanning results: CodeQL.

A second ruleset for tags `v*` and `instruments-*`:

- [ ] Restrict creations, updates and deletions to admins, because a tag starts a release.

**Actions, General**

- [ ] Allow GitHub's own actions and `Swatinem/rust-cache@*`, and nothing else.
- [ ] Require actions to be pinned to a full-length commit SHA.
- [ ] Workflow permissions: read only. Do not let Actions create or approve pull requests.
- [ ] Require approval for the workflows of outside contributors: at least for everybody who is new here.

**Advanced Security**

- [ ] Private vulnerability reporting on. `SECURITY.md` and the issue forms lead there.
- [ ] Dependency graph, Dependabot alerts and Dependabot security updates on. The dependency review needs the first one.
- [ ] Secret scanning on, with push protection.
- [ ] CodeQL: leave "Default setup" off. [`.github/workflows/codeql.yml`](../../.github/workflows/codeql.yml) runs it, and the two exclude each other.

**Pages**

- [ ] Source: GitHub Actions.
- [ ] Enforce HTTPS on. Guitars and microphones only work on a safe page.
- [ ] Environments, `github-pages`: only the default branch may publish.

**Issues, Labels**

- [ ] Add the label `sound`. The form for missing sounds uses it. `bug` and `enhancement` are already there.

**One address for one app.** Every project under the same `<name>.github.io` shares one storage in the browser. Any other page there could read a remembered key and the songs, and could swap files the app keeps for use without internet.

- [ ] Best: give Roadie an address of its own, a custom domain or a GitHub organisation that has only this project. Otherwise publish nothing else under this name that you do not trust as much as Roadie, now or later.

## 4. Instrument packs

They are too large for the repository, so they are files of a release of their own.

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
- [ ] If the website is there already, run **Pages** again. The website may have at most 1 GB, and GitHub asks to stay below 100 GB of traffic a month. A listener who opens every sound fetches all packs once.

## 5. The website

- [ ] Start the workflow **Pages** by hand: Actions, Pages, Run workflow. From then on every change on `main` publishes the website and the browser app.
- [ ] **CodeQL** and **Audit** are green too.
- [ ] Run `node site/build.mjs --cloud`. Check the documentation directory and the separate redirect file together. Keep the redirect file outside the public directory. Inspect the rendered guide and search results for personal information.
- [ ] Check the download links and every Play link from the public website. Play must open the root of `https://getroadie.studio/` directly. Test the two old cloud paths `/play` and `/play/` without passing on a query or fragment. Hold publication if the studio is unavailable. Keep old origins accessible for export without promoting them as alternatives. Publishing Pages does not update either custom domain.
- [ ] In a disposable browser profile, create a song and immediately make another. Simulate a storage failure both before and during the first save. The first song should stay open. Tap a new song several times in a row while saving fails, and check that it still stays open. Save it as a file, make another song, restore storage and verify both songs after a reload. Open the same song in two tabs, change it in both, and delete one in the other tab: every change should still be under **Your songs**. Rename a sound of your own in one tab, change the tuning in the other and reload: there should be one sound, with the new name. Start a recording during a save to check that the new song does not replace the take.
- [ ] Before publishing or rolling back a player, test with disposable browser data at the same origin. Reopen an ordinary song and change its sound. Check that it saves in place. Repeat with a newer song format and a damaged file as the last song. Press **Next sound**, wait for autosave and reopen the player. Check that each original record and its contents are unchanged and the edit has its own entry. Keep the last compatible player available. Never clear a user's site data.
- [ ] Try the browser app at its public address: a guitar, a sound, a recording, and opening it without internet.
- [ ] The Security tab offers "Report a vulnerability". Try it with a second account, or signed out.

## 6. Every version of the app

- [ ] `main` is green, and the version in `Cargo.toml` is the new one.
- [ ] Try the desktop app with a real guitar on each system you have: play, record, save, close, open again.
- [ ] Take the pictures of the guide again, if a screen or a name has changed: `node site/tools/pictures.mjs`.
- [ ] What the README, the guide and the front page say about macOS, Linux, live sessions and real guitars is still true.
- [ ] Open a song from the version before, in both apps.
- [ ] Tag it: `git tag v0.2.0`, then `git push origin v0.2.0`. **Release** tests, builds and makes a draft. It stops when the instrument packs have not been released.
- [ ] Never add files built on your own computer. `node scripts/package.mjs` is for trying out how the download will look.
- [ ] Download each archive from the draft and check it with `gh attestation verify <file> --repo OWNER/Roadie`, replacing `OWNER` with the repository owner. Open it on a computer that has never had Rust on it.
- [ ] Rewrite the notes for people who play: what is new, what is better, what to look out for.
- [ ] Publish. Then see that "latest release" leads to it.

If a version is bad, do not delete it. Publish a better one and say so in the notes of the old one. If it is dangerous, also publish a security advisory.

## 7. Names

- [ ] Anthropic, Claude, Jamstik, Rockstar Games, Grand Theft Auto and the names of songs and artists appear only to say what Roadie works with or what a sound goes with. Where they do, the page says that none of them made or approved it.
- [ ] The README, the guide and the website say that this app is not connected with Band Industries, whose tuners are called Roadie as well.
- [ ] No logos, artwork, screenshots, music, lyrics or tabs of theirs: not in the app, on the website, in the social picture or in the release notes.
- [ ] No names of theirs in our own names: sounds, files, topics and the short description of the repository.
