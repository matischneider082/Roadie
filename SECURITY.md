# Security

## Tell us about a problem

Please do not open an issue for a security problem, because everybody can read issues.

Instead, [report it privately](https://github.com/matischneider082/Roadie/security/advisories/new). You find
the same form on GitHub under Security, Advisories, Report a vulnerability. You need a GitHub account.

It helps to say:

- what somebody could do with it, and to whom,
- the steps, or a file that shows it,
- your system, and the version of Roadie or the address of the page.

Take out your own keys, invitation links to live sessions, and anything else that is private.

This is a small project made in spare time. There is no reward and no promised time to answer. If the
problem is real, it gets fixed, and the fix names you if you like. Please give us the chance to publish a
fixed version before you write about it.

## Versions that get fixes

| Version | Fixes |
|---|---|
| The latest release | yes |
| The browser app on the website | yes, it is always the latest |
| Older releases | no, please update |

## What counts

Roadie opens things that other people made. These must never do more than make music:

- **Files from strangers:** songs (`.roadie.json`), sounds and instrument packs (`.rhpack`). A file must not
  read or change other files, run programs, or make the app unusable.
- **Live sessions:** somebody without the invitation gets in, a guest does more than the host allowed, or a
  guest reaches anything beyond the open song.
- **The link to AI apps:** another user, another computer or a web page reaches it, or it works while it is
  switched off.
- **Keys for language models:** a key ends up in a song, a sound, a log, an error message, or at any other
  address than the service it belongs to.
- **Language models:** an answer from a model does anything other than describe a sound.
- **The browser app and the website:** scripts from elsewhere run in them.
- **Downloads:** a release has something in it that was not built from this repository.

## What does not count

- Somebody who already uses your account on your computer can do whatever you can, and that includes reading
  the keys your system keeps for you.
- A key you let the browser app remember is kept in the browser's storage without a password, where everybody who
  uses that browser can find it. The switch is off unless you turn it on, and on an address that other people's
  pages may share, such as `github.io`, it is not offered at all. For regular use, prefer the desktop app.
- Live sessions over the same Wi-Fi are not encrypted. The app says so.
- Warnings that the programs are not signed. They are not signed with a paid certificate.

## Check a download

Every file of a release is built by GitHub from this repository, and GitHub signs a statement that says so.
With [GitHub's command-line tool](https://cli.github.com):

```
gh attestation verify <file> --repo matischneider082/Roadie
```

`SHA256SUMS`, next to the files, has their checksums.
