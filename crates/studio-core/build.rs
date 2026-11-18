//! Embeds provenance: the exact Ferris source recorded in Cargo.lock, and the Git
//! revision of this repository when available.

use std::path::Path;
use std::process::Command;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let lock = root.join("Cargo.lock");
    println!("cargo:rerun-if-changed={}", lock.display());
    let source = std::fs::read_to_string(&lock)
        .ok()
        .and_then(|text| ferris_source(&text))
        .unwrap_or_else(|| "unknown".to_string());
    println!("cargo:rustc-env=STUDIO_FERRIS_SOURCE={source}");

    // Rebuild when the checked-out commit changes.
    for p in [".git/HEAD", ".git/index"] {
        let p = root.join(p);
        if p.exists() {
            println!("cargo:rerun-if-changed={}", p.display());
        }
    }
    let revision = Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["rev-parse", "--short=12", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .map(|rev| {
            let dirty = Command::new("git")
                .arg("-C")
                .arg(&root)
                .args(["status", "--porcelain", "--untracked-files=no"])
                .output()
                .map(|o| !o.stdout.is_empty())
                .unwrap_or(false);
            if dirty {
                format!("{rev}-modified")
            } else {
                rev
            }
        })
        .unwrap_or_default();
    println!("cargo:rustc-env=STUDIO_GIT_REVISION={revision}");
}

/// The `source = "..."` line of the `ferris-cdch` package in Cargo.lock.
fn ferris_source(lock: &str) -> Option<String> {
    let mut in_ferris = false;
    for line in lock.lines() {
        let line = line.trim();
        if line == "[[package]]" {
            in_ferris = false;
        } else if line == "name = \"ferris-cdch\"" {
            in_ferris = true;
        } else if in_ferris {
            if let Some(rest) = line.strip_prefix("source = \"") {
                return rest.strip_suffix('"').map(str::to_string);
            }
        }
    }
    None
}
