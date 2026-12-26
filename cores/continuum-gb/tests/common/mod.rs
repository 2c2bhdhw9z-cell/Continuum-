//! What a test does when its ROMs are not here.
//!
//! It fails, and says what is missing: a suite that quietly does nothing and is counted as passed
//! hides both the hole and whatever breaks inside it. `CBOY_ALLOW_SKIPS=1` is for a run that has
//! to go on without them (a download host is down). The test then counts as passed, because Rust's
//! runner has no third answer, but its SKIPPED line is printed even so: straight to the terminal,
//! where the runner does not hold it back. `scripts/test-all.sh` counts those lines.

use std::io::Write;

#[track_caller]
pub fn skipped(what: impl std::fmt::Display) {
    if !std::env::var("CBOY_ALLOW_SKIPS").is_ok_and(|v| v == "1") {
        panic!("SKIPPED: {what}. Run scripts/fetch-test-roms.sh, or set CBOY_ALLOW_SKIPS=1 to go on without it");
    }
    let test = std::thread::current().name().unwrap_or("?").to_string();
    // In one write, so that two tests skipping at once cannot mix their lines.
    let _ = std::io::stderr().write_all(format!("\nSKIPPED {test}: {what}\n").as_bytes());
}
