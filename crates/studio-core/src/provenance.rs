//! Provenance attached to every export.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

/// Version of the export schema.
pub const SCHEMA_VERSION: &str = "cdch-research-studio/export/1";

/// The application version.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Where Ferris came from, as recorded in Cargo.lock (URL, tag and commit).
pub const FERRIS_SOURCE: &str = env!("STUDIO_FERRIS_SOURCE");

/// Git revision of the application source at build time (empty if unknown).
pub const APP_GIT_REVISION: &str = env!("STUDIO_GIT_REVISION");

/// Provenance record. Contains no user names, host names or absolute paths.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Provenance {
    /// Export schema identifier.
    pub schema: &'static str,
    /// Application name.
    pub application: &'static str,
    /// Application version.
    pub application_version: &'static str,
    /// Application Git revision, if known.
    pub application_revision: Option<&'static str>,
    /// Ferris (`ferris-cdch`) version.
    pub ferris_version: &'static str,
    /// Ferris source: Git URL, tag and commit from Cargo.lock.
    pub ferris_source: &'static str,
    /// Ferris commit hash, parsed from [`Self::ferris_source`].
    pub ferris_commit: Option<String>,
    /// SHA-256 of the canonical `ip-1.js` reproduced by Ferris.
    pub canonical_cdch_sha256: &'static str,
    /// Operating system and architecture of the computing machine.
    pub platform: String,
    /// UTC time of the export, RFC 3339.
    pub created_utc: String,
}

impl Provenance {
    /// Provenance for an export created now.
    pub fn now() -> Self {
        let info = ferris_cdch::build_info();
        Self {
            schema: SCHEMA_VERSION,
            application: "CDCH Research Studio",
            application_version: APP_VERSION,
            application_revision: (!APP_GIT_REVISION.is_empty()).then_some(APP_GIT_REVISION),
            ferris_version: info.version,
            ferris_source: FERRIS_SOURCE,
            ferris_commit: FERRIS_SOURCE.rsplit_once('#').map(|(_, c)| c.to_string()),
            canonical_cdch_sha256: info.canonical_sha256,
            platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            created_utc: utc_timestamp(SystemTime::now()),
        }
    }
}

/// RFC 3339 UTC timestamp with second precision, e.g. `2026-11-18T17:05:03Z`.
pub fn utc_timestamp(t: SystemTime) -> String {
    let secs = t
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Compact timestamp for folder names, e.g. `20261118-170503`.
pub fn compact_timestamp(t: SystemTime) -> String {
    utc_timestamp(t)
        .replace(['-', ':'], "")
        .replace('T', "-")
        .trim_end_matches('Z')
        .to_string()
}

/// Days since 1970-01-01 to (year, month, day), proleptic Gregorian (H. Hinnant).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn timestamps() {
        let t = |s| UNIX_EPOCH + Duration::from_secs(s);
        assert_eq!(utc_timestamp(t(0)), "1970-01-01T00:00:00Z");
        assert_eq!(utc_timestamp(t(951_782_400)), "2000-02-29T00:00:00Z");
        assert_eq!(utc_timestamp(t(1_795_014_303)), "2026-11-18T15:05:03Z");
        assert_eq!(compact_timestamp(t(1_795_014_303)), "20261118-150503");
    }

    #[test]
    fn provenance_identifies_ferris() {
        let p = Provenance::now();
        assert!(p.ferris_source.contains("ferris"), "{}", p.ferris_source);
        assert_eq!(p.ferris_version, ferris_cdch::VERSION);
        assert_eq!(p.canonical_cdch_sha256.len(), 64);
        assert!(p.ferris_commit.as_deref().is_some_and(|c| c.len() == 40));
    }
}
