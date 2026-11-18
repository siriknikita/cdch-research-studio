# ADR 0002: Native desktop application rather than a browser / WebAssembly application

**Status:** accepted (2026-11-18)

**Context.** The Workbench is an HTML page that loads PyScript, Pyodide, NumPy, Pillow and
Chart.js from public CDNs at start-up and computes CDCH with JavaScript.

**Problem.** The research tool must work without a network, be fast on large images, and
use the verified implementation.

**Decision.** Build a native Rust application that links Ferris directly.

**Alternatives considered.**
- *Compile Ferris to WebAssembly and keep an HTML interface:* exact results are possible
  (Ferris has no libm dependency in the CDCH path), but the page still needs a browser,
  local file handling is restricted, and the Python screen would have to be rewritten
  anyway. Hosting adds an availability dependency.
- *Keep the Workbench and add a local server:* adds a server to install and run.
- *Electron/Tauri with a web UI:* larger runtime (Electron), or a WebView dependency that
  varies by OS (Tauri), plus a second language for the UI.

**Rationale.** Native code removes the CDN, browser and server dependencies, uses Ferris
without an intermediate layer, and offers real file dialogs and exports.

**Consequences.** One binary per operating system and architecture; packaging and signing
per platform (docs/PACKAGING.md).

**Risks and trade-offs.** Native packaging is more work than sharing a URL. End-to-end
latency was measured, not assumed: decoding dominates for large images
(docs/evidence/pipeline_bench.json).
