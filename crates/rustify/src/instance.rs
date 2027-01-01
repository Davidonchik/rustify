//! One running player per desktop session. A second launch brings the open
//! window forward instead of creating another copy.
use std::time::{Duration, Instant};

/// Installed copies are called `Rustify.exe`, downloaded ones carry the version
/// and platform in their name.
#[cfg(any(windows, test))]
fn player_file(path: &std::path::Path) -> bool {
    let name = path.to_string_lossy().to_ascii_lowercase();
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    name.strip_suffix(".exe")
        .and_then(|name| name.strip_prefix("rustify"))
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['-', ' ', '(', '_', '.']))
        && !name.starts_with("rustify-cli")
}

#[cfg(windows)]
pub use imp::{close_running, mark};
pub use imp::Guard;

pub enum Start {
    First(Guard),
    Existing,
}

pub fn acquire(handoff: bool, background: bool) -> Start {
    let mut deadline = Instant::now() + Duration::from_secs(if handoff { 15 } else { 4 });
    let mut last_focus = None;
    let mut ended = false;
    loop {
        if let Some(guard) = imp::try_acquire() {
            return Start::First(guard);
        }
        if background {
            return Start::Existing;
        }
        if !handoff
            && last_focus.is_none_or(|at: Instant| at.elapsed() >= Duration::from_millis(250))
        {
            last_focus = Some(Instant::now());
            if imp::focus_existing() {
                return Start::Existing;
            }
        }
        if Instant::now() >= deadline {
            // A copy that hangs would keep Rustify from opening until somebody ends it in the Task Manager.
            if ended || !imp::end_hanging() {
                return Start::Existing;
            }
            ended = true;
            deadline = Instant::now() + Duration::from_secs(4);
        }
        std::thread::sleep(Duration::from_millis(45));
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::{
        ffi::OsString,
        path::{Path, PathBuf},
    };
    use windows::{
        core::{w, BOOL, HSTRING, PCWSTR, PWSTR},
        Win32::{
            Foundation::{
                CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM,
                WAIT_TIMEOUT, WPARAM,
            },
            System::Threading::{
                AttachThreadInput, CreateMutexW, GetCurrentThreadId, OpenProcess,
                QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
                PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
                PROCESS_TERMINATE,
            },
            UI::WindowsAndMessaging::{
                BringWindowToTop, EnumWindows, GetForegroundWindow, GetPropW, GetWindowTextW,
                GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, PostMessageW,
                SendMessageTimeoutW, SetForegroundWindow, SetPropW, ShowWindow, SwitchToThisWindow,
                SMTO_ABORTIFHUNG, SW_RESTORE, SW_SHOW, WM_CLOSE, WM_NULL,
            },
        },
    };

    const MUTEX: &str = "Local\\Rustify.Player.v1";
    /// Set on the window of the player, whatever its file is called.
    const MARK: PCWSTR = w!("Rustify.Player.v1");

    pub struct Guard(Option<HANDLE>);

    impl Drop for Guard {
        fn drop(&mut self) {
            if let Some(handle) = self.0.take() {
                unsafe {
                    let _ = CloseHandle(handle);
                }
            }
        }
    }

    pub fn try_acquire() -> Option<Guard> {
        let name = HSTRING::from(MUTEX);
        unsafe {
            match CreateMutexW(None, false, &name) {
                Ok(handle) => {
                    if GetLastError() == ERROR_ALREADY_EXISTS {
                        let _ = CloseHandle(handle);
                        None
                    } else {
                        Some(Guard(Some(handle)))
                    }
                }
                Err(_) => Some(Guard(None)),
            }
        }
    }

    /// Lets other copies know the window of this one.
    pub fn mark(hwnd: isize) {
        let _ = unsafe { SetPropW(HWND(hwnd as _), MARK, Some(HANDLE(1 as _))) };
    }

    struct Search {
        visible: bool,
        found: Vec<HWND>,
    }

    /// Whether a program is a copy of Rustify. A window title is not enough: a
    /// folder or a web page called "Rustify" has the same one.
    fn is_player(pid: u32) -> bool {
        // Copies older than the mark. One may have been given any name, but starts from the same file.
        let same = |path: &Path| {
            std::env::current_exe().is_ok_and(|own| normalized(&own) == normalized(path))
        };
        pid == std::process::id()
            || process_path(pid).is_some_and(|path| super::player_file(&path) || same(&path))
    }

    unsafe extern "system" fn collect(hwnd: HWND, lp: LPARAM) -> BOOL {
        let search = &mut *(lp.0 as *mut Search);
        if search.visible && !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let marked = !GetPropW(hwnd, MARK).is_invalid();
        let mut text = [0u16; 64];
        let len = GetWindowTextW(hwnd, &mut text);
        let legacy = len > 0
            && String::from_utf16_lossy(&text[..len as usize]) == "Rustify"
            && is_player(window_pid(hwnd));
        if (marked || legacy) && !search.found.contains(&hwnd) {
            search.found.push(hwnd);
        }
        BOOL(1)
    }

    fn player_windows(visible: bool) -> Vec<HWND> {
        let mut search = Search {
            visible,
            found: Vec::new(),
        };
        unsafe {
            let _ = EnumWindows(
                Some(collect),
                LPARAM((&mut search as *mut Search).cast::<std::ffi::c_void>() as isize),
            );
        }
        search.found
    }

    fn window_pid(hwnd: HWND) -> u32 {
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        pid
    }

    pub fn focus_existing() -> bool {
        focus(player_windows(false))
    }

    fn focus(windows: Vec<HWND>) -> bool {
        windows.into_iter().any(|hwnd| answers(hwnd) && bring_to_front(hwnd))
    }

    /// Whether the copy with this window reads its messages. Most calls about a window wait for that,
    /// and never return when the copy hangs.
    fn answers(hwnd: HWND) -> bool {
        unsafe {
            !IsWindow(Some(hwnd)).as_bool()
                || SendMessageTimeoutW(hwnd, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 500, None).0 != 0
        }
    }

    /// Ends the copies that hang. Returns whether one of them did when this began.
    pub fn end_hanging() -> bool {
        // It may only be busy, for example while its graphics driver starts again.
        end(player_windows(false), Duration::from_secs(6))
    }

    fn end(windows: Vec<HWND>, patience: Duration) -> bool {
        let until = Instant::now() + patience;
        let mut silent: Vec<HWND> = windows.into_iter().filter(|&hwnd| !answers(hwnd)).collect();
        let found = !silent.is_empty();
        while !silent.is_empty() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
            silent.retain(|&hwnd| !answers(hwnd));
        }
        for pid in silent.into_iter().map(window_pid).filter(|&pid| is_player(pid)) {
            if let Ok(process) = unsafe { OpenProcess(PROCESS_TERMINATE, false, pid) } {
                unsafe {
                    let _ = TerminateProcess(process, 1);
                    let _ = CloseHandle(process);
                }
            }
        }
        found
    }

    fn bring_to_front(hwnd: HWND) -> bool {
        unsafe {
            // Only the open copy can bring its window back from the tray. If we show
            // it from here, winit still counts it as hidden and hides it again on the
            // next change of the window state.
            if !IsWindowVisible(hwnd).as_bool() && crate::tray::request_show(hwnd.0 as isize) {
                // Shown by the open copy.
            } else if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            } else {
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
            let foreground = GetForegroundWindow();
            let current = GetCurrentThreadId();
            let foreground_thread = if foreground.0.is_null() {
                0
            } else {
                GetWindowThreadProcessId(foreground, None)
            };
            let attached = foreground_thread != 0
                && foreground_thread != current
                && AttachThreadInput(current, foreground_thread, true).as_bool();
            let _ = BringWindowToTop(hwnd);
            let raised = SetForegroundWindow(hwnd).as_bool();
            if attached {
                let _ = AttachThreadInput(current, foreground_thread, false);
            }
            if !raised {
                SwitchToThisWindow(hwnd, true);
            }
            raised || GetForegroundWindow() == hwnd
        }
    }

    fn process_path(pid: u32) -> Option<PathBuf> {
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
        let mut buffer = [0u16; 32768];
        let mut len = buffer.len() as u32;
        let result = unsafe {
            QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(buffer.as_mut_ptr()),
                &mut len,
            )
        };
        unsafe {
            let _ = CloseHandle(handle);
        }
        result.ok()?;
        Some(PathBuf::from(String::from_utf16_lossy(
            &buffer[..len as usize],
        )))
    }

    fn normalized(path: &Path) -> String {
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let mut text: OsString = path.into_os_string();
        let value = text.to_string_lossy();
        let value = value.strip_prefix(r"\\?\").unwrap_or(&value).to_string();
        text = OsString::from(value);
        text.to_string_lossy()
            .replace('/', "\\")
            .to_ascii_lowercase()
    }

    /// Closes running Rustify windows gracefully so they save playback first.
    /// `target` limits the gesture to processes started from that executable.
    pub fn close_running(target: Option<&Path>) -> Result<usize, String> {
        let windows = player_windows(false);
        let own = std::process::id();
        let mut selected: Vec<u32> = Vec::new();
        for &hwnd in &windows {
            let pid = window_pid(hwnd);
            if pid == 0 || pid == own || selected.contains(&pid) {
                continue;
            }
            if let Some(target) = target {
                if !process_path(pid).is_some_and(|path| normalized(&path) == normalized(target)) {
                    continue;
                }
            }
            selected.push(pid);
        }
        if selected.is_empty() {
            return Ok(0);
        }
        let mut processes = Vec::new();
        for &pid in &selected {
            if let Ok(handle) = unsafe {
                OpenProcess(
                    PROCESS_SYNCHRONIZE | PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION,
                    false,
                    pid,
                )
            } {
                processes.push((pid, handle));
            }
        }
        for &hwnd in &windows {
            if selected.contains(&window_pid(hwnd)) {
                crate::tray::request_quit(hwnd.0 as isize);
                unsafe {
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
        }
        let alive = |handle: HANDLE| unsafe { WaitForSingleObject(handle, 0) == WAIT_TIMEOUT };
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if processes.iter().all(|(_, handle)| !alive(*handle)) {
                break;
            }
            if Instant::now() >= deadline {
                for (_, handle) in &processes {
                    if alive(*handle) {
                        unsafe {
                            let _ = TerminateProcess(*handle, 1);
                        }
                    }
                }
                let until = Instant::now() + Duration::from_secs(2);
                while Instant::now() < until && processes.iter().any(|(_, handle)| alive(*handle)) {
                    std::thread::sleep(Duration::from_millis(30));
                }
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        let failed = processes.iter().any(|(_, handle)| alive(*handle))
            || player_windows(false)
                .into_iter()
                .any(|hwnd| selected.contains(&window_pid(hwnd)));
        for (_, handle) in processes {
            unsafe {
                let _ = CloseHandle(handle);
            }
        }
        if failed {
            Err(crate::i18n::tr("Couldn’t close the open Rustify window.").into())
        } else {
            Ok(selected.len())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::process::{Child, Command};
        use std::sync::mpsc;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DispatchMessageW, PeekMessageW, MSG, PM_REMOVE, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
        };

        /// A copy of Rustify with a window that nobody sees. While it hangs it reads no messages, like one
        /// whose graphics driver does not come back.
        #[test]
        #[ignore = "a program for the test below, which starts it"]
        fn open_copy() {
            let Ok(how) = std::env::var("RUSTIFY_TEST_COPY") else { return };
            unsafe {
                CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), w!("Rustify"), WS_POPUP | WS_VISIBLE, -9999, -9999, 1, 1, None, None, None, None).unwrap();
            }
            let begun = Instant::now();
            let hangs = Duration::from_secs(match how.as_str() {
                "answers" => 0,
                "is busy" => 3,
                _ => 30,
            });
            while begun.elapsed() < Duration::from_secs(30) {
                let mut message = MSG::default();
                while begun.elapsed() >= hangs && unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                    unsafe { DispatchMessageW(&message) };
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        struct Copy(Child);

        impl Drop for Copy {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }

        /// Starts [`open_copy`], and waits for its window.
        fn copy(how: &str) -> (Copy, HWND) {
            let copy = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "instance::imp::tests::open_copy", "--ignored"])
                .env("RUSTIFY_TEST_COPY", how)
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap();
            let copy = Copy(copy);
            let begun = Instant::now();
            loop {
                if let Some(hwnd) = player_windows(false).into_iter().find(|&w| window_pid(w) == copy.0.id()) {
                    return (copy, hwnd);
                }
                assert!(begun.elapsed() < Duration::from_secs(20), "no window of the copy that {how}");
                std::thread::sleep(Duration::from_millis(20));
            }
        }

        #[test]
        fn a_start_does_not_wait_for_a_copy_that_hangs() {
            let (_copy, hwnd) = copy("hangs");
            let (raw, (done, is_done)) = (hwnd.0 as isize, mpsc::channel());
            std::thread::spawn(move || done.send(focus(vec![HWND(raw as _)])));
            assert_eq!(is_done.recv_timeout(Duration::from_secs(5)), Ok(false));
        }

        #[test]
        fn a_copy_that_hangs_is_ended() {
            let (mut copy, hwnd) = copy("hangs");
            assert!(end(vec![hwnd], Duration::from_millis(200)));
            let begun = Instant::now();
            while copy.0.try_wait().unwrap().is_none() {
                assert!(begun.elapsed() < Duration::from_secs(5), "it is still there");
                std::thread::sleep(Duration::from_millis(20));
            }
        }

        #[test]
        fn a_copy_that_answers_goes_on() {
            let (mut answering, hwnd) = copy("answers");
            assert!(!end(vec![hwnd], Duration::from_millis(200)));
            assert!(answering.0.try_wait().unwrap().is_none());
            let (mut busy, hwnd) = copy("is busy");
            assert!(end(vec![hwnd], Duration::from_secs(20)), "there was something to wait for");
            std::thread::sleep(Duration::from_millis(300));
            assert!(busy.0.try_wait().unwrap().is_none(), "it was only busy");
        }
    }
}

#[cfg(unix)]
mod imp {
    use super::*;
    use std::{
        fs::{File, OpenOptions, TryLockError},
        path::PathBuf,
        process::Command,
    };

    pub struct Guard {
        _file: Option<File>,
    }

    fn lock_path() -> PathBuf {
        crate::user_data::data_dir().join("instance.lock")
    }

    pub fn try_acquire() -> Option<Guard> {
        let path = lock_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let file = match OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(&path)
        {
            Ok(file) => file,
            Err(e) => {
                // Without the file nobody can hold the lock. Starting beats
                // waiting for a player that may not exist and then giving up.
                eprintln!("cannot open {}: {e}", path.display());
                return Some(Guard { _file: None });
            }
        };
        match file.try_lock() {
            Ok(()) | Err(TryLockError::Error(_)) => Some(Guard { _file: Some(file) }),
            Err(TryLockError::WouldBlock) => None,
        }
    }

    /// Only Windows says whether a window still answers.
    pub fn end_hanging() -> bool {
        false
    }

    pub fn focus_existing() -> bool {
        #[cfg(target_os = "macos")]
        {
            return Command::new("osascript")
                .args(["-e", &format!("tell application \"{}\" to activate", rustify_core::user_data::OWN_NAME.unwrap_or("Rustify"))])
                .output()
                .is_ok_and(|out| out.status.success());
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            #[cfg(target_os = "linux")]
            if crate::tray::raise_running() {
                return true;
            }
            for (bin, args) in [
                ("wmctrl", vec!["-a", "Rustify"]),
                (
                    "xdotool",
                    vec![
                        "search",
                        "--onlyvisible",
                        "--name",
                        "^Rustify$",
                        "windowactivate",
                        "--sync",
                    ],
                ),
            ] {
                if Command::new(bin)
                    .args(args)
                    .output()
                    .is_ok_and(|out| out.status.success())
                {
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(not(any(windows, unix)))]
mod imp {
    use super::*;

    pub struct Guard;

    pub fn try_acquire() -> Option<Guard> {
        Some(Guard)
    }

    pub fn end_hanging() -> bool {
        false
    }

    pub fn focus_existing() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::player_file;
    use std::path::Path;

    #[test]
    fn only_rustify_programs_count_as_the_player() {
        for path in [
            r"C:\Users\a\AppData\Local\Programs\Rustify\Rustify.exe",
            r"C:\Users\a\Downloads\Rustify-0.1.7-windows-x86_64.exe",
            r"C:\Users\a\Downloads\rustify-0.1.7-windows-x86_64 (1).exe",
        ] {
            assert!(player_file(Path::new(path)), "{path}");
        }
        for path in [
            r"C:\Windows\explorer.exe",
            r"C:\Program Files\Rustify\chrome.exe",
            r"C:\tools\rustify-cli.exe",
            r"C:\tools\rustifying.exe",
            r"C:\tools\Rustify",
        ] {
            assert!(!player_file(Path::new(path)), "{path}");
        }
    }
}
