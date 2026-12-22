//! Small questions to Windows: drives, memory use, opening files.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;

use windows::Win32::Foundation::FILETIME;
use windows::Win32::Storage::FileSystem::GetLogicalDrives;
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX, PROCESS_MEMORY_COUNTERS_EX2,
};
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::PCWSTR;

use file_explorer::listing::{Kind, Listing};

pub fn terminated(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain([0]).collect()
}

/// Every drive letter in use. Asks nothing of the drives, so it never waits for one.
pub fn drives() -> Listing {
    let mask = unsafe { GetLogicalDrives() };
    let mut list = Listing::default();
    for i in (0..26u16).filter(|i| mask & (1 << i) != 0) {
        list.push(&[b'A' as u16 + i, b':' as u16, b'\\' as u16], Kind::Drive);
    }
    list
}

/// Memory only this program uses, in bytes: the number Task Manager shows.
pub fn memory() -> usize {
    unsafe {
        let mut new = PROCESS_MEMORY_COUNTERS_EX2::default();
        let size = size_of_val(&new) as u32;
        if GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut new).cast(), size).is_ok()
            && new.PrivateWorkingSetSize > 0
        {
            return new.PrivateWorkingSetSize;
        }
        let mut old = PROCESS_MEMORY_COUNTERS_EX::default();
        let size = size_of_val(&old) as u32;
        let _ = GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut old).cast(), size);
        old.PrivateUsage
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

/// Opens a file in its usual program. Runs elsewhere because Windows may take its time.
pub fn open(path: PathBuf) {
    std::thread::spawn(move || unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let file = terminated(path.as_os_str());
        let folder = path.parent().map(|p| terminated(p.as_os_str()));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC,
            lpFile: PCWSTR(file.as_ptr()),
            lpDirectory: folder
                .as_ref()
                .map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr())),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // Windows tells the user itself when something cannot be opened.
        let _ = ShellExecuteExW(&mut info);
        if com.is_ok() {
            CoUninitialize();
        }
    });
}
