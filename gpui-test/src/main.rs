//! Shows 50,000 names in a grid, laid out like the explorer, to measure what GPUI costs.
//!   gpui-test                          made-up names, and a panel with numbers
//!   gpui-test <folder>                 the names in a folder
//!   gpui-test --empty                  no names, for what a bare window costs
//!   gpui-test --plain                  without the panel
//!   gpui-test --bench <file> [...]     scrolls, writes what it measured, and closes
#![windows_subsystem = "windows"]

mod system;

use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder;
use gpui::*;
use image::{Frame, RgbaImage};

const FRAMES: usize = 240;
const TILE: f32 = 124.0;
const ROW: f32 = 122.0;
const LINE: f32 = 16.0;

const BACKGROUND: u32 = 0x1B1C20;
const BEHIND_TABS: u32 = 0x15161A;
const SIDE: u32 = 0x202126;
const BAR: u32 = 0x24262B;
const BOX: u32 = 0x191A1D;
const TEXT: u32 = 0xE8E9EC;
const DIM: u32 = 0x9A9DA6;
const HOVER: u32 = 0x2A2C32;
const SELECTED: u32 = 0x2C4A63;
const ACCENT: u32 = 0x5AA9E6;

#[derive(Default)]
struct Measure {
    frames: Vec<f64>,
    between: Vec<f64>,
    last: Option<Instant>,
    /// Of all threads, in milliseconds, when it began.
    processor: f64,
    /// Where the page was before.
    was: f32,
}

struct Explorer {
    names: Vec<SharedString>,
    file: Arc<RenderImage>,
    scroll: UniformListScrollHandle,
    chosen: Option<usize>,
    /// Before and after the first picture was given to Windows.
    start: (f64, f64),
    measure: Option<Measure>,
    /// Where to write the result before closing.
    output: Option<PathBuf>,
    plain: bool,
    results: Vec<String>,
    memory: (f64, f64),
}

fn made_up() -> Vec<SharedString> {
    let kinds = [
        "IMG_20261222_184530_HDR_portrait_edited_copy_final_final.jpg",
        "Quarterly financial report - final version (revised after review).xlsx",
        "short.txt",
        "Meeting notes about the kitchen renovation.docx",
        "vacanze_estate_sardegna_originali.zip",
        "holiday video from the beach.mp4",
        "Città più bella.pdf",
    ];
    let name = |i: usize| format!("{} {}", i + 1, kinds[i % kinds.len()]).into();
    (0..50_000).map(name).collect()
}

/// Reads the names while the window opens, as the explorer does.
fn read(folder: PathBuf) -> JoinHandle<Vec<SharedString>> {
    std::thread::spawn(move || {
        let found = std::fs::read_dir(folder).into_iter().flatten().flatten();
        let mut names: Vec<SharedString> = found
            .map(|e| e.file_name().to_string_lossy().into_owned().into())
            .collect();
        names.sort();
        names
    })
}

/// A sheet of paper with a few lines, 48 by 48.
fn paper() -> Arc<RenderImage> {
    let mut picture = RgbaImage::new(48, 48);
    for (x, y, p) in picture.enumerate_pixels_mut() {
        if (8..40).contains(&x) && (3..45).contains(&y) {
            let line = (14..35).contains(&x) && y > 12 && y < 40 && y % 5 < 2;
            p.0 = if line {
                [170, 160, 150, 255]
            } else {
                [246, 244, 242, 255]
            };
        }
    }
    Arc::new(RenderImage::new(vec![Frame::new(picture)]))
}

fn summary(v: &mut [f64]) -> String {
    v.sort_by(f64::total_cmp);
    let at = |i: usize| v[i.min(v.len() - 1)];
    format!(
        "{:.2} ms typical, {:.2} ms at 99%, {:.2} ms worst",
        at(v.len() / 2),
        at(v.len() * 99 / 100),
        at(v.len() - 1)
    )
}

impl Explorer {
    fn offset(&self) -> f32 {
        -f32::from(self.scroll.0.borrow().base_handle.offset().y)
    }

    fn scroll_to(&self, y: f32) {
        let handle = self.scroll.0.borrow().base_handle.clone();
        let most = f32::from(handle.max_offset().y);
        handle.set_offset(point(px(0.0), px(-y.clamp(0.0, most))));
    }

    fn begin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.measure.is_some() {
            return;
        }
        self.measure = Some(Measure {
            processor: system::processor_time(),
            was: self.offset(),
            ..Default::default()
        });
        cx.on_next_frame(window, Self::step);
    }

    /// The same as the explorer does: steady scrolling, with a jump now and then.
    fn step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let Some(m) = &mut self.measure else { return };
        if let Some(last) = m.last.replace(now) {
            m.between.push((now - last).as_secs_f64() * 1000.0);
        }
        let n = m.frames.len();
        if n == FRAMES {
            return self.finish(cx);
        }
        let most = f32::from(self.scroll.0.borrow().base_handle.max_offset().y);
        self.scroll_to(if n % 40 == 39 {
            most * n as f32 / FRAMES as f32
        } else {
            self.offset() + ROW / 4.0
        });
        cx.notify();
        let this = cx.entity();
        // The view must be free while it is drawn. GPUI then finds the picture ready and shows it.
        window.defer(cx, move |window, cx| {
            let started = Instant::now();
            window.draw(cx).clear(cx);
            let took = started.elapsed().as_secs_f64() * 1000.0;
            this.update(cx, |this, cx| {
                if let Some(m) = &mut this.measure {
                    m.frames.push(took);
                }
                cx.on_next_frame(window, Self::step);
            });
        });
    }

    fn finish(&mut self, cx: &mut Context<Self>) {
        let Some(mut m) = self.measure.take() else {
            return;
        };
        let processor = (system::processor_time() - m.processor) / FRAMES as f64;
        let megabytes = |bytes: u64| bytes as f64 / 1_048_576.0;
        self.results = vec![
            format!("grid: drawing a frame: {}", summary(&mut m.frames)),
            format!("grid: time between frames: {}", summary(&mut m.between)),
            format!("grid: processor time per frame: {processor:.2} ms"),
            format!("grid: memory: {:.1} MB", megabytes(system::memory())),
            format!(
                "grid: graphics memory: {:.1} MB",
                megabytes(system::graphics_memory())
            ),
        ];
        if let Some(output) = &self.output {
            let mut all = vec![
                format!("items: {}", self.names.len()),
                format!("start to first picture: {:.0} ms", self.start.1),
                format!("ready to show it: {:.0} ms", self.start.0),
            ];
            all.append(&mut self.results);
            let _ = std::fs::write(output, all.join("\n") + "\n");
            return cx.quit();
        }
        self.scroll_to(m.was);
        cx.notify();
    }

    fn row(&self, row: usize, columns: usize, cx: &mut Context<Self>) -> Div {
        let first = row * columns;
        let last = (first + columns).min(self.names.len());
        div()
            .flex()
            .h(px(ROW))
            .pl(px(10.0))
            .children((first..last).map(|i| {
                let chosen = self.chosen == Some(i);
                div()
                    .id(i)
                    .w(px(TILE))
                    .h(px(ROW))
                    .p(px(2.0))
                    .child(
                        div()
                            .size_full()
                            .rounded(px(6.0))
                            .when(chosen, |d| d.bg(rgb(SELECTED)))
                            .when(!chosen, |d| d.hover(|s| s.bg(rgb(HOVER))))
                            .flex()
                            .flex_col()
                            .items_center()
                            .pt(px(10.0))
                            .child(img(self.file.clone()).size(px(48.0)))
                            .child(
                                div()
                                    .mt(px(6.0))
                                    .w(px(TILE - 14.0))
                                    .text_center()
                                    .line_clamp(3)
                                    .child(self.names[i].clone()),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.chosen = Some(i);
                        cx.notify();
                    }))
            }))
    }

    fn numbers(&self) -> Div {
        let lines = [
            format!("GPUI test: start to first picture: {:.0} ms", self.start.1),
            format!("Memory: {:.1} MB", self.memory.0),
            format!("Memory for graphics: {:.1} MB", self.memory.1),
        ];
        div()
            .absolute()
            .right(px(24.0))
            .bottom(px(16.0))
            .p(px(12.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(rgb(0x55585F))
            .bg(rgb(0x303238))
            .children(
                lines
                    .into_iter()
                    .chain(self.results.iter().cloned())
                    .map(|l| div().child(l)),
            )
    }
}

fn side(name: &'static str) -> Stateful<Div> {
    div()
        .id(name)
        .h(px(28.0))
        .mx(px(6.0))
        .px(px(10.0))
        .rounded(px(4.0))
        .flex()
        .items_center()
        .gap(px(10.0))
        .hover(|s| s.bg(rgb(0x34373E)))
        .child(div().size(px(14.0)).rounded(px(3.0)).bg(rgb(ACCENT)))
        .child(name)
}

fn button(name: &'static str, area: WindowControlArea) -> Div {
    let width = px(46.0);
    let button = div()
        .w(width)
        .h_full()
        .flex()
        .items_center()
        .justify_center();
    let button = button.hover(|s| s.bg(rgb(0x34373E)));
    // Segoe Fluent Icons is part of Windows 11.
    let button = button.font_family("Segoe Fluent Icons").text_size(px(10.0));
    button.window_control_area(area).child(name)
}

impl Render for Explorer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = f32::from(window.viewport_size().width) - 200.0;
        let columns = (((width - 20.0) / TILE) as usize).max(1);
        let rows = self.names.len().div_ceil(columns);
        let places = [
            "Home",
            "Desktop",
            "Documents",
            "Downloads",
            "Pictures",
            "Music",
            "Videos",
        ];
        let title = div()
            .h(px(36.0))
            .flex()
            .bg(rgb(BEHIND_TABS))
            .child(
                div()
                    .w(px(200.0))
                    .mt(px(4.0))
                    .ml(px(8.0))
                    .px(px(12.0))
                    .rounded_t(px(6.0))
                    .bg(rgb(BAR))
                    .flex()
                    .items_center()
                    .child("GPUI test"),
            )
            .child(div().flex_1().window_control_area(WindowControlArea::Drag))
            .child(button("\u{E921}", WindowControlArea::Min))
            .child(button("\u{E922}", WindowControlArea::Max))
            .child(button("\u{E8BB}", WindowControlArea::Close));
        let toolbar = div()
            .h(px(44.0))
            .px(px(12.0))
            .gap(px(12.0))
            .flex()
            .items_center()
            .bg(rgb(BAR))
            .text_size(px(13.0))
            .child(
                div()
                    .flex_1()
                    .h(px(30.0))
                    .px(px(10.0))
                    .rounded(px(4.0))
                    .bg(rgb(BOX))
                    .flex()
                    .items_center()
                    .child(format!("{} items", self.names.len())),
            )
            .child(
                div()
                    .id("measure")
                    .px(px(12.0))
                    .py(px(5.0))
                    .rounded(px(4.0))
                    .bg(rgb(SELECTED))
                    .hover(|s| s.bg(rgb(0x34373E)))
                    .child("Measure scrolling")
                    .on_click(cx.listener(|this, _, window, cx| this.begin(window, cx))),
            );
        let header = div()
            .h(px(28.0))
            .pl(px(16.0))
            .gap(px(40.0))
            .flex()
            .items_center();
        let header =
            header
                .text_color(rgb(DIM))
                .children(["Name", "Date modified", "Type", "Size"]);
        let grid = uniform_list(
            "grid",
            rows,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|row| this.row(row, columns, cx))
                    .collect::<Vec<_>>()
            }),
        );
        let main = div().flex_1().flex().flex_col().child(header);
        let main = main.child(grid.track_scroll(&self.scroll).flex_1());
        let sidebar = div()
            .w(px(200.0))
            .pt(px(8.0))
            .bg(rgb(SIDE))
            .children(places.map(side));
        let window = div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(rgb(BACKGROUND))
            .text_color(rgb(TEXT))
            .font_family("Segoe UI")
            .text_size(px(12.0))
            .line_height(px(LINE))
            .child(title)
            .child(toolbar)
            .child(div().flex_1().min_h_0().flex().child(sidebar).child(main));
        window.when(!self.plain, |d| d.child(self.numbers()))
    }
}

fn main() {
    let (mut folder, mut output, mut empty) = (None, None, false);
    let mut plain = false;
    let (mut w, mut h) = (1000.0, 660.0);
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        if a == "--bench" {
            output = args.next().map(PathBuf::from);
            plain = true;
        } else if a == "--plain" {
            plain = true;
        } else if a == "--empty" {
            empty = true;
        } else if a == "--size" {
            let mut number = || args.next()?.to_str()?.parse().ok();
            (w, h) = (number().unwrap_or(w), number().unwrap_or(h));
        } else {
            folder = Some(PathBuf::from(a));
        }
    }
    let reading = folder.map(read);
    gpui_platform::application().run(move |cx: &mut App| {
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: point(px(12.0), px(12.0)),
                size: size(px(w), px(h)),
            })),
            titlebar: Some(TitlebarOptions {
                title: Some("GPUI test".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            // It must not be slowed down on purpose while it is measured.
            inactive_frame_interval: None,
            low_power_frame_interval: None,
            thermal_frame_interval: None,
            ..Default::default()
        };
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let opened = cx.open_window(options, move |window, cx| {
            cx.new(|cx: &mut Context<Explorer>| {
                // The first of these comes just before the first picture is shown, and the next
                // one with the next refresh of the screen.
                cx.on_next_frame(window, |this, window, cx| {
                    this.start.0 = system::since_launch();
                    cx.on_next_frame(window, |this, window, cx| {
                        this.start.1 = system::since_launch();
                        if this.output.is_some() {
                            this.begin(window, cx);
                        }
                    });
                });
                if !plain {
                    cx.spawn(async move |this, cx| {
                        loop {
                            let now = [system::memory(), system::graphics_memory()];
                            let now = now.map(|b| b as f64 / 1_048_576.0);
                            let there = this.update(cx, |this, cx| {
                                this.memory = (now[0], now[1]);
                                cx.notify();
                            });
                            if there.is_err() {
                                break;
                            }
                            cx.background_executor().timer(Duration::from_secs(1)).await;
                        }
                    })
                    .detach();
                }
                Explorer {
                    names: match reading {
                        _ if empty => vec![],
                        Some(reading) => reading.join().unwrap_or_default(),
                        None => made_up(),
                    },
                    file: paper(),
                    scroll: UniformListScrollHandle::new(),
                    chosen: None,
                    start: (0.0, 0.0),
                    measure: None,
                    output,
                    plain,
                    results: vec![],
                    memory: (0.0, 0.0),
                }
            })
        });
        opened.detach_and_log_err(cx);
        cx.activate(true);
    });
}
