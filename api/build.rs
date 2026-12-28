//! Embeds the build identifier into the binary at compile time: `NIVAM_GIT_DESCRIBE` =
//! `git describe --tags --always --dirty` ("unknown" when git metadata is unavailable,
//! e.g. a source tarball) and `NIVAM_BUILD_TS` = UTC build time as YYYYMMDDHHMM
//! (chrono build-dependency). Surfaced via `GET /api/health` — see
//! `docs/005-build-identification/`. No `rerun-if-changed` directives on purpose: with
//! none emitted, the script re-runs whenever any package file changes, so the `-dirty`
//! suffix stays correct.

use std::process::Command;

fn git_describe() -> String {
    match Command::new("git")
        .args(["describe", "--tags", "--always", "--dirty"])
        .output()
    {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => "unknown".to_string(),
    }
}

/// UTC now as YYYYMMDDHHMM.
fn build_timestamp() -> String {
    chrono::Utc::now().format("%Y%m%d%H%M").to_string()
}

fn main() {
    let describe = git_describe();
    let ts = build_timestamp();
    println!("cargo:rustc-env=NIVAM_GIT_DESCRIBE={describe}");
    println!("cargo:rustc-env=NIVAM_BUILD_TS={ts}");
}
