//! What to tell the person when only a part of what they asked for was done.

/// What was to happen to the items.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verb {
    Copied,
    Moved,
    Deleted,
}

/// What came of an operation. Items are what was selected. Files are what is in the folders among them.
#[derive(Clone, Debug, Default)]
pub struct Tally {
    pub wanted: usize,
    pub done: usize,
    /// So many items the person chose to leave out.
    pub skipped: usize,
    pub files_done: usize,
    pub files_skipped: usize,
    /// The person pressed Cancel or Esc.
    pub stopped: bool,
    /// Files were skipped, and it is not known whether it was stopped as well.
    pub unsure: bool,
    /// Why Windows could not do something.
    pub why: Option<String>,
}

const NOTHING: &str = "Nothing was done.";
const FAILED: &str = "Windows could not do this: {}";
const HALF: &str = "One of the folders may be only partly done.";
const FILES_TOO: &str = "Some files in the folders were skipped too.";
/// For whatever Windows does not explain.
const SOME: &str = "Not everything was done: {} of {} items.";
const PART: &str =
    "Not everything was done: some files were left out, or it was stopped on the way.";

struct Texts {
    skipped: &'static str,
    files_skipped: &'static str,
    stopped: &'static str,
    stopped_inside: &'static str,
    failed: &'static str,
    failed_inside: &'static str,
}

const COPIED: Texts = Texts {
    skipped: "{} of {} items copied, {} skipped.",
    files_skipped: "Copied, except for the files that were skipped.",
    stopped: "Stopped: {} of {} items were copied.",
    stopped_inside: "Stopped: some files may not have been copied.",
    failed: "{} of {} items were copied. Windows could not copy everything: {}",
    failed_inside: "Not all files were copied. Windows could not do it: {}",
};
const MOVED: Texts = Texts {
    skipped: "{} of {} items moved, {} skipped.",
    files_skipped: "Moved, except for the files that were skipped.",
    stopped: "Stopped: {} of {} items were moved.",
    stopped_inside: "Stopped: some files may not have been moved.",
    failed: "{} of {} items were moved. Windows could not move everything: {}",
    failed_inside: "Not all files were moved. Windows could not do it: {}",
};
const DELETED: Texts = Texts {
    skipped: "{} of {} items deleted, {} skipped.",
    files_skipped: "Deleted, except for the files that were skipped.",
    stopped: "Stopped: {} of {} items were deleted.",
    stopped_inside: "Stopped: some files may not have been deleted.",
    failed: "{} of {} items were deleted. Windows could not delete everything: {}",
    failed_inside: "Not all files were deleted. Windows could not do it: {}",
};

/// Puts each part in the place of one `{}`.
fn fill(text: &str, parts: &[&dyn std::fmt::Display]) -> String {
    let mut pieces = text.split("{}");
    let mut out = pieces.next().unwrap_or_default().to_owned();
    for (piece, part) in pieces.zip(parts) {
        out += &part.to_string();
        out += piece;
    }
    out
}

impl Tally {
    /// Nothing when all went as it was asked. A failure is always told, whatever else happened.
    pub fn message(&self, verb: Verb) -> Option<String> {
        let texts = match verb {
            Verb::Copied => COPIED,
            Verb::Moved => MOVED,
            Verb::Deleted => DELETED,
        };
        let (done, wanted) = (self.done, self.wanted);
        // That some items are done and others not can be said in numbers.
        let numbers = done > 0 && done < wanted;
        let none = done == 0 && self.files_done == 0;
        if let Some(why) = &self.why {
            return Some(match numbers {
                _ if none => fill(FAILED, &[why]),
                true => fill(texts.failed, &[&done, &wanted, why]),
                false => fill(texts.failed_inside, &[why]),
            });
        }
        if self.stopped {
            return Some(match numbers {
                _ if none => NOTHING.into(),
                true => {
                    let text = fill(texts.stopped, &[&done, &wanted]);
                    match self.files_done {
                        0 => text,
                        // Windows also calls a folder done that it stopped in the middle of.
                        _ => format!("{text} {HALF}"),
                    }
                }
                false => texts.stopped_inside.into(),
            });
        }
        if self.unsure {
            return Some(PART.into());
        }
        if self.skipped > 0 && done + self.skipped >= wanted {
            if none {
                return Some(NOTHING.into());
            }
            let text = fill(texts.skipped, &[&done, &wanted, &self.skipped]);
            return Some(match self.files_skipped {
                0 => text,
                _ => format!("{text} {FILES_TOO}"),
            });
        }
        // A folder is not moved as a whole when a file in it was skipped.
        if self.files_skipped > 0 && (!numbers || verb == Verb::Moved) {
            return Some(match none {
                true => NOTHING.into(),
                false => texts.files_skipped.into(),
            });
        }
        match done >= wanted {
            true => None,
            false if none => Some(NOTHING.into()),
            false if done == 0 => Some(PART.into()),
            false => Some(fill(SOME, &[&done, &wanted])),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(done: usize, wanted: usize) -> Tally {
        Tally {
            done,
            wanted,
            ..Tally::default()
        }
    }

    fn says(tally: &Tally, verb: Verb, text: &str) {
        assert_eq!(tally.message(verb).as_deref(), Some(text), "{tally:?}");
    }

    #[test]
    fn all_done_says_nothing() {
        assert_eq!(of(3, 3).message(Verb::Copied), None);
    }

    #[test]
    fn skipping_is_a_choice_and_no_failure() {
        let mut t = Tally {
            skipped: 5,
            ..of(1, 6)
        };
        says(&t, Verb::Copied, "1 of 6 items copied, 5 skipped.");
        says(&t, Verb::Moved, "1 of 6 items moved, 5 skipped.");
        t.files_skipped = 2;
        let both = "1 of 6 items copied, 5 skipped. Some files in the folders were skipped too.";
        says(&t, Verb::Copied, both);
        let all = Tally {
            skipped: 1,
            ..of(0, 1)
        };
        says(&all, Verb::Copied, "Nothing was done.");
    }

    #[test]
    fn a_folder_with_skipped_files_is_not_called_complete() {
        let mut t = Tally {
            files_done: 3,
            files_skipped: 1,
            ..of(1, 1)
        };
        let text = "Copied, except for the files that were skipped.";
        says(&t, Verb::Copied, text);
        // After moving, the folder with what was skipped is still where it was.
        t.done = 0;
        let text = "Moved, except for the files that were skipped.";
        says(&t, Verb::Moved, text);
        (t.done, t.wanted) = (1, 2);
        says(&t, Verb::Moved, text);
        t.unsure = true;
        says(&t, Verb::Moved, PART);
    }

    #[test]
    fn stopped() {
        let mut t = Tally {
            stopped: true,
            skipped: 1,
            ..of(2, 6)
        };
        says(&t, Verb::Copied, "Stopped: 2 of 6 items were copied.");
        says(&t, Verb::Deleted, "Stopped: 2 of 6 items were deleted.");
        t.files_done = 4;
        let text = "Stopped: 2 of 6 items were moved. One of the folders may be only partly done.";
        says(&t, Verb::Moved, text);
        // Windows calls the only folder done although it was stopped in the middle of it.
        let t = Tally {
            stopped: true,
            files_done: 9,
            ..of(1, 1)
        };
        let text = "Stopped: some files may not have been copied.";
        says(&t, Verb::Copied, text);
        let t = Tally {
            stopped: true,
            ..of(0, 6)
        };
        says(&t, Verb::Copied, "Nothing was done.");
    }

    #[test]
    fn a_failure_is_never_hidden() {
        for (stopped, skipped) in [(false, 0), (true, 0), (false, 2), (true, 2)] {
            let mut t = Tally {
                stopped,
                skipped,
                why: Some("The disk is full. {}".into()),
                ..of(2, 6)
            };
            let text =
                "2 of 6 items were copied. Windows could not copy everything: The disk is full. {}";
            says(&t, Verb::Copied, text);
            t.done = 0;
            let text = "Windows could not do this: The disk is full. {}";
            says(&t, Verb::Copied, text);
            t.files_done = 4;
            let text = "Not all files were copied. Windows could not do it: The disk is full. {}";
            says(&t, Verb::Copied, text);
        }
    }

    #[test]
    fn without_an_explanation_it_still_says_so() {
        says(
            &of(2, 6),
            Verb::Copied,
            "Not everything was done: 2 of 6 items.",
        );
        says(&of(0, 6), Verb::Copied, "Nothing was done.");
        // One skipped, but where are the others?
        let t = Tally {
            skipped: 1,
            ..of(2, 6)
        };
        says(&t, Verb::Copied, "Not everything was done: 2 of 6 items.");
    }
}
