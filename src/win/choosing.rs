//! What was chosen in the settings, and what a folder has of its own, applied to what is on screen.

use super::render::title;
use super::works::{Joins, Kept};
use super::{App, look, shell};
use file_explorer::bin;
use file_explorer::choices::{Choices, Look, Own, TEXTS};
use file_explorer::frame::CHOOSABLE;
use file_explorer::grid;
use file_explorer::listing::{Column, Dirs, Location};
use file_explorer::popup::{Act, Row};
use file_explorer::theme::{self, Theme};
use file_explorer::words::{self, columns};

impl App {
    /// How a folder looks.
    pub fn look_of(&self, place: &Location) -> Look {
        self.owns.look(place, self.choices.look)
    }

    /// The same for the one that a pane is about to load.
    pub fn look_of_next(&mut self, p: usize) {
        let here = self.tabs.now.panes[p].here();
        self.owns.open(here);
        let look = self.look_of(here);
        let pane = &mut self.tabs.now.panes[p];
        pane.will_look(look, true);
        pane.will_have(self.owns.columns(pane.here(), self.choices.columns));
        let sizes = self.owns.sizes(pane.here(), self.choices.sizes);
        pane.view.set_sizes(sizes);
    }

    /// Takes something else from the settings, and shows it at once.
    pub fn choose(&mut self, change: impl FnOnce(&mut Choices)) {
        let before = self.choices.clone();
        change(&mut self.choices);
        if self.choices == before {
            return;
        }
        if self.choices.speaks != before.speaks {
            self.new_language();
        }
        self.new_text_size();
        self.new_theme();
        self.follow_choices();
    }

    /// Everything that was made with words in it is made again.
    fn new_language(&mut self) {
        let language = look::language(self.choices.speaks);
        if language == words::language() {
            return;
        }
        words::speak(language);
        self.stop_asking();
        self.close_menu();
        shell::forget_types();
        if let Some(r) = &mut self.renderer {
            r.new_text_size();
        }
        self.settings_words();
        // The names of places are in what was read.
        self.refresh_where(|_| true);
    }

    /// The colours for what Windows is set to and what was chosen here.
    pub fn theme(&self) -> Theme {
        Theme::new(&self.look())
    }

    /// What Windows has, with what was chosen here.
    pub fn look(&self) -> theme::Look {
        let choices = &self.choices;
        self.controls.look.with(choices.theme, choices.accent)
    }

    /// Shows the colours that are right now.
    pub fn new_theme(&mut self) {
        let theme = self.theme();
        let Some(r) = &mut self.renderer else { return };
        if r.theme != theme {
            r.theme = theme;
            look::set_frame(self.hwnd, theme.light);
            self.dress_windows();
            self.light_up();
            self.ask_wallpaper();
            self.settings_look();
            self.question_look();
        }
    }

    /// How folders and places are drawn, and whether anything may move.
    pub fn new_drawings(&mut self) {
        let moves = self.may_move();
        if let Some(r) = &mut self.renderer {
            r.art.folders = self.choices.folders;
            r.art.places = self.choices.places;
            r.art.moves = moves;
        }
    }

    /// Takes the size of names, how many lines they have, and whether there are boxes for selecting.
    pub fn new_text_size(&mut self) {
        let c = &self.choices;
        let (size, lines, space) = (TEXTS[c.text], c.lines, c.space);
        let tops: Vec<_> = self
            .tabs
            .now
            .panes
            .iter()
            .map(|p| p.view.top_item())
            .collect();
        let ticks = grid::choose_ticks(c.ticks);
        let (new_size, new_lines) = grid::choose_text(size, lines, space);
        if !new_size && !new_lines && !ticks {
            return;
        }
        if let Some(r) = &mut self.renderer {
            if new_size {
                r.new_text_size();
            }
            (0..tops.len()).for_each(|p| r.forget_names(p));
        }
        self.controls.words = None;
        self.part_widths.clear();
        if new_size {
            self.fit();
            self.settings_look();
            self.question_look();
        }
        for (p, top) in tops.into_iter().enumerate() {
            self.tabs.now.panes[p].view.keep_top(top);
            self.measure_selection(p);
        }
    }

    /// Lets all folders follow the settings again.
    pub fn reset_owns(&mut self) {
        let before = std::mem::take(&mut self.owns);
        self.follow_choices();
        let kept = Kept::Owns(self.owns.since(&before), None);
        self.notify_kept(words::view::ALL_FOLLOW.now(), kept, Joins::Nothing);
    }

    /// Lets both panes look as they should by now. Other tabs do so when they are shown.
    pub fn follow_choices(&mut self) {
        self.hide_tip();
        self.warm_up();
        let active = self.tabs.now.active;
        for p in 0..self.tabs.now.panes.len() {
            let look = self.look_of(self.tabs.now.panes[p].here());
            let sizes = (self.owns).sizes(self.tabs.now.panes[p].here(), self.choices.sizes);
            let columns = (self.owns).columns(self.tabs.now.panes[p].here(), self.choices.columns);
            let pane = &mut self.tabs.now.panes[p];
            if pane.loading {
                pane.will_have(columns);
            } else if !pane.shows_results() {
                pane.set_columns(columns);
            }
            let turned = pane.look_now(look, &self.post);
            let sized = pane.view.set_sizes(sizes);
            if turned && p == active {
                self.selection_changed(p, false);
            } else if turned || sized {
                self.measure_selection(p);
            }
        }
        self.rehover();
        self.save_soon();
        self.redraw();
    }

    /// The folder in this pane keeps something of its own from now on.
    pub fn keep(&mut self, p: usize, change: impl FnOnce(&mut Own)) {
        self.keep_as(p, Joins::Nothing, change);
    }

    pub fn keep_as(&mut self, p: usize, joins: Joins, change: impl FnOnce(&mut Own)) {
        let here = self.tabs.now.panes[p].here().clone();
        let before = self.owns.clone();
        self.owns.keep(&here, change);
        self.remember(Kept::Owns(self.owns.since(&before), None), joins);
        self.follow_choices();
    }

    /// The order of this pane was changed. Only results can be in order by folder, and that is not kept.
    pub fn keep_order(&mut self, p: usize) {
        let pane = &self.tabs.now.panes[p];
        let (order, here) = (pane.order(), pane.here());
        // Nor what all files of the folder would have to be read for, only because results were in that order once.
        let only_results = order.by == Column::Folder || pane.shows_results() && order.by.is_read();
        if !only_results && *here != Location::Drives {
            self.keep(p, |own| own.order = Some((order.by, order.descending)));
        }
    }

    /// The columns of this pane were changed. Those of results are only there for as long as these are shown.
    pub fn keep_columns(&mut self, p: usize) {
        let pane = &self.tabs.now.panes[p];
        let (here, columns) = (pane.here().clone(), pane.chosen);
        if pane.shows_results() || self.owns.columns(&here, self.choices.columns) == columns {
            return;
        }
        self.keep(p, |own| own.columns = Some(columns));
    }

    /// Shows a column, or no longer.
    pub fn toggle_column(&mut self, p: usize, column: Column) {
        let pane = &mut self.tabs.now.panes[p];
        pane.set_columns(pane.chosen.toggle(&pane.columns(), column));
        self.keep_columns(p);
        self.redraw();
    }

    /// Whether they can become those of all folders.
    fn may_be_everywhere(&self, p: usize) -> bool {
        let pane = &self.tabs.now.panes[p];
        let folder = matches!(pane.here(), Location::Folder(_)) && !pane.shows_results();
        folder && pane.view.grid.list && pane.chosen != self.choices.columns
    }

    /// The columns of this folder are the standard from now on. Folders with their own keep them.
    pub fn columns_everywhere(&mut self, p: usize) {
        if !self.may_be_everywhere(p) {
            return;
        }
        let pane = &self.tabs.now.panes[p];
        let (here, these) = (pane.here().clone(), pane.chosen);
        let before = self.owns.clone();
        // It goes with the others from now on, also when they get other ones later.
        self.owns.give_up_columns(&here);
        let was = std::mem::replace(&mut self.choices.columns, these);
        self.settings_changed();
        self.follow_choices();
        let kept = Kept::Columns(self.owns.since(&before), was);
        self.notify_kept(columns::NOW_EVERYWHERE.now(), kept, Joins::Nothing);
    }

    /// The menu of the titles. `on` is the one that it was opened on.
    pub fn column_rows(&self, on: Option<Column>) -> Vec<Row> {
        let pane = self.tabs.now.pane();
        let now = pane.columns();
        let list = !now.is_empty();
        let mut rows = Vec::new();
        if let Some(on) = on {
            rows.push(Row::new(Act::Fit(on), columns::FIT.now(), ""));
        }
        rows.push(Row::new(Act::FitAll, columns::FIT_ALL.now(), "").only_if(list));
        rows.push(Row::Line);
        for column in CHOOSABLE {
            // Drives have no other ones.
            let few = [Column::Name, Column::Type, Column::Size, Column::Date];
            let here = match pane.here() {
                Location::Drives => few.contains(&column),
                Location::Bin => bin::COLUMNS.contains(&column),
                _ => !bin::ONLY.contains(&column),
            };
            if !here {
                continue;
            }
            let chosen = pane.chosen.chosen(&now, column);
            let room = !chosen || !list || now.iter().any(|c| c.0 == column);
            let note = if room { "" } else { columns::NO_ROOM.now() };
            let row = Row::new(Act::Toggle(column), title(column), note).checked(chosen);
            rows.push(row.only_if(column != Column::Name && list));
        }
        rows.push(Row::Line);
        let may = self.may_be_everywhere(self.tabs.now.active);
        rows.push(Row::new(Act::Everywhere, columns::EVERYWHERE.now(), "").only_if(may));
        let own = self.has_own();
        rows.push(Row::new(Act::LikeAll, words::controls::LIKE_ALL.now(), "").only_if(own));
        rows
    }

    pub fn keep_dirs(&mut self, p: usize, dirs: Dirs) {
        self.keep(p, |own| own.dirs = Some(dirs));
    }

    /// Whether the folder in the active pane has something of its own.
    pub fn has_own(&self) -> bool {
        !self.owns.follows(self.tabs.now.pane().here())
    }

    /// Lets it follow the settings again.
    pub fn follow_settings(&mut self) {
        let before = self.owns.clone();
        if self.owns.give_up(self.tabs.now.pane().here()) {
            self.follow_choices();
            let kept = Kept::Owns(self.owns.since(&before), None);
            self.notify_kept(words::view::FOLLOWS.now(), kept, Joins::Nothing);
        }
    }
}
