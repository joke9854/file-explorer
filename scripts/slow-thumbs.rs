//! A program that makes thumbnails, as slow as it is told to be. For `try-videos.ps1` only, which registers it on the machine for
//! tests for files ending in .slowthumb. Such a file has the milliseconds it takes in it; after that may come how often it fails
//! before it works, and a word of its own by which that is counted, and then the width, height and bits of the picture, whatever
//! was asked for, with a minus before the height if it is kept from top to bottom. Such a picture is half pink and, below, half green. Windows loads this the way it loads
//! the one of a codec for videos. Every call writes a line with its process and when it began and ended into a file
//! beside this one.

#![allow(non_snake_case)]
use std::ffi::c_void;
use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering};

type Ptr = *mut c_void;
#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
struct Guid(u32, u16, u16, [u8; 8]);
const UNKNOWN: Guid = Guid(0, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const FACTORY: Guid = Guid(1, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const INITIALISE: Guid = Guid(
    0xb824b49d,
    0x22ac,
    0x4161,
    [0xac, 0x8a, 0x99, 0x16, 0xe8, 0xfa, 0x3f, 0x7f],
);
const THUMBNAILS: Guid = Guid(
    0xe357fccd,
    0xa995,
    0x4576,
    [0xb0, 0x1f, 0x23, 0x46, 0x30, 0x15, 0x4e, 0x96],
);

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateDIBSection(
        screen: Ptr,
        about: *const Shape,
        usage: u32,
        points: *mut *mut u8,
        file: Ptr,
        start: u32,
    ) -> Ptr;
    fn CreateBitmap(width: i32, height: i32, planes: u32, bits: u32, points: *const c_void) -> Ptr;
}

/// What Windows calls a BITMAPINFOHEADER.
#[repr(C)]
#[derive(Default)]
struct Shape {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bits: u16,
    rest: [u32; 6],
}

/// A picture as a codec may give it.
unsafe fn odd(width: i32, height: i32, bits: u16) -> Ptr {
    let shape = Shape {
        size: size_of::<Shape>() as u32,
        width,
        height,
        planes: 1,
        bits,
        ..Default::default()
    };
    let mut points = std::ptr::null_mut();
    unsafe {
        let null = std::ptr::null_mut();
        let bitmap = CreateDIBSection(null, &shape, 0, &mut points, null, 0);
        if bitmap.is_null() {
            return bitmap;
        }
        let each = bits as usize / 8;
        let row = (width as usize * each).next_multiple_of(4);
        let rows = height.unsigned_abs() as usize;
        let points = std::slice::from_raw_parts_mut(points, row * rows);
        for (y, line) in points.chunks_exact_mut(row).enumerate() {
            // With a height above zero the first row is the lowest.
            let upper = (y < rows / 2) == (height < 0);
            let colour: [u8; 4] = if upper {
                [200, 20, 230, 255]
            } else {
                [70, 170, 30, 255]
            };
            for point in line.chunks_exact_mut(each) {
                point.copy_from_slice(&colour[..each]);
            }
        }
        bitmap
    }
}

#[repr(C)]
struct Table {
    ask: unsafe extern "system" fn(*mut Face, *const Guid, *mut Ptr) -> i32,
    add: unsafe extern "system" fn(*mut Face) -> u32,
    release: unsafe extern "system" fn(*mut Face) -> u32,
    first: unsafe extern "system" fn(*mut Face, Ptr, Ptr, Ptr) -> i32,
    second: unsafe extern "system" fn(*mut Face, Ptr) -> i32,
}
#[repr(C)]
struct Face {
    table: &'static Table,
    whole: *mut Whole,
}
struct Whole {
    faces: [Face; 3],
    uses: AtomicU32,
    pause: u64,
    /// How often it fails, and the name for counting.
    fails: (u64, String),
    odd: Option<(i32, i32, u16)>,
}

static FACTORIES: Table = Table {
    ask,
    add,
    release,
    first: create,
    second: lock,
};
static INITIALISERS: Table = Table {
    ask,
    add,
    release,
    first: initialise,
    second: lock,
};
static MAKERS: Table = Table {
    ask,
    add,
    release,
    first: thumbnail,
    second: lock,
};

fn new() -> *mut Whole {
    let face = |table| Face {
        table,
        whole: std::ptr::null_mut(),
    };
    let faces = [face(&FACTORIES), face(&INITIALISERS), face(&MAKERS)];
    let whole = Box::into_raw(Box::new(Whole {
        faces,
        uses: AtomicU32::new(1),
        pause: 0,
        fails: (0, String::new()),
        odd: None,
    }));
    unsafe { (*whole).faces.iter_mut().for_each(|f| f.whole = whole) };
    whole
}
unsafe extern "system" fn ask(this: *mut Face, id: *const Guid, out: *mut Ptr) -> i32 {
    unsafe {
        let whole = (*this).whole;
        let face = match *id {
            UNKNOWN => 0,
            FACTORY => 0,
            INITIALISE => 1,
            THUMBNAILS => 2,
            _ => {
                *out = std::ptr::null_mut();
                return 0x80004002u32 as i32;
            }
        };
        (*whole).uses.fetch_add(1, Ordering::SeqCst);
        *out = (&raw mut (*whole).faces[face]).cast();
        0
    }
}
unsafe extern "system" fn add(this: *mut Face) -> u32 {
    unsafe { (*(*this).whole).uses.fetch_add(1, Ordering::SeqCst) + 1 }
}
unsafe extern "system" fn release(this: *mut Face) -> u32 {
    unsafe {
        let whole = (*this).whole;
        let left = (*whole).uses.fetch_sub(1, Ordering::SeqCst) - 1;
        if left == 0 {
            drop(Box::from_raw(whole));
        }
        left
    }
}
unsafe extern "system" fn create(_: *mut Face, _outer: Ptr, id: Ptr, out: Ptr) -> i32 {
    unsafe {
        let whole = new();
        let first = &raw mut (*whole).faces[0];
        let answer = ask(first, id as *const Guid, out as *mut Ptr);
        release(first);
        answer
    }
}
unsafe extern "system" fn lock(_: *mut Face, _: Ptr) -> i32 {
    0
}
/// The stream is the first thing given.
unsafe extern "system" fn initialise(this: *mut Face, stream: Ptr, _how: Ptr, _: Ptr) -> i32 {
    unsafe {
        type Read = unsafe extern "system" fn(Ptr, *mut u8, u32, *mut u32) -> i32;
        let table = *(stream as *const *const Read);
        let (mut bytes, mut count) = ([0u8; 80], 0);
        (*table.add(3))(stream, bytes.as_mut_ptr(), 80, &mut count);
        let text = String::from_utf8_lossy(&bytes[..count as usize]);
        let mut words = text.split_whitespace();
        let mut number = || words.next().and_then(|w| w.parse().ok()).unwrap_or(0);
        let (pause, fails) = (number(), number());
        let word = words.next().unwrap_or_default().to_string();
        let mut size = || words.next()?.parse().ok();
        (*(*this).whole).odd = (|| Some((size()?, size()?, size()? as u16)))();
        ((*(*this).whole).pause, (*(*this).whole).fails) = (pause, (fails, word));
        0
    }
}
fn note(what: &str) {
    let log = r"C:\slow-thumbs\log.txt";
    let file = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(log);
    if let Ok(mut file) = file {
        let _ = writeln!(file, "{} {what}", std::process::id());
    }
}
unsafe extern "system" fn thumbnail(this: *mut Face, size: Ptr, bitmap: Ptr, alpha: Ptr) -> i32 {
    unsafe {
        let now = || {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis()
        };
        let pause = (*(*this).whole).pause;
        let began = now();
        std::thread::sleep(std::time::Duration::from_millis(pause));
        let (fails, word) = &(*(*this).whole).fails;
        if *fails > 0 {
            let count = format!(r"C:\slow-thumbs\count-{word}");
            let before = std::fs::read(&count).map_or(0, |b| b.len() as u64);
            if before < *fails {
                let _ = std::fs::write(&count, vec![b'x'; before as usize + 1]);
                note(&format!("{pause} fails {word}"));
                return 0x80004005u32 as i32;
            }
        }
        let side = (size as usize as u32).clamp(1, 256) as i32;
        let points = vec![0xFF_E6_14_C8u32; (side * side) as usize];
        *(bitmap as *mut Ptr) = CreateBitmap(side, side, 1, 32, points.as_ptr().cast());
        *(alpha as *mut i32) = 1;
        if let Some((width, height, bits)) = (*(*this).whole).odd {
            *(bitmap as *mut Ptr) = odd(width, height, bits);
            // Some say that a picture with 24 bits can be seen through, which cannot be.
            *(alpha as *mut i32) = if bits == 24 && height < 0 { 2 } else { 1 };
        }
        note(&format!("{pause} {began} {}", now()));
        0
    }
}

#[unsafe(no_mangle)]
unsafe extern "system" fn DllGetClassObject(_: *const Guid, id: *const Guid, out: *mut Ptr) -> i32 {
    unsafe {
        create(
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            id as Ptr,
            out as Ptr,
        )
    }
}
#[unsafe(no_mangle)]
extern "system" fn DllCanUnloadNow() -> i32 {
    1
}
