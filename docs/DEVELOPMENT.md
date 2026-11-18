# Development

## Prerequisites

* rustup. The toolchain (Rust 1.100.0 with rustfmt and clippy) is installed automatically
  from `rust-toolchain.toml`; Slint 1.19 needs Rust ≥ 1.95.
* Linux: `libfontconfig1-dev libxkbcommon-dev libgtk-3-dev` (Debian/Ubuntu names).
* Access to Ferris (below).

## The Ferris dependency

`Cargo.toml` declares Ferris as an external Git dependency pinned to a release tag:

```toml
ferris-cdch = { git = "https://github.com/siriknikita/project-ferris-rust-cdch.git", tag = "v0.2.0" }
```

`Cargo.lock` (committed) pins the exact commit. There is no path dependency, and no Ferris
source is copied into this repository.

**While the tag is not on the remote** (current state; the remote is private and the tag
exists only in a local clone), resolve it locally:

```bash
scripts/use-local-ferris.sh /path/to/ferris    # writes .cargo/config.toml (git-ignored)
cargo build                                     # Cargo reads tag v0.2.0 from the local repo
```

The generated file is a Cargo [source replacement](https://doc.rust-lang.org/cargo/reference/source-replacement.html):
the declared URL, tag and commit stay the same; only where Cargo fetches them changes. Cargo
verifies the commit against `Cargo.lock`.

**After the tag is pushed:** `scripts/use-local-ferris.sh --remove`. Nothing else
changes. For a private remote, Cargo needs credentials: set
`CARGO_NET_GIT_FETCH_WITH_CLI=true` and use Git's credential helper (or the token setup in
CI).

**Upgrading Ferris:** change the tag in `Cargo.toml`, then `cargo update -p ferris-cdch`
(published tag) or `scripts/update-ferris-lock.sh /path/to/ferris` (local-only tag).

**Developing Ferris and the Studio together:** commit and tag in Ferris (or use a
pre-release tag), then run `update-ferris-lock.sh`. Do not replace the Git dependency
with a path dependency in commits.

## Commands

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                       # includes the interface tests
cargo doc --workspace --no-deps
cargo build --release --workspace
target/release/cdch-research-studio --self-test /tmp/selftest   # headless end-to-end
target/release/cdch-research-studio --screenshot /tmp/shots --size 1360x860 a.png b.png
cargo run --release -p studio-core --example pipeline_bench     # stage latencies
cargo run --release -p studio-core --example cdch_compare -- a.png b.png > out.json
```

Cross-target checks (no execution): `rustup target add x86_64-pc-windows-msvc` then
`cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc -- -D warnings`.

## Code layout rules

* No CDCH arithmetic outside Ferris. The Studio computes differences *between* Ferris
  results (`studio-core::cdch::compare_cdch`) and pixel differences (`image-diff`), and
  nothing else.
* `studio-core` and `image-diff` have no GUI dependency and must stay testable headless.
* The UI (`app/ui`) only displays state and raises callbacks; numerical work happens in
  Rust, off the UI thread.
* Never resize, crop or convert images implicitly. Every transformation is a user choice
  and is recorded in exports.
* No network access, telemetry or update checks.
