# Run an independent Roadie studio

Roadie uses the MIT licence. Read the root
LICENSE and instrument credits before distributing or hosting a build.
The free pilot uses the same code as a self-hosted instance. No billing,
central account directory or connection to a Roadie cloud API is required.

## Choose the deployment

- Local only. Build apps/web without VITE_STUDIO_SYNC. Serve the static
  build on HTTPS with the isolation headers in Caddyfile. No database,
  provider or account is required for file transfers.
- Independent host. Build with VITE_STUDIO_SYNC=1. Serve at the root of
  a dedicated HTTPS origin. Set STUDIO_ORIGIN to the exact browser origin
  (for example https://music.example.org without a trailing slash).
  Register STUDIO_ORIGIN plus /oauth2/callback at your own OIDC provider.
  Use unique client credentials, cookie secrets, data directory, project
  name and ingress port per deployment. Keep the issuer stable. No bearer
  credentials or cookies are transferred between hosts. A host operator
  can read their database, so choose a trusted host.
- Each instance is autonomous. There is no automatic federation, public
  discovery or cross-host replication. External model providers and links
  to the project website are separate from studio storage.

## Move between hosts

In My sounds, restore your old host's copy first if needed, then choose
Export studio. Move the unencrypted JSON file privately. At the new host,
use Import studio in My sounds. Review the result before using Save to
cloud. Import merges presets and replaces local MIDI input settings only.
The destination login is independent. Save songs separately and reinstall
any required instrument packs. File import and export never contact the API.

The version 1 file is the same JSON as the snapshot in GET /api/studio.
It contains version, input and sounds. The response also includes a local
profile label and revision. PUT the snapshot itself or DELETE the copy
with the current revision in If-Match. A 409 requires reopening the copy.
The API is same-origin and uses a trusted identity proxy. No remote URL
can be supplied through an imported file.

## Storage model

Keep live audio, MIDI, the local library and recording on the player's device.
The optional cloud copy contains My sounds and MIDI input configuration.
The service does not synchronize projects, MIDI mappings, recordings, model
credentials or the rest of IndexedDB. It accepts a versioned snapshot up to
2 MiB. Restoring merges sounds through Roadie's importer and applies input
settings. Local copies persist after logout. Use a separate browser profile
on shared computers. Signing in and out navigates away, so save work first.

One persistent SQLite database and one writer process serve the pilot.
Each issuer and immutable subject has its own row. The random revision changes
on save and delete. A stale tab must reread before writing. A save replaces
the one cloud copy. Export files separately for versioned backups. Before running multiple
API replicas, move to a shared transactional database with the same conditional
update. Never mount one live SQLite file across servers.

## Private staging checklist

1. Check CPU, memory, storage, I/O and current services across a representative
   CI peak on each candidate. Reserve capacity for production, backups and
   builds. Use a separate project and data directory. No changes to shared
   ingress listeners, existing databases, runner images or credentials.
2. Create a dedicated OIDC client restricted to pilot members at the provider.
   Use the callback in compose.yaml. Supply the required variables via the
   deployment secret store, including a new 32-byte cookie secret and reviewed
   image digests. Confirm the auth response user is the immutable OIDC sub,
   never a mutable display name or email. Verify that changing email leaves
   ownership intact. Block rollout if either check fails.
3. In an isolated checkout with verified packs, run
   `VITE_STUDIO_SYNC=1 npm run build --prefix apps/web`, then
   `node site/build.mjs --play apps/web/dist --instruments assets/instruments`.
   Keep this flag local to the private build. The Pages workflow publishes the
   public, account-free player on main. Mount the resulting site/dist/play directory as
   STUDIO_DIST, including the packs. Publish that build directly at the studio
   root to avoid forwarding profile cookies to the Pages origin. Keep the
   unflagged build available for rollback. Create STUDIO_DATA with mode 0700
   owned by UID 1000 on local persistent storage. Run node --test test.mjs,
   docker compose config --quiet and validate the Caddyfile with the chosen
   image. Start the isolated stack. The host ingress must terminate TLS, allow
   only the studio hostname, limit request rates and sizes, suppress cookie and
   OAuth query logging, and pass traffic to 127.0.0.1:18340 on the same host.
   Never expose the API directly. In a private backup environment, use
   `sqlite3 /data/studio.sqlite ".backup /backup/studio.sqlite"` with a fresh
   destination on encrypted storage. Copying the live database alone can lose
   recent saves in the write-ahead log. Rehearse a restore in a fresh directory
   and check `PRAGMA integrity_check` before accepting real profiles.
4. Test two accounts and two tabs. Anonymous and forged identity headers must
   fail. Verify sign-out, stale writes, deletion, database restart and no
   service worker caching of API responses. Verify clean-browser isolation,
   MIDI, WASM, pack range requests, offline reopening and audio while saving.
   Complete the web typecheck, build and tests. Update the local-only privacy
   language before inviting users.
5. For the project-operated instance only, keep Pages at its original address during the export window. Save songs and
   My sounds as files from the old browser origin and test reimport. Verify
   ownership of both domains and record the current hosting and DNS settings.
   After publishing, check HTTPS, the guide on getroadie.cloud and the player
   on getroadie.studio. Roll back the studio independently by
   serving the last static release, disabling sync and retaining the data.

## Optional batch capacity

capacity.mjs calculates a desired number of concurrent offline jobs per host.
It does not launch containers. Start with cap zero. After measuring, allow
one export worker on a suitable host, enforce 1 CPU and 1536 MiB per job,
and queue at most one active job per profile. Use a central leasing queue
with expiring leases, unique job IDs and per-owner result checks. Assign
demand once across hosts. Drain excess workers after jobs finish. Set cap
zero to return all batch capacity without stopping accounts. The 4 GiB free
reserve and 40% / 75% CPU reserves are trial inputs, not measured capacity.
