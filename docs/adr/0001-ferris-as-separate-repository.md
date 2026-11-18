# ADR 0001: Ferris is a separate repository; the Studio is one of its consumers

**Status:** accepted (2026-11-18)

**Context.** The CDCH algorithm had a verified Rust implementation (Ferris) and a
browser-based research tool (the Workbench) with its own JavaScript copy of the algorithm.
A native application was needed.

**Problem.** If the application owned or copied the algorithm, research results would
depend on which program produced them, and fixes would have to be repeated.

**Decision.** Ferris stays an independent repository and library (`ferris-cdch`). The
Studio is a separate repository that depends on it through Cargo. Dependency direction:
Studio → Ferris, never the reverse. The Studio contains no CDCH arithmetic; it only
computes differences between Ferris results.

**Alternatives considered.** One repository with library and application (tighter
coupling, mixed release cycles); copying `cdch-core` into the application (duplication);
calling the Ferris CLI as a subprocess (extra packaging, serialization, slower).

**Rationale.** One canonical implementation serves every project; the application can
evolve quickly without touching verified code.

**Consequences.** The Studio must pin and update Ferris deliberately (ADR 0004). Ferris
features needed by the application (RGBA policies, centroid, counts) were added to Ferris,
tested there against the oracle, and released as v0.2.0.

**Risks and trade-offs.** Cross-repository changes need two commits and a tag. Accepted.
