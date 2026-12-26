//! PDF documents, drawn by the part of Windows that is made for that.

use std::ffi::c_void;
use std::path::Path;

use windows::Data::Pdf::{PdfDocument, PdfPage, PdfPageRenderOptions};
use windows::Storage::Streams::IRandomAccessStream;
use windows::Win32::Foundation::{E_FAIL, ERROR_WRONG_PASSWORD};
use windows::Win32::Graphics::Imaging::CLSID_WICBmpEncoder;
use windows::Win32::System::Com::{IStream, STREAM_SEEK_SET};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{GUID, HRESULT, Interface, Result, s, w};

use super::{files, images};
use file_explorer::messages::{Pixels, Why};
use file_explorer::{picture, preview};

/// A page that would have more pixels is made less sharp.
const MOST_PIXELS: f32 = 16_000_000.0;

pub struct Document(PdfDocument);

impl Document {
    pub fn open(path: &Path) -> std::result::Result<Document, Why> {
        let stream = files::open(path)?;
        let open = || PdfDocument::LoadFromStreamAsync(&for_apps(&stream)?)?.join();
        match open() {
            Ok(document) => Ok(Document(document)),
            Err(e) if e.code() == ERROR_WRONG_PASSWORD.to_hresult() => Err(Why::Password),
            Err(_) => Err(Why::Damaged),
        }
    }

    pub fn pages(&self) -> u32 {
        let count = self.0.PageCount().unwrap_or(0);
        count.min(preview::MOST_PAGES as u32)
    }

    fn get(&self, n: u32) -> Result<(PdfPage, f32)> {
        let page = self.0.GetPage(n)?;
        let size = page.Size()?;
        let shape = size.Height / size.Width;
        let sound = shape.is_finite() && shape > 0.0;
        Ok((page, if sound { shape } else { 1.0 }))
    }

    /// Height divided by width.
    pub fn shape(&self, n: u32) -> f32 {
        self.get(n).map_or(1.414, |p| p.1)
    }

    pub fn page(&self, n: u32, width: u32) -> Result<Pixels> {
        let (page, shape) = self.get(n)?;
        let most = (MOST_PIXELS / shape).sqrt();
        let w = (width as f32).min(most).max(1.0);
        let h = (w * shape).round().clamp(1.0, 16_000.0);
        let options = PdfPageRenderOptions::new()?;
        options.SetDestinationWidth(w as u32)?;
        options.SetDestinationHeight(h as u32)?;
        // Packing it would only take time.
        options.SetBitmapEncoderId(CLSID_WICBmpEncoder)?;
        let memory = unsafe { SHCreateMemStream(None) }.ok_or(E_FAIL)?;
        page.RenderWithOptionsToStreamAsync(&for_apps(&memory)?, &options)?
            .join()?;
        unsafe { memory.Seek(0, STREAM_SEEK_SET, None)? };
        images::all(&memory)
    }
}

/// The width in which a page is drawn at least. The thumbnail is made from that like all others, since small
/// letters that are drawn very small at once become too pale.
const COVER: u32 = 256;

/// The first page, made small enough for this room.
pub fn cover(path: &Path, room: (u32, u32)) -> std::result::Result<Pixels, Why> {
    let document = Document::open(path)?;
    if document.pages() == 0 {
        return Err(Why::Damaged);
    }
    let large = document
        .page(0, COVER.max(room.0))
        .map_err(|_| Why::Damaged)?;
    let old = (large.width, large.height);
    let new = picture::fit_box(old.0, old.1, room);
    Ok(Pixels {
        width: new.0,
        height: new.1,
        bytes: if new == old {
            large.bytes
        } else {
            picture::shrink(&large.bytes, old, new)
        },
    })
}

/// The newer parts of Windows want another kind of stream.
fn for_apps(stream: &IStream) -> Result<IRandomAccessStream> {
    type Create =
        unsafe extern "system" fn(*mut c_void, i32, *const GUID, *mut *mut c_void) -> HRESULT;
    let create = super::function(w!("shcore.dll"), s!("CreateRandomAccessStreamOverStream"));
    let create = create.ok_or(E_FAIL)?;
    unsafe {
        let create: Create = std::mem::transmute(create);
        let mut out = std::ptr::null_mut();
        create(stream.as_raw(), 0, &IRandomAccessStream::IID, &mut out).ok()?;
        Ok(IRandomAccessStream::from_raw(out))
    }
}
