//! Embeds the build identifier into the binary at compile time: `NIVAM_GIT_DESCRIBE` =
//! `git describe --tags --always --dirty` ("unknown" when git metadata is unavailable,
//! e.g. a source tarball) and `NIVAM_BUILD_TS` = UTC build time as YYYYMMDDHHMM.
//! Surfaced via `GET /api/health` — see `docs/005-build-identification/`.
//! No `rerun-if-changed` directives on purpose: with none emitted, the script re-runs
//! whenever any package file changes, so the `-dirty` suffix stays correct.

use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn git_describe() -> String {
    match Command::new("git")
        .args(["describe", "--tags", "--always", "--dirty"])
        .output()
    {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => "unknown".to_string(),
    }
}

/// UTC now as YYYYMMDDHHMM. Civil date from days-since-epoch (Howard Hinnant's
/// `civil_from_days`), so no chrono build-dependency is needed.
fn build_timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let tod = secs % 86_400;
    let (hh, mm) = (tod / 3_600, (tod % 3_600) / 60);

    let z = days + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = (z - era * 146_097) as u64; // day of era [0, 146096]
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365; // year of era
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // day of year [0, 365]
    let mp = (5 * doy + 2) / 153; // month index [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}{m:02}{d:02}{hh:02}{mm:02}")
}

fn main() {
    let describe = git_describe();
    let ts = build_timestamp();
    println!("cargo:rustc-env=NIVAM_GIT_DESCRIBE={describe}");
    println!("cargo:rustc-env=NIVAM_BUILD_TS={ts}");
}
