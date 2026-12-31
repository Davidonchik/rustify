//! Startup stages shared by the application and the graphics backend.
//!
//! The Windows debug build enables `steps` and points
//! `RUST_GLASS_STARTUP_TRACE` at its portable log. The environment switch is
//! also useful when diagnosing a normal build without rebuilding it.

use std::fmt::Display;
use std::sync::OnceLock;

fn said() -> bool {
    static SAID: OnceLock<bool> = OnceLock::new();
    *SAID.get_or_init(|| {
        cfg!(feature = "steps")
            || std::env::var_os("RUST_GLASS_STEPS").is_some_and(|on| on != "0")
    })
}

/// Record a stage both on the console and in the optional startup trace.
pub(crate) fn note(step: impl Display) {
    if !said() {
        return;
    }
    let line = step.to_string();
    if std::env::var_os("RUSTIFY_LOG_REDIRECT").is_none() {
        eprintln!("Rustify: {line}");
    }
    crate::gpu::trace(&line);
}
