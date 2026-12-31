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

// SetStdHandle stores the numeric handle, so the File that owns it must stay
// alive for as long as stdout or stderr can use it.
#[cfg(windows)]
static CONSOLE_FILE: OnceLock<File> = OnceLock::new();

#[cfg(all(windows, feature = "windows-debug"))]
static IN_NATIVE_CRASH: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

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
    // A second launch must not erase the previous crash. Append mode also
    // keeps stdout and stderr safe when they share this file.
    OpenOptions::new().create(true).append(true).open(path)
}

fn epoch_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn write_header(mut file: File, path: &Path) -> std::io::Result<()> {
    let exe = std::env::current_exe()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| "unknown".into());
    writeln!(
        file,
        "\n=== Rustify {} windows-debug launch pid={} epoch_ms={} ===",
        env!("CARGO_PKG_VERSION"),
        std::process::id(),
        epoch_ms()
    )?;
    writeln!(
        file,
        "platform={} {}; exe={}; log={}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        exe,
        path.display()
    )?;
    file.flush()
}

/// Send stdout and stderr to the same portable log. This preserves messages
/// from dependencies as well as Rustify's own stage messages when a console
/// window disappears during a crash.
#[cfg(windows)]
fn redirect_console(file: &File) {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::{
        Foundation::HANDLE,
        System::Console::{SetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE},
    };

    let Ok(clone) = file.try_clone() else { return };
    let _ = CONSOLE_FILE.set(clone);
    let Some(stored) = CONSOLE_FILE.get() else { return };
    let handle = HANDLE(stored.as_raw_handle() as isize);
    let output = unsafe { SetStdHandle(STD_OUTPUT_HANDLE, handle) }.is_ok();
    let error = unsafe { SetStdHandle(STD_ERROR_HANDLE, handle) }.is_ok();
    if output || error {
        // trace and rust-glass use this to avoid writing every line twice.
        std::env::set_var("RUSTIFY_LOG_REDIRECT", "1");
    }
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
        #[cfg(windows)]
        redirect_console(&file);
        let _ = file.flush();
    }
    // Install the native handler first so even a failure while installing the
    // Rust panic hook has somewhere to go.
    #[cfg(all(windows, feature = "windows-debug"))]
    install_windows_exception_handler();
    install_panic_hook();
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
    if std::env::var_os("RUSTIFY_LOG_REDIRECT").is_none() {
        eprintln!("Rustify: {step}");
    }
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
        if IN_NATIVE_CRASH.swap(true, std::sync::atomic::Ordering::AcqRel) {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        // A panic must not unwind through this C ABI boundary. In particular,
        // allocation or file errors during crash reporting must not hide the
        // original exception.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            trace("Windows native exception");
            let pointers = unsafe { info.as_ref() };
            let record = pointers
                .and_then(|pointers| unsafe { pointers.ExceptionRecord.as_ref() });
            if let Some(record) = record {
                let code = record.ExceptionCode.0 as u32;
                let address = record.ExceptionAddress as usize;
                let fault = record.ExceptionInformation.get(1).copied().unwrap_or(0);
                let operation = match record.ExceptionInformation.first().copied() {
                    Some(0) => "read",
                    Some(1) => "write",
                    Some(8) => "execute",
                    _ => "unknown",
                };
                let count = (record.NumberParameters as usize)
                    .min(2)
                    .min(record.ExceptionInformation.len());
                trace(format!(
                    "exception=0x{code:08X} at 0x{address:X}; flags=0x{:X}; fault_address=0x{fault:X}; operation={operation}; parameters={:?}",
                    record.ExceptionFlags,
                    &record.ExceptionInformation[..count]
                ));
                #[cfg(target_arch = "x86_64")]
                if let Some(context) = pointers
                    .and_then(|pointers| unsafe { pointers.ContextRecord.as_ref() })
                {
                    trace(format!(
                        "context rip=0x{:X} rsp=0x{:X} rbp=0x{:X}",
                        context.Rip, context.Rsp, context.Rbp
                    ));
                }
            } else {
                trace("Windows exception with no exception record");
            }
        }));
        IN_NATIVE_CRASH.store(false, std::sync::atomic::Ordering::Release);
        EXCEPTION_CONTINUE_SEARCH
    }

    unsafe {
        let _ = SetUnhandledExceptionFilter(Some(on_exception));
    }
}

#[cfg(test)]
mod tests {
    use super::{create_log, portable_log_path, write_header};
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

    #[test]
    fn a_new_launch_preserves_the_previous_log() {
        let path = std::env::temp_dir().join(format!(
            "rustify-startup-log-test-{}.log",
            std::process::id()
        ));
        let _ = std::fs::write(&path, b"previous crash\n");
        let file = create_log(&path).expect("create test log");
        write_header(file, &path).expect("write test header");
        let contents = std::fs::read_to_string(&path).expect("read test log");
        assert!(contents.starts_with("previous crash\n"));
        assert!(contents.contains("launch pid="));
        let _ = std::fs::remove_file(path);
    }
}
