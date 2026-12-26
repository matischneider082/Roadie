# Private studio pilot

Keep live audio, MIDI, the local library and recording on the player's device.
The optional cloud copy contains My sounds and MIDI input configuration.
The service does not synchronize projects, MIDI mappings, recordings, model
credentials or the rest of IndexedDB. It accepts a versioned snapshot up to
2 MiB. Restoring merges sounds through Roadie's importer and applies input
settings. Local copies persist after logout. Use a separate browser profile
on shared computers. Signing in and out navigates away, so save work first.

One persistent SQLite database and one writer process serve the pilot.
Each issuer and immutable subject has its own row. The random revision changes
on save and delete. A stale tab must reread before writing. This is manual
backup and restore, not automatic background sync. Before running multiple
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
3. Build the PR website and packs using the Pages workflow with VITE_STUDIO_SYNC=1
   for the studio build only. Mount the resulting site/dist/play directory as
   STUDIO_DIST, including the packs. Publish that build directly at the studio
   root to avoid forwarding profile cookies to the Pages origin. Keep the
   unflagged build available for rollback. Create STUDIO_DATA with mode 0700
   owned by UID 1000 on local persistent storage. Run node --test test.mjs,
   docker compose config --quiet and validate the Caddyfile with the chosen
   image. Start the isolated stack. The host ingress must terminate TLS, allow
   only the studio hostname, limit request rates and sizes, suppress cookie and
   OAuth query logging, and pass traffic to 127.0.0.1:18340 on the same host.
   Never expose the API directly. Encrypt backups made with SQLite online backup
   and restore to a fresh directory before accepting real profiles.
4. Test two accounts and two tabs. Anonymous and forged identity headers must
   fail. Verify sign-out, stale writes, deletion, database restart and no
   service worker caching of API responses. Verify clean-browser isolation,
   MIDI, WASM, pack range requests, offline reopening and audio while saving.
   Complete the web typecheck, build and tests. Update the local-only privacy
   language before inviting users.
5. Keep Pages at its original address during the export window. Save songs and
   My sounds as files from the old browser origin and test reimport. Verify
   ownership of getroadie.cloud, configure the repository Pages custom domain,
   then set its DNS per GitHub's instructions. Check valid HTTPS and links on
   both domains before merging #9. Roll back the studio independently by
   serving the last static release, disabling sync and retaining the data.
   Record the prior Pages setting and DNS before any cutover.

## Optional batch capacity

capacity.mjs calculates a desired number of concurrent offline jobs per host.
It does not launch containers. Start with cap zero. After measuring, allow
one export worker on a suitable host, enforce 1 CPU and 1536 MiB per job,
and queue at most one active job per profile. Use a central leasing queue
with expiring leases, unique job IDs and per-owner result checks. Assign
demand once across hosts. Drain excess workers after jobs finish. Set cap
zero to return all batch capacity without stopping accounts. The 4 GiB free
reserve and 40% / 75% CPU reserves are trial inputs, not measured capacity.
