# ADR 0008: Testing and reproducibility strategy

**Status:** accepted (2026-11-18)

**Decision.**
- Pure logic (`image-diff`, `studio-core`) is tested headless with generated images only;
  no image of unknown licence is used in tests.
- The real interface is tested with Slint's testing backend: an inline executor and
  scripted dialogs make runs deterministic; elements are found by accessibility labels,
  which also checks that they are labelled.
- The release binary has a `--self-test` mode (no window), usable in CI and by users.
- Visual output is checked with `--screenshot` (real renderer).
- Equivalence with the Workbench is checked by running the Workbench's own JavaScript
  (`scripts/crosscheck_workbench.mjs`).
- Every export carries provenance (application and Ferris versions and commits, parameters,
  input hashes).
- Timing is measured by a separate example (`pipeline_bench`), never asserted in tests.

**Alternatives considered.** Pixel-comparison GUI tests (brittle across renderers and fonts);
end-to-end tests through OS automation (platform-specific, flaky).

**Consequences.** Native dialogs, pointer hover and screen readers need manual checks
(docs/TESTING.md).
