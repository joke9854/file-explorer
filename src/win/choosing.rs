//! What was chosen in the settings, and what a folder has of its own, applied to what is on screen.

use super::App;
use file_explorer::choices::{Choices, Look, Own};
use file_explorer::listing::{Column, Dirs, Location};

const FOLLOWS: &str = "Order and view follow the settings again.";

impl App {
    /// How a folder looks.
    fn look_of(&self, place: &Location) -> Look {
        let own = self.owns.of(place).unwrap_or_default();
        own.over(self.choices.look)
    }

    /// The same for the one that a pane is about to load.
    pub fn look_of_next(&mut self, p: usize) {
        let pane = &mut self.tabs.now.panes[p];
        let own = self.owns.open(pane.here()).unwrap_or_default();
        pane.will_look(own.over(self.choices.look));
        pane.view.set_level(self.choices.level);
    }

    /// Takes something else from the settings, and shows it at once.
    pub fn choose(&mut self, change: impl FnOnce(&mut Choices)) {
        let before = self.choices.clone();
        change(&mut self.choices);
        if self.choices != before {
            self.follow_choices();
        }
    }

    /// Lets both panes look as they should by now. Other tabs do so when they are shown.
    pub fn follow_choices(&mut self) {
        self.hide_tip();
        let active = self.tabs.now.active;
        for p in 0..self.tabs.now.panes.len() {
            let look = self.look_of(self.tabs.now.panes[p].here());
            let pane = &mut self.tabs.now.panes[p];
            let turned = pane.look_now(look, &self.post);
            let sized = pane.view.set_level(self.choices.level);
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
        let here = self.tabs.now.panes[p].here().clone();
        self.owns.keep(&here, change);
        self.follow_choices();
    }

    /// The order of this pane was changed. Only results can be in order by folder, and that is not kept.
    pub fn keep_order(&mut self, p: usize) {
        let order = self.tabs.now.panes[p].order();
        if order.by != Column::Folder && *self.tabs.now.panes[p].here() != Location::Drives {
            self.keep(p, |own| own.order = Some((order.by, order.descending)));
        }
    }

    pub fn keep_dirs(&mut self, p: usize, dirs: Dirs) {
        self.keep(p, |own| own.dirs = Some(dirs));
    }

    /// Whether the folder in the active pane has something of its own.
    pub fn has_own(&self) -> bool {
        self.owns.of(self.tabs.now.pane().here()).is_some()
    }

    /// Lets it follow the settings again.
    pub fn follow_settings(&mut self) {
        let before = self.owns.clone();
        if self.owns.give_up(self.tabs.now.pane().here()).is_some() {
            self.follow_choices();
            self.notify_owns(FOLLOWS, before);
        }
    }
}
