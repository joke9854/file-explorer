//! Files in groups: the button and its menu, folding a group, and what is today.

use std::sync::{LazyLock, Mutex};

use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{SystemTimeToFileTime, TzSpecificLocalTimeToSystemTime};

use super::App;
use super::pane::Change;
use super::render::{Hit, On, Taken, title};
use file_explorer::bar::{Act, Row};
use file_explorer::bin;
use file_explorer::choices::GROUPS;
use file_explorer::groups::{Day, Days, Folds, Label};
use file_explorer::listing::{Column, Location, Order};
use file_explorer::view::View;
use file_explorer::words;

/// Which groups are folded in which folder. All panes and tabs share it.
static FOLDS: LazyLock<Mutex<Folds>> = LazyLock::new(Default::default);

/// Lets a view show other items, with the same groups folded as the last time. It can open one, for what is selected.
pub fn with_folds<T>(
    view: &mut View,
    folder: Option<Vec<u16>>,
    order: Option<Order>,
    change: impl FnOnce(&mut View) -> T,
) -> T {
    let Some((folder, by)) = folder.zip(order.and_then(|o| o.group)) else {
        view.shut.clear();
        return change(view);
    };
    let before = FOLDS.lock().unwrap().of(&folder, by);
    view.shut.clone_from(&before);
    let out = change(view);
    if view.shut != before {
        FOLDS.lock().unwrap().keep(&folder, by, &view.shut);
    }
    out
}

/// When the days of the groups by date begin, by the clock and the time zone of this PC.
pub fn days() -> Days {
    let now = unsafe { GetLocalTime() };
    let today = Day {
        year: now.wYear,
        month: now.wMonth as u8,
        day: now.wDay as u8,
    };
    Days::new(today, |day| {
        let local = SYSTEMTIME {
            wYear: day.year,
            wMonth: day.month as u16,
            wDay: day.day as u16,
            ..Default::default()
        };
        let (mut utc, mut time) = (SYSTEMTIME::default(), FILETIME::default());
        unsafe {
            if TzSpecificLocalTimeToSystemTime(None, &local, &mut utc).is_err()
                || SystemTimeToFileTime(&utc, &mut time).is_err()
            {
                return 0;
            }
        }
        (time.dwHighDateTime as u64) << 32 | time.dwLowDateTime as u64
    })
}

/// What the choices are called.
pub fn group_word(by: Option<Column>) -> &'static str {
    by.map_or(words::groups::NONE.now(), title)
}

impl App {
    /// What is written on the button.
    pub fn group_word(&self) -> String {
        match self.tabs.now.pane().order().group {
            Some(by) => words::groups::GROUPED.with(title(by)),
            None => words::groups::GROUP.now().into(),
        }
    }

    pub fn group_rows(&self) -> Vec<Row> {
        let pane = self.tabs.now.pane();
        let by = pane.order().group;
        let parts = pane.view.grid.parts.as_ref();
        let any = |folded: bool| parts.is_some_and(|p| p.all.iter().any(|p| p.folded == folded));
        let entry = |(group, _): (Option<Column>, _)| {
            Row::new(Act::GroupBy(group), group_word(group), "").checked(group == by)
        };
        let fits = self.read_columns(by.unwrap_or_default());
        let in_bin = *pane.here() == Location::Bin;
        let there = |g: &&(Option<Column>, _)| match g.0 {
            None => true,
            Some(c) if in_bin => bin::COLUMNS.contains(&c),
            Some(c) => !bin::ONLY.contains(&c) && (!c.is_read() || fits.contains(&c)),
        };
        let mut rows: Vec<Row> = GROUPS.iter().filter(there).copied().map(entry).collect();
        rows.insert(1, Row::Line);
        let shut = words::groups::FOLD_ALL.now();
        let open = words::groups::OPEN_ALL.now();
        rows.extend([
            Row::Line,
            Row::new(Act::FoldAll(true), shut, "").only_if(any(false)),
            Row::new(Act::FoldAll(false), open, "").only_if(any(true)),
            Row::Line,
            Row::new(Act::LikeAll, words::controls::LIKE_ALL.now(), "").only_if(self.has_own()),
        ]);
        rows
    }

    pub fn group_by(&mut self, p: usize, group: Option<Column>) {
        let pane = &mut self.tabs.now.panes[p];
        let order = Order {
            group,
            ..pane.order()
        };
        pane.sort_as(order, &self.post);
        if self.tabs.now.panes[p].shows_results() && group.is_some_and(Column::is_read) {
            // As with the order, that is only for these results.
            return self.redraw();
        }
        self.keep(p, |own| own.group = Some(group));
    }

    /// A click on a heading.
    pub fn fold_one(&mut self, p: usize, k: usize) {
        let view = &self.tabs.now.panes[p].view;
        let part = view.grid.parts.as_ref().and_then(|parts| parts.all.get(k));
        if let Some(part) = part {
            let (label, shut) = (part.label.clone(), !part.folded);
            self.fold(p, &[label], shut, Some(k));
        }
    }

    pub fn fold_all(&mut self, p: usize, shut: bool) {
        let view = &self.tabs.now.panes[p].view;
        let Some(parts) = &view.grid.parts else {
            return;
        };
        let labels: Vec<Label> = parts.all.iter().map(|p| p.label.clone()).collect();
        self.fold(p, &labels, shut, None);
    }

    fn fold(&mut self, p: usize, labels: &[Label], shut: bool, at: Option<usize>) {
        if self.tabs.now.panes[p].loading {
            return;
        }
        self.moves_end();
        let glints = self.groups_before(p);
        // The files that go away are only there as a picture.
        if glints.is_none() {
            self.take_picture(Taken::Files(p));
        }
        let places = self.places_of_files();
        let shown = self.tabs.now.panes[p].shown.1.clone();
        self.tabs.now.panes[p].fold(labels, shut, at);
        self.changed(p, Change::Updated);
        // The other pane may show the same folder.
        for q in 0..self.tabs.now.panes.len() {
            let pane = &mut self.tabs.now.panes[q];
            if q != p && pane.shown.1 == shown && !pane.loading {
                pane.fold(labels, shut, None);
                self.changed(q, Change::Updated);
            }
        }
        match glints {
            Some(before) => self.groups_settle(before),
            None => self.groups_move(p, places),
        }
        // The heading that the keys are at stays in sight.
        if let Some(hit @ Hit::Pane(_, On::Heading(_))) = self.controls.focus {
            self.focus_on(hit);
        }
    }
}
