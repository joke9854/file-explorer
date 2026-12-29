//! How quickly the pictures of the folder that was opened last came, for the box with figures.

use std::time::Instant;

use super::icons::{self, Origin};
use super::{App, first, photos};
use file_explorer::choices::{Loading, Movement, Tempo};

#[derive(Default)]
pub struct Filling {
    /// When the folder was asked for, until all pictures are there.
    since: Option<Instant>,
    /// In milliseconds.
    first: Option<f64>,
    all: Option<f64>,
    /// How many came while they could be seen: those Windows had, those that were made, and smaller ones.
    came: [usize; 3],
    /// Everything was got ready for Glint's way.
    warmed: bool,
}

impl Filling {
    pub fn of_folder(&mut self, asked: Instant) {
        *self = Filling {
            since: Some(asked),
            warmed: self.warmed,
            ..Filling::default()
        };
    }

    /// One came that is on screen.
    pub fn came(&mut self, origin: Origin) {
        if self.since.is_some() {
            self.came[match origin {
                Origin::There => 0,
                Origin::Made => 1,
                Origin::Smaller => 2,
            }] += 1;
        }
    }

    /// The window was drawn, with everything on screen or not.
    fn drawn(&mut self, all: bool) {
        let Some(since) = self.since else { return };
        let passed = since.elapsed().as_secs_f64() * 1000.0;
        if self.came.iter().any(|&n| n > 0) {
            self.first.get_or_insert(passed);
        }
        if all {
            (self.all, self.since) = (Some(passed), None);
        }
    }

    pub fn text(&self) -> String {
        let [there, made, smaller] = self.came;
        let many = there + made + smaller;
        let ms = |t: Option<f64>| t.map_or("not yet".into(), |t| format!("{t:.0} ms"));
        if many == 0 && self.all.is_some() {
            return "Pictures of the last folder: none had to come".into();
        }
        format!(
            "Pictures of the last folder: first {}, all on screen {}\n{many} came: {there} from Windows, {made} made, {smaller} smaller ones",
            ms(self.first),
            ms(self.all)
        )
    }
}

impl App {
    /// Call after every picture of the window that says what is missing.
    pub fn pictures_drawn(&mut self) {
        let all = |r: &super::render::Renderer| r.missing.0 == 0 && !r.unsure;
        let all = !self.tabs.now.loading() && self.renderer.as_ref().is_some_and(all);
        self.filling.drawn(all);
    }

    /// Glint's way gets everything ready before the first folder with photos.
    pub fn warm_up(&mut self) {
        if self.choices.loading == Loading::Glint && !self.filling.warmed {
            self.filling.warmed = true;
            first::warm_up();
        }
    }

    /// The two choices to compare, and what came of them.
    pub fn filling_text(&self) -> String {
        let tempo = match self.choices.tempo {
            Tempo::Quick => "quick",
            Tempo::Usual => "usual",
            Tempo::Slow => "slow",
            Tempo::Springy => "springy",
        };
        let movement = match self.choices.movement {
            Movement::Off => "off".into(),
            _ if self.controls.look.still => "off in Windows".into(),
            Movement::Comet => "comet".into(),
            Movement::Glint => format!("glint, {tempo}"),
        };
        let loading = match self.choices.loading {
            Loading::Comet => "comet",
            Loading::Glint => "glint",
        };
        let [still, moving] = icons::makers(self.choices.loading);
        let (again, each) = photos::cost();
        format!(
            "Movement: {movement}\nLoading pictures: {loading}\nProcessors: {}, new thumbnails at a time: {still}, while scrolling: {moving}\n{}\nPhotos made in a process of their own: {again}, {each:.1} ms each to fetch",
            photos::processors(),
            self.filling.text()
        )
    }
}
