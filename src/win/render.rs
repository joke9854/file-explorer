//! Drawing, straight to the graphics card with Direct2D.

mod preview;
mod works;

use std::borrow::Cow;
use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::path::PathBuf;
use std::sync::Arc;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

use super::clipboard::Cut;
use super::dragging::HeldScene;
use super::icons::{Icon, Picture, Want, What};
use super::pane::can_be_pinned;
use super::thumbs::{self, Stamp, Thumb};
use super::{shell, system};
use file_explorer::cache::Cache;
use file_explorer::favourites;
use file_explorer::field::Field;
use file_explorer::format;
use file_explorer::frame::{self, Area, CELL_BESIDES, CIRCLE, Frame, NAME_BESIDES, Shown, Widths};
use file_explorer::grid::SMALL_ICON;
use file_explorer::grid::{self, Grid, ICON_LEFT, LINE_HEIGHT, ROW_HEIGHT, Rect};
use file_explorer::listing::{self, Column, Kind, Listing, Location, Order};
use file_explorer::motion;
use file_explorer::names::{self, Cluster};
use file_explorer::sidebar::{Drive, Sidebar, Spot};
use file_explorer::sort;
use file_explorer::tabs::{Part, Strip, TITLE};
use file_explorer::view::View;

pub use preview::{InPreview, PreviewScene, STILL};
pub use works::RenameScene;

const BACKGROUND: u32 = 0x1B1C20;
const BEHIND_TABS: u32 = 0x15161A;
const CLOSE: u32 = 0xC42B1C;
const SIDE: u32 = 0x202126;
const BAR: u32 = 0x24262B;
const BOX: u32 = 0x191A1D;
const TEXT: u32 = 0xE8E9EC;
const DIM: u32 = 0x9A9DA6;
const FAINT: u32 = 0x55585F;
const HOVER: u32 = 0x2A2C32;
const HOVER_BAR: u32 = 0x34373E;
const SELECTED: u32 = 0x2C4A63;
/// In the pane that is not active.
const SELECTED_DIM: u32 = 0x33363E;
const ACCENT: u32 = 0x5AA9E6;
const ALMOST_FULL: u32 = 0xD9574A;
const PROBLEM: u32 = 0xF0A39A;
const TIP: u32 = 0x303238;
const FOLDER: u32 = 0xD9A441;
const STAR: u32 = 0xF2C14E;
const PAPER: u32 = 0xD8DBE2;
const DRIVE: u32 = 0x8A94A6;

/// Pictures of icons kept ready, in bytes. More than one screen of them at any scaling.
const ICON_LIMIT: usize = 6 << 20;
/// The same for thumbnails, whatever the folder and the size of the pictures.
const THUMB_LIMIT: usize = 24 << 20;
/// Graphics drivers round up, so small pictures take more room than they need.
const LEAST_THUMB: usize = 16 << 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Title(Part),
    Back,
    Forward,
    Up,
    /// Between grid and list.
    Switch,
    /// Opens the search box.
    Lens,
    /// Between one and two panes.
    Dual,
    /// The line between two panes.
    Divider,
    /// A part of the path.
    Part(usize),
    /// The rest of the path bar.
    Path,
    Side(Spot),
    /// Something in the pane with this number.
    Pane(usize, On),
    /// Opens and closes the preview pane.
    Eye,
    /// The line at the left of the preview pane.
    PreviewEdge,
    Preview(InPreview),
}

/// The parts of a pane.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum On {
    /// The name of the folder, when there are two panes.
    Title,
    Column(Column),
    /// The line at the right of a column's title.
    Line(Column),
    Item(usize),
    /// The name of the folder that a result is in.
    Folder(usize),
    /// The star of an item, which makes it a favourite.
    Star(usize),
    /// Beside the items.
    Empty,
    Scrollbar,
    SearchBox,
    SearchCross,
    SearchButton,
    /// Beside the search box.
    Search,
    /// An answer to what the app starts with: the tabs from last time or not.
    Start(bool),
}

pub enum Bar<'a> {
    Parts {
        parts: &'a [(String, Location)],
        places: &'a [(usize, Rect)],
    },
    Edit {
        field: &'a Field,
        caret: bool,
        problem: Option<&'a str>,
    },
}

pub struct Scene<'a> {
    pub frame: Frame,
    pub strip: Strip,
    pub tabs: Vec<String>,
    /// The tab that is shown, and where its left edge is while it is being dragged.
    pub tab: usize,
    pub tab_left: Option<f32>,
    pub maximized: bool,
    /// Whether the window is the one being used.
    pub focused: bool,
    pub panes: Vec<PaneScene<'a>>,
    pub preview: Option<PreviewScene<'a>>,
    /// Whether the preview pane is open, even if there is no room for it.
    pub preview_open: bool,
    /// The view of the pane that the toolbar is about, and its folder.
    pub list: bool,
    pub here: &'a Location,
    pub sidebar: &'a Sidebar,
    pub hover: Option<Hit>,
    pub path: Rect,
    pub bar: Bar<'a>,
    pub count: &'a str,
    pub stats: Option<&'a str>,
    pub can_back: bool,
    pub can_forward: bool,
    pub can_up: bool,
    /// A text to show in full, and where the mouse is.
    pub tip: Option<(&'a [u16], f32, f32)>,
    /// A message to the person.
    pub notice: Option<&'a str>,
    /// While files are held over the window.
    pub held: Option<HeldScene<'a>>,
}

pub struct PaneScene<'a> {
    /// The name of its folder.
    pub title: String,
    /// Whether this is the pane that keys and path bar are about.
    pub active: bool,
    pub area: Area,
    pub view: &'a View,
    /// The folder the items came from and its number, which changes with every folder opened.
    pub shown: &'a (u64, Location),
    /// `None` while the items are in no order.
    pub order: Option<Order>,
    pub hover: Option<On>,
    pub message: Option<&'a str>,
    pub thumb: Option<Rect>,
    /// A frame being drawn around items.
    pub frame: Option<Rect>,
    pub rename: Option<RenameScene<'a>>,
    /// What was cut and waits to be put somewhere.
    pub cut: Option<&'a Cut>,
    pub widths: &'a Widths,
    /// The line being dragged.
    pub dragged: Option<Column>,
    /// On the Home page: whether the app starts with the tabs from last time.
    pub start: Option<bool>,
    pub search: Option<SearchScene<'a>>,
}

/// The search box of a pane.
pub struct SearchScene<'a> {
    pub field: &'a Field,
    /// Whether keys go there.
    pub typing: bool,
    pub caret: bool,
    /// What the button does, if there is one.
    pub button: Option<&'static str>,
    pub status: String,
}

/// The texts of a pane, prepared for the items near the screen only.
#[derive(Default)]
struct Texts {
    /// Whether names were prepared for the list, for which columns, and for which size of tiles.
    shape: (bool, Vec<Shown>, usize, bool),
    items: HashMap<usize, Prepared>,
    /// The selected name in full, if it does not fit in its place.
    full: Option<(usize, Name)>,
}

impl Texts {
    fn forget(&mut self) {
        self.items.clear();
        self.full = None;
    }
}

struct Name {
    layout: IDWriteTextLayout,
    lines: usize,
    shortened: bool,
}

/// What an item near the screen needs to be drawn.
struct Prepared {
    name: Name,
    icon: What,
    /// A better icon to show as soon as it is there.
    own_icon: Option<What>,
    /// Whether it is a favourite, or `None` if it cannot be one.
    starred: Option<bool>,
    /// It was cut, so it looks as if it was half gone.
    cut: bool,
    /// The other columns, in the list only. The type may still be missing.
    date: Option<IDWriteTextLayout>,
    kind: Option<IDWriteTextLayout>,
    size: Option<IDWriteTextLayout>,
    /// The name of the folder it is in and how wide that is, for results only.
    folder: Option<(IDWriteTextLayout, f32)>,
}

/// A thumbnail that is ready.
struct Ready {
    stamp: Stamp,
    /// With its size in real pixels, or `None` when Windows could not make it.
    picture: Option<(ID2D1Bitmap1, u32, u32)>,
}

pub struct Renderer {
    context: ID2D1DeviceContext,
    device: ID2D1Device,
    dxgi: IDXGIDevice1,
    adapter: Option<IDXGIAdapter3>,
    swap: IDXGISwapChain1,
    brush: ID2D1SolidColorBrush,
    star: ID2D1PathGeometry1,
    write: IDWriteFactory,
    name_format: IDWriteTextFormat,
    ui_format: IDWriteTextFormat,
    cell_format: IDWriteTextFormat,
    hint_format: IDWriteTextFormat,
    notice_format: IDWriteTextFormat,
    ellipsis: f32,
    size: (u32, u32),
    dpi: f32,
    /// One for each pane on screen.
    texts: [Texts; 2],
    clusters: Vec<DWRITE_CLUSTER_METRICS>,
    /// `None` for icons that Windows could not give.
    icons: Cache<Icon, Option<ID2D1Bitmap1>>,
    thumbs: Cache<Thumb, Ready>,
    /// How many thumbnails were missing on screen in the last frame, and near it as well.
    pub missing: (usize, usize),
    /// What the last frame would have liked to show but did not have.
    pub wants: Vec<Want>,
    /// How far the text in the path bar and in the two search boxes is scrolled.
    edit_scroll: [f32; 3],
    preview: preview::Kept,
    /// The field for a new name, if there is one.
    named: Option<works::NameField>,
}

/// The path bar for `edit_hit`, and the search box of a pane.
pub const PATH_BAR: usize = 0;
pub fn search_box(p: usize) -> usize {
    p + 1
}

fn color(rgb: u32) -> D2D1_COLOR_F {
    let c = |shift: u32| ((rgb >> shift) & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F {
        r: c(16),
        g: c(8),
        b: c(0),
        a: 1.0,
    }
}

fn d2d(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.x + r.w,
        bottom: r.y + r.h,
    }
}

fn at(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}

fn device() -> Result<ID3D11Device> {
    let create = |kind| {
        let mut device = None;
        unsafe {
            D3D11CreateDevice(
                None,
                kind,
                Default::default(),
                // One thread draws, so the driver need not start helpers of its own.
                D3D11_CREATE_DEVICE_BGRA_SUPPORT
                    | D3D11_CREATE_DEVICE_SINGLETHREADED
                    | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
        }
        Ok(device.unwrap())
    };
    create(D3D_DRIVER_TYPE_HARDWARE).or_else(|_: windows::core::Error| create(D3D_DRIVER_TYPE_WARP))
}

impl Renderer {
    pub fn new(hwnd: HWND, size: (u32, u32), dpi: f32) -> Result<Self> {
        unsafe {
            let dxgi: IDXGIDevice1 = device()?.cast()?;
            let _ = dxgi.SetMaximumFrameLatency(1);
            let factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let device: ID2D1Device = factory.CreateDevice(&dxgi)?;
            let context = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let adapter = dxgi.GetAdapter()?;
            let output: IDXGIFactory2 = adapter.GetParent()?;
            let size = (size.0.max(1), size.1.max(1));
            let swap = output.CreateSwapChainForHwnd(
                &dxgi,
                hwnd,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: size.0,
                    Height: size.1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    Scaling: DXGI_SCALING_NONE,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                    AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                    ..Default::default()
                },
                None,
                None,
            )?;
            let _ = output.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER);
            let brush = context.CreateSolidColorBrush(&color(TEXT), None)?;

            let star = factory.CreatePathGeometry()?;
            let outline = star.Open()?;
            let points: Vec<_> = star_points().map(|(x, y)| at(x, y)).collect();
            outline.BeginFigure(points[0], D2D1_FIGURE_BEGIN_FILLED);
            outline.AddLines(&points[1..]);
            outline.EndFigure(D2D1_FIGURE_END_CLOSED);
            outline.Close()?;

            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let format = |size, weight| {
                write.CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!(""),
                )
            };
            let name_format = format(grid::TEXT_SIZE, DWRITE_FONT_WEIGHT_NORMAL)?;
            name_format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            name_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            // Fixed lines, so a name in another script cannot push the others around.
            name_format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, LINE_HEIGHT, 12.5)?;
            let notice_format = format(frame::NOTICE_TEXT, DWRITE_FONT_WEIGHT_NORMAL)?;
            notice_format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let uniform = DWRITE_LINE_SPACING_METHOD_UNIFORM;
            notice_format.SetLineSpacing(uniform, frame::NOTICE_LINE, 15.0)?;
            let ui_format = format(grid::TOOLBAR_TEXT_SIZE, DWRITE_FONT_WEIGHT_NORMAL)?;
            ui_format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            ui_format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            // Text that is too long for its column ends in an ellipsis.
            let hint_format = format(grid::TEXT_SIZE, DWRITE_FONT_WEIGHT_NORMAL)?;
            let cell_format = format(grid::TEXT_SIZE, DWRITE_FONT_WEIGHT_NORMAL)?;
            cell_format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            cell_format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            let sign = write.CreateEllipsisTrimmingSign(&cell_format)?;
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                ..Default::default()
            };
            cell_format.SetTrimming(&trimming, &sign)?;
            ui_format.SetTrimming(&trimming, &sign)?;

            let mut metrics = DWRITE_TEXT_METRICS::default();
            write
                .CreateTextLayout(&[0x2026], &name_format, 1000.0, 100.0)?
                .GetMetrics(&mut metrics)?;

            let renderer = Renderer {
                context,
                device,
                adapter: adapter.cast().ok(),
                dxgi: dxgi.clone(),
                swap,
                brush,
                star,
                write,
                name_format,
                ui_format,
                cell_format,
                hint_format,
                notice_format,
                ellipsis: metrics.width,
                size,
                dpi,
                texts: Default::default(),
                clusters: Vec::new(),
                icons: Cache::new(ICON_LIMIT),
                thumbs: Cache::new(THUMB_LIMIT),
                missing: (0, 0),
                wants: Vec::new(),
                edit_scroll: [0.0; 3],
                preview: Default::default(),
                named: None,
            };
            renderer.attach()?;
            Ok(renderer)
        }
    }

    fn attach(&self) -> Result<()> {
        unsafe {
            let surface: IDXGISurface = self.swap.GetBuffer(0)?;
            let target = self.context.CreateBitmapFromDxgiSurface(
                &surface,
                Some(&D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_IGNORE,
                    },
                    dpiX: self.dpi,
                    dpiY: self.dpi,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                    colorContext: ManuallyDrop::new(None),
                }),
            )?;
            self.context.SetTarget(&target);
            self.context.SetDpi(self.dpi, self.dpi);
        }
        Ok(())
    }

    pub fn resize(&mut self, size: (u32, u32), dpi: f32) -> Result<()> {
        let size = (size.0.max(1), size.1.max(1));
        if size == self.size && dpi == self.dpi {
            return Ok(());
        }
        (self.size, self.dpi) = (size, dpi);
        unsafe {
            self.context.SetTarget(None);
            self.swap
                .ResizeBuffers(0, size.0, size.1, DXGI_FORMAT_UNKNOWN, Default::default())?;
        }
        self.attach()
    }

    /// Call when the items of a pane change.
    pub fn forget_names(&mut self, p: usize) {
        self.texts[p].forget();
    }

    /// Adapts to grid or list and its columns. Returns whether names have to be measured again.
    pub fn set_shape(&mut self, p: usize, grid: &Grid, widths: &Widths) -> bool {
        let columns = if grid.list {
            frame::columns(true, grid.width, widths, grid.below)
        } else {
            Vec::new()
        };
        let texts = &mut self.texts[p];
        let shape = (grid.list, columns, grid.level, grid.below);
        let changed = texts.shape != shape;
        if changed {
            texts.shape = shape;
            texts.forget();
        }
        changed
    }

    /// Icons and thumbnails of items in folders left behind are of no more use. True when
    /// there were thumbnails, so that `give_back` is worth calling.
    pub fn forget_icons(&mut self, shown: &[u64]) -> bool {
        self.icons.retain(|icon, picture| match &icon.what {
            What::Own(folder, _) => shown.contains(folder),
            // Windows had none, which can be a passing problem, so it is asked again.
            what => picture.is_some() || !what.is_shared(),
        });
        let before = self.thumbs.len();
        self.thumbs.retain(|t, _| shown.contains(&t.folder));
        self.thumbs.len() < before
    }

    /// Direct2D and the graphics driver keep some memory of dropped pictures for later. This asks
    /// for it back; Windows takes a few seconds to do so.
    pub fn give_back(&self) {
        unsafe {
            self.device.ClearResources(0);
            if let Ok(device) = self.dxgi.cast::<ID3D11Device>()
                && let Ok(context) = device.GetImmediateContext()
            {
                context.ClearState();
                context.Flush();
            }
            if let Ok(dxgi) = self.dxgi.cast::<IDXGIDevice3>() {
                dxgi.Trim();
            }
        }
    }

    /// Memory of the graphics card, or the part of ordinary memory it uses, in bytes.
    pub fn graphics_memory(&self) -> u64 {
        self.adapter.as_ref().map_or(0, system::graphics_memory)
    }

    /// How many thumbnails are kept, and how many bytes they count for.
    pub fn thumbs_kept(&self) -> (usize, usize) {
        (self.thumbs.len(), self.thumbs.bytes())
    }

    pub fn add_thumb(&mut self, thumb: Thumb, stamp: Stamp, new: Option<&Picture>) -> Result<()> {
        let bitmap = self.bitmap(new)?;
        let bytes = new.map_or(0, |p| p.pixels.len().max(LEAST_THUMB));
        let picture = bitmap.zip(new).map(|(b, p)| (b, p.width, p.height));
        self.thumbs.insert(thumb, Ready { stamp, picture }, bytes);
        Ok(())
    }

    pub fn add_icon(&mut self, icon: Icon, picture: Option<&Picture>) -> Result<()> {
        let bitmap = self.bitmap(picture)?;
        let bytes = picture.map_or(0, |p| p.pixels.len());
        self.icons.insert(icon, bitmap, bytes);
        Ok(())
    }

    fn bitmap(&self, picture: Option<&Picture>) -> Result<Option<ID2D1Bitmap1>> {
        let bitmap = picture.map(|p| unsafe {
            self.context.CreateBitmap(
                D2D_SIZE_U {
                    width: p.width,
                    height: p.height,
                },
                Some(p.pixels.as_ptr().cast()),
                p.width * 4,
                &D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                },
            )
        });
        bitmap.transpose()
    }

    /// The characters of a text and how wide they are.
    fn measure(&mut self, text: &[u16]) -> Result<Vec<Cluster>> {
        self.measure_in(text, &self.name_format.clone())
    }

    fn measure_in(&mut self, text: &[u16], format: &IDWriteTextFormat) -> Result<Vec<Cluster>> {
        if text.is_empty() {
            return Ok(Vec::new());
        }
        self.clusters.resize(text.len(), Default::default());
        let mut count = 0;
        unsafe {
            self.write
                .CreateTextLayout(text, format, 1e6, 100.0)?
                .GetClusterMetrics(Some(&mut self.clusters), &mut count)?;
        }
        let measured = self.clusters[..count as usize].iter();
        Ok(measured
            .map(|c| Cluster {
                units: c.length,
                width: c.width,
            })
            .collect())
    }

    /// A name over several lines. `below` gets a line of its own under it.
    fn name_layout(
        &mut self,
        name: &[u16],
        below: &str,
        width: f32,
        max_lines: usize,
    ) -> Result<Name> {
        let clusters = self.measure(name)?;
        let own_line = !below.is_empty() as usize;
        let mut wrapped = names::wrap(name, &clusters, width, max_lines - own_line, self.ellipsis);
        if own_line > 0 {
            wrapped.text.push(b'\n' as u16);
            wrapped.text.extend(below.encode_utf16());
            wrapped.lines += 1;
        }
        // Slightly wider than the wrapping width, for differences in letter spacing.
        let layout = unsafe {
            self.write
                .CreateTextLayout(&wrapped.text, &self.name_format, width + 4.0, 1e4)?
        };
        Ok(Name {
            layout,
            lines: wrapped.lines,
            shortened: wrapped.shortened,
        })
    }

    /// A name on one line, which ends in an ellipsis if there is no room for all of it.
    fn list_name(&mut self, name: &[u16], columns: &[Shown]) -> Result<Name> {
        let width = frame::list_name_width(columns);
        let full: f32 = self.measure(name)?.iter().map(|c| c.width).sum();
        Ok(Name {
            layout: self.cell(name, width)?,
            lines: 1,
            shortened: full > width,
        })
    }

    /// Whether an item on screen is a favourite.
    pub fn starred(&self, p: usize, i: usize) -> bool {
        let item = self.texts[p].items.get(&i);
        item.is_some_and(|item| item.starred == Some(true))
    }

    /// Whether the name of an item on screen in the list had to be cut.
    pub fn is_cut(&self, p: usize, i: usize) -> bool {
        let texts = &self.texts[p];
        texts.shape.0 && texts.items.get(&i).is_some_and(|p| p.name.shortened)
    }

    /// The width a column of the list needs for what is in it. In a big folder, only the longest
    /// names and what is on screen are measured, which may miss a name by a few letters.
    pub fn contents_width(
        &mut self,
        view: &View,
        sidebar: &Sidebar,
        column: Column,
    ) -> Result<f32> {
        const NAMES: usize = 60;
        let mut widest = self.text_width_in(title(column), &self.cell_format) + 28.0;
        let mut rows: Vec<usize> = view.grid.visible(view.scroll).collect();
        if column == Column::Name {
            rows.extend(view.items.longest(NAMES));
        }
        for i in rows {
            let facts = view.items.facts(i);
            let text: Cow<[u16]> = match column {
                Column::Name => shown_name(view, sidebar, i).0,
                Column::Date => system::date(facts.modified).encode_utf16().collect(),
                Column::Size if facts.kind == Kind::File => {
                    format::bytes(facts.size).encode_utf16().collect()
                }
                Column::Size => continue,
                Column::Folder => match view.items.folder(i) {
                    [] => continue,
                    folder => folder.into(),
                },
                Column::Type => match known_type(view, i) {
                    Some(name) => name.to_vec().into(),
                    None => continue,
                },
            };
            let besides = if column == Column::Name {
                NAME_BESIDES
            } else {
                CELL_BESIDES
            };
            let width: f32 = self.measure(&text)?.iter().map(|c| c.width).sum();
            widest = widest.max(width.ceil() + 1.0 + besides);
        }
        Ok(widest)
    }

    /// How far the full name of the selected item reaches below its place.
    /// In the list names stay on one line, as in File Explorer.
    pub fn select(
        &mut self,
        p: usize,
        view: &View,
        sidebar: &Sidebar,
        widths: &Widths,
    ) -> Result<f32> {
        self.set_shape(p, &view.grid, widths);
        let Some(i) = view.selected.filter(|_| !view.grid.list) else {
            self.texts[p].full = None;
            return Ok(0.0);
        };
        if self.texts[p].full.as_ref().is_none_or(|f| f.0 != i) {
            let (name, below) = shown_name(view, sidebar, i);
            let full = self.name_layout(&name, &below, view.grid.text_width(), usize::MAX)?;
            self.texts[p].full = Some((i, full));
        }
        let lines = self.texts[p].full.as_ref().map_or(0, |f| f.1.lines);
        Ok(lines.saturating_sub(grid::MAX_LINES) as f32 * LINE_HEIGHT)
    }

    fn cell(&self, text: &[u16], width: f32) -> Result<IDWriteTextLayout> {
        unsafe {
            self.write
                .CreateTextLayout(text, &self.cell_format, width.max(0.0), ROW_HEIGHT)
        }
    }

    /// The name of the folder of a result, on one line, and how wide it is. Those in the searched
    /// folder itself carry its name.
    fn folder_name(
        &self,
        folder: &[u16],
        searched: &Location,
        width: f32,
    ) -> Result<(IDWriteTextLayout, f32)> {
        let layout = if folder.is_empty() {
            let label = file_explorer::path::label(searched);
            self.cell(&label.encode_utf16().collect::<Vec<_>>(), width)?
        } else {
            self.cell(folder, width)?
        };
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe { layout.GetMetrics(&mut m)? };
        Ok((layout, m.width.min(width)))
    }

    /// Where the name of the folder of a result is, when the item is at `tile`.
    pub fn folder_place(&self, p: usize, i: usize, grid: &Grid, tile: Rect) -> Option<Rect> {
        let texts = &self.texts[p];
        let item = texts.items.get(&i)?;
        let width = item.folder.as_ref()?.1;
        if grid.list {
            let column = texts.shape.1.iter().find(|c| c.0 == Column::Folder)?;
            let x = tile.x - grid::LIST_MARGIN + column.1;
            return Some(Rect {
                x,
                w: width,
                ..tile
            });
        }
        let full = texts.full.as_ref().filter(|f| f.0 == i);
        let lines = full.map_or(item.name.lines, |f| f.1.lines);
        Some(Rect {
            x: tile.x + (tile.w - width) / 2.0,
            y: tile.y + grid.text_top() + lines as f32 * LINE_HEIGHT,
            w: width,
            h: LINE_HEIGHT,
        })
    }

    /// Whether a place in the items is on the icon or the name of one of them, and not on the empty
    /// room beside those.
    pub fn on_contents(&self, p: usize, i: usize, grid: &Grid, tile: Rect, at: (f32, f32)) -> bool {
        let texts = &self.texts[p];
        let Some(item) = texts.items.get(&i) else {
            return true;
        };
        let full = texts.full.as_ref().filter(|f| f.0 == i && !grid.list);
        let name = full.map_or(&item.name, |f| &f.1);
        let mut m = DWRITE_TEXT_METRICS::default();
        if unsafe { name.layout.GetMetrics(&mut m) }.is_err() {
            return true;
        }
        const AIR: f32 = 4.0;
        if grid.list {
            return at.0 < tile.x + ICON_LEFT + SMALL_ICON + 8.0 + m.width + AIR;
        }
        let (middle, icon) = (tile.x + tile.w / 2.0, grid.icon());
        let beside = (at.0 - middle).abs() - AIR;
        let y = at.1 - tile.y;
        if y < grid.text_top() {
            y >= grid::ICON_TOP - AIR && beside < icon / 2.0
        } else {
            beside < m.width / 2.0 && y < grid.text_top() + name.lines as f32 * LINE_HEIGHT + AIR
        }
    }

    /// Draws that name, as something that can be clicked when the mouse is on it.
    fn folder(&self, p: usize, pane: &PaneScene, i: usize, tile: Rect) {
        let place = self.folder_place(p, i, &pane.view.grid, tile);
        let item = self.texts[p].items.get(&i);
        let (Some(r), Some((layout, _))) = (place, item.and_then(|item| item.folder.as_ref()))
        else {
            return;
        };
        let hot = pane.hover == Some(On::Folder(i));
        let rgb = if hot { ACCENT } else { DIM };
        // Layouts are as high as a row, with their text in the middle.
        let y = self.snap(r.y + (r.h - ROW_HEIGHT) / 2.0);
        self.layout(layout, self.snap(r.x), y, rgb);
        if hot {
            let y = r.y + (r.h + LINE_HEIGHT) / 2.0 - 1.5;
            let line = Rect {
                y: self.snap(y),
                h: 1.0,
                ..r
            };
            self.fill(line, ACCENT);
        }
    }

    fn prepare(&mut self, scene: &Scene, p: usize, i: usize) -> Result<Prepared> {
        let pane = &scene.panes[p];
        let view = pane.view;
        let columns = self.texts[p].shape.1.clone();
        let facts = view.items.facts(i);
        let name = view.items.name(i);
        let (shown, below) = shown_name(view, scene.sidebar, i);
        let (icon, own_icon) = icon_of(pane.shown, &view.items, scene.sidebar, i);
        let mut out = Prepared {
            name: if view.grid.list {
                self.list_name(&shown, &columns)?
            } else {
                self.name_layout(&shown, &below, view.grid.text_width(), grid::MAX_LINES)?
            },
            icon,
            own_icon,
            starred: can_be_pinned(facts.kind).then(|| {
                let all = &scene.sidebar.favourites;
                facts.kind.pinned()
                    || !all.is_empty()
                        && match &pane.shown.1 {
                            Location::Folder(folder) => {
                                let path = folder.join(listing::os_string(&view.items.path(i)));
                                favourites::contains(all, &listing::wide(path.as_os_str()))
                            }
                            _ => false,
                        }
            }),
            cut: match &pane.shown.1 {
                Location::Folder(folder) if pane.cut.is_some() => {
                    let path = folder.join(listing::os_string(&view.items.path(i)));
                    pane.cut.is_some_and(|c| c.has(&path))
                }
                _ => false,
            },
            date: None,
            kind: None,
            size: None,
            folder: None,
        };
        if !view.grid.list {
            if view.grid.below {
                // The last part says most, and the rest is one rest of the mouse away.
                let folder = listing::last_part(view.items.folder(i));
                let width = view.grid.text_width() + 4.0;
                out.folder = Some(self.folder_name(folder, &pane.shown.1, width)?);
            }
            return Ok(out);
        }
        let utf16 = |s: String| s.encode_utf16().collect::<Vec<_>>();
        for (column, _, w) in columns {
            let w = w - CELL_BESIDES;
            match column {
                Column::Date => {
                    out.date = Some(self.cell(&utf16(system::date(facts.modified)), w)?)
                }
                Column::Folder => {
                    let folder = view.items.folder(i);
                    out.folder = Some(self.folder_name(folder, &pane.shown.1, w)?);
                }
                Column::Size if facts.kind == Kind::File => {
                    let size = self.cell(&utf16(format::bytes(facts.size)), w)?;
                    unsafe { size.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)? };
                    out.size = Some(size);
                }
                Column::Type if facts.kind == Kind::Drive => {
                    let free = scene
                        .sidebar
                        .drive(name)
                        .map_or(String::new(), |d| d.free());
                    out.kind = Some(self.cell(&utf16(free), w)?);
                }
                Column::Type if facts.kind == Kind::Computer => {
                    out.kind = Some(self.cell(&[], w)?);
                }
                _ => {}
            }
        }
        Ok(out)
    }

    fn fill(&self, r: Rect, rgb: u32) {
        unsafe {
            self.brush.SetColor(&color(rgb));
            self.context.FillRectangle(&d2d(r), &self.brush);
        }
    }

    fn round(&self, r: Rect, radius: f32, rgb: u32) {
        unsafe {
            self.brush.SetColor(&color(rgb));
            let shape = D2D1_ROUNDED_RECT {
                rect: d2d(r),
                radiusX: radius,
                radiusY: radius,
            };
            self.context.FillRoundedRectangle(&shape, &self.brush);
        }
    }

    fn line(&self, points: &[(f32, f32)], rgb: u32) {
        self.stroke(points, rgb, 1.6);
    }

    fn stroke(&self, points: &[(f32, f32)], rgb: u32, width: f32) {
        unsafe {
            self.brush.SetColor(&color(rgb));
            for p in points.windows(2) {
                self.context.DrawLine(
                    at(p[0].0, p[0].1),
                    at(p[1].0, p[1].1),
                    &self.brush,
                    width,
                    None,
                );
            }
        }
    }

    fn text(&self, s: &str, format: &IDWriteTextFormat, r: Rect, rgb: u32) {
        let units: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            self.brush.SetColor(&color(rgb));
            self.context.DrawText(
                &units,
                format,
                &d2d(r),
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    pub fn text_width(&self, s: &str) -> f32 {
        self.text_width_in(s, &self.ui_format)
    }

    fn text_width_in(&self, s: &str, format: &IDWriteTextFormat) -> f32 {
        let units: Vec<u16> = s.encode_utf16().collect();
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe {
            if let Ok(l) = self.write.CreateTextLayout(&units, format, 1e6, 100.0) {
                let _ = l.GetMetrics(&mut m);
            }
        }
        m.widthIncludingTrailingWhitespace
    }

    pub fn draw(&mut self, scene: &Scene) -> Result<()> {
        unsafe {
            self.context.BeginDraw();
            self.context.Clear(Some(&color(BACKGROUND)));
            self.wants.clear();
            self.icons.next_frame();
            self.thumbs.next_frame();
            self.missing = (0, 0);
            self.named = None;
            let mut items = Ok(());
            for p in 0..scene.panes.len() {
                items = items.and(self.pane(scene, p));
            }
            if let Some(space) = scene.frame.divider() {
                self.edge(space, scene.hover == Some(Hit::Divider));
            }
            items = items.and(self.preview(scene));
            self.sidebar(scene);
            self.toolbar(scene);
            self.title(scene);
            let tip = self.tip(scene);
            let said = self.name_problem(scene).and(self.held(scene));
            let said = said.and(self.notice(scene));
            if let Some(stats) = scene.stats {
                let h = 22.0 * stats.lines().count() as f32 + 12.0;
                let r = Rect {
                    x: scene.frame.width - 344.0,
                    y: scene.frame.height - h - 12.0,
                    w: 320.0,
                    h,
                };
                self.round(r, 6.0, 0x000000);
                for (i, l) in stats.lines().enumerate() {
                    let y = r.y + 6.0 + i as f32 * 22.0;
                    self.text(
                        l,
                        &self.ui_format,
                        Rect {
                            x: r.x + 12.0,
                            y,
                            w: r.w - 24.0,
                            h: 22.0,
                        },
                        TEXT,
                    );
                }
            }
            self.context.EndDraw(None, None)?;
            items.and(tip).and(said)
        }
    }

    /// A line between two parts of the window that can be dragged.
    fn edge(&self, space: Rect, hot: bool) {
        self.fill(space, SIDE);
        let line = Rect {
            x: self.snap(space.x + space.w / 2.0),
            w: 1.0,
            ..space
        };
        self.fill(line, if hot { ACCENT } else { FAINT });
    }

    /// The number of the last frame that was handed to the screen.
    pub fn frames(&self) -> u32 {
        unsafe { self.swap.GetLastPresentCount() }.unwrap_or(0)
    }

    /// The last frame that was really shown, if Windows tells.
    pub fn shown(&self) -> Option<motion::Shown> {
        let mut s = DXGI_FRAME_STATISTICS::default();
        unsafe { self.swap.GetFrameStatistics(&mut s) }.ok()?;
        (s.SyncQPCTime != 0).then_some(motion::Shown {
            frame: s.PresentCount,
            refresh: s.PresentRefreshCount,
            sync: s.SyncRefreshCount,
            ticks: s.SyncQPCTime,
        })
    }

    /// Shows the finished frame. Returns false if the window cannot be seen.
    pub fn present(&self) -> Result<bool> {
        let r = unsafe { self.swap.Present(1, DXGI_PRESENT(0)) };
        r.ok()?;
        Ok(r != windows::Win32::Foundation::DXGI_STATUS_OCCLUDED)
    }

    /// Whole pixels keep pictures and moving text crisp.
    fn snap(&self, v: f32) -> f32 {
        let scale = self.dpi / 96.0;
        (v * scale).round() / scale
    }

    /// The icon if Windows has answered; otherwise asks for it.
    /// `folder` is where items with an icon of their own are.
    fn find_icon(
        &mut self,
        folder: Option<&Location>,
        what: &What,
        size: f32,
    ) -> Option<Option<ID2D1Bitmap1>> {
        let icon = Icon {
            what: what.clone(),
            // Windows has no larger ones.
            pixels: ((size * self.dpi / 96.0).round() as u32).min(256),
        };
        match self.icons.get(&icon) {
            Some(ready) => Some(ready.clone()),
            None => {
                let path = match (what, folder) {
                    (What::Place(p) | What::Pinned(p), _) => Some(p.clone()),
                    (What::Own(_, name), Some(Location::Folder(p))) => {
                        Some(p.join(listing::os_string(name)))
                    }
                    _ => None,
                };
                let want = Want::Icon(icon, path);
                if !self.wants.contains(&want) {
                    self.wants.push(want);
                }
                None
            }
        }
    }

    /// Draws an icon if it is there.
    fn icon(&mut self, folder: Option<&Location>, what: &What, x: f32, y: f32, size: f32) {
        let Some(ready) = self.find_icon(folder, what, size) else {
            return;
        };
        let r = Rect {
            x: self.snap(x),
            y: self.snap(y),
            w: size,
            h: size,
        };
        match ready {
            Some(bitmap) => unsafe {
                self.context.DrawBitmap(
                    &bitmap,
                    Some(&d2d(r)),
                    1.0,
                    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                    None,
                    None,
                );
            },
            None => self.plain_icon(what, r),
        }
    }

    /// Asks for the thumbnail of an item, unless it is there already or cannot be.
    fn find_thumb(&mut self, pane: &PaneScene, i: usize) -> Option<Thumb> {
        let items = &pane.view.items;
        let facts = items.facts(i);
        let name = items.name(i);
        // Programs and shortcuts have icons of their own instead.
        let ext = match facts.kind {
            Kind::File if !facts.own_icon => folded_extension(name),
            Kind::PinnedFile if !listing::carries_icon(name) => {
                folded_extension(listing::last_part(name))
            }
            _ => return None,
        };
        if ext.is_empty() {
            return None;
        }
        match thumbs::known_type(&ext) {
            Some(true) => {}
            Some(false) => return None,
            None => {
                let want = Want::HasThumbs(ext);
                if !self.wants.contains(&want) {
                    self.wants.push(want);
                }
                return None;
            }
        }
        let thumb = Thumb {
            folder: pane.shown.0,
            name: items.path(i).into_owned(),
        };
        let stamp = Stamp {
            modified: facts.modified,
            size: facts.size,
            pixels: (pane.view.grid.icon() * self.dpi / 96.0).round() as u32,
        };
        // An older one stays until the new one is there.
        if self.thumbs.get(&thumb).is_none_or(|t| t.stamp != stamp) {
            let name = PathBuf::from(listing::os_string(&thumb.name));
            let path = match &pane.shown.1 {
                Location::Folder(folder) => folder.join(name),
                _ => name,
            };
            self.missing.1 += 1;
            self.wants.push(Want::Thumb(thumb.clone(), stamp, path));
        }
        Some(thumb)
    }

    /// Draws the thumbnail of an item in place of its icon. Returns false if there is none.
    fn thumb(&mut self, pane: &PaneScene, i: usize, x: f32, y: f32, size: f32) -> bool {
        let Some(thumb) = self.find_thumb(pane, i) else {
            return false;
        };
        let Some(ready) = self.thumbs.get(&thumb) else {
            return false;
        };
        let (stamp, picture) = (ready.stamp, ready.picture.clone());
        let Some((bitmap, w, h)) = &picture else {
            return false;
        };
        let scale = self.dpi / 96.0;
        // One made for another size of tiles fills the new size, unless the picture is small.
        let full = (*w).max(*h) == stamp.pixels;
        let wanted = (size * scale).round();
        let factor = if full {
            wanted / stamp.pixels as f32
        } else {
            1f32.min(wanted / (*w).max(*h) as f32)
        };
        let exact = factor == 1.0;
        let (w, h) = (*w as f32 * factor / scale, *h as f32 * factor / scale);
        // At the bottom, next to its name.
        let r = Rect {
            x: self.snap(x + (size - w) / 2.0),
            y: self.snap(y + size - h),
            w,
            h,
        };
        let how = if exact {
            D2D1_INTERPOLATION_MODE_LINEAR
        } else {
            D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC
        };
        unsafe {
            self.context
                .DrawBitmap(bitmap, Some(&d2d(r)), 1.0, how, None, None);
        }
        true
    }

    /// For when Windows has no icon to give.
    fn plain_icon(&self, what: &What, r: Rect) {
        let part = |x: f32, y: f32, w: f32, h: f32| Rect {
            x: r.x + x * r.w,
            y: r.y + y * r.h,
            w: w * r.w,
            h: h * r.h,
        };
        let radius = r.w * 0.06;
        match what {
            What::Folder | What::Place(_) | What::Pinned(_) => {
                self.round(part(0.02, 0.12, 0.45, 0.3), radius, FOLDER);
                self.round(part(0.02, 0.22, 0.96, 0.64), radius, FOLDER);
            }
            What::Drive(_) | What::Computer => {
                self.round(part(0.02, 0.3, 0.96, 0.4), radius, DRIVE)
            }
            What::Type(_) | What::Own(..) => self.round(part(0.15, 0.02, 0.7, 0.96), radius, PAPER),
        }
    }

    /// Icon and columns of one item; the name goes at the returned place.
    fn item(&mut self, p: usize, pane: &PaneScene, i: usize, r: Rect) -> (f32, f32) {
        let list = pane.view.grid.list;
        let mut what = self.texts[p].items[&i].icon.clone();
        let (x, y, size) = if list {
            (
                r.x + ICON_LEFT,
                r.y + (ROW_HEIGHT - SMALL_ICON) / 2.0,
                SMALL_ICON,
            )
        } else {
            let size = pane.view.grid.icon();
            (r.x + (r.w - size) / 2.0, r.y + grid::ICON_TOP, size)
        };
        if let Some(own) = self.texts[p].items[&i].own_icon.clone()
            && let Some(Some(_)) = self.find_icon(None, &own, size)
        {
            what = own;
        }
        if list || !self.thumb(pane, i, x, y, size) {
            self.icon(Some(&pane.shown.1), &what, x, y, size);
        }
        if is_shortcut(pane.view.items.name(i)) {
            self.shortcut_mark(x, y, size);
        }
        if !list {
            let grid = &pane.view.grid;
            let x = r.x + (r.w - grid.text_width() - 4.0) / 2.0;
            return (x, r.y + grid.text_top());
        }
        let columns = self.texts[p].shape.1.clone();
        self.type_cell(p, pane, i, &columns);
        let left = r.x - grid::LIST_MARGIN;
        let item = &self.texts[p].items[&i];
        for (column, x, _) in columns {
            let cell = match column {
                Column::Date => &item.date,
                Column::Type => &item.kind,
                Column::Size => &item.size,
                Column::Name | Column::Folder => continue,
            };
            if let Some(cell) = cell {
                self.layout(cell, left + x, r.y, DIM);
            }
        }
        (x + size + 8.0, r.y)
    }

    /// Names of types come from Windows a moment later.
    fn type_cell(&mut self, p: usize, pane: &PaneScene, i: usize, columns: &[Shown]) {
        let Some(&(_, _, w)) = columns.iter().find(|c| c.0 == Column::Type) else {
            return;
        };
        if self.texts[p].items[&i].kind.is_some() {
            return;
        }
        match known_type(pane.view, i) {
            Some(name) => {
                let cell = self.cell(&name, w - CELL_BESIDES).ok();
                if let Some(item) = self.texts[p].items.get_mut(&i) {
                    item.kind = cell;
                }
            }
            None => {
                let want = Want::TypeName(type_of(pane.view, i));
                if !self.wants.contains(&want) {
                    self.wants.push(want);
                }
            }
        }
    }

    fn shortcut_mark(&self, x: f32, y: f32, icon: f32) {
        let s = (icon * 0.34).max(8.0);
        let (x, y) = (x, y + icon - s);
        self.round(Rect { x, y, w: s, h: s }, s * 0.2, 0xF4F6F9);
        let p = |px: f32, py: f32| (x + px * s, y + py * s);
        let blue = 0x1F6FB2;
        self.stroke(&[p(0.25, 0.75), p(0.72, 0.28)], blue, s * 0.12);
        self.stroke(
            &[p(0.38, 0.26), p(0.74, 0.26), p(0.74, 0.62)],
            blue,
            s * 0.12,
        );
    }

    fn layout(&self, text: &IDWriteTextLayout, x: f32, y: f32, rgb: u32) {
        unsafe {
            self.brush.SetColor(&color(rgb));
            self.context.DrawTextLayout(
                at(x, y),
                text,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
        }
    }

    /// Everything of one pane, which never draws outside its own area.
    fn pane(&mut self, scene: &Scene, p: usize) -> Result<()> {
        let pane = &scene.panes[p];
        let area = pane.area;
        let whole = Rect {
            h: area.title.h + area.search.h + area.header.h + area.items.h + area.footer.h,
            ..area.title
        };
        unsafe {
            self.context
                .PushAxisAlignedClip(&d2d(whole), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        let items = self.items(scene, p);
        if let Some(frame) = pane.frame {
            unsafe {
                self.context
                    .PushAxisAlignedClip(&d2d(area.items), D2D1_ANTIALIAS_MODE_ALIASED);
                self.brush.SetOpacity(0.18);
                self.fill(frame, ACCENT);
                self.brush.SetOpacity(1.0);
            }
            self.outline_square(frame, ACCENT);
            unsafe { self.context.PopAxisAlignedClip() };
        }
        self.header(pane);
        self.search(pane, p);
        self.pane_title(pane);
        self.start_choice(pane);
        if let Some(thumb) = pane.thumb {
            let hot = pane.hover == Some(On::Scrollbar);
            self.round(thumb, thumb.w / 2.0, if hot { DIM } else { FAINT });
        }
        unsafe { self.context.PopAxisAlignedClip() };
        items
    }

    /// The search box of a pane, with its button and how it goes.
    fn search(&mut self, pane: &PaneScene, p: usize) {
        let (Some(search), Some(parts)) = (&pane.search, pane.area.search_parts()) else {
            return;
        };
        self.fill(pane.area.search, BAR);
        self.round(parts.field, 5.0, BOX);
        let middle = parts.field.y + parts.field.h / 2.0;
        self.lens(parts.field.x + 14.0, middle, DIM);
        let empty = search.field.text().is_empty();
        if empty {
            self.text(SEARCH_HINT, &self.ui_format, parts.text, FAINT);
        }
        let field = Rect {
            // As the text in the path bar, it keeps some distance from the edges.
            x: parts.text.x - EDIT_PAD,
            w: parts.text.w + 2.0 * EDIT_PAD,
            ..parts.text
        };
        let _ = self.edit(
            field,
            search.field,
            search.typing,
            search.caret,
            search_box(p),
        );
        if search.typing {
            self.outline(parts.field, ACCENT);
        }
        let hot = pane.hover == Some(On::SearchCross);
        let (x, y) = (parts.cross.x + parts.cross.w / 2.0, middle);
        let rgb = if hot { TEXT } else { DIM };
        self.stroke(&[(x - 4.0, y - 4.0), (x + 4.0, y + 4.0)], rgb, 1.3);
        self.stroke(&[(x - 4.0, y + 4.0), (x + 4.0, y - 4.0)], rgb, 1.3);
        if let Some(text) = search.button.filter(|_| parts.button.w > 0.0) {
            let hot = pane.hover == Some(On::SearchButton);
            self.round(parts.button, 5.0, if hot { SELECTED } else { HOVER_BAR });
            let w = self.text_width_in(text, &self.cell_format);
            let r = Rect {
                x: parts.button.x + ((parts.button.w - w) / 2.0).max(4.0),
                w: w + 1.0,
                ..parts.button
            };
            self.text(text, &self.cell_format, r, if hot { TEXT } else { DIM });
        }
        let status = if search.button.is_some() {
            parts.status
        } else {
            Rect {
                x: parts.button.x,
                w: parts.status.x + parts.status.w - parts.button.x,
                ..parts.status
            }
        };
        self.text(&search.status, &self.cell_format, status, DIM);
    }

    fn lens(&self, x: f32, y: f32, rgb: u32) {
        let ring = D2D1_ELLIPSE {
            point: at(x - 1.5, y - 1.5),
            radiusX: 4.5,
            radiusY: 4.5,
        };
        unsafe {
            self.brush.SetColor(&color(rgb));
            self.context.DrawEllipse(&ring, &self.brush, 1.5, None);
        }
        self.line(&[(x + 1.9, y + 1.9), (x + 5.5, y + 5.5)], rgb);
    }

    /// The question at the bottom of the Home page.
    fn start_choice(&self, pane: &PaneScene) {
        let (Some(restore), Some(answers)) = (pane.start, pane.area.answers()) else {
            return;
        };
        let footer = pane.area.footer;
        self.fill(footer, BACKGROUND);
        self.fill(Rect { h: 1.0, ..footer }, HOVER);
        self.text(START, &self.cell_format, pane.area.question(), DIM);
        for (n, (r, answer)) in answers
            .into_iter()
            .zip([START_HOME, START_TABS])
            .enumerate()
        {
            let chosen = restore == (n == 1);
            let hot = pane.hover == Some(On::Start(n == 1));
            let (x, y) = (r.x + CIRCLE / 2.0, r.y + r.h / 2.0);
            let circle = |size: f32, rgb: u32| {
                let r = Rect {
                    x: x - size / 2.0,
                    y: y - size / 2.0,
                    w: size,
                    h: size,
                };
                self.round(r, size / 2.0, rgb);
            };
            if chosen {
                circle(CIRCLE, ACCENT);
                circle(CIRCLE * 0.42, BACKGROUND);
            } else {
                circle(CIRCLE, if hot { TEXT } else { DIM });
                circle(CIRCLE - 2.4, BACKGROUND);
            }
            let text = Rect {
                x: r.x + CIRCLE + 8.0,
                w: (r.w - CIRCLE - 8.0).max(0.0),
                ..r
            };
            let rgb = if chosen || hot { TEXT } else { DIM };
            self.text(answer, &self.cell_format, text, rgb);
        }
    }

    /// Which folder it shows, and whether it is the active one.
    fn pane_title(&self, pane: &PaneScene) {
        let r = pane.area.title;
        if r.h == 0.0 {
            return;
        }
        self.fill(r, if pane.active { SELECTED } else { SIDE });
        if pane.active {
            self.fill(Rect { h: 2.0, ..r }, ACCENT);
        }
        let text = Rect {
            x: r.x + 12.0,
            w: (r.w - 24.0).max(0.0),
            ..r
        };
        let rgb = if pane.active { TEXT } else { DIM };
        self.text(&pane.title, &self.cell_format, text, rgb);
    }

    fn items(&mut self, scene: &Scene, p: usize) -> Result<()> {
        let pane = &scene.panes[p];
        let view = pane.view;
        let area = pane.area.items;
        if let Some(message) = pane.message {
            let w = self.text_width(message).min(area.w);
            let r = Rect {
                x: area.x + (area.w - w) / 2.0,
                y: area.y + 40.0,
                w: w + 2.0,
                h: 30.0,
            };
            self.text(message, &self.ui_format, r, DIM);
            return Ok(());
        }
        self.set_shape(p, &view.grid, pane.widths);
        // Whole pixels keep text crisp while scrolling.
        let scale = self.dpi as f64 / 96.0;
        let scroll = (view.scroll * scale).round() / scale;
        let visible = view.grid.visible(scroll);
        let keep = visible.start.saturating_sub(visible.len())..visible.end + visible.len();
        self.texts[p].items.retain(|i, _| keep.contains(i));

        let place = |i| {
            let mut r = view.grid.tile(i, scroll);
            r.x += area.x;
            r.y += area.y;
            r
        };
        let mark = if pane.active { SELECTED } else { SELECTED_DIM };
        let mut on_top = None;
        let seen = visible.clone();
        let missing = self.missing.1;
        for i in visible {
            if !self.texts[p].items.contains_key(&i) {
                let prepared = self.prepare(scene, p, i)?;
                self.texts[p].items.insert(i, prepared);
            }
            let r = place(i);
            let selected = view.is_selected(i);
            let texts = &self.texts[p];
            if view.selected == Some(i)
                && texts.items[&i].name.shortened
                && texts.full.as_ref().is_some_and(|f| f.0 == i)
            {
                on_top = Some((i, r));
                continue;
            }
            if selected {
                self.round(r, 6.0, mark);
            } else if matches!(pane.hover, Some(On::Item(h) | On::Star(h) | On::Folder(h)) if h == i)
            {
                self.round(r, 6.0, HOVER);
            }
            let (x, y) = self.item(p, pane, i, r);
            self.layout(&self.texts[p].items[&i].name.layout, x, y, TEXT);
            self.folder(p, pane, i, r);
            self.fade(p, i, r);
            self.star(p, pane, i, r);
        }
        if view.grid.hint {
            let mut r = view.grid.hint_place(scroll);
            r.x += area.x;
            r.y += area.y;
            self.text(NO_FAVOURITES, &self.hint_format, r, DIM);
        }
        // The rows next to the screen get their thumbnails before they come into view, but after
        // those that can be seen.
        if !view.grid.list {
            self.missing.0 += self.missing.1 - missing;
            let columns = view.grid.columns();
            let after = seen.end..(seen.end + columns).min(view.items.len());
            for i in after.chain(seen.start.saturating_sub(columns)..seen.start) {
                self.find_thumb(pane, i);
            }
        }
        // Last, because it covers the row below.
        let lines = self.texts[p].full.as_ref().map(|f| f.1.lines);
        if let (Some((i, mut r)), Some(lines)) = (on_top, lines) {
            let more = lines.saturating_sub(grid::MAX_LINES);
            r.h += more as f32 * LINE_HEIGHT;
            self.round(r, 6.0, mark);
            let (x, y) = self.item(p, pane, i, r);
            if let Some((_, full)) = &self.texts[p].full {
                self.layout(&full.layout, x, y, TEXT);
            }
            self.folder(p, pane, i, place(i));
            self.fade(p, i, r);
            self.star(p, pane, i, place(i));
        }
        if let Some(rename) = &pane.rename {
            self.name_field(pane, rename, place(rename.i))?;
        }
        Ok(())
    }

    /// Lets an item that was cut look half gone.
    fn fade(&self, p: usize, i: usize, r: Rect) {
        if self.texts[p].items.get(&i).is_some_and(|item| item.cut) {
            unsafe {
                self.brush.SetOpacity(0.5);
                self.round(r, 6.0, BACKGROUND);
                self.brush.SetOpacity(1.0);
            }
        }
    }

    /// The star of an item: filled for favourites, and only an outline on others, where it
    /// appears under the mouse and on the selected item.
    fn star(&self, p: usize, pane: &PaneScene, i: usize, tile: Rect) {
        let Some(starred) = self.texts[p].items.get(&i).and_then(|item| item.starred) else {
            return;
        };
        let hot = pane.hover == Some(On::Star(i));
        let seen = starred
            || hot
            || matches!(pane.hover, Some(On::Item(h) | On::Folder(h)) if h == i)
            || { pane.active && pane.view.selected == Some(i) };
        if !seen {
            return;
        }
        let names = pane.area.items.x + frame::names_end(&self.texts[p].shape.1);
        let r = pane.view.grid.star(tile, names);
        if hot {
            self.round(r, 4.0, HOVER_BAR);
        } else if !pane.view.grid.list && pane.view.grid.level > 1 {
            // There it may lie on a picture.
            unsafe {
                self.brush.SetOpacity(0.6);
                self.round(r, 4.0, 0x000000);
                self.brush.SetOpacity(1.0);
            }
        }
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0 + 0.5);
        if starred {
            unsafe {
                self.brush.SetColor(&color(STAR));
                self.context.SetTransform(&Matrix3x2::translation(x, y));
                self.context.FillGeometry(&self.star, &self.brush, None);
                self.context.SetTransform(&Matrix3x2::identity());
            }
        } else {
            let points: Vec<_> = star_points().map(|(a, b)| (x + a, y + b)).collect();
            self.stroke(&points, if hot { TEXT } else { DIM }, 1.1);
        }
    }

    /// A full name, in a box near the mouse.
    fn tip(&mut self, scene: &Scene) -> Result<()> {
        const PAD: f32 = 8.0;
        let Some((name, x, y)) = scene.tip else {
            return Ok(());
        };
        let full: f32 = self.measure(name)?.iter().map(|c| c.width).sum();
        let most = (scene.frame.width - 4.0 * PAD).clamp(40.0, 520.0);
        let width = (full + 1.0).min(most);
        let text = self.name_layout(name, "", width, usize::MAX)?;
        unsafe {
            text.layout
                .SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?
        };
        let (w, h) = (
            width + 2.0 * PAD,
            text.lines as f32 * LINE_HEIGHT + 2.0 * PAD - 2.0,
        );
        // Below the mouse, or above it where there is no room.
        let below = y + 20.0;
        let r = Rect {
            x: self.snap((x + 8.0).min(scene.frame.width - w - 4.0).max(4.0)),
            y: self.snap(if below + h > scene.frame.height {
                (y - h - 6.0).max(0.0)
            } else {
                below
            }),
            w,
            h,
        };
        self.round(r, 4.0, TIP);
        self.outline(r, FAINT);
        self.layout(&text.layout, r.x + PAD, r.y + PAD - 1.0, TEXT);
        Ok(())
    }

    fn header(&self, pane: &PaneScene) {
        let area = pane.area.header;
        self.fill(area, BACKGROUND);
        let list = pane.view.grid.list;
        if area.h == 0.0 {
            return;
        }
        // The Home page has nothing to sort.
        let home = pane.start.is_some();
        for (column, x, w) in frame::columns(
            list,
            pane.view.grid.width,
            pane.widths,
            pane.view.grid.below,
        ) {
            let r = Rect {
                x: area.x + x,
                y: area.y + 2.0,
                w: w - LINE_BEFORE - 2.0,
                h: area.h - 4.0,
            };
            if pane.hover == Some(On::Column(column)) {
                // Titles start where their text does, so leave them some air.
                let air = if column == Column::Name { 0.0 } else { 6.0 };
                let around = Rect { x: r.x - air, ..r };
                self.round(around, 4.0, HOVER);
            }
            if list {
                let line = Rect {
                    x: self.snap(area.x + x + w - LINE_BEFORE),
                    y: area.y + 7.0,
                    w: 1.0,
                    h: area.h - 14.0,
                };
                let used = pane.dragged == Some(column) || pane.hover == Some(On::Line(column));
                self.fill(line, if used { ACCENT } else { FAINT });
            }
            let title = title(column);
            let chosen = pane.order.filter(|o| o.by == column && !home);
            let descending = chosen.is_some_and(|o| o.descending);
            let chosen = chosen.is_some();
            let indent = if column == Column::Name { 8.0 } else { 0.0 };
            // In the list, sizes stand at the right, and so does their title.
            let room = r.w - indent - (CELL_BESIDES - LINE_BEFORE - 2.0).max(0.0);
            let shift = if column == Column::Size && list {
                let mark = if chosen { 14.0 } else { 0.0 };
                (room - self.text_width_in(title, &self.cell_format) - mark).max(0.0)
            } else {
                0.0
            };
            let x = r.x + indent + shift;
            let text = Rect {
                x,
                w: room - shift,
                ..r
            };
            self.text(
                title,
                &self.cell_format,
                text,
                if chosen { TEXT } else { DIM },
            );
            if chosen {
                let x = x + self.text_width_in(title, &self.cell_format) + 9.0;
                let y = r.y + r.h / 2.0;
                let d = if descending { 2.0 } else { -2.0 };
                self.line(&[(x - 4.0, y - d), (x, y + d), (x + 4.0, y - d)], ACCENT);
            }
        }
        let edge = Rect {
            y: area.y + area.h - 1.0,
            h: 1.0,
            ..area
        };
        self.fill(edge, HOVER);
    }

    fn sidebar(&mut self, scene: &Scene) {
        let area = scene.frame.sidebar();
        if area.w == 0.0 {
            return;
        }
        self.fill(area, SIDE);
        for (spot, mut r) in scene.sidebar.spots(area.w) {
            r.y += area.y;
            if r.y > area.y + area.h || r.y + r.h < area.y {
                continue;
            }
            let here = match (spot, scene.here) {
                (Spot::Home, Location::Home) | (Spot::Drives, Location::Drives) => true,
                (Spot::Place(i), Location::Folder(p)) => scene.sidebar.places[i].path == *p,
                (Spot::Drive(i), Location::Folder(p)) => {
                    p.as_os_str() == scene.sidebar.drives[i].root.as_str()
                }
                _ => false,
            };
            if here {
                self.round(r, 5.0, SELECTED);
            } else if scene.hover == Some(Hit::Side(spot)) {
                self.round(r, 5.0, HOVER_BAR);
            }
            let icon_x = r.x + 10.0;
            let line = |y: f32, h: f32| Rect {
                x: icon_x + SMALL_ICON + 10.0,
                y,
                w: r.w - SMALL_ICON - 28.0,
                h,
            };
            match spot {
                Spot::Home => {
                    self.house(icon_x, r.y + (r.h - SMALL_ICON) / 2.0);
                    let text = line(r.y, r.h);
                    self.text(file_explorer::path::HOME, &self.cell_format, text, TEXT);
                }
                Spot::Place(i) => {
                    let place = &scene.sidebar.places[i];
                    let y = r.y + (r.h - SMALL_ICON) / 2.0;
                    self.icon(
                        None,
                        &What::Place(place.path.clone()),
                        icon_x,
                        y,
                        SMALL_ICON,
                    );
                    self.text(&place.name, &self.cell_format, line(r.y, r.h), TEXT);
                }
                Spot::Drives => {
                    let text = Rect { x: icon_x, ..r };
                    self.text(file_explorer::path::DRIVES, &self.cell_format, text, DIM);
                }
                Spot::Drive(i) => {
                    let drive = &scene.sidebar.drives[i];
                    self.icon(
                        None,
                        &What::Drive(drive.kind),
                        icon_x,
                        r.y + 6.0,
                        SMALL_ICON,
                    );
                    self.text(
                        &drive.title(),
                        &self.cell_format,
                        line(r.y + 4.0, 20.0),
                        TEXT,
                    );
                    if let Some(used) = drive.used() {
                        let bar = Rect {
                            h: 3.0,
                            ..line(r.y + 25.0, 3.0)
                        };
                        self.round(bar, 1.5, FAINT);
                        let part = Rect {
                            w: bar.w * used,
                            ..bar
                        };
                        let rgb = if used > 0.92 { ALMOST_FULL } else { ACCENT };
                        self.round(part, 1.5, rgb);
                    }
                    self.text(
                        &drive.free(),
                        &self.cell_format,
                        line(r.y + 28.0, 18.0),
                        DIM,
                    );
                }
            }
        }
    }

    fn house(&self, x: f32, y: f32) {
        let p = |px: f32, py: f32| (x + px * SMALL_ICON, y + py * SMALL_ICON);
        self.line(&[p(0.06, 0.52), p(0.5, 0.12), p(0.94, 0.52)], ACCENT);
        let walls = [p(0.2, 0.42), p(0.2, 0.9), p(0.8, 0.9), p(0.8, 0.42)];
        self.line(&walls, ACCENT);
        self.line(&[p(0.5, 0.9), p(0.5, 0.62)], ACCENT);
    }

    /// The title bar with the tabs.
    fn title(&self, scene: &Scene) {
        let strip = &scene.strip;
        let whole = Rect {
            w: scene.frame.width,
            h: TITLE,
            ..Rect::default()
        };
        self.fill(whole, BEHIND_TABS);
        let room = strip.room();
        unsafe {
            self.context
                .PushAxisAlignedClip(&d2d(room), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        // The shown one is last, because it covers the others while it is dragged.
        let others = (0..strip.count).filter(|&i| i != scene.tab);
        for i in others.chain([scene.tab]) {
            let mut r = strip.tab(i);
            if let Some(left) = scene.tab_left.filter(|_| i == scene.tab) {
                r.x = left;
            }
            if r.x < room.x + room.w && r.x + r.w > room.x {
                self.tab(scene, i, r);
            }
        }
        unsafe { self.context.PopAxisAlignedClip() };

        let dim = if scene.focused { TEXT } else { DIM };
        let plus = strip.plus();
        if scene.hover == Some(Hit::Title(Part::New)) {
            self.round(plus, 5.0, HOVER_BAR);
        }
        let (x, y) = (plus.x + plus.w / 2.0, plus.y + plus.h / 2.0);
        self.stroke(&[(x - 5.0, y), (x + 5.0, y)], dim, 1.2);
        self.stroke(&[(x, y - 5.0), (x, y + 5.0)], dim, 1.2);

        for (n, part) in [Part::Minimize, Part::Maximize, Part::Close]
            .into_iter()
            .enumerate()
        {
            let r = strip.button(n);
            let hot = scene.hover == Some(Hit::Title(part));
            if hot {
                let rgb = if part == Part::Close {
                    CLOSE
                } else {
                    HOVER_BAR
                };
                self.fill(r, rgb);
            }
            let rgb = if hot { TEXT } else { dim };
            let (x, y) = (self.snap(r.x + r.w / 2.0), self.snap(r.y + r.h / 2.0));
            let line = |points: &[(f32, f32)]| {
                let points: Vec<_> = points.iter().map(|p| (x + p.0, y + p.1)).collect();
                self.stroke(&points, rgb, 1.0);
            };
            match part {
                Part::Minimize => line(&[(-5.0, 0.5), (5.0, 0.5)]),
                Part::Close => {
                    line(&[(-4.5, -4.5), (5.0, 5.0)]);
                    line(&[(-4.5, 5.0), (5.0, -4.5)]);
                }
                _ if scene.maximized => {
                    square(&line, -4.5, -2.5, 7.0, 7.0);
                    line(&[(-2.5, -4.5), (4.5, -4.5), (4.5, 2.5)]);
                }
                _ => square(&line, -4.5, -4.5, 9.0, 9.0),
            }
        }
    }

    fn tab(&self, scene: &Scene, i: usize, r: Rect) {
        let shown = i == scene.tab;
        let on_cross = scene.hover == Some(Hit::Title(Part::Cross(i)));
        let hot = on_cross || scene.hover == Some(Hit::Title(Part::Tab(i)));
        if shown {
            // Its lower corners are out of sight, so it grows out of the toolbar.
            let r = Rect { h: r.h + 10.0, ..r };
            self.round(r, 7.0, BAR);
        } else if hot {
            let r = Rect {
                y: r.y + 1.0,
                h: r.h - 5.0,
                x: r.x + 2.0,
                w: r.w - 4.0,
            };
            self.round(r, 5.0, HOVER);
        }
        // A line between two tabs that would otherwise run into each other.
        if !shown && i + 1 != scene.tab {
            let line = Rect {
                x: self.snap(r.x + r.w - 1.0),
                y: r.y + 9.0,
                w: 1.0,
                h: r.h - 18.0,
            };
            self.fill(line, HOVER_BAR);
        }
        let cross = Strip::cross(r);
        let closing = shown || hot;
        let end = if closing {
            cross.x - 4.0
        } else {
            r.x + r.w - 10.0
        };
        let text = Rect {
            x: r.x + 12.0,
            w: (end - r.x - 12.0).max(0.0),
            ..r
        };
        let rgb = if shown && scene.focused { TEXT } else { DIM };
        self.text(&scene.tabs[i], &self.cell_format, text, rgb);
        if closing {
            if on_cross {
                self.round(cross, 4.0, HOVER_BAR);
            }
            let (x, y) = (cross.x + cross.w / 2.0, cross.y + cross.h / 2.0);
            self.stroke(&[(x - 3.5, y - 3.5), (x + 3.5, y + 3.5)], rgb, 1.1);
            self.stroke(&[(x - 3.5, y + 3.5), (x + 3.5, y - 3.5)], rgb, 1.1);
        }
    }

    fn toolbar(&mut self, scene: &Scene) {
        let frame = scene.frame;
        self.fill(
            Rect {
                x: 0.0,
                y: TITLE,
                w: frame.width,
                h: frame::TOOLBAR,
            },
            BAR,
        );
        for (n, hit, enabled) in [
            (0, Hit::Back, scene.can_back),
            (1, Hit::Forward, scene.can_forward),
            (2, Hit::Up, scene.can_up),
        ] {
            let r = frame.button(n);
            if enabled && scene.hover == Some(hit) {
                self.round(r, 5.0, HOVER_BAR);
            }
            let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
            let rgb = if enabled { TEXT } else { FAINT };
            match hit {
                Hit::Back => {
                    self.line(&[(x + 2.5, y - 5.5), (x - 3.0, y), (x + 2.5, y + 5.5)], rgb)
                }
                Hit::Forward => {
                    self.line(&[(x - 2.5, y - 5.5), (x + 3.0, y), (x - 2.5, y + 5.5)], rgb)
                }
                _ => {
                    self.line(&[(x - 5.0, y - 0.5), (x, y - 5.5), (x + 5.0, y - 0.5)], rgb);
                    self.line(&[(x, y - 5.0), (x, y + 6.0)], rgb);
                }
            }
        }

        let r = frame.eye();
        if scene.hover == Some(Hit::Eye) {
            self.round(r, 5.0, HOVER_BAR);
        }
        // A window with a pane at its right.
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let rgb = if scene.preview_open { ACCENT } else { TEXT };
        square(&|p| self.line(p, rgb), x - 7.0, y - 5.5, 14.0, 11.0);
        let right = Rect {
            x: x + 1.5,
            y: y - 3.0,
            w: 3.5,
            h: 6.0,
        };
        self.fill(right, rgb);

        let r = frame.lens();
        if scene.hover == Some(Hit::Lens) {
            self.round(r, 5.0, HOVER_BAR);
        }
        let active = scene.panes.iter().find(|p| p.active);
        let open = active.is_some_and(|p| p.search.is_some());
        let rgb = if open { ACCENT } else { TEXT };
        self.lens(r.x + r.w / 2.0, r.y + r.h / 2.0, rgb);

        let r = frame.dual();
        if scene.hover == Some(Hit::Dual) {
            self.round(r, 5.0, HOVER_BAR);
        }
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let rgb = if scene.panes.len() > 1 { ACCENT } else { TEXT };
        square(&|p| self.line(p, rgb), x - 7.0, y - 5.5, 14.0, 11.0);
        self.line(&[(x, y - 5.0), (x, y + 5.0)], rgb);

        // The picture shows what a click leads to.
        let r = frame.switch();
        if scene.hover == Some(Hit::Switch) {
            self.round(r, 5.0, HOVER_BAR);
        }
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        if scene.list {
            for (dx, dy) in [(-6.0, -6.0), (1.0, -6.0), (-6.0, 1.0), (1.0, 1.0)] {
                let square = Rect {
                    x: x + dx,
                    y: y + dy,
                    w: 5.0,
                    h: 5.0,
                };
                self.round(square, 1.0, TEXT);
            }
        } else {
            for dy in [-5.0, 0.0, 5.0] {
                self.line(&[(x - 6.0, y + dy), (x + 6.0, y + dy)], TEXT);
            }
        }

        let count = Rect {
            x: scene.path.x + scene.path.w + 12.0,
            y: TITLE,
            w: 200.0,
            h: frame::TOOLBAR,
        };
        self.text(scene.count, &self.ui_format, count, DIM);
        self.path_bar(scene);
    }

    fn path_bar(&mut self, scene: &Scene) {
        let r = scene.path;
        if r.w < 20.0 {
            return;
        }
        self.round(r, 5.0, BOX);
        match &scene.bar {
            Bar::Parts { parts, places } => {
                if places.first().is_some_and(|p| p.0 > 0) {
                    let hidden = Rect {
                        x: r.x + 8.0,
                        w: 14.0,
                        ..r
                    };
                    self.text("…", &self.ui_format, hidden, DIM);
                }
                for &(i, p) in *places {
                    let last = i + 1 == parts.len();
                    if scene.hover == Some(Hit::Part(i)) {
                        let r = Rect {
                            y: p.y + 3.0,
                            h: p.h - 6.0,
                            ..p
                        };
                        self.round(r, 4.0, HOVER_BAR);
                    }
                    let text = Rect {
                        x: p.x + PART_PAD,
                        w: p.w - 2.0 * PART_PAD + 1.0,
                        ..p
                    };
                    self.text(
                        &parts[i].0,
                        &self.ui_format,
                        text,
                        if last { TEXT } else { DIM },
                    );
                    if !last {
                        let (x, y) = (p.x + p.w + PART_GAP / 2.0, p.y + p.h / 2.0);
                        self.line(
                            &[(x - 1.5, y - 3.0), (x + 1.5, y), (x - 1.5, y + 3.0)],
                            FAINT,
                        );
                    }
                }
            }
            Bar::Edit {
                field,
                caret,
                problem,
            } => {
                let _ = self.edit(r, field, true, *caret, PATH_BAR);
                self.outline(r, ACCENT);
                if let Some(problem) = problem {
                    let below = Rect {
                        x: r.x,
                        y: r.y + r.h + 4.0,
                        w: self.text_width(problem) + 26.0,
                        h: 30.0,
                    };
                    self.round(below, 5.0, 0x000000);
                    let text = Rect {
                        x: below.x + 12.0,
                        w: below.w - 24.0,
                        ..below
                    };
                    self.text(problem, &self.ui_format, text, PROBLEM);
                }
            }
        }
    }

    fn edit_layout(&self, text: &[u16]) -> Result<IDWriteTextLayout> {
        unsafe {
            self.write
                .CreateTextLayout(text, &self.ui_format, 1e6, 30.0)
        }
    }

    /// Draws a text being edited, in one of the boxes for that. Only while keys go there does it
    /// have a caret and a selection.
    fn edit(
        &mut self,
        r: Rect,
        field: &Field,
        typing: bool,
        caret: bool,
        which: usize,
    ) -> Result<()> {
        let layout = self.edit_layout(field.text())?;
        let stops = self.edit_stops(&layout, field.text().len())?;
        let x_of = |position: usize| {
            let after = stops.partition_point(|s| s.0 <= position);
            stops[after - 1].1
        };
        let room = r.w - 2.0 * EDIT_PAD;
        let end = x_of(field.text().len());
        let at_caret = x_of(field.caret());
        self.edit_scroll[which] = self.edit_scroll[which]
            .clamp(at_caret - room, at_caret.max(0.0))
            .clamp(0.0, (end - room).max(0.0));
        let left = r.x + EDIT_PAD - self.edit_scroll[which];
        let clip = Rect {
            x: r.x + EDIT_PAD - 2.0,
            w: room + 4.0,
            ..r
        };
        unsafe {
            self.context
                .PushAxisAlignedClip(&d2d(clip), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        let chosen = field.selection();
        if typing && !chosen.is_empty() {
            let (from, to) = (x_of(chosen.start), x_of(chosen.end));
            let mark = Rect {
                x: left + from,
                y: r.y + 5.0,
                w: to - from,
                h: r.h - 10.0,
            };
            self.fill(mark, 0x2F6EA3);
        }
        self.layout(&layout, left, r.y, TEXT);
        if typing && caret {
            let line = Rect {
                x: self.snap(left + at_caret),
                y: r.y + 6.0,
                w: 1.0,
                h: r.h - 12.0,
            };
            self.fill(line, TEXT);
        }
        unsafe { self.context.PopAxisAlignedClip() };
        Ok(())
    }

    /// The position in the text being edited that is nearest to the mouse.
    /// `left` is where the text starts, when it is not scrolled.
    pub fn edit_hit(&self, which: usize, left: f32, field: &Field, x: f32) -> usize {
        let x = x - left + self.edit_scroll[which];
        let stops = self
            .edit_layout(field.text())
            .and_then(|l| self.edit_stops(&l, field.text().len()))
            .unwrap_or_default();
        let near = |s: &(usize, f32)| (s.1 - x).abs();
        let nearest = stops.iter().min_by(|a, b| near(a).total_cmp(&near(b)));
        nearest.map_or(0, |s| s.0)
    }

    /// Every place the caret can be: the position in the text and how far from its start.
    fn edit_stops(&self, layout: &IDWriteTextLayout, len: usize) -> Result<Vec<(usize, f32)>> {
        let mut clusters = vec![DWRITE_CLUSTER_METRICS::default(); len];
        let mut count = 0;
        if len > 0 {
            unsafe { layout.GetClusterMetrics(Some(&mut clusters), &mut count)? };
        }
        let mut stops = vec![(0, 0.0)];
        let (mut at, mut x) = (0, 0.0);
        for c in &clusters[..count as usize] {
            at += c.length as usize;
            x += c.width;
            stops.push((at, x));
        }
        Ok(stops)
    }

    fn outline_square(&self, r: Rect, rgb: u32) {
        let (x, y) = (self.snap(r.x), self.snap(r.y));
        let (right, below) = (self.snap(r.x + r.w), self.snap(r.y + r.h));
        for (x, y, w, h) in [
            (x, y, right - x, 1.0),
            (x, below - 1.0, right - x, 1.0),
            (x, y, 1.0, below - y),
            (right - 1.0, y, 1.0, below - y),
        ] {
            self.fill(Rect { x, y, w, h }, rgb);
        }
    }

    fn outline(&self, r: Rect, rgb: u32) {
        let shape = D2D1_ROUNDED_RECT {
            rect: d2d(Rect {
                x: r.x + 0.5,
                y: r.y + 0.5,
                w: r.w - 1.0,
                h: r.h - 1.0,
            }),
            radiusX: 5.0,
            radiusY: 5.0,
        };
        unsafe {
            self.brush.SetColor(&color(rgb));
            self.context
                .DrawRoundedRectangle(&shape, &self.brush, 1.0, None);
        }
    }
}

/// The outline of a star around the point 0, ending where it began.
fn star_points() -> impl Iterator<Item = (f32, f32)> {
    const SIZE: f32 = 6.5;
    (0..=10).map(|n| {
        let size = if n % 2 == 0 { SIZE } else { SIZE * 0.42 };
        let angle = n as f32 * std::f32::consts::PI / 5.0;
        (size * angle.sin(), -size * angle.cos())
    })
}

/// How far the line between two titles stands before the next column's text.
pub const LINE_BEFORE: f32 = 7.0;
pub const EDIT_PAD: f32 = 10.0;
pub const PART_PAD: f32 = 7.0;
pub const PART_GAP: f32 = 10.0;

const SEARCH_HINT: &str = "Search";
const NO_FAVOURITES: &str = "No favourites yet. To add one, rest the mouse on a file or folder and click its star, or press Ctrl+D.";
const START: &str = "When the app starts, open";
const START_HOME: &str = "Home";
const START_TABS: &str = "The tabs from last time";

/// Drives show their own name rather than just the letter, and in the grid their free space.
/// The usual folders have a name in the user's language.
pub fn shown_name<'a>(view: &'a View, sidebar: &Sidebar, i: usize) -> (Cow<'a, [u16]>, String) {
    let below = |drive: Option<&Drive>| match drive {
        Some(d) if !view.grid.list => d.free(),
        _ => String::new(),
    };
    let drive = (view.items.kind(i) == Kind::Drive).then(|| sidebar.drive(view.items.name(i)));
    (title_of(&view.items, sidebar, i), below(drive.flatten()))
}

/// What an item is called on screen.
pub fn title_of<'a>(items: &'a Listing, sidebar: &Sidebar, i: usize) -> Cow<'a, [u16]> {
    let name = items.name(i);
    let title = match items.kind(i) {
        Kind::Place => {
            let place = sidebar.place(name);
            place.map(|p| p.name.encode_utf16().collect())
        }
        Kind::PinnedFolder | Kind::PinnedFile => return listing::last_part(name).into(),
        Kind::Drive => {
            let drive = sidebar.drive(name);
            drive.map(|d| d.title().encode_utf16().collect())
        }
        _ => None,
    };
    title.map_or(name.into(), Cow::Owned)
}

/// The icon of an item, and a better one to show as soon as it is there.
pub fn icon_of(
    shown: &(u64, Location),
    items: &Listing,
    sidebar: &Sidebar,
    i: usize,
) -> (What, Option<What>) {
    let facts = items.facts(i);
    let name = items.name(i);
    let icon = match facts.kind {
        Kind::Drive => What::Drive(
            sidebar
                .drive(name)
                .map_or(file_explorer::sidebar::DriveKind::Fixed, |d| d.kind),
        ),
        Kind::Place => What::Place(PathBuf::from(listing::os_string(name))),
        Kind::Computer => What::Computer,
        Kind::PinnedFolder => What::Folder,
        Kind::PinnedFile => What::Type(folded_extension(listing::last_part(name))),
        _ if facts.own_icon => What::Own(shown.0, items.path(i).into_owned()),
        Kind::Folder => What::Folder,
        Kind::File => What::Type(folded_extension(name)),
    };
    let own = facts.kind == Kind::PinnedFolder
        || facts.kind == Kind::PinnedFile && listing::carries_icon(name);
    let own = own.then(|| What::Pinned(PathBuf::from(listing::os_string(name))));
    (icon, own)
}

fn square(line: &impl Fn(&[(f32, f32)]), x: f32, y: f32, w: f32, h: f32) {
    let (right, below) = (x + w, y + h);
    line(&[(x, y), (right, y), (right, below), (x, below), (x, y)]);
}

fn folded_extension(name: &[u16]) -> Vec<u16> {
    let mut out = Vec::new();
    sort::fold_into(listing::extension(name), &mut out);
    out
}

fn is_shortcut(name: &[u16]) -> bool {
    folded_extension(name)
        .iter()
        .copied()
        .eq("lnk".encode_utf16())
}

fn title(column: Column) -> &'static str {
    match column {
        Column::Name => "Name",
        Column::Folder => "Folder",
        Column::Date => "Date modified",
        Column::Type => "Type",
        Column::Size => "Size",
    }
}

/// The key of an item's type: its extension, or `None` for folders.
fn type_of(view: &View, i: usize) -> Option<Vec<u16>> {
    match view.items.kind(i) {
        Kind::File => Some(folded_extension(view.items.name(i))),
        Kind::PinnedFile => Some(folded_extension(listing::last_part(view.items.name(i)))),
        _ => None,
    }
}

fn known_type(view: &View, i: usize) -> Option<Arc<[u16]>> {
    shell::known_type(type_of(view, i).as_deref())
}
