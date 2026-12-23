//! What a TableView keeps between frames.

use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use web_time::Instant;

use gpui_kit::base::input::InputState;
use gpui_kit::{App, Context, Entity, FocusHandle, Pixels, ScrollHandle, SharedString, Window};

use super::shape::{self, Expansion, Row, Source};
use super::{TableView, TableViewDensity};
use crate::visual::Spring;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDirection {
    Ascending,
    Descending,
}

/// What the keyboard is on. Rows and groups go by their key, columns by their id.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum Cursor {
    #[default]
    None,
    Header(SharedString),
    Row(SharedString),
    Cell(SharedString, SharedString),
}

#[derive(Clone, Debug)]
pub(super) enum MenuTarget {
    Cell(SharedString, SharedString),
    Row(SharedString),
    Header(SharedString),
    Table,
}

pub(super) struct Editing {
    pub key: SharedString,
    pub column: SharedString,
    pub input: Entity<InputState>,
    pub had_focus: bool,
}

/// A header edge being dragged.
pub(super) struct Resize {
    pub column: SharedString,
    pub start: Pixels,
    pub from: f32,
    pub bounds: (f32, f32),
    /// The widths of the stars up to the column, which stop sharing once it moves.
    pub stars: Vec<(SharedString, f32)>,
    /// What the user had set before the drag, for Escape.
    pub before: HashMap<SharedString, f32>,
}

/// A row on its way to its place.
#[derive(Clone, Copy)]
pub(super) struct Slide {
    pub top: Spring,
    /// When a row that wasn't there before came in.
    pub born: Option<Instant>,
    pub index: usize,
}

/// Everything the rows were worked out from.
#[derive(Clone, PartialEq)]
pub(super) struct Criteria {
    filter: Option<SharedString>,
    group: Option<SharedString>,
    nested: bool,
    revision: u64,
}

/// A [`TableView`]'s sorting, selection, expansion and scroll position. Make
/// one with `cx.new(TableViewState::new)` and give it to [`TableView::state`]
/// to drive the table from outside.
pub struct TableViewState {
    pub(super) focus: FocusHandle,
    pub(super) scroll: ScrollHandle,
    pub(super) sort: Option<(SharedString, SortDirection)>,
    started: bool,
    pub(super) open_groups: Expansion,
    pub(super) open_rows: Expansion,
    /// Counts the changes the rows have to be worked out again for.
    revision: u64,
    criteria: Option<Criteria>,
    /// The items the rows are of, held so their address stays theirs.
    items: Option<Box<dyn Any>>,
    items_at: usize,
    pub(super) keys: Rc<[SharedString]>,
    pub(super) rows: Rc<Vec<Row>>,
    /// Where every row was before the last change, by key.
    pub(super) before: HashMap<SharedString, f32>,
    pub(super) tops: Rc<Vec<f32>>,
    /// Counts the times the rows came out different.
    pub(super) shaped: u64,
    pub(super) drawn: u64,
    pub(super) slides: HashMap<SharedString, Slide>,
    pub(super) selected: Option<SharedString>,
    pub(super) cursor: Cursor,
    pub(super) reveal: bool,
    pub(super) widths: HashMap<SharedString, f32>,
    /// What `Auto` columns need, and the rows that has been measured for.
    pub(super) content: HashMap<SharedString, f32>,
    pub(super) measured: HashSet<(SharedString, usize)>,
    pub(super) row_height: Option<(u64, TableViewDensity, f32)>,
    /// The shown columns, left edges first, as they were last laid out.
    pub(super) laid: Vec<(SharedString, f32, f32)>,
    /// The rows a page holds.
    pub(super) page: usize,
    pub(super) editing: Option<Editing>,
    pub(super) resize: Option<Resize>,
    /// The column to fit to its content at the next layout.
    pub(super) fit: Option<SharedString>,
    pub(super) menu: Option<MenuTarget>,
    /// Where a menu that has yet to open was asked for.
    pub(super) menu_at: Option<gpui_kit::Point<Pixels>>,
}

impl TableViewState {
    /// The edge being dragged, now at `x`.
    pub(super) fn resize_to(&mut self, x: Pixels) {
        let Some(resize) = &self.resize else { return };
        let by = (x - resize.start).as_f32();
        let width = (resize.from + by).clamp(resize.bounds.0, resize.bounds.1);
        if by != 0. || self.widths.contains_key(&resize.column) {
            self.widths.extend(resize.stars.iter().cloned());
            self.widths.insert(resize.column.clone(), width);
        }
    }

    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            sort: None,
            started: false,
            open_groups: Expansion::new(true),
            open_rows: Expansion::new(false),
            revision: 0,
            criteria: None,
            items: None,
            items_at: 0,
            keys: Rc::from([]),
            rows: Rc::default(),
            before: HashMap::new(),
            tops: Rc::new(vec![0.]),
            shaped: 0,
            drawn: 0,
            slides: HashMap::new(),
            selected: None,
            cursor: Cursor::None,
            reveal: false,
            widths: HashMap::new(),
            content: HashMap::new(),
            measured: HashSet::new(),
            row_height: None,
            laid: Vec::new(),
            page: 1,
            editing: None,
            resize: None,
            fit: None,
            menu: None,
            menu_at: None,
        }
    }

    pub(super) fn reshape(&mut self, cx: &mut Context<Self>) {
        self.revision += 1;
        cx.notify();
    }

    pub fn expand_all_groups(&mut self, cx: &mut Context<Self>) {
        self.open_groups.set_all(true);
        self.reshape(cx);
    }

    pub fn collapse_all_groups(&mut self, cx: &mut Context<Self>) {
        self.open_groups.set_all(false);
        self.reshape(cx);
    }

    /// Opens every nested row.
    pub fn expand_all_rows(&mut self, cx: &mut Context<Self>) {
        self.open_rows.set_all(true);
        self.reshape(cx);
    }

    pub fn collapse_all_rows(&mut self, cx: &mut Context<Self>) {
        self.open_rows.set_all(false);
        self.reshape(cx);
    }

    /// Sorts by the column with this id (`SortByColumn`).
    pub fn sort_by(&mut self, column: impl Into<SharedString>, direction: SortDirection, cx: &mut Context<Self>) {
        self.started = true;
        self.sort = Some((column.into(), direction));
        self.reshape(cx);
    }

    pub fn clear_sort(&mut self, cx: &mut Context<Self>) {
        self.started = true;
        self.sort = None;
        self.reshape(cx);
    }

    /// The column sorted by, and its direction.
    pub fn sort(&self) -> Option<(&SharedString, SortDirection)> {
        self.sort.as_ref().map(|(column, direction)| (column, *direction))
    }

    /// The selected item's key.
    pub fn selected(&self) -> Option<&SharedString> {
        self.selected.as_ref()
    }

    pub fn select(&mut self, key: Option<SharedString>, cx: &mut Context<Self>) {
        self.selected = key;
        cx.notify();
    }

    /// `IsEditing`.
    pub fn is_editing(&self) -> bool {
        self.editing.is_some()
    }

    pub(super) fn direction_of(&self, column: &SharedString) -> Option<SortDirection> {
        self.sort.as_ref().filter(|(c, _)| c == column).map(|(_, direction)| *direction)
    }

    pub(super) fn set_expanded(&mut self, row: &Row, expanded: bool, cx: &mut Context<Self>) {
        match row.item() {
            Some(_) => self.open_rows.set(&row.key, expanded),
            None => self.open_groups.set(&row.key, expanded),
        }
        self.reshape(cx);
    }

    pub(super) fn row_index(&self, key: &SharedString) -> Option<usize> {
        self.rows.iter().position(|row| &row.key == key)
    }
}

impl<T: 'static> TableView<T> {
    /// Works the rows out again if anything they come from has changed.
    pub(super) fn reshape(&self, state: &Entity<TableViewState>, window: &mut Window, cx: &mut App) {
        let s = state.read(cx);
        if !s.started {
            let sort = self.columns.iter().find_map(|c| c.sorted.map(|direction| (c.id.clone(), direction)));
            state.update(cx, |s, _| {
                s.started = true;
                s.sort = sort;
            });
        }
        let s = state.read(cx);
        let criteria = Criteria {
            filter: self.filter.as_ref().map(|(criterion, _)| criterion.clone()),
            group: self.group.as_ref().map(|(name, _)| name.clone()),
            nested: self.parent.is_some(),
            revision: s.revision,
        };
        let items_at = self.items.as_ptr() as usize;
        let same_items = s.items.is_some() && s.items_at == items_at && s.keys.len() == self.items.len();
        let same_criteria = s.criteria.as_ref() == Some(&criteria);
        if same_items && same_criteria {
            return;
        }
        let keys: Rc<[SharedString]> = if same_items { s.keys.clone() } else { self.items.iter().map(|item| (self.key)(item)).collect() };
        let stays = same_criteria && !self.live_shaping && keys == s.keys;
        let rows = (!stays).then(|| self.shape(&keys, s));
        let lost = s.selected.as_ref().is_some_and(|selected| !keys.contains(selected));
        let items: Box<dyn Any> = Box::new(self.items.clone());
        state.update(cx, |s, _| {
            s.criteria = Some(criteria);
            s.items = Some(items);
            s.items_at = items_at;
            s.keys = keys;
            s.measured.clear();
            if lost {
                s.selected = None;
            }
            if let Some(rows) = rows.filter(|rows| *rows != *s.rows) {
                // only where rows were matters, and only until they've been drawn in their new place
                s.before = s.rows.iter().zip(s.tops.iter()).map(|(row, top)| (row.key.clone(), *top)).collect();
                s.rows = Rc::new(rows);
                s.shaped += 1;
            }
        });
        if lost && let Some(handler) = self.on_selection_change.clone() {
            window.defer(cx, move |window, cx| handler(None, window, cx));
        }
    }

    fn shape(&self, keys: &[SharedString], s: &TableViewState) -> Vec<Row> {
        let passes: Option<Vec<bool>> = self.filter.as_ref().map(|(_, passes)| self.items.iter().map(|item| passes(item)).collect());
        let mut order: Vec<usize> = (0..keys.len()).collect();
        if let Some((column, direction)) = &s.sort
            && let Some(compare) = self.column_named(column).and_then(|c| c.compare.as_ref())
        {
            order.sort_by(|&a, &b| {
                let by = compare(&self.items[a], &self.items[b]);
                if *direction == SortDirection::Ascending { by } else { by.reverse() }
            });
        }
        let groups: Option<Vec<SharedString>> = self.group.as_ref().map(|(_, group)| self.items.iter().map(|item| group(item)).collect());
        let parents: Option<Vec<Option<SharedString>>> = self.parent.as_ref().map(|parent| self.items.iter().map(|item| parent(item)).collect());
        shape::rows(&Source {
            keys,
            passes: passes.as_deref(),
            order: &order,
            groups: groups.as_deref(),
            parents: parents.as_deref(),
            open_groups: &s.open_groups,
            open_rows: &s.open_rows,
        })
    }
}
