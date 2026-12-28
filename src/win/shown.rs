//! "Show in folder" of other programs. They ask Windows to open a folder and select a file in it. Windows opens the
//! folder with us, waits until a window says that it shows it, and then asks that window to select the file. This is
//! that window's answer: it is entered in the list that Windows has of windows with folders, and passes on what is
//! asked for. Without it the other program would wait for 20 seconds, and nothing would be selected.
//!
//! What Windows asks for was found out with `scripts/in-place.ps1`. It all happens on a thread of its own, because
//! Windows Explorer has the list and may be slow.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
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
    BOOL, BSTR, GUID, HRESULT, HSTRING, IUnknown, Interface, PCWSTR, Ref, Result, implement,
};

use super::{News, Post};

/// Something waits in the channel.
const LOOK: u32 = WM_APP;
/// The window only waits so long for it at the end.
const AT_MOST: Duration = Duration::from_millis(500);

enum Tell {
    /// The window shows another folder, or none.
    Now(Option<PathBuf>),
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
            let _ = answer(first, &post, &tells);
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

fn answer(first: PathBuf, post: &Post, tells: &Receiver<Tell>) -> Result<()> {
    unsafe {
        let list: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let folder = Folder::of(&first)?;
        let (place, nothing) = (folder.variant()?, VARIANT::default());
        let window = post.window();
        let here: Here = Arc::new(Mutex::new(Some(first)));
        // Who waits for the folder is told of a window only if it was announced before. Windows knows by the thread
        // of the window, which is not this one, that both are the same.
        let thread = GetWindowThreadProcessId(window, None) as i32;
        let pending = list.RegisterPending(thread, &place, &nothing, SWC_BROWSER);
        let seen: IWebBrowserApp = Seen {
            post: post.clone(),
            here: here.clone(),
        }
        .into();
        let cookie = match list.Register(&seen, window.0 as i32, SWC_BROWSER) {
            Ok(cookie) => cookie,
            Err(e) => {
                // Left there, it would keep everyone waiting who wants to see something in this folder.
                if let Ok(pending) = pending {
                    let _ = list.Revoke(pending);
                }
                return Err(e);
            }
        };
        let _ = list.OnNavigate(cookie, &place);
        let mut message = MSG::default();
        'all: while GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
            let mut last = None;
            while let Ok(tell) = tells.try_recv() {
                match tell {
                    Tell::Now(folder) => last = Some(folder),
                    Tell::End => break 'all,
                }
            }
            if let Some(folder) = last {
                here.lock().unwrap().clone_from(&folder);
                let place = folder.and_then(|f| Folder::of(&f).ok()?.variant().ok());
                let _ = list.OnNavigate(cookie, &place.unwrap_or_default());
            }
        }
        list.Revoke(cookie)
    }
}

/// The whole path of something that is named from its folder on.
fn file_in(folder: &Path, item: *const ITEMIDLIST) -> Result<PathBuf> {
    let folder = Folder::of(folder)?;
    unsafe {
        let whole = Folder(ILCombine(Some(folder.0), Some(item)));
        if whole.0.is_null() {
            return Err(E_FAIL.into());
        }
        let name = SHGetNameFromIDList(whole.0, SIGDN_DESKTOPABSOLUTEPARSING)?;
        let path = PathBuf::from(file_explorer::listing::os_string(name.as_wide()));
        CoTaskMemFree(Some(name.0.cast()));
        Ok(path)
    }
}

#[track_caller]
fn no<T>() -> Result<T> {
    #[cfg(test)]
    println!(
        "not answered, line {}",
        std::panic::Location::caller().line()
    );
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
        #[cfg(test)]
        println!("document");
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
        #[cfg(test)]
        println!("HWND");
        Ok(SHANDLE_PTR(self.post.window().0 as isize))
    }
    fn Visible(&self) -> Result<VARIANT_BOOL> {
        #[cfg(test)]
        println!("visible");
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
        #[cfg(test)]
        println!("query service {:?}", unsafe { *face });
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
        #[cfg(test)]
        println!(
            "select item {how:x} {:?}",
            self.here.lock().unwrap().clone().map(|h| file_in(&h, item))
        );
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
            let last = ILFindLastID(whole.0);
            let how = SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0 | SVSI_ENSUREVISIBLE.0 | SVSI_FOCUSED.0;
            view.SelectItem(last, how as u32).unwrap();
        }
        assert!(matches!(news.try_recv(), Ok(News::Show(f, true)) if f == file));
        let place = Folder::of(&folder).unwrap().variant().unwrap();
        drop(place);
    }

    /// Lets the window live as long.
    fn wait(time: Duration) {
        let began = std::time::Instant::now();
        let mut message = MSG::default();
        while began.elapsed() < time {
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&message) };
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// With the real list of Windows, where a program asks for a file in a window that is there already. Each step
    /// is written down, since nothing here can be seen on a screen.
    #[test]
    #[ignore = "needs Windows Explorer"]
    fn windows_finds_the_window_and_forgets_it() {
        let _com = super::super::shell::Com::start();
        let file = std::env::current_exe().unwrap();
        let folder = file.parent().unwrap().to_path_buf();
        let place = Folder::of(&folder).unwrap().variant().unwrap();
        let nothing = VARIANT::default();
        unsafe {
            let window = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                windows::core::w!("STATIC"),
                windows::core::w!("shown"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                0,
                0,
                300,
                200,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let list: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).unwrap();
            let there = |when: &str| {
                let mut found = 0;
                let options = SWFO_INCLUDEPENDING;
                let one = list.FindWindowSW(&place, &nothing, SWC_BROWSER, &mut found, options);
                println!("{when}: window {found:x}, {:?}", one.map(|_| ()));
                found
            };
            there("before");
            let (sender, news) = channel();
            let post = Post {
                sender,
                window: window.0 as usize,
            };
            let shown = Shown::new(folder.clone(), post).unwrap();
            wait(Duration::from_secs(1));
            assert_eq!(there("while it is shown"), window.0 as i32);
            let began = std::time::Instant::now();
            // Another program would ask, while this window goes on.
            let (done, asked) = channel();
            let name = file.clone();
            std::thread::spawn(move || {
                let _com = super::super::shell::Com::start();
                let whole = Folder::of(&name).unwrap();
                let _ = done.send(SHOpenFolderAndSelectItems(whole.0, None, 0));
            });
            let asked = loop {
                wait(Duration::from_millis(1));
                if let Ok(asked) = asked.try_recv() {
                    break asked;
                }
            };
            println!("asked for a file: {asked:?} after {:?}", began.elapsed());
            let told = news.recv_timeout(Duration::from_secs(2));
            match told {
                Ok(News::Show(f, alone)) => assert_eq!((f, alone), (file, true)),
                Ok(_) => panic!("something else was told"),
                Err(e) => panic!("nothing was told: {e}"),
            }
            let began = std::time::Instant::now();
            shown.end();
            println!("ended after {:?}", began.elapsed());
            assert_eq!(there("afterwards"), 0);
            let _ = DestroyWindow(window);
        }
    }
}
