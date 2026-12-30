//! Opt-in startup diagnostics for the portable Windows build.
//!
//! `main` initializes this before doing any other work. The log is placed next
//! to the executable by default, so a crash does not depend on a writable
//! `%LOCALAPPDATA%` directory. A fallback is used for installed copies in a
//! read-only Program Files directory.

use std::{
    fs::{File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();
static STARTED: OnceLock<Instant> = OnceLock::new();

/// The log belongs to this particular executable, rather than to whichever
/// Rustify copy happens to be installed in the user's data directory.
fn portable_log_path(exe: &Path) -> PathBuf {
    exe.with_extension("log")
}

fn requested_path() -> PathBuf {
    // An explicit override is useful for automated smoke tests. Normal users
    // get the portable path below.
    if let Some(path) = std::env::var_os("RUSTIFY_LOG") {
        return PathBuf::from(path);
    }
    if let Ok(exe) = std::env::current_exe() {
        return portable_log_path(&exe);
    }
    rustify_core::user_data::data_dir().join("rustify.log")
}

fn fallback_path() -> PathBuf {
    rustify_core::user_data::data_dir().join("rustify.log")
}

fn create_log(path: &Path) -> std::io::Result<File> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    OpenOptions::new().create(true).write(true).truncate(true).open(path)
}

fn epoch_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn write_header(mut file: File, path: &Path) -> std::io::Result<()> {
    writeln!(
        file,
        "Rustify {} windows-debug {} {}; epoch_ms={}; log={}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        epoch_ms(),
        path.display()
    )?;
    file.flush()
}

/// Start writing the launch log and install the crash hooks.
///
/// This is called only by the `windows-debug` feature. All operations are
/// best-effort: a read-only executable directory must not prevent the player
/// from starting.
pub fn init() {
    let _ = STARTED.set(Instant::now());
    let requested = requested_path();
    let fallback = fallback_path();
    let (path, file) = match create_log(&requested).and_then(|file| {
        write_header(file.try_clone()?, &requested)?;
        Ok(file)
    }) {
        Ok(opened) => (requested, Some(opened)),
        Err(error) => {
            eprintln!("Rustify: could not write {} ({error}); trying the data directory", requested.display());
            if fallback != requested {
                match create_log(&fallback).and_then(|file| {
                    write_header(file.try_clone()?, &fallback)?;
                    Ok(file)
                }) {
                    Ok(opened) => (fallback, Some(opened)),
                    Err(fallback_error) => {
                        eprintln!("Rustify: could not write {} ({fallback_error})", fallback.display());
                        (requested, None)
                    }
                }
            } else {
                (requested, None)
            }
        }
    };
    let _ = LOG_PATH.set(path.clone());
    // rust-glass writes its shader/pipeline stages to this same file. Setting
    // this before any window or GPU work also covers a native driver crash.
    std::env::set_var("RUST_GLASS_STARTUP_TRACE", &path);
    std::env::set_var("RUST_BACKTRACE", "1");
    if let Some(mut file) = file {
        let _ = file.flush();
    }
    install_panic_hook();
    #[cfg(all(windows, feature = "windows-debug"))]
    install_windows_exception_handler();
    trace("diagnostics initialized");
}

/// The active log path, used by the console diagnostics and tests.
pub fn path() -> Option<&'static Path> {
    LOG_PATH.get().map(PathBuf::as_path)
}

/// Append one launch stage. Each write is flushed immediately: the last line
/// is useful even when the process is killed by a graphics driver.
pub fn trace(step: impl AsRef<str>) {
    let Some(path) = LOG_PATH.get() else { return };
    let elapsed = STARTED.get().map(|start| start.elapsed().as_secs_f64()).unwrap_or(0.);
    let step = step.as_ref();
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "[{elapsed:9.3}s] {step}");
        let _ = file.flush();
    }
    eprintln!("Rustify: {step}");
}

fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let thread = thread.name().unwrap_or("unnamed");
        trace(format!("PANIC on thread {thread}: {info}"));
        let backtrace = std::backtrace::Backtrace::capture();
        if backtrace.status() == std::backtrace::BacktraceStatus::Captured {
            trace(format!("Backtrace:\n{backtrace}"));
        }
        previous(info);
    }));
}

/// Windows native exceptions do not go through Rust's panic hook. Record the
/// exception code and address, then let Windows continue its normal crash
/// handling. This is best-effort because the process may already be unstable.
#[cfg(all(windows, feature = "windows-debug"))]
fn install_windows_exception_handler() {
    use windows::Win32::System::Diagnostics::Debug::{
        SetUnhandledExceptionFilter, EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS,
    };

    unsafe extern "system" fn on_exception(info: *const EXCEPTION_POINTERS) -> i32 {
        let record = unsafe { info.as_ref() }
            .and_then(|pointers| unsafe { pointers.ExceptionRecord.as_ref() });
        if let Some(record) = record {
            let code = record.ExceptionCode.0 as u32;
            let address = record.ExceptionAddress as usize;
            trace(format!(
                "Windows exception 0x{code:08X} at 0x{address:X}; flags=0x{:X}; parameters={}",
                record.ExceptionFlags, record.NumberParameters
            ));
        } else {
            trace("Windows exception with no exception record");
        }
        EXCEPTION_CONTINUE_SEARCH
    }

    unsafe {
        let _ = SetUnhandledExceptionFilter(Some(on_exception));
    }
}

#[cfg(test)]
mod tests {
    use super::portable_log_path;
    use std::path::Path;

    #[test]
    fn the_log_is_next_to_the_executable() {
        assert_eq!(
            portable_log_path(Path::new("/tmp/Rustify-0.2.3.exe")),
            Path::new("/tmp/Rustify-0.2.3.log")
        );
        assert_eq!(
            portable_log_path(Path::new("Rustify")),
            Path::new("Rustify.log")
        );
    }
}
