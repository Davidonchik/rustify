//! Memory that was freed goes back to the system, instead of waiting in the heap for the next time.

/// For an app that goes on without a window: what it does not touch any more leaves the RAM, too.
pub fn give_back() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::{
            Memory::{GetProcessHeap, HeapCompact, HeapOptimizeResources, HeapSetInformation, HEAP_FLAGS},
            Threading::{GetCurrentProcess, SetProcessWorkingSetSize},
        };
        // HEAP_OPTIMIZE_RESOURCES_INFORMATION: its version and no flags.
        let info = [1u32, 0];
        let _ = HeapSetInformation(None, HeapOptimizeResources, Some(&info as *const _ as _), size_of_val(&info));
        if let Ok(heap) = GetProcessHeap() {
            HeapCompact(heap, HEAP_FLAGS(0));
        }
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        malloc_trim(0);
    }
    #[cfg(target_os = "macos")]
    unsafe {
        extern "C" {
            fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
        }
        malloc_zone_pressure_relief(std::ptr::null_mut(), 0);
    }
}
