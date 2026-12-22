//! Drawing, straight to the graphics card with Direct2D.

use std::collections::HashMap;
use std::mem::ManuallyDrop;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, Result, w};
use windows_numerics::Vector2;

use file_explorer::grid::{self, LINE_HEIGHT, Rect, TEXT_TOP, TEXT_WIDTH};
use file_explorer::listing::{Kind, Listing};
use file_explorer::names::{self, Cluster};
use file_explorer::view::View;

pub const TOOLBAR: f32 = 44.0;
pub const SCROLLBAR: f32 = 14.0;

const BACKGROUND: u32 = 0x1B1C20;
const BAR: u32 = 0x24262B;
const TEXT: u32 = 0xE8E9EC;
const DIM: u32 = 0x9A9DA6;
const FAINT: u32 = 0x55585F;
const HOVER: u32 = 0x2A2C32;
const SELECTED: u32 = 0x2C4A63;
const FOLDER: u32 = 0xD9A441;
const FOLDER_BACK: u32 = 0xB07F27;
const PAPER: u32 = 0xD8DBE2;
const DRIVE: u32 = 0x8A94A6;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Back,
    Forward,
    Up,
    Item(usize),
    Scrollbar,
}

pub fn button(hit: Hit) -> Rect {
    let n = match hit {
        Hit::Back => 0.0,
        Hit::Forward => 1.0,
        _ => 2.0,
    };
    Rect {
        x: 8.0 + n * 36.0,
        y: 7.0,
        w: 32.0,
        h: 30.0,
    }
}

pub struct Scene<'a> {
    pub view: &'a View,
    pub hover: Option<Hit>,
    pub path: &'a str,
    pub count: &'a str,
    pub message: Option<&'a str>,
    pub stats: Option<&'a str>,
    pub can_back: bool,
    pub can_forward: bool,
    pub can_up: bool,
    pub thumb: Option<Rect>,
}

struct Name {
    layout: IDWriteTextLayout,
    lines: usize,
    shortened: bool,
}

pub struct Renderer {
    context: ID2D1DeviceContext,
    swap: IDXGISwapChain1,
    brush: ID2D1SolidColorBrush,
    write: IDWriteFactory,
    name_format: IDWriteTextFormat,
    ui_format: IDWriteTextFormat,
    label_format: IDWriteTextFormat,
    ellipsis: f32,
    size: (u32, u32),
    dpi: f32,
    names: HashMap<usize, Name>,
    /// The selected name in full, if it does not fit in its tile.
    full: Option<(usize, Name)>,
    clusters: Vec<DWRITE_CLUSTER_METRICS>,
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
            let context = factory
                .CreateDevice(&dxgi)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let output: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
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
            let name_format = format(12.0, DWRITE_FONT_WEIGHT_NORMAL)?;
            name_format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            name_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            // Fixed lines, so a name in another script cannot push the others around.
            name_format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, LINE_HEIGHT, 12.5)?;
            let ui_format = format(13.0, DWRITE_FONT_WEIGHT_NORMAL)?;
            ui_format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            ui_format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            let label_format = format(11.0, DWRITE_FONT_WEIGHT_BOLD)?;
            label_format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            label_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            label_format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;

            let mut metrics = DWRITE_TEXT_METRICS::default();
            write
                .CreateTextLayout(&[0x2026], &name_format, 1000.0, 100.0)?
                .GetMetrics(&mut metrics)?;

            let renderer = Renderer {
                context,
                swap,
                brush,
                write,
                name_format,
                ui_format,
                label_format,
                ellipsis: metrics.width,
                size,
                dpi,
                names: HashMap::new(),
                full: None,
                clusters: Vec::new(),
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

    /// Call when the items change.
    pub fn forget_names(&mut self) {
        self.names.clear();
        self.full = None;
    }

    fn name_layout(&mut self, name: &[u16], max_lines: usize) -> Result<Name> {
        unsafe {
            let plain = self
                .write
                .CreateTextLayout(name, &self.name_format, 1e6, 100.0)?;
            self.clusters.resize(name.len(), Default::default());
            let mut count = 0;
            if !name.is_empty() {
                plain.GetClusterMetrics(Some(&mut self.clusters), &mut count)?;
            }
            let clusters: Vec<Cluster> = self.clusters[..count as usize]
                .iter()
                .map(|c| Cluster {
                    units: c.length,
                    width: c.width,
                })
                .collect();
            let wrapped = names::wrap(name, &clusters, TEXT_WIDTH, max_lines, self.ellipsis);
            // Slightly wider than the wrapping width, for differences in letter spacing.
            let layout = self.write.CreateTextLayout(
                &wrapped.text,
                &self.name_format,
                TEXT_WIDTH + 4.0,
                1e4,
            )?;
            Ok(Name {
                layout,
                lines: wrapped.lines,
                shortened: wrapped.shortened,
            })
        }
    }

    /// How far the full name of the selected item reaches below its tile.
    pub fn select(&mut self, items: &Listing, selected: Option<usize>) -> Result<f32> {
        let Some(i) = selected else {
            self.full = None;
            return Ok(0.0);
        };
        if self.full.as_ref().is_none_or(|f| f.0 != i) {
            self.full = Some((i, self.name_layout(items.name(i), usize::MAX)?));
        }
        let lines = self.full.as_ref().map_or(0, |f| f.1.lines);
        Ok(lines.saturating_sub(grid::MAX_LINES) as f32 * LINE_HEIGHT)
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
        unsafe {
            self.brush.SetColor(&color(rgb));
            for p in points.windows(2) {
                self.context.DrawLine(
                    at(p[0].0, p[0].1),
                    at(p[1].0, p[1].1),
                    &self.brush,
                    1.6,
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

    fn text_width(&self, s: &str) -> f32 {
        let units: Vec<u16> = s.encode_utf16().collect();
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe {
            if let Ok(l) = self
                .write
                .CreateTextLayout(&units, &self.ui_format, 1e6, 100.0)
            {
                let _ = l.GetMetrics(&mut m);
            }
        }
        m.widthIncludingTrailingWhitespace
    }

    pub fn draw(&mut self, scene: &Scene) -> Result<()> {
        unsafe {
            self.context.BeginDraw();
            self.context.Clear(Some(&color(BACKGROUND)));
            let items = self.items(scene);
            self.toolbar(scene);
            if let Some(thumb) = scene.thumb {
                let hot = scene.hover == Some(Hit::Scrollbar);
                self.round(thumb, thumb.w / 2.0, if hot { DIM } else { FAINT });
            }
            if let Some(stats) = scene.stats {
                let grid = &scene.view.grid;
                let h = 22.0 * stats.lines().count() as f32 + 12.0;
                let r = Rect {
                    x: grid.width - 330.0,
                    y: TOOLBAR + grid.height - h - 12.0,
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
            items
        }
    }

    /// Shows the finished frame. Returns false if the window cannot be seen.
    pub fn present(&self) -> Result<bool> {
        let r = unsafe { self.swap.Present(1, DXGI_PRESENT(0)) };
        r.ok()?;
        Ok(r != windows::Win32::Foundation::DXGI_STATUS_OCCLUDED)
    }

    fn items(&mut self, scene: &Scene) -> Result<()> {
        let view = scene.view;
        let area = Rect {
            x: 0.0,
            y: TOOLBAR,
            w: view.grid.width,
            h: view.grid.height,
        };
        if let Some(message) = scene.message {
            let w = self.text_width(message).min(area.w);
            let r = Rect {
                x: (area.w - w) / 2.0,
                y: TOOLBAR + 40.0,
                w: w + 2.0,
                h: 30.0,
            };
            self.text(message, &self.ui_format, r, DIM);
            return Ok(());
        }
        // Whole pixels keep text crisp while scrolling.
        let scale = self.dpi as f64 / 96.0;
        let scroll = (view.scroll * scale).round() / scale;
        let visible = view.grid.visible(scroll);
        let keep = visible.start.saturating_sub(visible.len())..visible.end + visible.len();
        self.names.retain(|i, _| keep.contains(i));

        let tile = |i| {
            let mut r = view.grid.tile(i, scroll);
            r.y += TOOLBAR;
            r
        };
        let mut on_top = None;
        for i in visible {
            if !self.names.contains_key(&i) {
                let name = self.name_layout(view.items.name(i), grid::MAX_LINES)?;
                self.names.insert(i, name);
            }
            let r = tile(i);
            let selected = view.selected == Some(i);
            if selected && self.names[&i].shortened && self.full.as_ref().is_some_and(|f| f.0 == i)
            {
                on_top = Some(i);
                continue;
            }
            if selected {
                self.round(r, 6.0, SELECTED);
            } else if scene.hover == Some(Hit::Item(i)) {
                self.round(r, 6.0, HOVER);
            }
            self.icon(r, view.items.kind(i), view.items.name(i));
            self.name(r, &self.names[&i]);
        }
        // Last, because it covers the row below.
        if let (Some(i), Some((_, full))) = (on_top, &self.full) {
            let mut r = tile(i);
            r.h = r.h.max(TEXT_TOP + full.lines as f32 * LINE_HEIGHT + 8.0);
            self.round(r, 6.0, SELECTED);
            self.icon(r, view.items.kind(i), view.items.name(i));
            self.name(r, full);
        }
        Ok(())
    }

    fn name(&self, r: Rect, name: &Name) {
        unsafe {
            self.brush.SetColor(&color(TEXT));
            let x = r.x + (r.w - TEXT_WIDTH - 4.0) / 2.0;
            self.context.DrawTextLayout(
                at(x, r.y + TEXT_TOP),
                &name.layout,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
        }
    }

    /// Simple shapes for now; real Windows icons come with milestone 2.
    fn icon(&self, tile: Rect, kind: Kind, name: &[u16]) {
        let x = tile.x + (tile.w - grid::ICON) / 2.0;
        let y = tile.y + grid::ICON_TOP;
        match kind {
            Kind::Folder => {
                self.round(
                    Rect {
                        x: x + 2.0,
                        y: y + 7.0,
                        w: 24.0,
                        h: 14.0,
                    },
                    3.0,
                    FOLDER_BACK,
                );
                self.round(
                    Rect {
                        x: x + 2.0,
                        y: y + 12.0,
                        w: 52.0,
                        h: 37.0,
                    },
                    3.0,
                    FOLDER_BACK,
                );
                self.round(
                    Rect {
                        x: x + 2.0,
                        y: y + 17.0,
                        w: 52.0,
                        h: 32.0,
                    },
                    3.0,
                    FOLDER,
                );
            }
            Kind::File => {
                self.round(
                    Rect {
                        x: x + 8.0,
                        y: y + 1.0,
                        w: 40.0,
                        h: 53.0,
                    },
                    3.0,
                    PAPER,
                );
                if let Some((label, rgb)) = label(name) {
                    let r = Rect {
                        x: x + 8.0,
                        y: y + 32.0,
                        w: 40.0,
                        h: 16.0,
                    };
                    self.fill(r, rgb);
                    self.text(&label, &self.label_format, r, 0xFFFFFF);
                }
            }
            Kind::Drive => {
                self.round(
                    Rect {
                        x: x + 2.0,
                        y: y + 16.0,
                        w: 52.0,
                        h: 26.0,
                    },
                    4.0,
                    DRIVE,
                );
                self.round(
                    Rect {
                        x: x + 8.0,
                        y: y + 30.0,
                        w: 28.0,
                        h: 5.0,
                    },
                    2.0,
                    BACKGROUND,
                );
                self.round(
                    Rect {
                        x: x + 43.0,
                        y: y + 30.0,
                        w: 5.0,
                        h: 5.0,
                    },
                    2.5,
                    0x6FD08C,
                );
            }
        }
    }

    fn toolbar(&self, scene: &Scene) {
        let width = self.size.0 as f32 * 96.0 / self.dpi;
        self.fill(
            Rect {
                x: 0.0,
                y: 0.0,
                w: width,
                h: TOOLBAR,
            },
            BAR,
        );
        for (hit, enabled) in [
            (Hit::Back, scene.can_back),
            (Hit::Forward, scene.can_forward),
            (Hit::Up, scene.can_up),
        ] {
            let r = button(hit);
            if enabled && scene.hover == Some(hit) {
                self.round(r, 5.0, 0x34373E);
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
        let count_width = self.text_width(scene.count) + 1.0;
        let left = 124.0;
        let right = width - count_width - 16.0;
        self.text(
            scene.count,
            &self.ui_format,
            Rect {
                x: right,
                y: 0.0,
                w: count_width,
                h: TOOLBAR,
            },
            DIM,
        );

        // A path that does not fit loses its beginning, since the end says where you are.
        let room = (right - left - 20.0).max(0.0);
        let mut path = scene.path;
        let mut shown = path.to_owned();
        while self.text_width(&shown) > room {
            let mut rest = path.chars();
            if rest.next().is_none() {
                break;
            }
            path = rest.as_str();
            path = path
                .find('\\')
                .filter(|&p| p + 1 < path.len())
                .map_or(path, |p| &path[p..]);
            shown = format!("…{path}");
        }
        self.text(
            &shown,
            &self.ui_format,
            Rect {
                x: left,
                y: 0.0,
                w: room,
                h: TOOLBAR,
            },
            TEXT,
        );
    }
}

/// The extension and a colour for its type.
fn label(name: &[u16]) -> Option<(String, u32)> {
    let dot = name.iter().rposition(|&c| c == b'.' as u16)?;
    let ext = String::from_utf16_lossy(&name[dot + 1..]).to_uppercase();
    if ext.is_empty() || ext.chars().count() > 4 {
        return None;
    }
    let rgb = match ext.as_str() {
        "JPG" | "JPEG" | "PNG" | "GIF" | "WEBP" | "BMP" | "HEIC" | "SVG" | "TIFF" => 0x3D8B5F,
        "MP4" | "MKV" | "AVI" | "MOV" | "WEBM" | "WMV" => 0x8A4FBF,
        "MP3" | "FLAC" | "WAV" | "OGG" | "M4A" | "AAC" => 0xB8567E,
        "PDF" => 0xC2413B,
        "DOC" | "DOCX" | "ODT" | "RTF" | "TXT" | "MD" => 0x3C6DB5,
        "XLS" | "XLSX" | "CSV" | "ODS" => 0x2E7D4F,
        "PPT" | "PPTX" | "ODP" => 0xC4622D,
        "ZIP" | "RAR" | "7Z" | "TAR" | "GZ" => 0x8C6D2F,
        "EXE" | "MSI" | "BAT" | "PS1" => 0x4A5568,
        _ => 0x6B7280,
    };
    Some((ext, rgb))
}
