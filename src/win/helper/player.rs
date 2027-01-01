//! Videos and sounds, played by the Media Engine of Windows. Sound goes straight to the speakers,
//! and frames go to the window one at a time, already as small as they are shown.

use std::ffi::c_void;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{E_FAIL, HMODULE, RECT, S_OK};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::{IDXGIAdapter3, IDXGIDevice};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::Storage::EnhancedStorage::*;
use windows::Win32::System::Com::StructuredStorage::{PropVariantToGUID, PropVariantToString};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::core::{BSTR, GUID, HRESULT, IUnknown, Interface, PCWSTR, Result, implement, s, w};

use super::Out;
use super::files;
use crate::win::system::{attributes, graphics_memory, terminated};
use file_explorer::listing;
use file_explorer::messages::{Ask, Codec, Detail, Pixels, Tell, Why};
use file_explorer::picture;

/// How often the time is told.
const TELLS: Duration = Duration::from_millis(200);
/// How often to look for a new frame. Windows waits a little longer than it is told to.
const LOOKS: Duration = Duration::from_millis(4);

type Facts = ((u32, u32), f64);

/// Dimensions and length, as Windows knows them without playing. Zero if it does not.
pub fn facts(path: &Path) -> std::result::Result<Facts, Why> {
    detail(path).map(|d| (d.size, d.seconds))
}

/// The same, and who made it.
pub fn detail(path: &Path) -> std::result::Result<Detail, Why> {
    if listing::only_online(attributes(path).ok_or(Why::Unreadable)?) {
        return Err(Why::Online);
    }
    let name = terminated(path.as_os_str());
    let store: Result<IPropertyStore> =
        unsafe { SHGetPropertyStoreFromParsingName(PCWSTR(name.as_ptr()), None, GPS_BESTEFFORT) };
    let Ok(store) = store else {
        return Ok(Detail::default());
    };
    let get = |key| unsafe { store.GetValue(key) }.unwrap_or_default();
    let number = |key| u32::try_from(&get(key)).unwrap_or(0);
    let ticks = u64::try_from(&get(&PKEY_Media_Duration)).unwrap_or(0);
    let size = (
        number(&PKEY_Video_FrameWidth),
        number(&PKEY_Video_FrameHeight),
    );
    let turned = matches!(number(&PKEY_Video_Orientation), 90 | 270);
    let size = if turned { (size.1, size.0) } else { size };
    // Several artists are in it one after the other, and more than fits is cut.
    let text = |key| {
        let mut text = [0u16; 256];
        let _ = unsafe { PropVariantToString(&get(key), &mut text) };
        let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
        text[..end].to_vec()
    };
    Ok(Detail {
        size,
        seconds: ticks as f64 / 1e7,
        taken: 0,
        rate: number(&PKEY_Video_FrameRate),
        artist: text(&PKEY_Music_Artist),
        album: text(&PKEY_Music_AlbumTitle),
        title: text(&PKEY_Title),
    })
}

pub enum Input {
    Ask(Ask),
    /// What the engine with this number has to say: the event and its two values.
    Event(u64, u32, usize, u32),
}

/// Why it does not play, and what Windows said.
type Fault = (Why, u32);

#[implement(IMFMediaEngineNotify)]
struct Notify(u64, Sender<Input>);

impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, event: u32, param1: usize, param2: u32) -> Result<()> {
        let _ = self.1.send(Input::Event(self.0, event, param1, param2));
        Ok(())
    }
}

/// Runs until the helper ends.
pub fn run(asks: Receiver<Input>, back: Sender<Input>, out: &Out) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut playing: Option<Playing> = None;
    loop {
        let wait = playing
            .as_ref()
            .map_or(Duration::from_secs(3600), |p| p.wait());
        let first = match asks.recv_timeout(wait) {
            Ok(first) => Some(first),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        // Of many places to go to, while the mouse drags, only the last one counts.
        let mut seek = None;
        for input in first.into_iter().chain(asks.try_iter()) {
            match input {
                Input::Ask(Ask::Play {
                    ticket,
                    path,
                    room,
                    volume,
                    video,
                }) => {
                    seek = None;
                    // The old one first, so that there is never more than one.
                    drop(playing.take());
                    out.tell(Tell::Began(ticket));
                    let order = Order {
                        ticket,
                        path: super::to_path(&path),
                        volume,
                        video,
                        card: video,
                    };
                    playing = start(order, room, None, &back, out);
                }
                Input::Ask(Ask::Stop) => playing = None,
                Input::Ask(Ask::Seek(to)) => seek = Some(to),
                Input::Ask(ask) => {
                    if let Some(p) = &mut playing {
                        p.asked(ask);
                    }
                }
                Input::Event(id, event, value, code) => {
                    if let Some(p) = playing.as_mut().filter(|p| p.id == id)
                        && let Err(fault) = p.happened(event, value, code, out)
                    {
                        playing = playing.and_then(|p| p.failed(fault, &back, out));
                    }
                }
            }
        }
        if let Some(p) = &mut playing {
            if let Some(to) = seek {
                p.seek(to);
            }
            if let Err(e) = p.step(out) {
                let fault = (Why::Damaged, e.code().0 as u32);
                playing = playing.and_then(|p| p.failed(fault, &back, out));
            }
        }
    }
}

/// What to play.
struct Order {
    ticket: u64,
    path: PathBuf,
    volume: f32,
    video: bool,
    /// Whether to try it with the graphics card.
    card: bool,
}

/// Starts it, if need be without the graphics card, or tells why that is not possible.
fn start(
    mut order: Order,
    room: (u32, u32),
    first: Option<f64>,
    back: &Sender<Input>,
    out: &Out,
) -> Option<Playing> {
    loop {
        match Playing::start(order, room, first, back) {
            Ok(new) => return Some(new),
            Err((old, _)) if old.card => order = Order { card: false, ..old },
            Err((old, (why, code))) => {
                out.tell(Tell::Failed {
                    ticket: old.ticket,
                    why,
                    code,
                });
                return None;
            }
        }
    }
}

struct Playing {
    /// Of its engine: what an earlier one says does not count.
    id: u64,
    order: Order,
    engine: Engine,
    graphics: Graphics,
    room: (u32, u32),
    /// Of the video, once it is known.
    size: (u32, u32),
    /// Where to go as soon as that is possible.
    first: Option<f64>,
    ready: bool,
    /// Windows has nothing for its sound.
    mute: bool,
    /// Whether the window has shown the last frame.
    taken: bool,
    /// Whether to send the frame again, for another size.
    again: bool,
    /// The state changed, or the time was told so long ago.
    news: bool,
    told: Instant,
}

/// The engine, which plays on until it is told to stop.
struct Engine(IMFMediaEngine);

impl Deref for Engine {
    type Target = IMFMediaEngine;

    fn deref(&self) -> &IMFMediaEngine {
        &self.0
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = unsafe { self.0.Shutdown() };
    }
}

/// Media Foundation is only loaded when something is played for the first time.
fn start_up() -> Result<()> {
    type Start = unsafe extern "system" fn(u32, u32) -> HRESULT;
    let start = super::function(w!("mfplat.dll"), s!("MFStartup")).ok_or(E_FAIL)?;
    // It counts how often it was called, and the helper ends without counting down.
    unsafe {
        let start: Start = std::mem::transmute(start);
        start(MF_VERSION, MFSTARTUP_FULL).ok()
    }
}

fn new_attributes() -> Result<IMFAttributes> {
    type Create = unsafe extern "system" fn(*mut *mut c_void, u32) -> HRESULT;
    let create = super::function(w!("mfplat.dll"), s!("MFCreateAttributes")).ok_or(E_FAIL)?;
    let mut out = std::ptr::null_mut();
    unsafe {
        let create: Create = std::mem::transmute(create);
        create(&mut out, 4).ok()?;
        Ok(IMFAttributes::from_raw(out))
    }
}

fn byte_stream(stream: &IStream) -> Result<IMFByteStream> {
    type Create = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
    let create = super::function(w!("mfplat.dll"), s!("MFCreateMFByteStreamOnStream"));
    let mut out = std::ptr::null_mut();
    unsafe {
        let create: Create = std::mem::transmute(create.ok_or(E_FAIL)?);
        create(stream.as_raw(), &mut out).ok()?;
        Ok(IMFByteStream::from_raw(out))
    }
}

/// Whether Windows has something that decodes this kind of sound or video.
fn has_decoder(sound: bool, kind: GUID) -> bool {
    if !sound {
        return transforms(MFMediaType_Video, MFT_CATEGORY_VIDEO_DECODER, kind, None);
    }
    // Windows calls it a decoder too when something only hands Dolby or DTS on, for a receiver that decodes it.
    [MFAudioFormat_PCM, MFAudioFormat_Float].iter().any(|to| {
        transforms(
            MFMediaType_Audio,
            MFT_CATEGORY_AUDIO_DECODER,
            kind,
            Some(*to),
        )
    })
}

/// Whether something of this category takes this kind, and makes that of it. When in doubt there is one: nothing may be said to
/// be missing that is there.
fn transforms(major: GUID, category: GUID, from: GUID, to: Option<GUID>) -> bool {
    type Find = unsafe extern "system" fn(
        GUID,
        u32,
        *const MFT_REGISTER_TYPE_INFO,
        *const MFT_REGISTER_TYPE_INFO,
        *mut *mut Option<IMFActivate>,
        *mut u32,
    ) -> HRESULT;
    let Some(find) = super::function(w!("mfplat.dll"), s!("MFTEnumEx")) else {
        return true;
    };
    let info = |kind| MFT_REGISTER_TYPE_INFO {
        guidMajorType: major,
        guidSubtype: kind,
    };
    let (from, to) = (info(from), to.map(info));
    let to = to.as_ref().map_or(std::ptr::null(), std::ptr::from_ref);
    let (mut all, mut count) = (std::ptr::null_mut(), 0);
    unsafe {
        let find: Find = std::mem::transmute(find);
        let flags = MFT_ENUM_FLAG_ALL.0 as u32;
        if find(category, flags, &from, to, &mut all, &mut count).is_err() {
            return true;
        }
        if !all.is_null() {
            for i in 0..count as usize {
                drop((*all.add(i)).take());
            }
            CoTaskMemFree(Some(all.cast()));
        }
    }
    count > 0
}

/// What the sounds and videos in it are made with. Known as soon as its length is.
fn streams(engine: &IMFMediaEngine) -> Vec<(bool, GUID)> {
    let Ok(engine) = engine.cast::<IMFMediaEngineEx>() else {
        return Vec::new();
    };
    let get = |i, key: &GUID| unsafe {
        let value = engine.GetStreamAttribute(i, key).ok()?;
        PropVariantToGUID(&value).ok()
    };
    let count = unsafe { engine.GetNumberOfStreams() }.unwrap_or(0);
    let all = (0..count).filter_map(|i| {
        let major = get(i, &MF_MT_MAJOR_TYPE)?;
        let sound = major == MFMediaType_Audio;
        if !sound && major != MFMediaType_Video {
            return None;
        }
        Some((sound, get(i, &MF_MT_SUBTYPE)?))
    });
    all.collect()
}

/// What the sounds or the videos among these are made with, if Windows has nothing for any of them.
fn lacks(all: &[(bool, GUID)], sound: bool) -> Option<Codec> {
    // With several languages, one that can be heard is enough.
    let mut of = all.iter().filter(|s| s.0 == sound).map(|s| s.1).peekable();
    let first = Codec::of(of.peek()?.to_u128())?;
    (!of.any(|kind| has_decoder(sound, kind))).then_some(first)
}

/// The same for a file that the engine refused.
fn lacking(order: &Order) -> Option<Codec> {
    let all = streams_in(&order.path).ok()?;
    let video = order.video.then(|| lacks(&all, false)).flatten();
    video.or_else(|| lacks(&all, true))
}

/// What is in a file, without decoding any of it.
fn streams_in(path: &Path) -> Result<Vec<(bool, GUID)>> {
    type Create = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;
    let create = super::function(
        w!("mfreadwrite.dll"),
        s!("MFCreateSourceReaderFromByteStream"),
    );
    let stream = files::open(path).map_err(|_| E_FAIL)?;
    let bytes = byte_stream(&stream)?;
    let mut out = std::ptr::null_mut();
    let reader = unsafe {
        let create: Create = std::mem::transmute(create.ok_or(E_FAIL)?);
        create(bytes.as_raw(), std::ptr::null_mut(), &mut out).ok()?;
        IMFSourceReader::from_raw(out)
    };
    let mut all = Vec::new();
    // No file has more that anybody would want.
    for i in 0..32 {
        let Ok(kind) = (unsafe { reader.GetNativeMediaType(i, 0) }) else {
            break;
        };
        let get = |key: &GUID| unsafe { kind.GetGUID(key) };
        let major = get(&MF_MT_MAJOR_TYPE)?;
        if major == MFMediaType_Audio || major == MFMediaType_Video {
            all.push((major == MFMediaType_Audio, get(&MF_MT_SUBTYPE)?));
        }
    }
    Ok(all)
}

impl Playing {
    fn start(
        order: Order,
        room: (u32, u32),
        first: Option<f64>,
        back: &Sender<Input>,
    ) -> std::result::Result<Playing, (Order, Fault)> {
        static ENGINES: AtomicU64 = AtomicU64::new(0);
        let id = ENGINES.fetch_add(1, Ordering::Relaxed);
        let stream = match files::open(&order.path) {
            Ok(stream) => stream,
            Err(why) => return Err((order, (why, 0))),
        };
        let make = || unsafe {
            let graphics = if order.card {
                Graphics::card()?
            } else {
                Graphics::None
            };
            start_up()?;
            let wishes = new_attributes()?;
            let notify: IMFMediaEngineNotify = Notify(id, back.clone()).into();
            wishes.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)?;
            if order.video {
                let format = DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32;
                wishes.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, format)?;
            }
            if let Graphics::Card { manager, .. } = &graphics {
                wishes.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, manager)?;
            }
            let class: IMFMediaEngineClassFactory =
                CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            let how = if order.video {
                0
            } else {
                MF_MEDIA_ENGINE_AUDIOONLY.0 as u32
            };
            let engine = Engine(class.CreateInstance(how, &wishes)?);
            engine.SetVolume(order.volume.clamp(0.0, 1.0) as f64)?;
            // The name only helps to recognise the kind of file.
            let name = BSTR::from(order.path.to_string_lossy().as_ref());
            engine
                .cast::<IMFMediaEngineEx>()?
                .SetSourceFromByteStream(&byte_stream(&stream)?, &name)?;
            engine.Play()?;
            Ok::<_, windows::core::Error>((engine, graphics))
        };
        match make() {
            Ok((engine, graphics)) => Ok(Playing {
                id,
                order,
                engine,
                graphics,
                room,
                size: (0, 0),
                first,
                ready: false,
                mute: false,
                taken: true,
                again: false,
                news: true,
                told: Instant::now(),
            }),
            // Editions of Windows without media features do not have the engine.
            Err(e) => Err((order, (Why::Unknown, e.code().0 as u32))),
        }
    }

    /// Tries once more without the graphics card, which not every video agrees with.
    fn failed(self, (why, code): Fault, back: &Sender<Input>, out: &Out) -> Option<Playing> {
        let ticket = self.order.ticket;
        if !self.order.card {
            out.tell(Tell::Failed { ticket, why, code });
            return None;
        }
        let at = unsafe { self.engine.GetCurrentTime() };
        let (order, room) = (self.order, self.room);
        drop(self.engine);
        start(
            Order {
                card: false,
                ..order
            },
            room,
            Some(at),
            back,
            out,
        )
    }

    fn wait(&self) -> Duration {
        let paused = unsafe { self.engine.IsPaused() }.as_bool();
        if self.size.0 > 0 && self.taken && (!paused || self.again) {
            LOOKS
        } else if paused && self.told.elapsed() > Duration::from_secs(2) {
            // Nothing happens until someone asks for it.
            Duration::from_secs(1)
        } else if paused && !self.news {
            // A frame may still come after going somewhere while paused.
            Duration::from_millis(40)
        } else {
            TELLS / 4
        }
    }

    fn asked(&mut self, ask: Ask) {
        unsafe {
            let _ = match ask {
                Ask::Room(w, h) => {
                    self.room = (w, h);
                    self.again = true;
                    Ok(())
                }
                Ask::Pause(true) => self.engine.Pause(),
                Ask::Pause(false) => {
                    if self.is_over() {
                        let _ = self.engine.SetCurrentTime(0.0);
                    }
                    self.engine.Play()
                }
                Ask::Volume(v) => self.engine.SetVolume(v.clamp(0.0, 1.0) as f64),
                Ask::Taken => {
                    self.taken = true;
                    Ok(())
                }
                _ => Ok(()),
            };
        }
        self.news = true;
    }

    fn seek(&mut self, to: f64) {
        if self.ready {
            let _ = unsafe { self.engine.SetCurrentTime(to.max(0.0)) };
        } else {
            self.first = Some(to);
        }
        self.news = true;
    }

    fn happened(
        &mut self,
        event: u32,
        value: usize,
        code: u32,
        out: &Out,
    ) -> std::result::Result<(), Fault> {
        match MF_MEDIA_ENGINE_EVENT(event as _) {
            MF_MEDIA_ENGINE_EVENT_ERROR => {
                let unknown = value == MF_MEDIA_ENGINE_ERR_SRC_NOT_SUPPORTED.0 as usize;
                let why = match HRESULT(code as i32) {
                    MF_E_NO_AUDIO_PLAYBACK_DEVICE => Why::Silent,
                    MF_E_CANNOT_CREATE_SINK if !self.order.video => Why::Silent,
                    // The engine tells nothing about a file that it cannot play.
                    _ if unknown => lacking(&self.order).map_or(Why::Unknown, Why::Lacks),
                    _ => Why::Damaged,
                };
                return Err((why, code));
            }
            // While it is paused, nothing else says that there is another frame.
            MF_MEDIA_ENGINE_EVENT_SEEKED => self.again = true,
            MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA => {
                self.ready = true;
                let (mut w, mut h) = (0, 0);
                unsafe {
                    if self.engine.HasVideo().as_bool() {
                        let _ = self.engine.GetNativeVideoSize(Some(&mut w), Some(&mut h));
                    }
                }
                self.size = if h > 0 { (w, h) } else { (0, 0) };
                if let Some(to) = self.first.take() {
                    self.seek(to);
                }
                if self.size.0 > 0
                    && let Some(codec) = self.lacks(true)
                {
                    self.is_mute(Some(codec), out);
                }
            }
            MF_MEDIA_ENGINE_EVENT_STREAMRENDERINGERROR
                if code == MF_MEDIA_ENGINE_STREAMTYPE_FAILED_AUDIO.0 as u32 && self.size.0 > 0 =>
            {
                // Without a device for sound, nothing is wrong with the video.
                if HRESULT(value as i32) != MF_E_NO_AUDIO_PLAYBACK_DEVICE {
                    let kind = streams(&self.engine).into_iter().find(|s| s.0);
                    self.is_mute(kind.and_then(|s| Codec::of(s.1.to_u128())), out);
                }
            }
            MF_MEDIA_ENGINE_EVENT_TIMEUPDATE => return Ok(()),
            _ => {}
        }
        self.news = true;
        Ok(())
    }

    /// What its sound or its video is made with, if Windows has nothing for that. Only for what is known by name: something
    /// else may be read in another way.
    fn lacks(&self, sound: bool) -> Option<Codec> {
        lacks(&streams(&self.engine), sound)
    }

    fn is_mute(&mut self, codec: Option<Codec>, out: &Out) {
        if !std::mem::replace(&mut self.mute, true) {
            let ticket = self.order.ticket;
            out.tell(Tell::Mute { ticket, codec });
        }
    }

    /// Whether it is at the end. Without its sound, the engine may not say so.
    fn is_over(&self) -> bool {
        unsafe {
            let left = self.engine.GetDuration() - self.engine.GetCurrentTime();
            self.engine.IsEnded().as_bool() || self.mute && left < 0.05
        }
    }

    /// Sends what is new: a frame, and the time now and then.
    fn step(&mut self, out: &Out) -> Result<()> {
        if self.size.0 > 0 && self.taken {
            let mut time = 0i64;
            // The usual way does not tell whether there is a new frame.
            let new = unsafe {
                (self.engine.vtable().OnVideoStreamTick)(self.engine.as_raw(), &mut time) == S_OK
            };
            if new || self.again {
                let size = picture::fit_box(self.size.0, self.size.1, self.room);
                let pixels = self.graphics.frame(&self.engine, size)?;
                let ticket = self.order.ticket;
                out.tell(Tell::Frame { ticket, pixels });
                self.taken = false;
                self.again = false;
            }
        }
        let playing = unsafe { !self.engine.IsPaused().as_bool() } && !self.is_over();
        if self.news || (playing && self.told.elapsed() >= TELLS) {
            self.news = false;
            self.told = Instant::now();
            let number = |v: f64| if v.is_finite() { v } else { 0.0 };
            out.tell(Tell::Playing {
                ticket: self.order.ticket,
                at: number(unsafe { self.engine.GetCurrentTime() }),
                seconds: number(unsafe { self.engine.GetDuration() }),
                playing,
                video: self.size.0 > 0,
                graphics: self.graphics.memory(),
            });
        }
        Ok(())
    }
}

/// How frames are made.
enum Graphics {
    /// The graphics card decodes and shrinks them.
    Card {
        device: ID3D11Device,
        context: ID3D11DeviceContext,
        manager: IMFDXGIDeviceManager,
        /// Where a frame is drawn, and a copy that can be read, with their size.
        kept: Option<(ID3D11Texture2D, ID3D11Texture2D, (u32, u32))>,
    },
    /// Without one that can do that, Windows does it in ordinary memory.
    None,
}

impl Graphics {
    fn card() -> Result<Graphics> {
        type Create = unsafe extern "system" fn(*mut u32, *mut *mut c_void) -> HRESULT;
        unsafe {
            let (mut device, mut context) = (None, None);
            // So that this can be tried on machines without a graphics card.
            let (kind, video) = if std::env::var_os("FILE_EXPLORER_TEST_CARD").is_some() {
                (D3D_DRIVER_TYPE_WARP, D3D11_CREATE_DEVICE_FLAG(0))
            } else {
                (D3D_DRIVER_TYPE_HARDWARE, D3D11_CREATE_DEVICE_VIDEO_SUPPORT)
            };
            D3D11CreateDevice(
                None,
                kind,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | video,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device: ID3D11Device = device.ok_or(E_FAIL)?;
            let context: ID3D11DeviceContext = context.ok_or(E_FAIL)?;
            // The engine uses it from threads of its own.
            let _ = context
                .cast::<ID3D11Multithread>()?
                .SetMultithreadProtected(true);
            let create = super::function(w!("mfplat.dll"), s!("MFCreateDXGIDeviceManager"));
            let create: Create = std::mem::transmute(create.ok_or(E_FAIL)?);
            let (mut token, mut manager) = (0, std::ptr::null_mut());
            create(&mut token, &mut manager).ok()?;
            let manager = IMFDXGIDeviceManager::from_raw(manager);
            manager.ResetDevice(&device, token)?;
            Ok(Graphics::Card {
                device,
                context,
                manager,
                kept: None,
            })
        }
    }

    /// What this process uses of it, in bytes.
    fn memory(&self) -> u64 {
        let Graphics::Card { device, .. } = self else {
            return 0;
        };
        let device = device.cast::<IDXGIDevice>();
        let adapter = device.and_then(|d| unsafe { d.GetAdapter() }?.cast::<IDXGIAdapter3>());
        adapter.map_or(0, |a| graphics_memory(&a))
    }

    fn frame(&mut self, engine: &IMFMediaEngine, size: (u32, u32)) -> Result<Pixels> {
        let (width, height) = size;
        let whole = RECT {
            right: width as i32,
            bottom: height as i32,
            ..Default::default()
        };
        let row = width as usize * 4;
        let mut bytes = Vec::with_capacity(row * height as usize);
        let black = MFARGB {
            rgbAlpha: 255,
            ..Default::default()
        };
        unsafe {
            match self {
                Graphics::Card {
                    device,
                    context,
                    kept,
                    ..
                } => {
                    if kept.as_ref().is_none_or(|k| k.2 != size) {
                        *kept = Some((
                            texture(device, size, false)?,
                            texture(device, size, true)?,
                            size,
                        ));
                    }
                    let Some((drawn, copy, _)) = kept else {
                        return Err(E_FAIL.into());
                    };
                    let to: IUnknown = drawn.cast()?;
                    engine.TransferVideoFrame(&to, None, &whole, Some(&black))?;
                    context.CopyResource(&*copy, &*drawn);
                    let mut map = D3D11_MAPPED_SUBRESOURCE::default();
                    context.Map(&*copy, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
                    for y in 0..height as usize {
                        let start = map.pData.cast::<u8>().add(y * map.RowPitch as usize);
                        bytes.extend_from_slice(std::slice::from_raw_parts(start, row));
                    }
                    context.Unmap(&*copy, 0);
                }
                Graphics::None => {
                    let factory: IWICImagingFactory =
                        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
                    let bitmap = factory.CreateBitmap(
                        width,
                        height,
                        &GUID_WICPixelFormat32bppPBGRA,
                        WICBitmapCacheOnDemand,
                    )?;
                    let to: IUnknown = bitmap.cast()?;
                    engine.TransferVideoFrame(&to, None, &whole, Some(&black))?;
                    bytes.resize(row * height as usize, 0);
                    bitmap.CopyPixels(std::ptr::null(), width * 4, &mut bytes)?;
                }
            }
        }
        // Videos are never see-through, whatever the frame says.
        bytes
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .for_each(|p| p[3] = 255);
        Ok(Pixels {
            width,
            height,
            bytes,
        })
    }
}

fn texture(device: &ID3D11Device, size: (u32, u32), copy: bool) -> Result<ID3D11Texture2D> {
    let shape = D3D11_TEXTURE2D_DESC {
        Width: size.0,
        Height: size.1,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: if copy {
            D3D11_USAGE_STAGING
        } else {
            D3D11_USAGE_DEFAULT
        },
        BindFlags: if copy {
            0
        } else {
            (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32
        },
        CPUAccessFlags: if copy {
            D3D11_CPU_ACCESS_READ.0 as u32
        } else {
            0
        },
        MiscFlags: 0,
    };
    let mut out = None;
    unsafe { device.CreateTexture2D(&shape, None, Some(&mut out))? };
    out.ok_or_else(|| E_FAIL.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything that Windows says about videos in a folder. `[look videos]` runs it.
    #[test]
    #[ignore = "needs videos, and only tells"]
    fn what_windows_says() {
        let Some(folder) = std::env::var_os("FILE_EXPLORER_TEST_VIDEOS") else {
            return;
        };
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut files: Vec<_> = std::fs::read_dir(&folder).unwrap().collect();
        files.sort_by_key(|f| f.as_ref().unwrap().path());
        start_up().unwrap();
        for (name, kind) in [
            ("AAC", MFAudioFormat_AAC),
            ("MP3", MFAudioFormat_MP3),
            ("FLAC", MFAudioFormat_FLAC),
            ("Opus", MFAudioFormat_Opus),
            ("AC-3", MFAudioFormat_Dolby_AC3),
            ("E-AC-3", MFAudioFormat_Dolby_DDPlus),
            ("DTS", MFAudioFormat_DTS),
            ("PCM", MFAudioFormat_PCM),
        ] {
            println!(
                "said decoder for {name} {kind:?}: {}",
                has_decoder(true, kind)
            );
        }
        for file in files {
            let path = file.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let wide = terminated(path.as_os_str());
            let store: Result<IPropertyStore> = unsafe {
                SHGetPropertyStoreFromParsingName(PCWSTR(wide.as_ptr()), None, GPS_BESTEFFORT)
            };
            let text = |key| {
                let mut text = [0u16; 128];
                let value = unsafe { store.as_ref().unwrap().GetValue(key) }.unwrap_or_default();
                let _ = unsafe { PropVariantToString(&value, &mut text) };
                let end = text.iter().position(|&c| c == 0).unwrap();
                String::from_utf16_lossy(&text[..end])
            };
            println!(
                "said {name}: audio format '{}', compression '{}', video '{}'",
                text(&PKEY_Audio_Format),
                text(&PKEY_Audio_Compression),
                text(&PKEY_Video_Compression)
            );
            let (back, events) = std::sync::mpsc::channel();
            let order = Order {
                ticket: 1,
                path,
                volume: 0.5,
                video: true,
                card: false,
            };
            let playing = match Playing::start(order, (200, 200), None, &back) {
                Ok(playing) => playing,
                Err((_, (why, code))) => {
                    println!("said {name}: does not start, {why:?} {code:#x}");
                    continue;
                }
            };
            let started = Instant::now();
            while started.elapsed() < Duration::from_secs(7) {
                let Ok(Input::Event(_, event, value, code)) =
                    events.recv_timeout(Duration::from_millis(200))
                else {
                    continue;
                };
                // The time passes many times a second.
                if event == MF_MEDIA_ENGINE_EVENT_TIMEUPDATE.0 as u32 {
                    continue;
                }
                let (sound, video, at) = unsafe {
                    (
                        playing.engine.HasAudio().as_bool(),
                        playing.engine.HasVideo().as_bool(),
                        playing.engine.GetCurrentTime(),
                    )
                };
                println!(
                    "said {name}: event {event} {value:#x} {code:#x}, sound {sound}, video {video}, at {at:.1}"
                );
            }
            match streams_in(&playing.order.path) {
                Ok(all) => println!("said {name}: in the file {all:?}"),
                Err(e) => println!("said {name}: in the file {e}"),
            }
            println!("said {name}: lacks {:?}", lacking(&playing.order));
            for (sound, kind) in streams(&playing.engine) {
                let there = has_decoder(sound, kind);
                println!("said {name}: sound {sound}, {kind:?}, a decoder {there}");
            }
            println!("said {name}: at the end {:.1}", unsafe {
                playing.engine.GetCurrentTime()
            });
        }
    }
}
