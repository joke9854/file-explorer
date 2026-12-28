//! The window of Windows for sharing files. It has to belong to a window that can be seen, so ours asks for it itself and not
//! the process for the menus.

use std::path::PathBuf;

use windows::ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager};
use windows::Foundation::TypedEventHandler;
use windows::Storage::{IStorageItem, StorageFile};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::Shell::IDataTransferManagerInterop;
use windows::core::{AgileReference, HSTRING, Interface, Result, factory};
use windows_collections::IIterable;

/// Files as Windows wants them for it, and what they are called.
pub struct Ready {
    files: Vec<AgileReference<IStorageItem>>,
    title: HSTRING,
}

/// Asks Windows for the files, which can take a moment. Their contents are not read. Not for the thread of the window.
pub fn prepare(paths: Vec<PathBuf>) -> Result<Ready> {
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let name = paths.first().and_then(|p| p.file_name());
    let mut title = name.unwrap_or_default().to_string_lossy().into_owned();
    if paths.len() > 1 {
        title += &format!(" + {}", paths.len() - 1);
    }
    let files = paths.iter().map(|path| {
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?;
        AgileReference::new(&file.join()?.cast::<IStorageItem>()?)
    });
    Ok(Ready {
        files: files.collect::<Result<_>>()?,
        title: title.into(),
    })
}

pub fn is_there() -> bool {
    DataTransferManager::IsSupported().unwrap_or(false)
}

/// Opens it. Windows then asks what is to be shared, now or a little later.
pub fn show(window: HWND, ready: Ready) -> Result<()> {
    let maker = factory::<DataTransferManager, IDataTransferManagerInterop>()?;
    let manager: DataTransferManager = unsafe { maker.GetForWindow(window)? };
    let Ready { files, title } = ready;
    let give = move |args: &DataRequestedEventArgs| -> Result<()> {
        let data = args.Request()?.Data()?;
        data.Properties()?.SetTitle(&title)?;
        let files = files.iter().map(|f| f.resolve().map(Some));
        let files: Vec<_> = files.collect::<Result<_>>()?;
        data.SetStorageItemsReadOnly(&IIterable::from_marshaled(files)?)
    };
    // The one before is for other files.
    thread_local!(static LAST: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) });
    if let Some(last) = LAST.take() {
        let _ = manager.RemoveDataRequested(last);
    }
    let handler =
        TypedEventHandler::new(move |_, args: windows::core::Ref<DataRequestedEventArgs>| {
            args.as_ref().map_or(Ok(()), &give)
        });
    LAST.set(Some(manager.DataRequested(&handler)?));
    unsafe { maker.ShowShareUIForWindow(window) }
}
