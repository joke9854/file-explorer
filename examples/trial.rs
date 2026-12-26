//! Thrown away after the trial: compares ways to make new thumbnails.
#[cfg(windows)]
mod trial {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::Security::*;
    use windows::Win32::System::Com::*;
    use windows::Win32::System::ProcessStatus::*;
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::Shell::*;
    use windows::core::*;

    type Pixels = (u32, u32, Vec<u8>);

    fn files(folder: &str) -> Vec<PathBuf> {
        let mut all: Vec<_> = std::fs::read_dir(folder.replace('/', "\\"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        all.sort();
        all
    }

    fn pixels(bitmap: HBITMAP) -> Option<Pixels> {
        unsafe {
            let mut shape = BITMAP::default();
            GetObjectW(
                bitmap.into(),
                size_of::<BITMAP>() as i32,
                Some((&raw mut shape).cast()),
            );
            let (w, h) = (shape.bmWidth, shape.bmHeight.abs());
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut to = vec![0u8; (w * h * 4) as usize];
            let dc = GetDC(None);
            let n = GetDIBits(
                dc,
                bitmap,
                0,
                h as u32,
                Some(to.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            );
            ReleaseDC(None, dc);
            (n == h).then_some((w as u32, h as u32, to))
        }
    }

    fn windows(cache: &IThumbnailCache, path: &Path, how: WTS_FLAGS) -> Option<Pixels> {
        unsafe {
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
            let (mut shared, mut flags) = (None, WTS_CACHEFLAGS::default());
            cache
                .GetThumbnail(&item, 256, how, Some(&mut shared), Some(&mut flags), None)
                .ok()?;
            let shared: ISharedBitmap = shared?;
            pixels(shared.GetSharedBitmap().ok()?)
        }
    }

    /// Our own reader: a JPEG is read at a smaller size at once.
    fn own(factory: &IWICImagingFactory, path: &Path) -> Option<Pixels> {
        unsafe {
            let decoder = factory
                .CreateDecoderFromFilename(
                    &HSTRING::from(path),
                    None,
                    GENERIC_READ,
                    WICDecodeMetadataCacheOnDemand,
                )
                .ok()?;
            let frame = decoder.GetFrame(0).ok()?;
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h).ok()?;
            let factor = (256.0 / w.max(h) as f64).min(1.0);
            let small = (
                (w as f64 * factor).round() as u32,
                (h as f64 * factor).round() as u32,
            );
            let mut source: IWICBitmapSource = frame.cast().ok()?;
            if let Ok(t) = frame.cast::<IWICBitmapSourceTransform>() {
                let (mut cw, mut ch) = (small.0 * 3 / 2, small.1 * 3 / 2);
                let mut format = GUID_WICPixelFormat24bppBGR;
                t.GetClosestSize(&mut cw, &mut ch).ok()?;
                t.GetClosestPixelFormat(&mut format).ok()?;
                if format == GUID_WICPixelFormat24bppBGR && cw < w {
                    let stride = (cw * 3).next_multiple_of(4);
                    let mut to = vec![0u8; (stride * ch) as usize];
                    t.CopyPixels(
                        std::ptr::null(),
                        cw,
                        ch,
                        &format,
                        WICBitmapTransformRotate0,
                        stride,
                        &mut to,
                    )
                    .ok()?;
                    source = factory
                        .CreateBitmapFromMemory(cw, ch, &format, stride, &to)
                        .ok()?
                        .cast()
                        .ok()?;
                }
            }
            let scaler = factory.CreateBitmapScaler().ok()?;
            scaler
                .Initialize(
                    &source,
                    small.0,
                    small.1,
                    WICBitmapInterpolationModeHighQualityCubic,
                )
                .ok()?;
            let ready = WICConvertBitmapSource(&GUID_WICPixelFormat32bppBGRA, &scaler).ok()?;
            let mut to = vec![0u8; (small.0 * small.1 * 4) as usize];
            ready
                .CopyPixels(std::ptr::null(), small.0 * 4, &mut to)
                .ok()?;
            Some((small.0, small.1, to))
        }
    }

    struct Process(HANDLE);
    impl Drop for Process {
        fn drop(&mut self) {
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    /// The processes in which Windows makes thumbnails (and maybe others of that name).
    fn hosts() -> Vec<(u32, Process)> {
        unsafe {
            let (mut ids, mut size) = (vec![0u32; 4096], 0);
            let _ = K32EnumProcesses(ids.as_mut_ptr(), 4096 * 4, &mut size);
            ids.truncate(size as usize / 4);
            let mut found = Vec::new();
            for id in ids {
                let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) else {
                    continue;
                };
                let p = Process(p);
                let mut name = [0u16; 300];
                let n = K32GetProcessImageFileNameW(p.0, &mut name) as usize;
                let name = String::from_utf16_lossy(&name[..n]).to_lowercase();
                if name.ends_with("dllhost.exe") {
                    found.push((id, p));
                }
            }
            found
        }
    }

    fn memory(p: HANDLE) -> u64 {
        let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let ok = unsafe { K32GetProcessMemoryInfo(p, (&raw mut m).cast(), size) };
        if ok.as_bool() {
            m.PrivateUsage as u64
        } else {
            0
        }
    }

    fn rights(p: HANDLE) -> String {
        unsafe {
            let mut token = HANDLE::default();
            if OpenProcessToken(p, TOKEN_QUERY, &mut token).is_err() {
                return "unknown".into();
            }
            let (mut to, mut n) = ([0u64; 32], 0);
            let ask = |what, to: &mut [u64; 32], n: &mut u32| {
                GetTokenInformation(token, what, Some(to.as_mut_ptr().cast()), 256, n).is_ok()
            };
            let mut level = 0;
            if ask(TokenIntegrityLevel, &mut to, &mut n) {
                let label = &*(to.as_ptr().cast::<TOKEN_MANDATORY_LABEL>());
                let count = *GetSidSubAuthorityCount(label.Label.Sid) as u32;
                level = *GetSidSubAuthority(label.Label.Sid, count - 1);
            }
            let app = ask(TokenIsAppContainer, &mut to, &mut n) && to[0] as u32 != 0;
            let limited = ask(TokenHasRestrictions, &mut to, &mut n) && to[0] as u32 != 0;
            let elevated = ask(TokenElevation, &mut to, &mut n) && to[0] as u32 != 0;
            format!(
                "level {level:#x}, app container {app}, restrictions {limited}, elevated {elevated}"
            )
        }
    }

    fn make(way: &str, threads: usize, folder: &str, tell: bool) {
        let all = files(folder);
        let (next, failed) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let (done, screen) = (AtomicUsize::new(0), AtomicU64::new(0));
        let (over, peak) = (
            AtomicBool::new(false),
            (AtomicU64::new(0), AtomicU64::new(0)),
        );
        let seen = std::sync::Mutex::new(BTreeMap::new());
        let before: u64 = hosts().iter().map(|h| memory(h.1.0)).sum();
        let started = Instant::now();
        let mut took = Duration::ZERO;
        std::thread::scope(|s| {
            if tell {
                s.spawn(|| {
                    while !over.load(SeqCst) {
                        let hosts = hosts();
                        let sum: u64 = hosts.iter().map(|h| memory(h.1.0)).sum();
                        peak.0
                            .fetch_max(memory(unsafe { GetCurrentProcess() }), SeqCst);
                        peak.1.fetch_max(sum, SeqCst);
                        for h in &hosts {
                            seen.lock()
                                .unwrap()
                                .entry(h.0)
                                .or_insert_with(|| rights(h.1.0));
                        }
                        std::thread::sleep(Duration::from_millis(25));
                    }
                });
            }
            let workers: Vec<_> = (0..threads)
                .map(|_| {
                    s.spawn(|| unsafe {
                        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                        let cache: IThumbnailCache =
                            CoCreateInstance(&LocalThumbnailCache, None, CLSCTX_INPROC_SERVER)
                                .unwrap();
                        let factory: IWICImagingFactory =
                            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                                .unwrap();
                        while let Some(path) = all.get(next.fetch_add(1, SeqCst)) {
                            let found = match way {
                                "own" => own(&factory, path),
                                "inside" => windows(&cache, path, WTS_FLAGS(0x100)),
                                _ => windows(&cache, path, WTS_EXTRACT),
                            };
                            if found.is_none() {
                                failed.fetch_add(1, SeqCst);
                            }
                            if done.fetch_add(1, SeqCst) == 39 {
                                screen.store(started.elapsed().as_millis() as u64, SeqCst);
                            }
                        }
                    })
                })
                .collect();
            for w in workers {
                w.join().unwrap();
            }
            took = started.elapsed();
            over.store(true, SeqCst);
        });
        if tell {
            let mb = |b: u64| b as f64 / 1048576.0;
            let (own, hosts) = (mb(peak.0.load(SeqCst)), mb(peak.1.load(SeqCst)));
            println!(
                "{way} {threads}: {:.1} a second, screen {} ms, {} failed, memory {own:.0} own, {hosts:.0} hosts ({:.0} before)",
                all.len() as f64 / took.as_secs_f64(),
                screen.load(SeqCst),
                failed.load(SeqCst),
                mb(before)
            );
            println!("  us: {}", rights(unsafe { GetCurrentProcess() }));
            for (id, r) in seen.lock().unwrap().iter() {
                println!("  host {id}: {r}");
            }
        }
    }

    /// Compares what the store has for files with what it has for the same file made in the usual way.
    fn same(right: &str, folder: &str, how: &str) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let cache: IThumbnailCache =
                CoCreateInstance(&LocalThumbnailCache, None, CLSCTX_INPROC_SERVER).unwrap();
            let factory: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let base: Vec<_> = files(right)
                .iter()
                .map(|p| windows(&cache, p, WTS_EXTRACT).expect("the right one"))
                .collect();
            let (mut missing, mut sizes, mut most, mut sum, mut n) = (0, 0, 0, 0u64, 0u64);
            let all = files(folder);
            for path in &all {
                let name = path.file_stem().unwrap().to_string_lossy().into_owned();
                let k: usize = name.rsplit('_').next().unwrap().parse().unwrap();
                let found = match how {
                    "own" => own(&factory, path),
                    "make" => windows(&cache, path, WTS_EXTRACT),
                    _ => windows(&cache, path, WTS_INCACHEONLY),
                };
                let Some(found) = found else {
                    missing += 1;
                    continue;
                };
                let good = &base[k];
                if (good.0, good.1) != (found.0, found.1) {
                    sizes += 1;
                    println!(
                        "  size {}x{} instead of {}x{}",
                        found.0, found.1, good.0, good.1
                    );
                    continue;
                }
                for (i, (a, b)) in good.2.iter().zip(&found.2).enumerate() {
                    if i % 4 != 3 {
                        let d = a.abs_diff(*b);
                        most = most.max(d);
                        sum += d as u64;
                        n += 1;
                    }
                }
            }
            println!(
                "{how} {folder}: {} files, {missing} missing, {sizes} of another size, difference {most} at most, {:.2} on average",
                all.len(),
                sum as f64 / n.max(1) as f64
            );
        }
    }

    pub fn main() {
        let a: Vec<String> = std::env::args().skip(1).collect();
        match a[0].as_str() {
            "make" => make(&a[1], a[2].parse().unwrap(), &a[3], true),
            "quiet" => make("inside", 8, &a[1], false),
            "same" => same(&a[1], &a[2], &a[3]),
            // Ended in the middle, many times. Each has a folder of its own.
            "end" => {
                let me = std::env::current_exe().unwrap();
                for (i, folder) in files(&a[1]).iter().enumerate() {
                    let mut child = Command::new(&me)
                        .arg("quiet")
                        .arg(folder)
                        .stdout(Stdio::null())
                        .spawn()
                        .unwrap();
                    std::thread::sleep(Duration::from_millis(60 + (i as u64 * 97) % 700));
                    let was = child.try_wait().unwrap().is_none();
                    let _ = child.kill();
                    let _ = child.wait();
                    print!("{}", if was { "x" } else { "-" });
                }
                println!(" (x: ended while it worked)");
            }
            _ => panic!(),
        }
    }
}

#[cfg(windows)]
fn main() {
    trial::main();
}
#[cfg(not(windows))]
fn main() {}
