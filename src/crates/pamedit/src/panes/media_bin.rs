// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer and Concat contributors

//! The media bin: the project's files as cards, filtered, sorted and
//! selected.
//!
//! The bin owns what is the window's about the media and not the
//! document's: the integer row Slint knows each item by, the selection,
//! the filter and the sort, and the card artwork. The peaks and
//! filmstrips are not here: the lanes draw them too, so they stay on the
//! controller's art store. An import probes on a worker and comes back
//! as [`MediaMsg::Imported`], one batch of `AddMedia` commands.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use pamedit_host::media::{self, MediaSummary};
use pamedit_project::Command;
use pamedit_project::model::{self, MediaItem, MediaOrigin, Project};

use crate::format::wave_path;
use crate::host::{probe_error, spawn_in_project};
use crate::i18n::{t, tf};
use crate::panes::Msg;
use crate::studio::Studio;
use crate::ui::{MediaFilter, MediaItemData, MediaKind};

/// Everything that can happen to the bin.
#[derive(Clone, Debug)]
pub enum MediaMsg {
    FilterChanged(MediaFilter),
    /// 0 added, 1 name, 2 kind.
    SortChanged(i32),
    /// A card clicked, by its row; additive keeps what was selected.
    Select {
        row: i32,
        additive: bool,
    },
    /// A marquee closed over the grid: the block of cells it caught.
    Band {
        columns: i32,
        from_col: i32,
        to_col: i32,
        from_row: i32,
        to_row: i32,
        additive: bool,
    },
    Remove(i32),
    RemoveSelected,
    /// Files picked, dropped or handed over by the platform.
    Import(Vec<PathBuf>),
    /// The import's worker is done probing.
    Imported(Vec<Result<MediaSummary, String>>),
    /// Everything selected goes on the timeline at the playhead.
    AddSelectedAtPlayhead,
}

/// The bin's state.
pub struct MediaBin {
    /// Slint's rows are integers; the document's ids are strings. Assigned
    /// once per id and never reused, so a payload in flight names the row it
    /// was dragged from.
    rows: HashMap<String, i32>,
    next_row: i32,
    pub selected: HashSet<String>,
    /// Whether the bin, rather than the timeline, was the last place a
    /// selection was made: Ctrl+A selects in whichever it was.
    pub active: bool,
    pub filter: MediaFilter,
    /// 0 = Added, 1 = Name, 2 = Kind
    pub sort: usize,
    /// The cards' pictures by media id.
    pub thumbs: HashMap<String, slint::Image>,
    /// A card's waveform path by media id, with the peaks it was drawn
    /// from and the duration it spans: the rows are rebuilt on every
    /// publish, thirty times a second in playback, and the path is the
    /// one expensive line of a row.
    waves: std::cell::RefCell<HashMap<String, (usize, f32, slint::SharedString)>>,
}

impl Default for MediaBin {
    fn default() -> Self {
        Self {
            rows: HashMap::new(),
            next_row: 1,
            selected: HashSet::new(),
            active: false,
            filter: MediaFilter::All,
            // PAM_Edit Video: by name, 1 to Z, from the first import.
            sort: 1,
            thumbs: HashMap::new(),
            waves: Default::default(),
        }
    }
}

impl MediaBin {
    /// Applies one message. The studio is the rest of the window; while
    /// this runs the studio's copy of the pane is a blank it must not read.
    pub fn update(&mut self, msg: MediaMsg, studio: &mut Studio) {
        match msg {
            MediaMsg::FilterChanged(filter) => self.filter = filter,
            MediaMsg::SortChanged(index) => self.sort = (index.max(0) as usize).min(2),
            MediaMsg::Select { row, additive } => {
                let Some(id) = self
                    .by_row(studio.project(), row)
                    .map(|item| item.id.clone())
                else {
                    return;
                };
                self.active = true;
                self.select(id.clone(), additive);
                // A plain click shows a picture on the monitor, or plays a
                // sound, without putting it on the timeline.
                if !additive {
                    studio.preview_media(&id, row);
                }
            }
            MediaMsg::Band {
                columns,
                from_col,
                to_col,
                from_row,
                to_row,
                additive,
            } => {
                self.active = true;
                self.selected = self.band(
                    studio.project(),
                    columns,
                    (from_col, to_col),
                    (from_row, to_row),
                    additive,
                );
            }
            MediaMsg::Remove(row) => {
                if let Some(id) = self
                    .by_row(studio.project(), row)
                    .map(|item| item.id.clone())
                {
                    self.selected.remove(&id);
                    studio.apply(Command::RemoveMedia { media_id: id });
                }
            }
            MediaMsg::RemoveSelected => {
                let doomed: Vec<String> = self.selected.drain().collect();
                if doomed.is_empty() {
                    return;
                }
                studio.apply(Command::Batch {
                    commands: doomed
                        .into_iter()
                        .map(|media_id| Command::RemoveMedia { media_id })
                        .collect(),
                });
            }
            MediaMsg::Import(paths) => {
                if paths.is_empty() || studio.session.is_none() {
                    return;
                }
                spawn_in_project(
                    move || {
                        // PAM_Edit Video: the files are read side by side,
                        // eight at a time, and kept in the order picked: a
                        // probe is mostly waiting on the disk, a quarter of a
                        // second a file off a hard drive, and one after
                        // another a drop of twenty took five seconds to show.
                        let mut results: Vec<Option<Result<_, String>>> =
                            (0..paths.len()).map(|_| None).collect();
                        for (paths, slots) in paths.chunks(8).zip(results.chunks_mut(8)) {
                            std::thread::scope(|scope| {
                                for (path, slot) in paths.iter().zip(slots.iter_mut()) {
                                    scope.spawn(move || {
                                        *slot = Some(media::probe(&path.to_string_lossy()));
                                    });
                                }
                            });
                        }
                        results
                            .into_iter()
                            .map(|result| {
                                result.unwrap_or_else(|| Err("the file could not be read".to_owned()))
                            })
                            .collect::<Vec<_>>()
                    },
                    |studio, _, _, results| studio.handle(Msg::Media(MediaMsg::Imported(results))),
                );
            }
            MediaMsg::Imported(results) => {
                let mut commands = Vec::new();
                let mut failures = Vec::new();
                for result in results {
                    match result {
                        Ok(summary) => commands.push(Command::AddMedia {
                            item: summary.to_new_media(),
                        }),
                        Err(error) => failures.push(error),
                    }
                }
                let added = commands.len();
                if !commands.is_empty() {
                    studio.apply(Command::Batch { commands });
                }
                if let Some(error) = failures.first() {
                    studio.notify(&probe_error(error), true);
                } else if added > 0 {
                    studio.notify(
                        &if added == 1 {
                            t("mediaBin.importedOneFile")
                        } else {
                            tf("mediaBin.importedFiles", &[&added])
                        },
                        false,
                    );
                }
            }
            MediaMsg::AddSelectedAtPlayhead => {
                // Onto the timeline: the monitor goes back to it.
                studio.close_source();
                // One after another from the playhead, in the bin's order,
                // as one undo step - not stacked on a lane each.
                let mut start = f64::from(studio.playhead.max(0.0));
                let commands: Vec<Command> = self
                    .selected_in_order(studio.project())
                    .into_iter()
                    .map(|item| {
                        let command = Command::AddClipAtFirstFree {
                            media_id: item.id.clone(),
                            start,
                        };
                        start += clip_length(item);
                        command
                    })
                    .collect();
                if !commands.is_empty() {
                    studio.apply(Command::Batch { commands });
                }
            }
        }
    }

    /// Gives every media item the integer row Slint knows it by. New items
    /// get the next number; nothing is ever renumbered.
    pub fn assign_rows(&mut self, project: &Project) {
        for item in &project.media {
            if !self.rows.contains_key(&item.id) {
                self.rows.insert(item.id.clone(), self.next_row);
                self.next_row += 1;
            }
        }
    }

    /// The item Slint's row names, if it is still in the project.
    pub fn by_row<'a>(&self, project: &'a Project, row: i32) -> Option<&'a MediaItem> {
        let id = self.rows.iter().find(|(_, held)| **held == row)?.0;
        project.media_by_id(id)
    }

    /// The row an id is shown at, for a message that names rows.
    pub fn row_of(&self, id: &str) -> Option<i32> {
        self.rows.get(id).copied()
    }

    /// Whether the filter lets an item through. The Media shelves, "All
    /// media" included, are the imports: a file the editor made is on its
    /// origin's shelf under Generated and nowhere else, so a read-aloud
    /// voice is not also the fifth thing under Audio.
    fn shows(filter: MediaFilter, item: &MediaItem) -> bool {
        let imported = item.origin.is_none();
        match filter {
            MediaFilter::All => imported,
            MediaFilter::Video => imported && item.kind == model::MediaKind::Video,
            MediaFilter::Audio => imported && item.kind == model::MediaKind::Audio,
            MediaFilter::Images => imported && item.kind == model::MediaKind::Image,
            MediaFilter::Speech => item.origin == Some(MediaOrigin::Speech),
            MediaFilter::Processed => item.origin == Some(MediaOrigin::Processed),
        }
    }

    /// Every card the bin shows, for Ctrl+A.
    pub fn visible_ids(&self, project: &Project) -> HashSet<String> {
        self.visible(project)
            .into_iter()
            .map(|item| item.id.clone())
            .collect()
    }

    /// The selected items in the order the bin shows them: the order a
    /// group lands on the timeline in. Selected items a filter hides follow,
    /// in import order.
    pub fn selected_in_order<'a>(&self, project: &'a Project) -> Vec<&'a MediaItem> {
        let mut ordered: Vec<&MediaItem> = self
            .visible(project)
            .into_iter()
            .filter(|item| self.selected.contains(&item.id))
            .collect();
        // PAM_Edit Video: never a file another timeline's bin holds.
        for item in project.bin_media() {
            if self.selected.contains(&item.id) && !ordered.iter().any(|held| held.id == item.id) {
                ordered.push(item);
            }
        }
        ordered
    }

    /// A click: the one card, or toggled into what is held.
    fn select(&mut self, id: String, additive: bool) {
        if additive {
            if !self.selected.remove(&id) {
                self.selected.insert(id);
            }
        } else {
            self.selected.clear();
            self.selected.insert(id);
        }
    }

    /// A marquee closed over the grid, as the block of cells it caught. The
    /// walk is over the filtered order, because that is what the grid was
    /// laid out from.
    fn band(
        &self,
        project: &Project,
        columns: i32,
        (from_col, to_col): (i32, i32),
        (from_row, to_row): (i32, i32),
        additive: bool,
    ) -> HashSet<String> {
        let mut cell = 0;
        let mut next = if additive {
            self.selected.clone()
        } else {
            HashSet::new()
        };
        for item in self.visible(project) {
            let (row, col) = (cell / columns.max(1), cell % columns.max(1));
            if row >= from_row && row <= to_row && col >= from_col && col <= to_col {
                next.insert(item.id.clone());
            }
            cell += 1;
        }
        next
    }

    /// The items the bin shows, filtered and in the chosen order.
    fn visible<'a>(&self, project: &'a Project) -> Vec<&'a MediaItem> {
        // PAM_Edit Video: the active timeline's own bin.
        let mut visible: Vec<&MediaItem> = project
            .bin_media()
            .filter(|item| Self::shows(self.filter, item))
            .collect();
        match self.sort {
            // Added: the import order, as the document keeps it.
            0 => {}
            // By name the way a person reads one: 2_x before 10_x.
            1 => visible.sort_by(|a, b| natural_cmp(&a.name, &b.name)),
            // Video, then audio, then stills; each by name.
            2 => visible.sort_by(|a, b| {
                let rank = |kind: model::MediaKind| match kind {
                    model::MediaKind::Video => 0,
                    model::MediaKind::Audio => 1,
                    model::MediaKind::Image => 2,
                };
                rank(a.kind)
                    .cmp(&rank(b.kind))
                    .then_with(|| natural_cmp(&a.name, &b.name))
            }),
            _ => {}
        }
        visible
    }

    /// The cards, as Slint shows them.
    pub fn rows(&self, studio: &Studio) -> Vec<MediaItemData> {
        self.visible(studio.project())
            .into_iter()
            .map(|item| {
                // A card is a couple of hundred pixels: sixty-four bars,
                // each three quarters of its pitch, is what reads best at
                // that size - fuller than a lane's candles, on purpose.
                let wave = match studio.peaks.get(&item.id) {
                    Some(peaks) if item.kind == model::MediaKind::Audio => {
                        let duration = item.duration.unwrap_or(0.0) as f32;
                        let drawn_from = std::sync::Arc::as_ptr(peaks) as usize;
                        let mut waves = self.waves.borrow_mut();
                        match waves.get(&item.id) {
                            Some((from, span, path))
                                if *from == drawn_from && *span == duration =>
                            {
                                path.clone()
                            }
                            _ => {
                                let path: slint::SharedString =
                                    wave_path(peaks, 0.0, duration, 64, 0.75).as_str().into();
                                waves.insert(item.id.clone(), (drawn_from, duration, path.clone()));
                                path
                            }
                        }
                    }
                    _ => slint::SharedString::default(),
                };
                MediaItemData {
                    id: *self.rows.get(&item.id).unwrap_or(&0),
                    name: item.name.as_str().into(),
                    kind: media_kind_of(item.kind),
                    duration: item.duration.unwrap_or(0.0) as f32,
                    format: std::path::Path::new(&item.path)
                        .extension()
                        .and_then(|extension| extension.to_str())
                        .map(|extension| extension.to_ascii_lowercase())
                        .unwrap_or_default()
                        .into(),
                    thumbnail: self.thumbs.get(&item.id).cloned().unwrap_or_default(),
                    wave,
                    selected: self.selected.contains(&item.id),
                }
            })
            .collect()
    }
}

/// The document's kind as the card's.
/// How long a clip of `item` is when it is placed: the media's own length,
/// five seconds for a still or an unknown one. The engine's rule for
/// `AddClip` (pamedit-project's `clip_length`), so a group laid end to end
/// leaves no gap and no overlap.
pub fn clip_length(item: &MediaItem) -> f64 {
    match item.kind {
        model::MediaKind::Image => 5.0,
        _ => item.duration.unwrap_or(5.0),
    }
}

fn media_kind_of(kind: model::MediaKind) -> MediaKind {
    match kind {
        model::MediaKind::Video => MediaKind::Video,
        model::MediaKind::Audio => MediaKind::Audio,
        model::MediaKind::Image => MediaKind::Image,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pamedit_project::model::{MediaKind as Kind, Project};

    fn project() -> Project {
        let mut project = Project::default();
        for (id, name, kind) in [
            ("v1", "Zebra.mp4", Kind::Video),
            ("a1", "alpha.wav", Kind::Audio),
            ("i1", "Mid.png", Kind::Image),
            ("v2", "apple.mov", Kind::Video),
        ] {
            project.media.push(MediaItem {
                id: id.to_owned(),
                name: name.to_owned(),
                kind,
                ..MediaItem::default()
            });
        }
        project
    }

    #[test]
    fn rows_are_assigned_once_and_never_reused() {
        let mut bin = MediaBin::default();
        let mut project = project();
        bin.assign_rows(&project);
        let zebra = bin.by_row(&project, 1).expect("row 1").id.clone();
        assert_eq!(zebra, "v1");
        // The first item goes; its row goes with it and is never given out
        // again, so a payload in flight cannot name the wrong file.
        project.media.remove(0);
        bin.assign_rows(&project);
        assert!(bin.by_row(&project, 1).is_none());
        project.media.push(MediaItem {
            id: "v3".to_owned(),
            ..MediaItem::default()
        });
        bin.assign_rows(&project);
        assert_eq!(bin.by_row(&project, 5).expect("a new row").id, "v3");
        assert!(bin.by_row(&project, 0).is_none(), "zero names nothing");
        assert!(bin.by_row(&project, -7).is_none());
    }

    #[test]
    fn a_filter_and_a_sort_shape_the_visible_list() {
        let mut bin = MediaBin::default();
        let project = project();
        bin.filter = MediaFilter::Video;
        bin.sort = 1;
        let names: Vec<&str> = bin
            .visible(&project)
            .iter()
            .map(|item| item.name.as_str())
            .collect();
        assert_eq!(names, ["apple.mov", "Zebra.mp4"], "by name, case aside");
        bin.filter = MediaFilter::All;
        bin.sort = 2;
        let names: Vec<&str> = bin
            .visible(&project)
            .iter()
            .map(|item| item.name.as_str())
            .collect();
        assert_eq!(names, ["apple.mov", "Zebra.mp4", "alpha.wav", "Mid.png"]);
        bin.sort = 99;
        assert_eq!(
            bin.visible(&project).len(),
            4,
            "an unknown sort keeps the order"
        );
    }

    #[test]
    fn a_generated_voice_is_on_its_own_shelf_and_no_other() {
        let mut bin = MediaBin::default();
        let mut project = project();
        project.media.push(MediaItem {
            id: "s1".to_owned(),
            name: "Voice 1.wav".to_owned(),
            kind: Kind::Audio,
            origin: Some(MediaOrigin::Speech),
            ..MediaItem::default()
        });
        let names = |bin: &MediaBin| -> Vec<String> {
            bin.visible(&project)
                .iter()
                .map(|item| item.name.clone())
                .collect()
        };
        // Not under All media, not under Audio, though it is audio.
        bin.filter = MediaFilter::All;
        assert_eq!(names(&bin).len(), 4, "the imports, and only them");
        bin.filter = MediaFilter::Audio;
        assert_eq!(names(&bin), ["alpha.wav"]);
        bin.filter = MediaFilter::Speech;
        assert_eq!(names(&bin), ["Voice 1.wav"]);
        // A marquee on the Speech shelf walks the Speech shelf.
        let caught = bin.band(&project, 3, (0, 2), (0, 0), false);
        assert_eq!(caught.len(), 1);
        assert!(caught.contains("s1"));
        // Rows are minted for it like any other, so a drag can name it.
        bin.assign_rows(&project);
        assert_eq!(bin.by_row(&project, 5).expect("row 5").id, "s1");
    }

    #[test]
    fn a_click_toggles_only_when_additive() {
        let mut bin = MediaBin::default();
        bin.select("a".into(), false);
        bin.select("b".into(), false);
        assert_eq!(bin.selected.len(), 1);
        assert!(bin.selected.contains("b"));
        bin.select("a".into(), true);
        assert_eq!(bin.selected.len(), 2);
        bin.select("a".into(), true);
        assert!(!bin.selected.contains("a"));
    }

    #[test]
    fn a_band_walks_the_filtered_grid_and_survives_zero_columns() {
        let mut bin = MediaBin::default();
        let project = project();
        // Two columns over all four: rows are (v1 a1) (i1 v2).
        let caught = bin.band(&project, 2, (1, 1), (0, 1), false);
        assert_eq!(caught.len(), 2);
        assert!(caught.contains("a1") && caught.contains("v2"));
        // Zero or negative columns is one column, not a division by zero.
        let caught = bin.band(&project, 0, (0, 0), (0, 3), false);
        assert_eq!(caught.len(), 4);
        let caught = bin.band(&project, -3, (0, 0), (5, 9), false);
        assert!(caught.is_empty(), "rows past the end catch nothing");
        // Additive keeps what was there; a filter changes the walk.
        bin.selected.insert("x".into());
        bin.filter = MediaFilter::Images;
        let caught = bin.band(&project, 1, (0, 0), (0, 0), true);
        assert_eq!(caught.len(), 2);
        assert!(caught.contains("i1") && caught.contains("x"));
    }
}

/// PAM_Edit Video: names compared as a person reads them - case aside, and
/// a run of digits as the number it spells, so "2_clip" comes before
/// "10_clip" and "01_a" before "02_a".
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut left = String::new();
                while let Some(c) = a.peek().copied().filter(char::is_ascii_digit) {
                    left.push(c);
                    a.next();
                }
                let mut right = String::new();
                while let Some(c) = b.peek().copied().filter(char::is_ascii_digit) {
                    right.push(c);
                    b.next();
                }
                let (l, r) = (left.trim_start_matches('0'), right.trim_start_matches('0'));
                let order = l.len().cmp(&r.len()).then_with(|| l.cmp(r));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
                a.next();
                b.next();
            }
        }
    }
}
