//! Pictures of all the kinds that Windows knows, made as small as they are shown.

use std::path::Path;

use windows::Win32::Foundation::{
    WINCODEC_ERR_COMPONENTINITIALIZEFAILURE, WINCODEC_ERR_COMPONENTNOTFOUND,
    WINCODEC_ERR_UNKNOWNIMAGEFORMAT,
};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PropVariantToFileTime, PropVariantToString,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IStream};
use windows::Win32::System::Variant::PSTF_LOCAL;
use windows::core::{Interface, Result, w};

use super::files;
use file_explorer::details;
use file_explorer::messages::{Detail, Pixels, Why};
use file_explorer::picture::{self, Shrinker};

/// The largest panorama of a phone has 200 million pixels.
const MOST_PIXELS: u64 = 400_000_000;
/// Those that cannot be read in parts take four bytes of memory for each.
const MOST_AT_ONCE: u64 = 120_000_000;
/// How many rows are read at once.
const STRIP: u32 = 64;

/// Real size and pixels, or `None` if nobody wants it any more.
type Made = Option<((u32, u32), Pixels)>;

pub fn open(
    path: &Path,
    room: (u32, u32),
    wanted: &dyn Fn() -> bool,
) -> std::result::Result<Made, Why> {
    let stream = files::open(path)?;
    let known = path.extension().is_some_and(|e| {
        let usual = ["jpg", "jpeg", "png", "gif", "bmp", "tif", "tiff", "ico"];
        usual.iter().any(|u| e.eq_ignore_ascii_case(u))
    });
    match read(&stream, room, None, wanted) {
        Ok(made) => made,
        Err(e) => {
            // No codec, not a picture at all, or a codec that does not start.
            let nobody = [
                WINCODEC_ERR_COMPONENTNOTFOUND,
                WINCODEC_ERR_UNKNOWNIMAGEFORMAT,
                WINCODEC_ERR_COMPONENTINITIALIZEFAILURE,
            ];
            Err(match nobody.contains(&e.code()) && !known {
                true => Why::Unknown,
                false => Why::Damaged,
            })
        }
    }
}

/// The size of a picture as it is seen, from the first few parts of the file.
pub fn size(path: &Path) -> std::result::Result<(u32, u32), Why> {
    detail(path).map(|d| d.size)
}

/// The same, and when it was taken.
pub fn detail(path: &Path) -> std::result::Result<Detail, Why> {
    let stream = files::open(path)?;
    let look = || unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let how = WICDecodeMetadataCacheOnDemand;
        let decoder = factory.CreateDecoderFromStream(&stream, std::ptr::null(), how)?;
        let frame = decoder.GetFrame(0)?;
        let size = size_of(&frame)?;
        Ok(Detail {
            size: match picture::is_on_its_side(orientation(&frame)) {
                true => (size.1, size.0),
                false => size,
            },
            taken: taken(&frame).unwrap_or(0),
            ..Detail::default()
        })
    };
    look().map_err(|_: windows::core::Error| Why::Unknown)
}

/// A JPEG in memory, at most so large on its long side, and upright if the camera was `held` in this way.
pub fn small(stream: &IStream, size: u32, held: u16) -> Option<Pixels> {
    let made = read(stream, (size, size), Some(held), &|| true)
        .ok()?
        .ok()??;
    Some(made.1)
}

/// What the picture says about how the camera was held does not count if that is known.
fn read(
    stream: &IStream,
    room: (u32, u32),
    held: Option<u16>,
    wanted: &dyn Fn() -> bool,
) -> Result<std::result::Result<Made, Why>> {
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let decoder = factory.CreateDecoderFromStream(
            stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        let format = decoder.GetContainerFormat()?;
        let mut frame = decoder.GetFrame(0)?;
        let mut size = size_of(&frame)?;
        if format == GUID_ContainerFormatIco {
            // An icon has the same picture in many sizes.
            for n in 1..decoder.GetFrameCount()?.min(64) {
                if let Ok(other) = decoder.GetFrame(n)
                    && let Ok(large) = size_of(&other)
                    && large > size
                {
                    (frame, size) = (other, large);
                }
            }
        }
        if size.0 == 0 || size.1 == 0 {
            return Ok(Err(Why::Damaged));
        }
        let count = size.0 as u64 * size.1 as u64;
        let in_parts = [
            GUID_ContainerFormatJpeg,
            GUID_ContainerFormatPng,
            GUID_ContainerFormatBmp,
            GUID_ContainerFormatTiff,
            GUID_ContainerFormatGif,
        ];
        let in_parts = in_parts.contains(&format);
        if count > if in_parts { MOST_PIXELS } else { MOST_AT_ONCE } {
            return Ok(Err(Why::TooLarge));
        }
        let turned = held.unwrap_or_else(|| orientation(&frame));
        let side = picture::is_on_its_side(turned);
        let full = if side { (size.1, size.0) } else { size };
        // The size to make, before it is turned.
        let new = picture::fit_box(full.0, full.1, room);
        let new = if side { (new.1, new.0) } else { new };

        let mut source: IWICBitmapSource = frame.cast()?;
        let mut old = size;
        if format == GUID_ContainerFormatJpeg {
            // These can be read at a fraction of their size, which takes far less time.
            let enough = |k: u32| {
                size.0.div_ceil(k) as f32 >= new.0 as f32 * 1.6
                    && size.1.div_ceil(k) as f32 >= new.1 as f32 * 1.6
            };
            if let Some(k) = [8, 4, 2].into_iter().find(|&k| enough(k)) {
                let part = (size.0.div_ceil(k), size.1.div_ceil(k));
                let scaler = factory.CreateBitmapScaler()?;
                scaler.Initialize(&source, part.0, part.1, WICBitmapInterpolationModeFant)?;
                (source, old) = (scaler.cast()?, part);
            }
        }
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &source,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let strip = if in_parts { STRIP } else { old.1 };
        let row = old.0 as usize * 4;
        let mut buffer = vec![0u8; row * strip as usize];
        let mut shrinker = Shrinker::new(old, new);
        let mut whole = Vec::new();
        let same = old == new;
        for y in (0..old.1).step_by(strip as usize) {
            if !wanted() {
                return Ok(Ok(None));
            }
            let rows = strip.min(old.1 - y);
            let part = WICRect {
                X: 0,
                Y: y as i32,
                Width: old.0 as i32,
                Height: rows as i32,
            };
            let bytes = &mut buffer[..row * rows as usize];
            let read = converter.CopyPixels(&part, old.0 * 4, bytes);
            if let Err(e) = read {
                if y == 0 {
                    return Err(e);
                }
                // Of a file that was cut off, the part that is there is better than nothing.
                bytes.fill(0);
            }
            if same {
                whole.extend_from_slice(bytes);
            } else {
                bytes.chunks_exact(row).for_each(|r| shrinker.row(r));
            }
        }
        let pixels = if same { whole } else { shrinker.finish() };
        let (bytes, width, height) = picture::upright(pixels, new.0, new.1, turned);
        let pixels = Pixels {
            width,
            height,
            bytes,
        };
        Ok(Ok(Some((full, pixels))))
    }
}

unsafe fn size_of(source: &IWICBitmapSource) -> Result<(u32, u32)> {
    let (mut w, mut h) = (0, 0);
    unsafe { source.GetSize(&mut w, &mut h)? };
    Ok((w, h))
}

/// How the camera was held.
fn orientation(frame: &IWICBitmapFrameDecode) -> u16 {
    let mut value = PROPVARIANT::default();
    unsafe {
        let Ok(reader) = frame.GetMetadataQueryReader() else {
            return 1;
        };
        // Windows knows where each kind of file keeps it.
        let name = w!("System.Photo.Orientation");
        if reader.GetMetadataByName(name, &mut value).is_err() {
            return 1;
        }
    }
    u16::try_from(&value).unwrap_or(1)
}

/// By the clock where it was, as the camera wrote it. Windows would take that for the time zone of this PC and move it.
fn taken(frame: &IWICBitmapFrameDecode) -> Option<u64> {
    // In JPEG, and in the kinds that are made like TIFF.
    let places = [
        w!("/app1/ifd/exif/{ushort=36867}"),
        w!("/ifd/exif/{ushort=36867}"),
    ];
    unsafe {
        let reader = frame.GetMetadataQueryReader().ok()?;
        for place in places {
            let (mut value, mut text) = (PROPVARIANT::default(), [0u16; 40]);
            if reader.GetMetadataByName(place, &mut value).is_ok()
                && PropVariantToString(&value, &mut text).is_ok()
                && let Some(time) = details::taken(&String::from_utf16_lossy(&text))
            {
                return Some(time);
            }
        }
        // Wherever else it may be, Windows finds it, and here it is moved back.
        let mut value = PROPVARIANT::default();
        let name = w!("System.Photo.DateTaken");
        reader.GetMetadataByName(name, &mut value).ok()?;
        let time = PropVariantToFileTime(&value, PSTF_LOCAL).ok()?;
        Some((time.dwHighDateTime as u64) << 32 | time.dwLowDateTime as u64)
    }
}

/// The pixels of a finished picture in memory, such as a page.
pub fn all(stream: &IStream) -> Result<Pixels> {
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let decoder = factory.CreateDecoderFromStream(
            stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let (width, height) = size_of(&frame)?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let mut bytes = vec![0; width as usize * height as usize * 4];
        converter.CopyPixels(std::ptr::null(), width * 4, &mut bytes)?;
        Ok(Pixels {
            width,
            height,
            bytes,
        })
    }
}
