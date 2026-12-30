//! "Show in folder" of other programs. They ask Windows to open a folder and select a file in it. Windows opens the
//! folder with us, waits until a window says that it shows it, and then asks that window to select the file. This is
//! that window's answer: it is entered in the list that Windows has of windows with folders, and passes on what is
//! asked for. Without it the other program would wait for 20 seconds, and nothing would be selected.
//!
//! What Windows asks for was found out with `scripts/in-place.ps1`. It all happens on a thread of its own, because
//! Windows Explorer has the list and may be slow. When Explorer ends, by itself or because the person ended it, the list is lost with
//! it, so we enter the window again as soon as there is a new taskbar.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::System::Variant::*;
use windows::Win32::UI::Controls::LPFNSVADDPROPSHEETPAGE;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{
    BOOL, BSTR, GUID, HRESULT, HSTRING, IUnknown, Interface, PCWSTR, Ref, Result, implement, w,
};

use super::{News, Post};

/// Something waits in the channel.
const LOOK: u32 = WM_APP;
/// Explorer may not have its list yet when the taskbar is there. So often it is tried again, after so many milliseconds.
const TIMES: u32 = 20;
const AFTER: u32 = 500;
/// The window only waits so long for it at the end.
const AT_MOST: Duration = Duration::from_millis(500);

enum Tell {
    /// The window shows another folder, or none.
    Now(Option<PathBuf>),
    /// There is a new Windows Explorer, which knows nothing of the window.
    Again,
    End,
}

pub struct Shown {
    to: Sender<Tell>,
    thread: u32,
    ended: Receiver<()>,
    /// What was told last.
    now: Option<PathBuf>,
}

impl Shown {
    pub fn new(folder: PathBuf, post: Post) -> Option<Shown> {
        let (to, tells) = channel();
        let (say, thread) = channel();
        let (end, ended) = channel();
        let first = folder.clone();
        std::thread::spawn(move || {
            unsafe {
                // So that there is a queue before anyone is told of this thread.
                let mut message = MSG::default();
                let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
                let _ = say.send(GetCurrentThreadId());
            }
            let _com = super::shell::Com::start();
            // Without the list of Windows, only nothing gets selected.
            answer(first, &post, &tells);
            let _ = end.send(());
        });
        Some(Shown {
            to,
            thread: thread.recv().ok()?,
            ended,
            now: Some(folder),
        })
    }

    fn tell(&self, tell: Tell) {
        let _ = self.to.send(tell);
        let _ = unsafe { PostThreadMessageW(self.thread, LOOK, WPARAM(0), LPARAM(0)) };
    }

    pub fn now(&mut self, folder: Option<&PathBuf>) {
        if self.now.as_ref() != folder {
            self.now = folder.cloned();
            self.tell(Tell::Now(folder.cloned()));
        }
    }

    pub fn again(&self) {
        self.tell(Tell::Again);
    }

    /// Takes the window from the list. Called when it is gone already.
    pub fn end(self) {
        self.tell(Tell::End);
        let _ = self.ended.recv_timeout(AT_MOST);
    }
}

/// A folder as the shell names it.
struct Folder(*mut ITEMIDLIST);

impl Folder {
    fn of(path: &Path) -> Result<Folder> {
        let mut id = std::ptr::null_mut();
        let name = HSTRING::from(path.as_os_str());
        unsafe { SHParseDisplayName(&name, None::<&IBindCtx>, &mut id, 0, None)? };
        Ok(Folder(id))
    }

    /// The way from the desktop through the drives, as browsers name folders. For Downloads, Documents and the like
    /// this is another name than the usual one, and Windows does not see that both mean the same.
    fn through_the_drives(path: &Path) -> Result<Folder> {
        let mut id = std::ptr::null_mut();
        let name = HSTRING::from(path.as_os_str());
        unsafe {
            SHGetDesktopFolder()?.ParseDisplayName(
                HWND::default(),
                None::<&IBindCtx>,
                &name,
                None,
                &mut id,
                std::ptr::null_mut(),
            )?
        };
        Ok(Folder(id))
    }

    /// All names that other programs may give this folder.
    fn names(path: &Path) -> Vec<Folder> {
        let mut all: Vec<Folder> = Vec::new();
        for name in [Folder::of(path), Folder::through_the_drives(path)] {
            all.extend(
                name.ok()
                    .filter(|n| all.iter().all(|a| a.bytes() != n.bytes())),
            );
        }
        all
    }

    fn path(&self) -> Result<PathBuf> {
        let name = unsafe { SHGetNameFromIDList(self.0, SIGDN_DESKTOPABSOLUTEPARSING)? };
        let path = PathBuf::from(file_explorer::listing::os_string(unsafe { name.as_wide() }));
        unsafe { CoTaskMemFree(Some(name.0.cast())) };
        Ok(path)
    }

    fn bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.0.cast(), ILGetSize(Some(self.0)) as usize) }
    }

    fn variant(&self) -> Result<VARIANT> {
        unsafe { InitVariantFromBuffer(self.0.cast(), ILGetSize(Some(self.0))) }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.cast())) };
    }
}

/// The folder on screen, which everything that Windows asks for is about.
type Here = Arc<Mutex<Option<PathBuf>>>;

/// Our entries in the list that Windows has: one for each name of the folder on screen.
struct Entries {
    list: IShellWindows,
    post: Post,
    here: Here,
    all: Vec<i32>,
}

impl Entries {
    fn add(&mut self, place: &VARIANT) -> Result<()> {
        let window = self.post.window();
        let seen: IWebBrowserApp = Seen {
            post: self.post.clone(),
            here: self.here.clone(),
        }
        .into();
        unsafe {
            // Who waits for the folder is told of a window only if it was announced before. Windows knows by the
            // thread of the window, which is not this one, that both are the same.
            let thread = GetWindowThreadProcessId(window, None) as i32;
            let nothing = VARIANT::default();
            let pending = (self.list).RegisterPending(thread, place, &nothing, SWC_BROWSER);
            match self.list.Register(&seen, window.0 as i32, SWC_BROWSER) {
                Ok(cookie) => {
                    self.all.push(cookie);
                    let _ = self.list.OnNavigate(cookie, place);
                    Ok(())
                }
                Err(e) => {
                    // Left there, it would keep everyone waiting who wants to see something in this folder.
                    if let Ok(pending) = pending {
                        let _ = self.list.Revoke(pending);
                    }
                    Err(e)
                }
            }
        }
    }

    /// The window shows this folder now, or none.
    fn show(&mut self, folder: Option<PathBuf>) -> Result<()> {
        let names = folder.as_deref().map(Folder::names).unwrap_or_default();
        *self.here.lock().unwrap() = folder;
        let mut places: Vec<_> = names.iter().filter_map(|n| n.variant().ok()).collect();
        if places.is_empty() {
            places.push(VARIANT::default());
        }
        for cookie in self.all.drain(places.len().min(self.all.len())..) {
            let _ = unsafe { self.list.Revoke(cookie) };
        }
        for (i, place) in places.iter().enumerate() {
            match self.all.get(i) {
                Some(&cookie) => {
                    let _ = unsafe { self.list.OnNavigate(cookie, place) };
                }
                // Without the second name, most still works.
                None => match self.add(place) {
                    Err(e) if i == 0 => return Err(e),
                    _ => {}
                },
            }
        }
        Ok(())
    }
}

impl Drop for Entries {
    fn drop(&mut self) {
        for cookie in self.all.drain(..) {
            let _ = unsafe { self.list.Revoke(cookie) };
        }
    }
}

/// Every window is told this by a new Windows Explorer, when its taskbar is there.
pub fn is_new_explorer(msg: u32) -> bool {
    static NUMBER: OnceLock<u32> = OnceLock::new();
    // Numbers below are never of messages with a name.
    msg >= 0xC000
        && msg == *NUMBER.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

fn enter(folder: &Option<PathBuf>, post: &Post) -> Result<Entries> {
    let list = unsafe { CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)? };
    let mut entries = Entries {
        list,
        post: post.clone(),
        here: Here::default(),
        all: Vec::new(),
    };
    entries.show(folder.clone())?;
    Ok(entries)
}

fn answer(first: PathBuf, post: &Post, tells: &Receiver<Tell>) {
    let mut now = Some(first);
    let mut entries = enter(&now, post).ok();
    let mut left = 0;
    let mut message = MSG::default();
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {
        unsafe { DispatchMessageW(&message) };
        let mut changed = false;
        while let Ok(tell) = tells.try_recv() {
            match tell {
                Tell::Now(folder) => {
                    now = folder;
                    changed = true;
                }
                Tell::Again => {
                    entries = None;
                    left = TIMES;
                }
                Tell::End => return,
            }
        }
        if left > 0 {
            entries = enter(&now, post).ok();
            left = if entries.is_some() { 0 } else { left - 1 };
            if left > 0 {
                unsafe { SetTimer(None, 0, AFTER, Some(once)) };
            }
        } else if changed && let Some(e) = &mut entries {
            // Without Windows Explorer this fails. It is entered again when that is back.
            if e.show(now.clone()).is_err() {
                entries = None;
            }
        }
    }
}

/// Only wakes the loop.
unsafe extern "system" fn once(_: HWND, _: u32, timer: usize, _: u32) {
    let _ = unsafe { KillTimer(None, timer) };
}

/// The whole path of something that is named from its folder on. Browsers name it from the desktop on, and Windows passes that on as it is.
/// The last part fits only the name of the folder that it came with: in the folder of the person, both kinds look different.
fn file_in(folder: &Path, item: *const ITEMIDLIST) -> Result<PathBuf> {
    let names = Folder::names(folder);
    let joined = (names.iter()).map(|n| Folder(unsafe { ILCombine(Some(n.0), Some(item)) }));
    let whole = std::iter::once(Folder(unsafe { ILClone(item) }));
    let all = joined.chain(whole).filter(|f| !f.0.is_null());
    let mut all: Vec<PathBuf> = all.filter_map(|f| f.path().ok()).collect();
    // Windows may write the folder in another way than we do.
    let usual = names.first().and_then(|n| n.path().ok());
    let home = |p: &PathBuf| {
        let above = p.parent().map(|a| a.as_os_str());
        let same = |f: &Path| above.is_some_and(|a| a.eq_ignore_ascii_case(f));
        same(folder) || usual.as_deref().is_some_and(same)
    };
    let at = all.iter().position(home).unwrap_or(0);
    if all.is_empty() {
        return Err(E_FAIL.into());
    }
    Ok(all.swap_remove(at))
}

fn no<T>() -> Result<T> {
    Err(E_NOTIMPL.into())
}

/// The window as Windows knows windows with folders. Only its handle and its document are asked for.
#[implement(IWebBrowserApp)]
struct Seen {
    post: Post,
    here: Here,
}

impl IDispatch_Impl for Seen_Impl {
    fn GetTypeInfoCount(&self) -> Result<u32> {
        Ok(0)
    }
    fn GetTypeInfo(&self, _: u32, _: u32) -> Result<ITypeInfo> {
        no()
    }
    fn GetIDsOfNames(
        &self,
        _: *const GUID,
        _: *const PCWSTR,
        _: u32,
        _: u32,
        _: *mut i32,
    ) -> Result<()> {
        no()
    }
    fn Invoke(
        &self,
        _: i32,
        _: *const GUID,
        _: u32,
        _: DISPATCH_FLAGS,
        _: *const DISPPARAMS,
        _: *mut VARIANT,
        _: *mut EXCEPINFO,
        _: *mut u32,
    ) -> Result<()> {
        no()
    }
}

/// Everything that Windows never asked for in the tests.
macro_rules! nothing {
    ($($name:ident($($t:ty),*) -> $r:ty;)*) => {
        $(fn $name(&self $(, _: $t)*) -> Result<$r> { no() })*
    };
}

impl IWebBrowser_Impl for Seen_Impl {
    fn Document(&self) -> Result<IDispatch> {
        let (post, here) = (self.post.clone(), self.here.clone());
        Ok(Page { post, here }.into())
    }
    nothing! {
        GoBack() -> ();
        GoForward() -> ();
        GoHome() -> ();
        GoSearch() -> ();
        Navigate(&BSTR, *const VARIANT, *const VARIANT, *const VARIANT, *const VARIANT) -> ();
        Refresh() -> ();
        Refresh2(*const VARIANT) -> ();
        Stop() -> ();
        Application() -> IDispatch;
        Parent() -> IDispatch;
        Container() -> IDispatch;
        TopLevelContainer() -> VARIANT_BOOL;
        Type() -> BSTR;
        Left() -> i32;
        SetLeft(i32) -> ();
        Top() -> i32;
        SetTop(i32) -> ();
        Width() -> i32;
        SetWidth(i32) -> ();
        Height() -> i32;
        SetHeight(i32) -> ();
        LocationName() -> BSTR;
        LocationURL() -> BSTR;
        Busy() -> VARIANT_BOOL;
    }
}

impl IWebBrowserApp_Impl for Seen_Impl {
    fn HWND(&self) -> Result<SHANDLE_PTR> {
        Ok(SHANDLE_PTR(self.post.window().0 as isize))
    }
    fn Visible(&self) -> Result<VARIANT_BOOL> {
        Ok(VARIANT_TRUE)
    }
    nothing! {
        Quit() -> ();
        ClientToWindow(*mut i32, *mut i32) -> ();
        PutProperty(&BSTR, &VARIANT) -> ();
        GetProperty(&BSTR) -> VARIANT;
        Name() -> BSTR;
        FullName() -> BSTR;
        Path() -> BSTR;
        SetVisible(VARIANT_BOOL) -> ();
        StatusBar() -> VARIANT_BOOL;
        SetStatusBar(VARIANT_BOOL) -> ();
        StatusText() -> BSTR;
        SetStatusText(&BSTR) -> ();
        ToolBar() -> i32;
        SetToolBar(i32) -> ();
        MenuBar() -> VARIANT_BOOL;
        SetMenuBar(VARIANT_BOOL) -> ();
        FullScreen() -> VARIANT_BOOL;
        SetFullScreen(VARIANT_BOOL) -> ();
    }
}

/// What the window shows, which is only asked for the view in it.
#[implement(IDispatch, IServiceProvider)]
struct Page {
    post: Post,
    here: Here,
}

impl IDispatch_Impl for Page_Impl {
    fn GetTypeInfoCount(&self) -> Result<u32> {
        Ok(0)
    }
    fn GetTypeInfo(&self, _: u32, _: u32) -> Result<ITypeInfo> {
        no()
    }
    fn GetIDsOfNames(
        &self,
        _: *const GUID,
        _: *const PCWSTR,
        _: u32,
        _: u32,
        _: *mut i32,
    ) -> Result<()> {
        no()
    }
    fn Invoke(
        &self,
        _: i32,
        _: *const GUID,
        _: u32,
        _: DISPATCH_FLAGS,
        _: *const DISPPARAMS,
        _: *mut VARIANT,
        _: *mut EXCEPINFO,
        _: *mut u32,
    ) -> Result<()> {
        no()
    }
}

impl IServiceProvider_Impl for Page_Impl {
    fn QueryService(&self, _: *const GUID, face: *const GUID, to: *mut *mut c_void) -> Result<()> {
        let (post, here) = (self.post.clone(), self.here.clone());
        let view: IShellView = View { post, here }.into();
        let view: IUnknown = view.cast()?;
        unsafe { view.query(face, to).ok() }
    }
}

/// Selects what it is told to.
#[implement(IShellView)]
struct View {
    post: Post,
    here: Here,
}

impl IOleWindow_Impl for View_Impl {
    fn GetWindow(&self) -> Result<HWND> {
        Ok(self.post.window())
    }
    fn ContextSensitiveHelp(&self, _: BOOL) -> Result<()> {
        no()
    }
}

impl IShellView_Impl for View_Impl {
    fn SelectItem(&self, item: *const ITEMIDLIST, how: u32) -> Result<()> {
        // Something may be deselected first, without a file.
        if !item.is_null() && how & SVSI_SELECT.0 as u32 != 0 {
            let here = self.here.lock().unwrap().clone();
            let file = file_in(&here.ok_or(E_FAIL)?, item)?;
            let alone = how & SVSI_DESELECTOTHERS.0 as u32 != 0;
            self.post.send(News::Show(file, alone));
        }
        Ok(())
    }
    fn TranslateAccelerator(&self, _: *const MSG) -> HRESULT {
        S_FALSE
    }
    fn UIActivate(&self, _: u32) -> Result<()> {
        Ok(())
    }
    nothing! {
        EnableModeless(BOOL) -> ();
        Refresh() -> ();
        CreateViewWindow(Ref<IShellView>, *const FOLDERSETTINGS, Ref<IShellBrowser>, *const RECT) -> HWND;
        DestroyViewWindow() -> ();
        GetCurrentInfo() -> FOLDERSETTINGS;
        AddPropertySheetPages(u32, LPFNSVADDPROPSHEETPAGE, LPARAM) -> ();
        SaveViewState() -> ();
        GetItemObject(&_SVGIO, *const GUID, *mut *mut c_void) -> ();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Asks what Windows asks, in the same order.
    #[test]
    fn a_file_is_passed_on() {
        let _com = super::super::shell::Com::start();
        let (sender, news) = channel();
        let post = Post { sender, window: 0 };
        let file = std::env::current_exe().unwrap();
        let folder = file.parent().unwrap().to_path_buf();
        let here = Arc::new(Mutex::new(Some(folder.clone())));
        let seen: IWebBrowserApp = Seen { post, here }.into();
        let whole = Folder::of(&file).unwrap();
        unsafe {
            assert_eq!(seen.HWND().unwrap().0, 0);
            let page: IServiceProvider = seen.Document().unwrap().cast().unwrap();
            let view: IShellView = page.QueryService(&GUID::zeroed()).unwrap();
            let how = SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0 | SVSI_ENSUREVISIBLE.0 | SVSI_FOCUSED.0;
            // The last part, and the whole path from the desktop on, as browsers give it.
            for item in [ILFindLastID(whole.0), whole.0] {
                view.SelectItem(item, how as u32).unwrap();
                assert!(matches!(news.try_recv(), Ok(News::Show(f, true)) if f == file));
            }
        }
        let place = Folder::of(&folder).unwrap().variant().unwrap();
        drop(place);
    }

    /// The folder of the person has two names, and what lies in it is named differently in each. Only looks.
    #[test]
    fn what_lies_in_the_folder_of_the_person_is_found() {
        let _com = super::super::shell::Com::start();
        let folder = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
        let mut tried = 0;
        for entry in std::fs::read_dir(&folder).unwrap().flatten().take(60) {
            let file = entry.path();
            let drives = Folder::through_the_drives(&file).unwrap();
            let usual = Folder::of(&file).unwrap();
            let parent = Folder::of(&folder).unwrap();
            // Documents and the like do not lie in it by their usual name.
            let lies = unsafe { ILIsParent(parent.0, usual.0, true) }.as_bool();
            for whole in [Some(drives), lies.then_some(usual)].into_iter().flatten() {
                for item in [unsafe { ILFindLastID(whole.0) }, whole.0] {
                    let found = file_in(&folder, item);
                    assert_eq!(found.as_ref().ok(), Some(&file), "{found:?}");
                    tried += 1;
                }
            }
        }
        assert!(tried > 0);
    }
}
