//! Small questions to Windows that are answered at once: memory use, dates.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::Win32::Foundation::{FILETIME, HANDLE, SYSTEMTIME};
use windows::Win32::Globalization::{
    DATE_LONGDATE, DATE_SHORTDATE, ENUM_DATE_FORMATS_FLAGS, GetDateFormatEx, GetTimeFormatEx,
    TIME_NOSECONDS,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL,
    DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3,
};
use windows::Win32::Graphics::Gdi::{
    DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetMonitorInfoW, HMONITOR,
    MONITORINFOEXW,
};
use windows::Win32::Storage::FileSystem::{GetFileAttributesW, INVALID_FILE_ATTRIBUTES};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Memory::{HeapOptimizeResources, HeapSetInformation};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX, PROCESS_MEMORY_COUNTERS_EX2,
};
use windows::Win32::System::SystemInformation::{
    GetSystemTimePreciseAsFileTime, GetSystemWindowsDirectoryW,
};
use windows::Win32::System::Threading::{
    GR_GDIOBJECTS, GetCurrentProcess, GetGuiResources, GetProcessTimes,
    PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
    PROCESS_POWER_THROTTLING_STATE, ProcessPowerThrottling, SetProcessInformation,
};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::core::PCWSTR;

pub fn terminated(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain([0]).collect()
}

/// A process keeps the folder that it was started in busy for as long as it runs, and hands it on to those it starts. Nobody could delete,
/// move or rename that folder then, nor take its stick out. So this goes to one that always stays.
pub fn leave_folder() {
    let mut folder = [0; 300];
    let len = unsafe { GetSystemWindowsDirectoryW(Some(&mut folder)) } as usize;
    if let Some(folder) = folder.get(..len).filter(|f| !f.is_empty()) {
        let _ = std::env::set_current_dir(String::from_utf16_lossy(folder));
    }
}

/// Windows 11 may run a process without a window on its slow processors to save power. Not this one, for which someone waits.
pub fn at_full_speed() {
    full_speed(unsafe { GetCurrentProcess() });
}

/// The same for another process.
pub fn full_speed(process: HANDLE) {
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: 0,
    };
    unsafe {
        let _ = SetProcessInformation(
            process,
            ProcessPowerThrottling,
            (&raw const state).cast(),
            size_of_val(&state) as u32,
        );
    }
}

/// Memory only this program uses, in bytes: the number Task Manager shows.
pub fn memory() -> usize {
    memory_of(unsafe { GetCurrentProcess() })
}

/// The same for another process.
pub fn memory_of(process: HANDLE) -> usize {
    unsafe {
        let mut new = PROCESS_MEMORY_COUNTERS_EX2::default();
        let size = size_of_val(&new) as u32;
        if GetProcessMemoryInfo(process, (&raw mut new).cast(), size).is_ok()
            && new.PrivateWorkingSetSize > 0
        {
            return new.PrivateWorkingSetSize;
        }
        let mut old = PROCESS_MEMORY_COUNTERS_EX::default();
        let size = size_of_val(&old) as u32;
        let _ = GetProcessMemoryInfo(process, (&raw mut old).cast(), size);
        old.PrivateUsage
    }
}

/// Gives memory that was freed, but is kept for later, back to Windows.
pub fn tidy_heap() {
    // Version 1 of HEAP_OPTIMIZE_RESOURCES_INFORMATION, without flags.
    let ask = [1u32, 0];
    let _ = unsafe {
        HeapSetInformation(
            None,
            HeapOptimizeResources,
            Some((&raw const ask).cast()),
            size_of_val(&ask),
        )
    };
}

/// How many bitmaps and other old graphics objects this program holds.
pub fn graphics_objects() -> u32 {
    unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) }
}

/// What kind of file something is. This does not open it, but its drive may be slow.
pub fn attributes(path: &Path) -> Option<u32> {
    let name = terminated(path.as_os_str());
    let found = unsafe { GetFileAttributesW(PCWSTR(name.as_ptr())) };
    (found != INVALID_FILE_ATTRIBUTES).then_some(found)
}

/// The clock that Windows also uses to say when frames were shown, and its ticks a second.
pub fn ticks() -> (i64, f64) {
    let (mut now, mut rate) = (0, 0);
    unsafe {
        // Neither can fail since Windows XP.
        let _ = QueryPerformanceCounter(&mut now);
        let _ = QueryPerformanceFrequency(&mut rate);
    }
    (now, rate.max(1) as f64)
}

/// The time between two refreshes of a screen, in seconds, as set in Windows.
pub fn refresh_period(screen: HMONITOR) -> f64 {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let mut mode = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    let known = unsafe {
        GetMonitorInfoW(screen, (&raw mut info).cast()).as_bool()
            && EnumDisplaySettingsW(
                PCWSTR(info.szDevice.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut mode,
            )
            .as_bool()
    };
    // 0 and 1 stand for whatever the screen does by itself.
    match mode.dmDisplayFrequency {
        hertz @ 20..=1000 if known => 1.0 / hertz as f64,
        _ => 1.0 / 60.0,
    }
}

/// Milliseconds since Windows created this process.
pub fn since_launch() -> f64 {
    let ticks = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    let (mut start, mut x, mut y, mut z) = Default::default();
    unsafe {
        if GetProcessTimes(GetCurrentProcess(), &mut start, &mut x, &mut y, &mut z).is_err() {
            return 0.0;
        }
        ticks(GetSystemTimePreciseAsFileTime()).saturating_sub(ticks(start)) as f64 / 10_000.0
    }
}

/// A date and time the way this PC writes them.
pub fn date(modified: u64) -> String {
    date_as(modified, DATE_SHORTDATE, " ")
}

/// The same for a time that was written down by the clock of wherever that was.
pub fn date_by_the_clock(time: u64) -> String {
    let time = filetime(time);
    let mut clock = SYSTEMTIME::default();
    match unsafe { FileTimeToSystemTime(&time, &mut clock) } {
        Ok(()) => written(&clock, DATE_SHORTDATE, " "),
        Err(_) => String::new(),
    }
}

fn filetime(time: u64) -> FILETIME {
    FILETIME {
        dwLowDateTime: time as u32,
        dwHighDateTime: (time >> 32) as u32,
    }
}

/// The same with the names of the day and the month.
pub fn long_date(modified: u64) -> String {
    date_as(modified, DATE_LONGDATE, ", ")
}

fn date_as(modified: u64, how: ENUM_DATE_FORMATS_FLAGS, between: &str) -> String {
    if modified == 0 {
        return String::new();
    }
    let time = filetime(modified);
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        if FileTimeToSystemTime(&time, &mut utc).is_err()
            || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err()
        {
            return String::new();
        }
    }
    written(&local, how, between)
}

fn written(local: &SYSTEMTIME, how: ENUM_DATE_FORMATS_FLAGS, between: &str) -> String {
    let (mut day, mut clock) = ([0u16; 80], [0u16; 80]);
    unsafe {
        GetDateFormatEx(
            PCWSTR::null(),
            how,
            Some(local),
            PCWSTR::null(),
            Some(&mut day),
            PCWSTR::null(),
        );
        GetTimeFormatEx(
            PCWSTR::null(),
            TIME_NOSECONDS,
            Some(local),
            PCWSTR::null(),
            Some(&mut clock),
        );
    }
    format!("{}{between}{}", text(&day), text(&clock))
}

/// The text before the zero that ends it.
pub fn text(units: &[u16]) -> String {
    let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

/// Fills in variables such as `%TEMP%`.
pub fn expand(typed: &[u16]) -> Vec<u16> {
    let source: Vec<u16> = typed.iter().copied().chain([0]).collect();
    let mut out = vec![0u16; 32_768];
    let n = unsafe { ExpandEnvironmentStringsW(PCWSTR(source.as_ptr()), Some(&mut out)) } as usize;
    if n == 0 || n > out.len() {
        return typed.to_vec();
    }
    out.truncate(n - 1);
    out
}

/// Memory of the graphics card that this process uses, or the part of ordinary memory, in bytes.
pub fn graphics_memory(adapter: &IDXGIAdapter3) -> u64 {
    let used = |group| {
        let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        unsafe { adapter.QueryVideoMemoryInfo(0, group, &mut info) }.ok()?;
        Some(info.CurrentUsage)
    };
    let groups = [
        DXGI_MEMORY_SEGMENT_GROUP_LOCAL,
        DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL,
    ];
    groups.into_iter().filter_map(used).sum()
}
