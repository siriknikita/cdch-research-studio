# ADR 0006: Offline-first, local-only processing

**Status:** accepted (2026-11-18)

**Context.** The Workbench needs CDNs to start. Research images may be unpublished or
sensitive. Demonstrations happen during meetings with unreliable networks.

**Decision.** The Studio has no network code at all: no telemetry, analytics, update
checks, remote computation or accounts. Images are processed in memory on the local
machine; exports go only where the user chooses. Preferences contain no image paths.

**Alternatives considered.** Optional cloud processing (unnecessary: CDCH takes
milliseconds locally); automatic update checks (would contact a server without consent).

**Rationale.** Availability (works during network or hosting outages), privacy, and
reproducibility (the result cannot depend on a remote service version).

**Consequences.** Updates are manual. A future update check must be opt-in and documented.

**Verification.** No networking crate in `cargo tree`; the packaged app runs its
end-to-end self-test and full GUI under a sandbox that denies network access (docs/TESTING.md).
