# Session room pilot

Run a two-person room beside Roadie. The studio stays in its own tab with
cross-origin isolation for audio. The room opens separately at /room/.
It has a reference player, a call and a private coach. The coach receives
text only. A room is independent of Roadie's desktop MIDI sessions.

## Start without provider keys

1. Read [the independent studio setup](../studio/README.md). Use a dedicated
   HTTPS origin and restrict the OIDC client to invited testers at the provider.
   Do not start a paid API pilot with unrestricted enrollment. The existing
   studio proxy is the only trusted source of identity. Never expose the
   room container directly or put untrusted workloads on its Docker network.
2. On a Linux host with no unrelated account using group 10001, reserve a
   separate data directory and secret directory for this instance.

   ```sh
   sudo install -d -m 0700 -o 10001 -g 10001 /var/lib/roadie/room
   sudo install -d -m 0750 -o root -g 10001 /etc/roadie/room
   ```

3. Build Roadie's web app with VITE_SESSION_ROOM=1 to show links under My
   sounds and Roadie Radio. Only this public feature switch enters the build.
   Review the pinned images and settings in the studio project. From
   services/studio, validate and stage the stack.

   ```sh
   docker compose --profile room config --quiet
   docker compose --profile room build room
   docker compose --profile room run --rm --no-deps edge caddy validate --config /etc/caddy/Caddyfile
   docker compose --profile room up -d
   ```

4. Pass WebSocket upgrades through the host ingress. Disable logging of
   invitation paths, request bodies, cookies and query strings at every hop.
   Set an ingress rate limit and a 2 MB body limit on /room/ai/. Check
   anonymous /room/options returns 401, including with a forged identity
   header. Test with two accounts before using private material.

The static player works with no sign-in or API key. The call needs the
room service, OIDC and two browsers. Send Copy private invite only to
the intended musician. Sign in first and reopen the link if prompted.
There is no public room directory. One signaling worker holds up to 64
pairs in memory for at most an hour. Restarting ends active rooms. Chat
passes through the server without database storage. WebRTC peers can
learn each other's network addresses. Use your own coturn with a shared
REST secret and TURN_URL such as turns:relay.example.org:5349?transport=tcp
for separate networks. Without it, text can still work when calls fail.
The TURN secret is distinct from provider keys. Limit relay bandwidth
and allocations, restrict relay destinations and test restrictive NAT.

## Add keys privately

Use separate Roadie projects, keys and provider budgets. Verify actual API
billing and eligibility for credits in each console before enabling usage.
Do not paste keys into chat, repository files, build arguments, Actions
workflows, PRs or browser settings. No upstream key is shared with forks.

| Prompt | Where to create a key | Capability |
| --- | --- | --- |
| anthropic | [Anthropic](https://console.anthropic.com/settings/keys) | Claude coaching |
| openai | [OpenAI](https://platform.openai.com/api-keys) | Dictation, speech and optional coaching |
| google | [Google AI Studio](https://aistudio.google.com/apikey) | Gemini coaching |
| xai | [xAI](https://console.x.ai/) | Grok coaching |
| turn | Your own coturn server | Temporary relay credentials |

From the **reviewed checkout** in a private terminal on the target server,
run the following. It prompts with echo off. Press Enter to skip or keep a
previous key. Do not use a recorded terminal.

```sh
sudo python3 services/room/setup_keys.py
```

This writes root-owned files under /etc/roadie/room accessible to the
dedicated service group. The room reads them at runtime from a read-only
mount. Rotate by rerunning the prompt, checking the replacement and revoking
the old key in the provider console. To disable a provider, revoke its key
and remove its specific secret file. Keep keys out of backups and logs.
For separate instances use separate machines or isolated directories,
service identities and per-instance secret mounts. The helper targets the
default single-instance path. A production vault can populate the same
five filenames. Use deployment credentials only in protected CI environments.

## Turn on coaching deliberately

Choose tool-calling models permitted in each account. Set ANTHROPIC_MODEL,
OPENAI_MODEL, GOOGLE_MODEL and XAI_MODEL only for desired providers in the
server deployment settings. Leave any blank to omit that text provider.
An OpenAI key also enables speech if limits are positive. STT_MODEL defaults
to gpt-transcribe and TTS_MODEL to gpt-4o-mini-tts. Test model access before
inviting users. No automatic fallback sends a prompt to another provider.

Set DAILY_ACTIONS per signed-in subject and MONTHLY_ACTIONS for the whole
instance. Both default to zero. For a small trial consider 10 and 300
respectively after verifying provider budgets. Recreate the room container
when deployment settings change. Each chat request, transcription or
read-aloud attempt reserves one action, including failures. These counters
are UTC-based, survive restarts and **do not cap dollars**. Limit upstream
spend separately. Persistent usage rows contain a hashed subject or global
counter, period and count. Keep one process per instance.

Voice questions are recorded for at most 25 seconds in the UI. OpenAI
transcribes them. Review the text before sending to the selected provider.
Read aloud separately sends the answer to OpenAI. No native Claude speech
endpoint is assumed. Do not use dictation around private conversations.
The six roles use Instructor to structure an action, listening cue and
verification step. Changing role or provider clears local coaching context.
The reference track, call media and chat are never attached to AI requests.

## Before public access

- Verify two accounts, third-person rejection, explicit device permissions,
  reconnection, private invite handling, TURN, mobile Safari and Chrome.
  Test studio WASM/audio isolation and that the separate room permits frames.
- Verify rate limits, redacted logs, backups, dependency pins and image
  digests. Review data processing terms, music embed rules and update the
  public privacy guide. Keep the pilot invitation-only pending this review.
- From services/room, use Python 3.12 in a fresh environment. Install
  requirements.txt and httpx for tests. Run python -m unittest -v and
  node --test reference.test.mjs. The tests mock providers and need no keys.
- To stop AI, set either cap to zero and recreate the room service. To stop
  calls, stop the room container. No need to stop the studio database.
- Forks remain subject to the [repository license](../../LICENSE) and
  instrument licenses. This feature does not change those rights.

## Musical practice and integration references

- [Shure recording guide](https://content-files.shure.com/Pubs/introduction-to-home-recording-and-podcasting/homerecording-podcasting.pdf)
  informs the recording engineer's source placement and bleed checks.
- [EBU R128](https://tech.ebu.ch/publications/r128/) is a broadcast reference.
  The mastering role asks for the actual destination before choosing targets.
- Compare short passages at matched perceived volume. Check masking and mono
  compatibility before adding compression. Monitor through headphones in
  music mode. Network calls are for feedback, not sample-accurate performance.
- [Spotify](https://developer.spotify.com/documentation/embeds),
  [Apple Music](https://support.apple.com/guide/music-web/share-music-apdm0783785d/web)
  and [YouTube](https://developers.google.com/youtube/player_parameters)
  host the players. They may set cookies or require a subscription. A link
  opens the original when embedding is unavailable. No stream extraction,
  downloaded audio, third-party search API or recording into the mix.
