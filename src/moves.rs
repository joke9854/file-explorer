//! What moves when a tab, a folder or the preview is opened or closed: how long, and where everything is meanwhile.
//! Nobody waits for it. What is on screen can be used from the first moment, as if nothing moved. Times are in seconds.

use crate::choices::Tempo;
use crate::glints::{self, Camera, Settle};
use crate::grid::Rect;
use crate::guard;
use crate::listing::{Location, wide};

const LASTS: f64 = 0.28;
/// A closed tab is gone sooner.
const CLOSES: f64 = 0.18;
/// Into a folder and out of it. The old files are gone after the first half.
const STEPS: f64 = 0.19;
/// So far the first picture of that is on its way already.
const AHEAD: f64 = 0.016;
/// So far the content of another tab comes from the side, and that of a folder somewhere else from below.
const ASIDE: f32 = 18.0;
const RISES: f32 = 12.0;
/// So far above their place the files of a group come from and go to.
pub const LIFTS: f32 = 10.0;
/// How much larger everything gets on the way into a folder.
const NEARER: f32 = 1.06;

/// How far something is after a part of its time: quick at first and slow at the end, as cubic-bezier(.2, .8, .2, 1).
pub fn ease(part: f64) -> f32 {
    bezier((0.2, 0.8), (0.2, 1.0), part)
}

/// The same for a step into a folder: cubic-bezier(.2, 0, 0, 1).
pub fn step(part: f64) -> f32 {
    bezier((0.2, 0.0), (0.0, 1.0), part)
}

pub fn bezier(a: (f64, f64), b: (f64, f64), part: f64) -> f32 {
    let part = part.clamp(0.0, 1.0);
    let curve = |a: f64, b: f64, t: f64| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let (mut from, mut to) = (0.0, 1.0);
    for _ in 0..24 {
        let middle = (from + to) / 2.0;
        if curve(a.0, b.0, middle) < part {
            from = middle;
        } else {
            to = middle;
        }
    }
    if part == 1.0 {
        return 1.0;
    }
    curve(a.1, b.1, from) as f32
}

/// How large everything is on the way into a folder. It is the same for the old files and the new ones, as if they were one picture.
fn nearer(part: f32) -> f32 {
    1.0 + (NEARER - 1.0) * part
}

/// How one gets from one place to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    In,
    Out,
    Elsewhere,
}

impl Way {
    /// `None` if they are the same. Home is above everything.
    pub fn between(from: &Location, to: &Location) -> Option<Way> {
        let path = |l: &Location| match l {
            Location::Folder(path) => wide(path.as_os_str()),
            _ => Vec::new(),
        };
        let inside = |below: &Location, above: &Location| match (below, above) {
            (Location::Home, _) => false,
            (_, Location::Home) => true,
            (Location::Folder(_), Location::Folder(_)) => guard::within(&path(below), &path(above)),
            (_, above) => *above == Location::Drives,
        };
        match () {
            _ if from == to => None,
            // The same path with other capitals.
            _ if inside(to, from) && inside(from, to) => None,
            _ if inside(to, from) => Some(Way::In),
            _ if inside(from, to) => Some(Way::Out),
            _ => Some(Way::Elsewhere),
        }
    }
}

/// How the files come.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Files {
    /// Those of all panes from the side: 1 from the right, -1 from the left.
    Tab { from: f32 },
    /// Those of one pane, out of a point of the window or towards it, or from below.
    Folder {
        pane: usize,
        way: Way,
        at: (f32, f32),
    },
    /// The same ones in another size or another view, or a few that came or went.
    Same { pane: usize },
}

/// A picture of a part of the window: how large it is drawn around a point, how far beside its place, and how solid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub scale: f32,
    pub around: (f32, f32),
    pub beside: (f32, f32),
    pub solid: f32,
}

impl Pose {
    pub fn place(&self, r: Rect) -> Rect {
        let along = |v: f32, around: f32, beside: f32| around + (v - around) * self.scale + beside;
        Rect {
            x: along(r.x, self.around.0, self.beside.0),
            y: along(r.y, self.around.1, self.beside.1),
            w: r.w * self.scale,
            h: r.h * self.scale,
        }
    }
}

/// The tabs before something happened to them.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// The left edge of each.
    pub lefts: Vec<f32>,
    /// The raised one, with its width.
    pub raised: (f32, f32),
    pub shown: usize,
    /// The button for a new one.
    pub plus: f32,
}

#[derive(Clone, Debug, PartialEq)]
struct Strip {
    before: Row,
    /// The one that was closed, by its place in the row.
    closed: Option<usize>,
    /// Another one is shown now.
    turned: bool,
}

/// Everything that moves at the moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moves {
    passed: f64,
    /// It has been asked for, and nothing of it was on screen yet.
    fresh: bool,
    strip: Option<Strip>,
    files: Option<Files>,
    /// Whether the preview opens or closes.
    preview: Option<bool>,
    /// The pane in which groups are folded or opened.
    fold: Option<usize>,
    /// The kind of movement in Glint's way. `None` for ours.
    tempo: Option<Tempo>,
    /// How the files come in that way.
    camera: Option<Camera>,
    /// There and back, because there is no other size.
    bumps: bool,
    /// The files fly from the list to the grid or back.
    flies: bool,
    /// Rows glide because a few files came or went.
    settles: Option<Settle>,
}

impl Moves {
    pub fn going(&self) -> bool {
        self.strip.is_some()
            || self.files.is_some()
            || self.preview.is_some()
            || self.fold.is_some()
    }

    /// The first step of it. Until then its time does not count.
    pub fn starts(&mut self) -> bool {
        std::mem::take(&mut self.fresh)
    }

    pub fn end(&mut self) {
        *self = Moves {
            tempo: self.tempo,
            ..Moves::default()
        };
    }

    /// In whose way things move from now on.
    pub fn like_glint(&mut self, tempo: Option<Tempo>) {
        if self.tempo != tempo {
            self.end();
            self.tempo = tempo;
        }
    }

    /// The kind of movement in Glint's way, if that is the one.
    pub fn tempo(&self) -> Option<Tempo> {
        self.tempo
    }

    /// Goes on by some time. It ends by itself.
    pub fn tick(&mut self, seconds: f64) {
        self.passed += seconds;
        if self.passed >= self.lasts() {
            self.end();
        }
    }

    fn lasts(&self) -> f64 {
        let Some(tempo) = self.tempo else {
            return match self.files {
                Some(Files::Folder { .. }) => STEPS,
                _ => LASTS,
            };
        };
        tempo.times()
            * match () {
                _ if let Some(camera) = &self.camera => camera.lasts,
                _ if self.flies => glints::MORPH,
                _ if self.preview == Some(false) => glints::LEAVE,
                // Groups fold as with us.
                _ if self.fold.is_some() || self.settles.as_ref().is_some_and(Settle::folds) => {
                    LASTS
                }
                _ => glints::BASE,
            }
    }

    fn begin(&mut self) {
        self.end();
        self.fresh = true;
        if self.tempo.is_some() {
            self.passed = glints::HEAD_START;
        }
    }

    /// In Glint's way: another tab is shown, with a picture of the files before. `same` if it shows the same folders in the same
    /// way.
    pub fn another_tab(&mut self, same: bool, middle: (f32, f32)) {
        self.begin();
        self.files = Some(Files::Tab { from: 0.0 });
        self.camera = Some(match same {
            true => Camera::twin(middle),
            false => Camera::swap(middle),
        });
    }

    /// The files are so many times larger now.
    pub fn sized(&mut self, pane: usize, ratio: f32, around: (f32, f32)) {
        self.begin();
        self.files = Some(Files::Same { pane });
        self.camera = Some(Camera::size(ratio, around));
    }

    /// There is no larger or no smaller size.
    pub fn bump(&mut self, pane: usize, larger: bool, around: (f32, f32)) {
        self.begin();
        self.files = Some(Files::Same { pane });
        self.camera = Some(Camera::bump(larger, around));
        self.bumps = true;
    }

    pub fn bumps(&self) -> bool {
        self.bumps
    }

    /// The files fly between list and grid.
    pub fn fly(&mut self, pane: usize) {
        self.begin();
        self.files = Some(Files::Same { pane });
        self.flies = true;
    }

    /// How far they are, and how solid what was there before still is.
    pub fn flies(&self) -> Option<(f32, Option<f32>)> {
        let tempo = self.tempo.filter(|_| self.flies)?;
        let part = self.passed / self.lasts();
        Some((tempo.glide(part), glints::uncovers(part)))
    }

    /// A few files came or went, and the others glide to their places.
    pub fn settle(&mut self, pane: usize, rows: Settle) {
        self.begin();
        self.files = Some(Files::Same { pane });
        self.settles = Some(rows);
    }

    /// The rows that glide, and how much of their way is left.
    pub fn settles(&self) -> Option<(&Settle, f32)> {
        let tempo = self.tempo?;
        let left = 1.0 - tempo.glide(self.passed / self.lasts());
        self.settles.as_ref().map(|rows| (rows, left))
    }

    /// Another tab is shown, or one was closed, `closed` being its place in the row before.
    pub fn tabs(&mut self, before: Row, shown: usize, closed: Option<usize>) {
        self.begin();
        // Where the one shown now was in the row before.
        let was = shown + closed.is_some_and(|c| c <= shown) as usize;
        let turned = was != before.shown;
        if turned {
            let from = if was > before.shown { 1.0 } else { -1.0 };
            self.files = Some(Files::Tab { from });
        }
        if turned || closed.is_some() {
            self.strip = Some(Strip {
                before,
                closed,
                turned,
            });
        }
    }

    pub fn folder(&mut self, pane: usize, way: Way, at: (f32, f32)) {
        self.begin();
        self.files = Some(Files::Folder { pane, way, at });
        self.passed = AHEAD;
        if self.tempo.is_some() {
            self.camera = Some(match way {
                Way::Elsewhere => Camera::swap(at),
                way => Camera::step(way == Way::In, at),
            });
        }
    }

    pub fn preview(&mut self, opens: bool) {
        self.begin();
        self.preview = Some(opens);
    }

    pub fn fold(&mut self, pane: usize) {
        self.begin();
        self.fold = Some(pane);
    }

    pub fn folds(&self) -> Option<usize> {
        self.fold
    }

    /// Where the files of a group that was folded are, as a picture. `None` as soon as they are gone.
    pub fn folded(&self) -> Option<Pose> {
        let closes = CLOSES * self.tempo.map_or(1.0, Tempo::times);
        let part = (self.passed / closes).min(1.0);
        let solid = 1.0 - ease(part);
        (solid > 0.0).then_some(Pose {
            scale: 1.0,
            around: (0.0, 0.0),
            beside: (0.0, -LIFTS * (1.0 - solid)),
            solid,
        })
    }

    /// The files are not there yet, so they come without moving.
    pub fn without_files(&mut self) {
        (self.files, self.camera) = (None, None);
        (self.flies, self.bumps, self.settles) = (false, false, None);
    }

    /// The pane whose files move.
    pub fn pane(&self) -> Option<usize> {
        match self.files? {
            Files::Folder { pane, .. } | Files::Same { pane } => Some(pane),
            Files::Tab { .. } => None,
        }
    }

    pub fn files(&self) -> Option<Files> {
        self.files
    }

    pub fn previews(&self) -> Option<bool> {
        self.preview
    }

    /// How far it is, from 0 to 1.
    pub fn part(&self) -> f32 {
        let part = self.passed / self.lasts();
        match self.files {
            _ if !self.going() => 1.0,
            Some(Files::Folder { .. }) => step(part),
            _ => ease(part),
        }
    }

    /// How solid the files of the folder that is left are. What comes is as solid as these are not, so that two texts are
    /// never both there to be read.
    fn old(&self) -> f32 {
        let left = 1.0 - (self.passed / (STEPS / 2.0)).min(1.0);
        (left * left) as f32
    }

    /// How solid what fades in is, and nothing else happens to: the path, and what is in the preview.
    pub fn fades(&self) -> f32 {
        match self.files {
            None | Some(Files::Same { .. }) => 1.0,
            _ if let Some(pose) = self.filmed() => pose.solid,
            Some(Files::Folder { .. }) => 1.0 - self.old(),
            Some(Files::Tab { .. }) => self.part(),
        }
    }

    /// Where the files are that come in Glint's way.
    fn filmed(&self) -> Option<Pose> {
        let (camera, tempo) = (self.camera.as_ref()?, self.tempo?);
        Some(camera.comes(tempo, self.passed / self.lasts()))
    }

    /// Where the files are that come.
    pub fn comes(&self) -> Option<Pose> {
        if let Some(pose) = self.filmed() {
            return Some(pose);
        }
        let part = self.part();
        let left = 1.0 - part;
        let mut pose = Pose {
            scale: 1.0,
            around: (0.0, 0.0),
            beside: (0.0, 0.0),
            solid: self.fades(),
        };
        match self.files? {
            Files::Tab { from } => pose.beside.0 = from * ASIDE * left,
            Files::Same { .. } => {}
            Files::Folder { way, at, .. } => {
                pose.around = at;
                match way {
                    Way::In => pose.scale = nearer(part) / NEARER,
                    Way::Out => pose.scale = NEARER / nearer(part),
                    Way::Elsewhere => pose.beside.1 = RISES * left,
                }
            }
        }
        Some(pose)
    }

    /// Where the picture of those is that were there before. `None` as soon as it is gone.
    pub fn leaves(&self) -> Option<Pose> {
        if let (Some(camera), Some(tempo)) = (&self.camera, self.tempo) {
            return camera.leaves(tempo, self.passed / self.lasts());
        }
        let Files::Folder { way, at, .. } = self.files? else {
            return None;
        };
        let scale = match way {
            Way::In => nearer(self.part()),
            Way::Out => 1.0 / nearer(self.part()),
            Way::Elsewhere => 1.0,
        };
        let solid = self.old();
        (solid > 0.0).then_some(Pose {
            scale,
            around: at,
            beside: (0.0, 0.0),
            solid,
        })
    }

    /// Where the preview is, when it is so wide.
    pub fn slides(&self, width: f32) -> Option<Pose> {
        if let (Some(opens), Some(tempo)) = (self.preview, self.tempo) {
            let part = self.passed / self.lasts();
            let (_, solid, left) = glints::arrives(tempo, part);
            let (beside, solid) = match opens {
                true => (glints::ASIDE * left, solid),
                false => (width * (1.0 - glints::going(part)), 1.0),
            };
            return Some(Pose {
                scale: 1.0,
                around: (0.0, 0.0),
                beside: (beside, 0.0),
                solid,
            });
        }
        let there = match self.preview? {
            true => self.part(),
            false => 1.0 - self.part(),
        };
        Some(Pose {
            scale: 1.0,
            around: (0.0, 0.0),
            beside: (width * (1.0 - there), 0.0),
            solid: there,
        })
    }

    /// How far a tab is beside its place now.
    pub fn tab(&self, i: usize, left: f32) -> f32 {
        let Some(Strip {
            before,
            closed: Some(closed),
            ..
        }) = &self.strip
        else {
            return 0.0;
        };
        let was = before.lefts.get(i + (*closed <= i) as usize);
        was.map_or(0.0, |was| (was - left) * (1.0 - self.part()))
    }

    /// The same for the button for a new tab.
    pub fn plus(&self, left: f32) -> f32 {
        match &self.strip {
            Some(s) if s.closed.is_some() => (s.before.plus - left) * (1.0 - self.part()),
            _ => 0.0,
        }
    }

    /// Where the raised shape is, on its way to a place and a width.
    pub fn raised(&self, to: (f32, f32)) -> (f32, f32) {
        let Some(strip) = &self.strip else { return to };
        let (from, part) = (strip.before.raised, self.part());
        let between = |a: f32, b: f32| a + (b - a) * part;
        (between(from.0, to.0), between(from.1, to.1))
    }

    /// How much of the colour of the shown tab this one has: 1 for the shown one when nothing moves.
    pub fn lit(&self, i: usize, shown: usize) -> f32 {
        let Some(strip) = self.strip.as_ref().filter(|s| s.turned) else {
            return (i == shown) as u8 as f32;
        };
        let was = i + strip.closed.is_some_and(|c| c <= i) as usize;
        match (i == shown, was == strip.before.shown) {
            (true, _) => self.part(),
            (_, true) => 1.0 - self.part(),
            _ => 0.0,
        }
    }

    /// The closed tab, as long as anything of it is there: how large and how solid.
    pub fn closed(&self) -> Option<(f32, f32)> {
        self.strip.as_ref()?.closed?;
        let part = ease(self.passed / CLOSES);
        (self.passed < CLOSES).then_some((1.0 - 0.1 * part, 1.0 - part))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(path: &str) -> Location {
        Location::Folder(path.into())
    }

    fn row(count: usize, shown: usize) -> Row {
        let left = |i: usize| 8.0 + 204.0 * i as f32;
        Row {
            lefts: (0..count).map(left).collect(),
            raised: (left(shown), 200.0),
            shown,
            plus: left(count),
        }
    }

    #[test]
    fn quick_at_first_and_slow_at_the_end() {
        assert_eq!((ease(0.0), ease(1.0), ease(2.0)), (0.0, 1.0, 1.0));
        let steps: Vec<f32> = (0..=20).map(|n| ease(n as f64 / 20.0)).collect();
        assert!(steps.is_sorted());
        // As a browser has it.
        assert!((ease(0.25) - 0.7).abs() < 0.1, "{}", ease(0.25));
        assert!(steps[10] > 0.9 && steps[1] < 0.3, "{steps:?}");
    }

    #[test]
    fn the_way_between_two_places() {
        use Way::*;
        let (home, drives) = (Location::Home, Location::Drives);
        for (from, to, way) in [
            (folder(r"C:\a"), folder(r"C:\a"), None),
            (folder(r"C:\a"), folder(r"C:\a\b\c"), Some(In)),
            (folder(r"C:\a\b\c"), folder(r"C:\a"), Some(Out)),
            (folder(r"C:\a"), folder(r"C:\ab"), Some(Elsewhere)),
            (folder(r"C:\a"), folder(r"D:\"), Some(Elsewhere)),
            (drives.clone(), folder(r"D:\x"), Some(In)),
            (folder(r"D:\"), drives.clone(), Some(Out)),
            (home.clone(), folder(r"D:\x"), Some(In)),
            (home.clone(), drives.clone(), Some(In)),
            (folder(r"D:\x"), home.clone(), Some(Out)),
            (drives, home, Some(Out)),
        ] {
            assert_eq!(Way::between(&from, &to), way, "{from:?} {to:?}");
        }
    }

    #[test]
    fn everything_ends_where_it_belongs() {
        let mut m = Moves::default();
        assert_eq!((m.part(), m.fades(), m.going()), (1.0, 1.0, false));
        m.folder(0, Way::In, (300.0, 200.0));
        assert!(m.starts() && !m.starts());
        let place = Rect {
            x: 200.0,
            y: 100.0,
            w: 600.0,
            h: 400.0,
        };
        // The first picture is on its way already.
        let first = m.leaves().unwrap();
        assert!(first.solid < 0.8 && first.scale > 1.0);
        let mut before = 0.0;
        for _ in 0..10 {
            let pose = m.comes().unwrap();
            // Both are parts of one picture that gets larger around the point.
            if let Some(old) = m.leaves() {
                assert!((old.scale / pose.scale - NEARER).abs() < 1e-4);
                assert!((old.solid + pose.solid - 1.0).abs() < 1e-4);
                assert_eq!(old.around, pose.around);
            }
            assert!(pose.solid >= before && pose.scale <= 1.0);
            before = pose.solid;
            m.tick(1.0 / 60.0);
        }
        assert!(m.leaves().is_none() && before == 1.0);
        m.tick(1.0 / 60.0);
        assert!(!m.going() && m.comes().is_none());
        // The way back is the same in the other direction.
        m.folder(0, Way::Out, (300.0, 200.0));
        let (comes, leaves) = (m.comes().unwrap(), m.leaves().unwrap());
        assert!(comes.scale > 1.05 && leaves.scale < 1.0);
        m.tick(0.1);
        let there = m.comes().unwrap().place(place);
        assert!(there.w > 600.0 && there.w < 610.0, "{there:?}");
        m.folder(0, Way::Elsewhere, (300.0, 200.0));
        assert!(m.comes().unwrap().scale == 1.0 && m.comes().unwrap().beside.1 > 5.0);
    }

    #[test]
    fn another_tab() {
        let mut m = Moves::default();
        m.tabs(row(3, 0), 2, None);
        assert_eq!(m.files(), Some(Files::Tab { from: 1.0 }));
        assert_eq!(m.raised((416.0, 200.0)), (8.0, 200.0));
        assert_eq!((m.lit(0, 2), m.lit(1, 2), m.lit(2, 2)), (1.0, 0.0, 0.0));
        assert_eq!((m.tab(1, 212.0), m.plus(620.0)), (0.0, 0.0));
        assert!(m.closed().is_none());
        m.tick(0.1);
        assert!(m.raised((416.0, 200.0)).0 > 200.0 && m.lit(2, 2) > 0.5);
        // The same one again is no movement.
        m.tabs(row(3, 1), 1, None);
        assert!(!m.going());
    }

    #[test]
    fn a_closed_tab_leaves_a_gap_that_closes() {
        let mut m = Moves::default();
        // One beside the shown one: only the row moves.
        m.tabs(row(4, 0), 0, Some(1));
        assert!(m.files().is_none() && m.closed() == Some((1.0, 1.0)));
        assert_eq!((m.tab(0, 8.0), m.tab(1, 212.0)), (0.0, 204.0));
        assert_eq!(m.plus(620.0), 204.0);
        assert_eq!(m.lit(0, 0), 1.0);
        // The shown one: the next comes into its place, from the right.
        m.tabs(row(4, 1), 1, Some(1));
        assert_eq!(m.files(), Some(Files::Tab { from: 1.0 }));
        assert_eq!(m.raised((212.0, 200.0)), (212.0, 200.0));
        // The last one: the one before it is shown.
        m.tabs(row(3, 2), 1, Some(2));
        assert_eq!(m.files(), Some(Files::Tab { from: -1.0 }));
        assert_eq!((m.lit(1, 1), m.lit(0, 1)), (0.0, 0.0));
        m.tick(CLOSES + 0.01);
        assert!(m.closed().is_none() && m.going());
        m.tick(LASTS);
        assert_eq!((m.tab(1, 212.0), m.lit(1, 1)), (0.0, 1.0));
    }

    #[test]
    fn the_preview_slides() {
        let mut m = Moves::default();
        m.preview(true);
        assert_eq!(m.slides(330.0).unwrap().beside.0, 330.0);
        m.tick(0.2);
        assert!(m.slides(330.0).unwrap().beside.0 < 20.0);
        m.preview(false);
        assert_eq!(m.slides(330.0).unwrap().solid, 1.0);
        assert!(m.comes().is_none() && m.fades() == 1.0);
    }

    #[test]
    fn the_other_way_has_its_own_times_and_forgets_nothing() {
        let mut m = Moves::default();
        m.like_glint(Some(Tempo::Quick));
        m.another_tab(false, (100.0, 100.0));
        assert!(m.going() && m.comes().unwrap().solid < 0.7 && m.leaves().is_some());
        m.tick(0.03);
        assert!(m.going() && m.leaves().is_none());
        m.tick(0.05);
        assert_eq!((m.going(), m.tempo()), (false, Some(Tempo::Quick)));
        m.fly(0);
        assert!(m.flies().is_some_and(|f| f.0 < 0.5 && f.1.is_some()));
        assert_eq!((m.files(), m.fades()), (Some(Files::Same { pane: 0 }), 1.0));
        m.bump(0, true, (0.0, 0.0));
        assert!(m.bumps() && m.leaves().is_none() && m.flies().is_none());
        // Ours is as it was.
        m.like_glint(None);
        assert!(!m.going());
        m.folder(0, Way::Elsewhere, (0.0, 0.0));
        assert!(m.comes().unwrap().beside.1 > 5.0);
    }
}
