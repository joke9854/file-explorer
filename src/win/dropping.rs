//! The part of dragging that Windows talks to: it tells the window what is held over it and is told what
//! letting go would do, and it carries files out of the window. What that means is decided in `dragging.rs`.
//!
//! Adapted from Glint (`crates/glint-win/src/window/drop.rs` and `shell/drag.rs`), Copyright (c)
//! 2025-2026 Shadi Sadi, MIT licence: see `licences/glint.txt`. From there are the words on the dragged
//! picture, telling the source that the files were moved already, the picture itself, and looking up
//! the folder of the files only once.
//!
//! Asking other programs can let messages of the window through, so nothing here does that while the app
//! is in use.

use std::cell::RefCell;
use std::mem::ManuallyDrop;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Ref, Result, implement};

use super::dragging::{Answer, Carried};
use super::icons::Picture;
use super::system::terminated;
use super::with_app;
use file_explorer::held::{self, Does, Keys, Offer};

/// `MK_ALT` is missing in the `windows` crate.
const MK_RBUTTON: u32 = 0x02;
const MK_SHIFT: u32 = 0x04;
const MK_CONTROL: u32 = 0x08;
const MK_ALT: u32 = 0x20;

/// What is held over the window now.
struct Now {
    data: IDataObject,
    said: Answer,
    prefers: Option<Does>,
    /// Letting go comes when no button is down any more.
    right: bool,
}

thread_local! {
    static NOW: RefCell<Option<Now>> = const { RefCell::new(None) };
    /// Draws the picture that other programs give what they drag.
    static HELPER: RefCell<Option<IDropTargetHelper>> = const { RefCell::new(None) };
}

/// Lets files be dropped on the window from now on.
pub fn register(window: HWND) {
    unsafe {
        if OleInitialize(None).is_ok() {
            let target: IDropTarget = Target.into();
            let _ = RegisterDragDrop(window, &target);
        }
    }
}

/// Before the window goes.
pub fn revoke(window: HWND) {
    let _ = unsafe { RevokeDragDrop(window) };
}

fn helper() -> Option<IDropTargetHelper> {
    HELPER.with_borrow_mut(|h| {
        if h.is_none() {
            *h =
                unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) }.ok();
        }
        h.clone()
    })
}

fn keys_of(state: MODIFIERKEYS_FLAGS) -> Keys {
    Keys {
        shift: state.0 & MK_SHIFT != 0,
        control: state.0 & MK_CONTROL != 0,
        alt: state.0 & MK_ALT != 0,
    }
}

fn effect_of(does: Option<Does>) -> DROPEFFECT {
    match does {
        None => DROPEFFECT_NONE,
        Some(Does::Copy) => DROPEFFECT_COPY,
        Some(Does::Move | Does::Bin) => DROPEFFECT_MOVE,
    }
}

fn offer(allowed: DROPEFFECT, now: &Now) -> Offer {
    Offer {
        copy: allowed.0 & DROPEFFECT_COPY.0 != 0,
        moves: allowed.0 & DROPEFFECT_MOVE.0 != 0,
        prefers: now.prefers,
        right: now.right,
    }
}

/// Our own drags are known without asking anyone.
fn is_ours() -> bool {
    with_app(|app| app.drags_out()) == Some(true)
}

#[implement(IDropTarget)]
struct Target;

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let data = data.ok()?;
        let paths = if is_ours() { None } else { Some(files(data)) };
        let now = Now {
            data: data.clone(),
            said: Answer::default(),
            prefers: preferred(data),
            right: keys.0 & MK_RBUTTON != 0,
        };
        let offer = offer(unsafe { *effect }, &now);
        NOW.set(Some(now));
        let carried = match paths {
            None => Carried::Ours,
            Some(paths) => Carried::Files(paths),
        };
        let at = POINT { x: at.x, y: at.y };
        let answer = with_app(|app| app.held_enters(carried, offer, keys_of(keys), at));
        let answer = answer.unwrap_or_default();
        let chosen = effect_of(answer.does);
        say(&answer);
        unsafe {
            *effect = chosen;
            if let Some(helper) = helper()
                && let Ok(window) = with_app(|app| app.window()).ok_or(E_FAIL)
            {
                let _ = helper.DragEnter(window, data, &at, chosen);
            }
        }
        let shown = shows_words(data);
        with_app(|app| app.words_are_shown(shown));
        Ok(())
    }

    fn DragOver(
        &self,
        keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let allowed = unsafe { *effect };
        let offer = NOW.with_borrow_mut(|now| {
            let now = now.as_mut()?;
            now.right = keys.0 & MK_RBUTTON != 0;
            Some(offer(allowed, now))
        });
        let at = POINT { x: at.x, y: at.y };
        let answer = offer.and_then(|o| with_app(|app| app.held_moves(o, keys_of(keys), at)));
        let answer = answer.unwrap_or_default();
        say(&answer);
        unsafe {
            *effect = effect_of(answer.does);
            if let Some(helper) = helper() {
                let _ = helper.DragOver(&at, *effect);
            }
        }
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if let Some(helper) = helper() {
            let _ = unsafe { helper.DragLeave() };
        }
        // Outside of the window others have the word.
        say(&Answer::default());
        NOW.set(None);
        with_app(|app| app.held_leaves());
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let data = data.ok()?;
        let allowed = unsafe { *effect };
        let offer = NOW.with_borrow(|now| now.as_ref().map(|now| offer(allowed, now)));
        // Some programs, such as those for archives, only make their files now.
        let paths = if is_ours() { None } else { Some(files(data)) };
        let at = POINT { x: at.x, y: at.y };
        let dropped = offer
            .and_then(|o| with_app(|app| app.held_drops(paths, o, keys_of(keys), at)))
            .flatten();
        let does = dropped.as_ref().map(|d| d.does);
        unsafe {
            if let Some(helper) = helper() {
                let _ = helper.Drop(data, &at, effect_of(does));
            }
        }
        NOW.set(None);
        if let Some(id) = dropped.and_then(|d| d.wait_for) {
            wait_for(id);
        }
        // We move files ourselves. Whoever they came from is told so, and deletes nothing.
        let result = if matches!(does, Some(Does::Move | Does::Bin)) {
            put_number(data, "Performed DropEffect", DROPEFFECT_NONE.0);
            put_number(data, "Logical Performed DropEffect", DROPEFFECT_MOVE.0);
            DROPEFFECT_NONE
        } else {
            effect_of(does)
        };
        unsafe { *effect = result };
        Ok(())
    }
}

/// Files in the folder for temporary ones may be deleted as soon as the program that they come from hears that
/// they were taken. It hears that only when they are copied. The window can be used meanwhile.
fn wait_for(id: u64) {
    let mut message = MSG::default();
    while with_app(|app| app.goes_on(id)) == Some(true) {
        unsafe {
            if !GetMessageW(&mut message, None, 0, 0).as_bool() {
                PostQuitMessage(0);
                return;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

/// The page moved below the mouse, or a panel opened.
pub fn timed() {
    let answer = with_app(|app| app.held_timed()).flatten();
    if let Some(answer) = answer {
        say(&answer);
    }
}

// Words ---------------------------------------------------------------------

/// Puts the words on what is dragged, for the picture at the mouse.
fn say(answer: &Answer) {
    let data = NOW.with_borrow_mut(|now| {
        let now = now.as_mut()?;
        if now.said == *answer {
            return None;
        }
        now.said = answer.clone();
        Some(now.data.clone())
    });
    let Some(data) = data else { return };
    let text = |s: &str| {
        let mut out = [0u16; 260];
        let units = s.encode_utf16().take(259);
        out.iter_mut().zip(units).for_each(|(to, unit)| *to = unit);
        out
    };
    let description = DROPDESCRIPTION {
        r#type: match answer.does {
            // The picture that the source has for that.
            None => DROPIMAGE_INVALID,
            Some(Does::Copy) => DROPIMAGE_COPY,
            Some(Does::Move | Does::Bin) => DROPIMAGE_MOVE,
        },
        szMessage: text(&answer.message),
        szInsert: text(&answer.name),
    };
    let start = (&raw const description).cast::<u8>();
    let bytes = unsafe { std::slice::from_raw_parts(start, size_of::<DROPDESCRIPTION>()) };
    put(&data, "DropDescription", bytes);
}

/// Whether Windows shows these words. It does not with programs that never asked for it.
fn shows_words(data: &IDataObject) -> bool {
    const ALLOWED: u32 = DSH_ALLOWDROPDESCRIPTIONTEXT.0 as u32;
    let flags = number(data, "DragSourceHelperFlags").unwrap_or(0);
    flags & ALLOWED != 0 && number(data, "DragWindow").is_some_and(|w| w != 0)
}

// Data ----------------------------------------------------------------------

fn format(name: &str) -> u16 {
    // These numbers never need more than 16 bits.
    unsafe { RegisterClipboardFormatW(&HSTRING::from(name)) as u16 }
}

fn in_memory(format: u16) -> FORMATETC {
    FORMATETC {
        cfFormat: format,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

/// What it holds in this format, if it hands it over in memory, as it was asked to.
fn read(data: &IDataObject, format: u16) -> Option<Vec<u8>> {
    unsafe {
        let mut medium = data.GetData(&in_memory(format)).ok()?;
        let mut bytes = None;
        if medium.tymed == TYMED_HGLOBAL.0 as u32 && !medium.u.hGlobal.is_invalid() {
            let memory = medium.u.hGlobal;
            let (start, size) = (GlobalLock(memory) as *const u8, GlobalSize(memory));
            if !start.is_null() {
                bytes = Some(std::slice::from_raw_parts(start, size).to_vec());
                let _ = GlobalUnlock(memory);
            }
        }
        ReleaseStgMedium(&mut medium);
        bytes
    }
}

fn number(data: &IDataObject, name: &str) -> Option<u32> {
    read(data, format(name))?
        .first_chunk()
        .map(|b| u32::from_le_bytes(*b))
}

/// The files it carries. None if it has something else, as a picture in a web page.
fn files(data: &IDataObject) -> Vec<Vec<u16>> {
    let bytes = read(data, CF_HDROP.0);
    bytes.and_then(|b| held::paths(&b)).unwrap_or_default()
}

/// What the source asks for. Asking for either is asking for nothing.
fn preferred(data: &IDataObject) -> Option<Does> {
    let wish = number(data, "Preferred DropEffect")?;
    match (wish & DROPEFFECT_COPY.0 != 0, wish & DROPEFFECT_MOVE.0 != 0) {
        (true, false) => Some(Does::Copy),
        (false, true) => Some(Does::Move),
        _ => None,
    }
}

fn put(data: &IDataObject, name: &str, bytes: &[u8]) {
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, bytes.len()) else {
            return;
        };
        let start = GlobalLock(memory) as *mut u8;
        let mut taken = false;
        if !start.is_null() {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), start, bytes.len());
            let _ = GlobalUnlock(memory);
            let medium = STGMEDIUM {
                tymed: TYMED_HGLOBAL.0 as u32,
                u: STGMEDIUM_0 { hGlobal: memory },
                pUnkForRelease: ManuallyDrop::new(None),
            };
            // If that works, the memory belongs to the data.
            taken = data
                .SetData(&in_memory(format(name)), &medium, true)
                .is_ok();
        }
        if !taken {
            let _ = GlobalFree(Some(memory));
        }
    }
}

fn put_number(data: &IDataObject, name: &str, value: u32) {
    put(data, name, &value.to_le_bytes());
}

// Out of the window ---------------------------------------------------------

/// Files that are ready to be dragged. A worker makes this.
pub struct Load {
    /// How the shell calls each of them.
    ids: Vec<Vec<u8>>,
    picture: Option<Picture>,
}

/// An ID list of the shell, which has to be freed.
struct Ids(*mut ITEMIDLIST);

impl Drop for Ids {
    fn drop(&mut self) {
        unsafe { ILFree(Some(self.0)) };
    }
}

impl Ids {
    fn of(path: &std::path::Path) -> Option<Ids> {
        let name = terminated(path.as_os_str());
        let mut ids = std::ptr::null_mut();
        let found = unsafe {
            SHParseDisplayName(PCWSTR(name.as_ptr()), None::<&IBindCtx>, &mut ids, 0, None)
        };
        (found.is_ok() && !ids.is_null()).then_some(Ids(ids))
    }

    fn within(&self, folder: &IShellFolder, name: &std::ffi::OsStr) -> Option<Ids> {
        let name = terminated(name);
        let (mut child, mut nothing) = (std::ptr::null_mut(), 0);
        unsafe {
            let name = PCWSTR(name.as_ptr());
            let none = None::<&IBindCtx>;
            let found = folder.ParseDisplayName(
                HWND::default(),
                none,
                name,
                None,
                &mut child,
                &mut nothing,
            );
            found.ok()?;
            let child = Ids(child);
            let all = ILCombine(Some(self.0), Some(child.0));
            (!all.is_null()).then_some(Ids(all))
        }
    }

    fn bytes(&self) -> Vec<u8> {
        unsafe {
            let size = ILGetSize(Some(self.0)) as usize;
            std::slice::from_raw_parts(self.0.cast::<u8>(), size).to_vec()
        }
    }
}

/// How the shell calls each of these. The error is the one that it does not find. Needs `Com`.
pub fn ids_of(paths: &[PathBuf]) -> std::result::Result<Vec<Vec<u8>>, PathBuf> {
    let mut last: Option<(PathBuf, Option<(Ids, IShellFolder)>)> = None;
    let mut ids = Vec::with_capacity(paths.len());
    for path in paths {
        let folder = path.parent().unwrap_or(path);
        if last.as_ref().is_none_or(|l| l.0 != folder) {
            let found = Ids::of(folder).and_then(|ids| {
                let none = (None::<&IShellFolder>, None::<&IBindCtx>);
                let folder = unsafe { SHBindToObject(none.0, ids.0, none.1) }.ok()?;
                Some((ids, folder))
            });
            last = Some((folder.to_path_buf(), found));
        }
        let folder = last.as_ref().and_then(|l| l.1.as_ref());
        let quick = folder
            .zip(path.file_name())
            .filter(|(_, name)| name.encode_wide().count() > 0)
            .and_then(|((ids, folder), name)| ids.within(folder, name));
        let found = quick.or_else(|| Ids::of(path)).ok_or(path)?;
        ids.push(found.bytes());
    }
    Ok(ids)
}

/// How the shell calls a file that need not be there.
pub fn ids_of_example(path: &std::path::Path) -> Option<Vec<u8>> {
    let name = terminated(path.as_os_str());
    let ids = Ids(unsafe { SHSimpleIDListFromPath(PCWSTR(name.as_ptr())) });
    (!ids.0.is_null()).then(|| ids.bytes())
}

/// The items themselves.
pub fn items_of(ids: &[Vec<u8>]) -> Result<IShellItemArray> {
    let ids: Vec<*const ITEMIDLIST> = ids.iter().map(|i| i.as_ptr().cast()).collect();
    unsafe { SHCreateShellItemArrayFromIDLists(&ids) }
}

impl Load {
    /// For what lies in the Recycle Bin: only this window knows what is dragged, and no other program gets a file.
    pub fn only_here(picture: Option<Picture>) -> Load {
        Load {
            ids: Vec::new(),
            picture,
        }
    }

    /// The error is the item that the shell does not find. Needs `Com`.
    pub fn new(paths: &[PathBuf], picture: Option<Picture>) -> std::result::Result<Load, PathBuf> {
        let ids = ids_of(paths)?;
        Ok(Load { ids, picture })
    }
}

/// Lets Windows drag the files that are ready, and comes back when that is over.
pub fn drag_out(window: HWND) {
    let Some((load, may_move)) = with_app(|app| app.takes_off()).flatten() else {
        return;
    };
    let _ = carry(window, &load, may_move);
    NOW.set(None);
    with_app(|app| app.has_landed());
}

fn carry(window: HWND, load: &Load, may_move: bool) -> Result<()> {
    unsafe {
        let data: IDataObject = match load.ids.is_empty() {
            true => SHCreateDataObject(None, None, None::<&IDataObject>)?,
            false => items_of(&load.ids)?.BindToHandler(None::<&IBindCtx>, &BHID_DataObject)?,
        };
        if let Some(picture) = &load.picture {
            show(&data, picture);
        }
        let mut allowed = DROPEFFECT_COPY | DROPEFFECT_LINK;
        if load.ids.is_empty() {
            allowed = DROPEFFECT_MOVE;
        } else if may_move {
            allowed |= DROPEFFECT_MOVE;
        }
        // Should the other program want us to delete what it has copied, that does not happen.
        SHDoDragDrop(Some(window), &data, None::<&IDropSource>, allowed)?;
    }
    Ok(())
}

/// The picture at the mouse, beside which Windows then also writes what letting go does.
fn show(data: &IDataObject, picture: &Picture) {
    let (w, h) = (picture.width as i32, picture.height as i32);
    unsafe {
        let helper = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER);
        let Ok(helper): Result<IDragSourceHelper2> = helper else {
            return;
        };
        let _ = helper.SetFlags(DSH_ALLOWDROPDESCRIPTIONTEXT.0 as u32);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                // From the top down.
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            return;
        };
        let size = (w * h * 4) as usize;
        if !bits.is_null() && picture.pixels.len() >= size {
            std::ptr::copy_nonoverlapping(picture.pixels.as_ptr(), bits.cast(), size);
        }
        let image = SHDRAGIMAGE {
            sizeDragImage: SIZE { cx: w, cy: h },
            ptOffset: POINT {
                x: w / 2,
                y: h * 7 / 8,
            },
            hbmpDragImage: bitmap,
            crColorKey: COLORREF(u32::MAX),
        };
        // The bitmap belongs to Windows if that works.
        if helper.InitializeFromBitmap(&image, data).is_err() {
            let _ = DeleteObject(bitmap.into());
        }
    }
}
