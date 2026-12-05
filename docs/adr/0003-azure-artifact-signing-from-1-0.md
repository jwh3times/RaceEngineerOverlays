# reo is signed with Azure Artifact Signing, from 1.0

reo 1.0 is the first signed release. It is signed with Azure Artifact Signing, under the
maintainer's validated legal name as an individual (the Basic plan). The 0.x releases before it
ship unsigned, in public: an **alpha** on the `0.1.x` line, then a **beta** from `0.2.0` (see
`GLOSSARY.md`, Releases). The route's last slice before 1.0 creates the Azure account and turns
signing on. Every release built from then on is signed once, inside `vpk pack`, and 1.0 is
promoted from one of those builds. A release is never re-signed at promotion, because Velopack
has already recorded its files' hashes in the update feed. Decided in
[Which code-signing route does reo use, and when does signing start?](https://github.com/jwh3times/RaceEngineerOverlays/issues/49),
from the findings in `docs/research/installer-updates-signing.md`.

## Considered options

- **SignPath Foundation (free for open source).**
  - Every signing request waits on a manual approval, so each release would hold for the
    maintainer.
  - Users would see "SignPath Foundation" as the publisher, not the maintainer.
  - Velopack signs at several points inside `vpk pack`, and nobody has documented it working with
    SignPath's upload-and-return flow.
- **A CA certificate** (about €69 to US$970 a year). Signing in CI needs a paid cloud HSM on top of
  the certificate, and since 2026-03-01 a certificate lasts at most 460 days.
- **Signing from the first public release.** SmartScreen warns about a new app on any route until
  reputation builds, so signing the 0.x releases would mostly buy the absence of the unsigned
  "Windows protected your PC" prompt, at US$9.99 a month from the first alpha. The maintainer chose
  to take on that cost with 1.0, the official release.

## Consequences

- **Reputation is tied to the identity.** SmartScreen reputation follows the signing identity, not
  the short-lived certificates. Changing route later starts it again from nothing, so reopen this
  only for a reason weighty enough to pay that.
- **The 0.x releases explain the unsigned download.** Every promoted 0.x release's notes and the
  README's install section say three things:
  - SmartScreen asks for "More info → Run anyway";
  - Smart App Control, where it is on, blocks reo;
  - `SHA256SUMS.txt` verifies the download.
- **Only the release workflow can sign.**
  - The OIDC federated credential trusts only a GitHub environment named `signing`, used only by
    `release.yml`'s `package` job.
  - The endpoint, account and profile names are repository variables, not secrets.
- **Signing fails closed.**
  - A failed signing step uploads nothing; there is no unsigned fallback.
  - Before upload, every `.exe` is checked with `Get-AuthenticodeSignature`: the status is
    `Valid`, the signer is the validated name, and the file is timestamped.
- **The identity validation expires.** Signing stops if it lapses. A `ready-for-human` follow-up
  with a `Due` date 60 days before expiry tracks each renewal.
- **The certificate names a person.** It shows the maintainer's legal name and city, state and
  country, not "Race Engineer Overlays"; an individual can't set a custom name on it.
