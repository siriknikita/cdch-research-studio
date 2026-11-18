# ADR 0004: Ferris as a pinned Git dependency, with local source replacement until publication

**Status:** accepted (2026-11-18). Update the same day: Ferris was published as the public
repository `github.com/siriknikita/ferris-cdch` with tag `v0.2.0`; the local override is
no longer needed and remains only for unreleased Ferris tags.

**Context.** Ferris is not on crates.io, and at decision time its remote was private and
publishing the new tag required the owner's authorization.

**Problem.** The Studio must declare a real, reproducible dependency on Ferris that works
from a clean checkout, without hidden relative paths, before and after the tag is published.

**Decision.** `Cargo.toml` declares `ferris-cdch = { git = "<Ferris remote>", tag = "v0.2.0" }`;
the committed `Cargo.lock` pins commit `d597002…` (or the final tag commit). Until the tag is
pushed, `scripts/use-local-ferris.sh` writes an **untracked** `.cargo/config.toml` that
uses Cargo *source replacement* to fetch the same URL + tag from a local Git repository.
`scripts/update-ferris-lock.sh` bootstraps the lock entry from a local tag, then rewrites
the source URL to the canonical remote (the commit hash is unchanged).

**Alternatives considered.** Path dependency (hides the dependency, breaks clean checkouts);
`[patch]` in a config file (still fetches the original remote, which fails); `file://` URL in
the manifest (machine-specific, reveals local paths); vendoring (duplicates Ferris);
publishing (not authorized).

**Rationale.** The committed files describe exactly the published end state; the local
override is explicit, scripted and git-ignored. Cargo verifies the commit hash.

**Consequences.** Clean checkouts need either the published tag or a local Ferris clone
with the tag (tested; docs/IMPLEMENTATION_REPORT.md). CI needs the tag on the remote and a
read token.

**Risks and trade-offs.** If someone moved the tag, Cargo would refuse the mismatched
commit rather than build silently.
