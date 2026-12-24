//! The same questions to Windows as in the explorer's `system.rs`, so that the answers compare.

#[cfg(windows)]
mod real {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::Graphics::Dxgi::*;
    use windows::Win32::System::ProcessStatus::*;
    use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    use windows::core::Interface;

    /// Memory only this program uses, in bytes: the number Task Manager shows.
    pub fn memory() -> u64 {
        let mut now = PROCESS_MEMORY_COUNTERS_EX2::default();
        let size = size_of_val(&now) as u32;
        let _ = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut now).cast(), size) };
        now.PrivateWorkingSetSize as u64
    }

    fn ticks(t: FILETIME) -> u64 {
        (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
    }

    fn times() -> [u64; 3] {
        let (mut start, mut end, mut kernel, mut user) = Default::default();
        unsafe {
            let _ = GetProcessTimes(
                GetCurrentProcess(),
                &mut start,
                &mut end,
                &mut kernel,
                &mut user,
            );
        }
        [ticks(start), ticks(kernel), ticks(user)]
    }

    /// Milliseconds since Windows created this process.
    pub fn since_launch() -> f64 {
        let now = ticks(unsafe { GetSystemTimePreciseAsFileTime() });
        now.saturating_sub(times()[0]) as f64 / 10_000.0
    }

    /// Milliseconds that all threads of this process have worked.
    pub fn processor_time() -> f64 {
        let [_, kernel, user] = times();
        (kernel + user) as f64 / 10_000.0
    }

    /// Memory for graphics that this process uses on all graphics cards, in bytes.
    pub fn graphics_memory() -> u64 {
        let mut all = 0;
        unsafe {
            let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
                return 0;
            };
            for i in 0.. {
                let Ok(adapter) = factory.EnumAdapters1(i) else {
                    break;
                };
                let Ok(adapter) = adapter.cast::<IDXGIAdapter3>() else {
                    continue;
                };
                for group in [
                    DXGI_MEMORY_SEGMENT_GROUP_LOCAL,
                    DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL,
                ] {
                    let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
                    if adapter.QueryVideoMemoryInfo(0, group, &mut info).is_ok() {
                        all += info.CurrentUsage;
                    }
                }
            }
        }
        all
    }
}

#[cfg(windows)]
pub use real::*;

/// Only so that it can be checked on other systems.
#[cfg(not(windows))]
mod none {
    pub fn memory() -> u64 {
        0
    }
    pub fn since_launch() -> f64 {
        0.0
    }
    pub fn processor_time() -> f64 {
        0.0
    }
    pub fn graphics_memory() -> u64 {
        0
    }
}
#[cfg(not(windows))]
pub use none::*;
