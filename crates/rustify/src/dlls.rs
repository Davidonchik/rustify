//! Windows looks for most DLLs next to the program before it takes its own, and Setup lies among
//! everything else that was downloaded. One that belongs to a game is enough, and Setup does not open.
//!
//! Those that are loaded before `main` are taken from the folder of Windows because of `build.rs`.

use windows::Win32::System::LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32};

/// Takes those that are loaded later by their name from there too. Programs that are started look where
/// they always do.
pub fn only_from_windows() {
    // SAFETY: it takes no pointer. Without it everything is as before.
    let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
}

#[cfg(test)]
mod tests {
    use std::ffi::{c_void, CStr, OsString};
    use std::os::windows::ffi::OsStringExt;
    use std::path::Path;

    /// What the graphics load by their name.
    const LATER: [&CStr; 4] = [c"d3d12.dll", c"dxgi.dll", c"dcomp.dll", c"d3dcompiler_47.dll"];
    /// Windows has none of this name.
    const UNKNOWN: &CStr = c"rustify-test.dll";

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleA(name: *const i8) -> *const u8;
        fn LoadLibraryA(name: *const i8) -> *const c_void;
        fn GetModuleFileNameW(module: *const c_void, name: *mut u16, size: u32) -> u32;
        fn SetErrorMode(mode: u32) -> u32;
    }

    /// The DLLs that this program needs from the start, out of its own header.
    fn imports() -> Vec<&'static str> {
        // SAFETY: Windows has read the same header to start this program, and it stays.
        unsafe {
            let base = GetModuleHandleA(std::ptr::null());
            let read = |at: usize| base.add(at).cast::<u32>().read_unaligned() as usize;
            let table = read(read(0x3c) + 24 + 120);
            let names = (0..).map(|n| read(table + n * 20 + 12)).take_while(|name| *name != 0);
            names.map(|name| CStr::from_ptr(base.add(name).cast()).to_str().unwrap()).collect()
        }
    }

    #[test]
    fn a_dll_next_to_the_program_is_left_alone() {
        let dir = std::env::temp_dir().join(format!("rustify-dlls-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("program.exe");
        std::fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
        for name in imports().into_iter().chain(LATER.map(|name| name.to_str().unwrap())).chain([UNKNOWN.to_str().unwrap()]) {
            std::fs::write(dir.join(name), "This is no DLL.").unwrap();
        }
        // The program inherits this, so there is no message that waits for somebody.
        unsafe { SetErrorMode(1) };
        let out = std::process::Command::new(&program).args(["--exact", "dlls::tests::program", "--ignored", "--nocapture"]).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && said.contains("1 passed"), "{}\n{said}\n{}", out.status, String::from_utf8_lossy(&out.stderr));
    }

    #[test]
    #[ignore = "a program for the test above, which starts it"]
    fn program() {
        super::only_from_windows();
        for name in LATER {
            let mut path = [0; 300];
            let length = unsafe {
                let module = LoadLibraryA(name.as_ptr());
                assert!(!module.is_null(), "{name:?}: {}", std::io::Error::last_os_error());
                GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32)
            };
            let path = OsString::from_wide(&path[..length as usize]);
            let folder = Path::new(&path).parent().and_then(Path::file_name).unwrap();
            assert!(folder.eq_ignore_ascii_case("system32"), "{path:?}");
        }
        assert!(unsafe { LoadLibraryA(UNKNOWN.as_ptr()) }.is_null());
        assert_eq!(std::io::Error::last_os_error().raw_os_error(), Some(126), "it was found next to the program");
    }

    #[test]
    fn nothing_has_to_be_installed_first() {
        let imports = imports();
        assert!(imports.iter().any(|name| name.eq_ignore_ascii_case("kernel32.dll")), "{imports:?}");
        // The runtime of C, which Windows does not come with.
        assert!(!imports.iter().any(|name| name.to_ascii_lowercase().starts_with("vcruntime")), "{imports:?}");
    }
}
