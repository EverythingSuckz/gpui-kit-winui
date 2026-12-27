//! `RichEditBox`: an editor of paragraphs with character formatting.
//!
//! The parts, top to bottom: the document, the editing operations on it, RTF,
//! line layout, [`RichEditState`], the element that paints it, and the control.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, AvailableSpace, Bounds, ClipboardItem, Context, CursorStyle, DispatchPhase, Element, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable, FontStyle, FontWeight, GlobalElementId, Hitbox,
    HitboxBehavior, Hsla, InspectorElementId, InteractiveElement as _, IntoElement, KeyDownEvent, LayoutId, LineLayout, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Refineable as _, RenderOnce, ScrollHandle,
    SharedString, Size, Style, StyleRefinement, Styled, Task, TextRun, UTF16Selection, WeakEntity, Window, fill, point, px, relative,
    rgb, size,
};

use crate::templates::{CONTROL, Look, Template, styles};
use crate::tokens::keys;
use crate::visual::{Chrome, VisualState, track_pointer};
use crate::{
    AppBarButton, AppBarCommand, AppBarToggleButton, CommandBarFlyout, CommandBarFlyoutPlacement, CommandBarFlyoutState, FlyoutShowMode,
    ScrollViewer,
};
use crate::zoom_text::Glyph;
use crate::zoom::{Pen, div};

const BORDER: &str = "BorderElement";
const CONTENT: &str = "ContentElement";
const HEADER: &str = "HeaderContentPresenter";
const PLACEHOLDER: &str = "PlaceholderTextContentPresenter";

// Windows' default GetCaretBlinkTime
const BLINK: Duration = Duration::from_millis(530);
const CARET_WIDTH: f32 = 1.;
// RichEdit's default tab stops: every half inch
const TAB_STOP: f32 = 48.;
// how far a selected paragraph break shows past its line
const BREAK_WIDTH: f32 = 4.;
// ITextDocument's default UndoLimit
const UNDO_LIMIT: usize = 100;

// ---------------------------------------------------------------- document

/// How a range of characters looks. `None` leaves it as the control draws text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CharacterFormat {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub foreground: Option<Hsla>,
    pub background: Option<Hsla>,
    /// In pixels, as XAML's `FontSize`.
    pub font_size: Option<f32>,
    pub font_family: Option<SharedString>,
}

/// One property of a [`CharacterFormat`] to set on a range.
#[derive(Clone, Debug, PartialEq)]
pub enum FormatChange {
    Bold(bool),
    Italic(bool),
    Underline(bool),
    Strikethrough(bool),
    Foreground(Option<Hsla>),
    Background(Option<Hsla>),
    FontSize(Option<f32>),
    FontFamily(Option<SharedString>),
}

impl FormatChange {
    fn apply(&self, format: &mut CharacterFormat) {
        match self {
            Self::Bold(v) => format.bold = *v,
            Self::Italic(v) => format.italic = *v,
            Self::Underline(v) => format.underline = *v,
            Self::Strikethrough(v) => format.strikethrough = *v,
            Self::Foreground(v) => format.foreground = *v,
            Self::Background(v) => format.background = *v,
            Self::FontSize(v) => format.font_size = *v,
            Self::FontFamily(v) => format.font_family = v.clone(),
        }
    }
}

fn next_version() -> u64 {
    static VERSION: AtomicU64 = AtomicU64::new(1);
    VERSION.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Debug, PartialEq)]
struct Run {
    len: usize,
    format: CharacterFormat,
}

#[derive(Clone, Debug)]
struct Paragraph {
    text: String,
    /// They cover `text` exactly.
    runs: Vec<Run>,
    /// The paragraph mark's format: what an empty paragraph types in.
    end: CharacterFormat,
    /// Changes with the content, so its layout can be kept until then.
    version: u64,
}

impl Paragraph {
    fn new(text: impl Into<String>, format: CharacterFormat) -> Self {
        let text = text.into();
        let runs = if text.is_empty() {
            Vec::new()
        } else {
            vec![Run {
                len: text.len(),
                format: format.clone(),
            }]
        };
        Self {
            text,
            runs,
            end: format,
            version: next_version(),
        }
    }

    fn slice(&self, range: Range<usize>) -> Self {
        let mut runs = Vec::new();
        let mut at = 0;
        for run in &self.runs {
            let (from, to) = (at.max(range.start), (at + run.len).min(range.end));
            if to > from {
                runs.push(Run {
                    len: to - from,
                    format: run.format.clone(),
                });
            }
            at += run.len;
        }
        Self {
            text: self.text[range].to_string(),
            runs,
            end: self.end.clone(),
            version: next_version(),
        }
    }

    fn append(&mut self, other: &Paragraph) {
        self.text.push_str(&other.text);
        self.runs.extend(other.runs.iter().cloned());
        self.end = other.end.clone();
        self.merge_runs();
        self.version = next_version();
    }

    fn merge_runs(&mut self) {
        self.runs.retain(|run| run.len > 0);
        self.runs.dedup_by(|next, run| {
            let same = run.format == next.format;
            if same {
                run.len += next.len;
            }
            same
        });
    }

    /// The format of the character at byte `col`, or the paragraph mark's.
    fn format_at(&self, col: usize) -> &CharacterFormat {
        let mut at = 0;
        for run in &self.runs {
            at += run.len;
            if col < at {
                return &run.format;
            }
        }
        &self.end
    }

    fn apply(&mut self, range: Range<usize>, change: &FormatChange) {
        let mut runs = Vec::new();
        let mut at = 0;
        for run in &self.runs {
            let end = at + run.len;
            let (from, to) = (range.start.clamp(at, end), range.end.clamp(at, end));
            for (len, changed) in [(from - at, false), (to - from, true), (end - to, false)] {
                if len > 0 {
                    let mut format = run.format.clone();
                    if changed {
                        change.apply(&mut format);
                    }
                    runs.push(Run { len, format });
                }
            }
            at = end;
        }
        self.runs = runs;
        self.merge_runs();
        self.version = next_version();
    }
}

/// Paragraphs, addressed by byte offsets into their text joined by `\n`.
#[derive(Clone, Debug)]
struct Document {
    paragraphs: Vec<Rc<Paragraph>>,
}

impl Default for Document {
    fn default() -> Self {
        Self::from_text("")
    }
}

fn normalize_breaks(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|c| *c >= ' ' || matches!(c, '\n' | '\t'))
        .collect()
}

fn fragment(text: &str, format: &CharacterFormat) -> Vec<Paragraph> {
    text.split('\n').map(|line| Paragraph::new(line, format.clone())).collect()
}

impl Document {
    fn from_text(text: &str) -> Self {
        Self {
            paragraphs: fragment(&normalize_breaks(text), &CharacterFormat::default())
                .into_iter()
                .map(Rc::new)
                .collect(),
        }
    }

    fn len(&self) -> usize {
        self.paragraphs.iter().map(|p| p.text.len() + 1).sum::<usize>() - 1
    }

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn text(&self) -> String {
        self.paragraphs.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join("\n")
    }

    /// The paragraph `offset` is in and the byte in it.
    fn locate(&self, offset: usize) -> (usize, usize) {
        let mut start = 0;
        for (i, p) in self.paragraphs.iter().enumerate() {
            if offset <= start + p.text.len() {
                return (i, offset - start);
            }
            start += p.text.len() + 1;
        }
        let last = self.paragraphs.len() - 1;
        (last, self.paragraphs[last].text.len())
    }

    fn start_of(&self, paragraph: usize) -> usize {
        self.paragraphs[..paragraph].iter().map(|p| p.text.len() + 1).sum()
    }

    /// `offset` moved back onto a character and into the document.
    fn clamp(&self, offset: usize) -> usize {
        let (i, col) = self.locate(offset.min(self.len()));
        let text = &self.paragraphs[i].text;
        let col = (0..=col).rev().find(|c| text.is_char_boundary(*c)).unwrap_or(0);
        self.start_of(i) + col
    }

    fn slice(&self, range: Range<usize>) -> String {
        self.text()[range].to_string()
    }

    /// Replaces `range` with paragraphs: the first joins what's before the
    /// range and the last what's after it.
    fn replace(&mut self, range: Range<usize>, mut with: Vec<Paragraph>) {
        let (a, from) = self.locate(range.start);
        let (b, to) = self.locate(range.end);
        let removed = (!range.is_empty()).then(|| self.paragraphs[a].format_at(from).clone());
        let mut head = self.paragraphs[a].slice(0..from);
        let tail = self.paragraphs[b].slice(to..self.paragraphs[b].text.len());
        if with.is_empty() {
            with.push(Paragraph::new("", head.end.clone()));
            with[0].end = tail.end.clone();
        }
        head.append(&with[0]);
        with[0] = head;
        let last = with.len() - 1;
        with[last].append(&tail);
        if let Some(format) = removed
            && with[last].text.is_empty()
        {
            with[last].end = format;
        }
        self.paragraphs.splice(a..=b, with.into_iter().map(Rc::new));
    }

    fn format(&mut self, range: Range<usize>, change: &FormatChange) {
        let mut start = 0;
        for p in &mut self.paragraphs {
            let end = start + p.text.len();
            if range.start <= end && range.end >= start {
                let (from, to) = (range.start.saturating_sub(start), range.end.min(end) - start);
                let covers_mark = range.end > end || (p.text.is_empty() && !range.is_empty());
                if to > from || covers_mark {
                    let p = Rc::make_mut(p);
                    p.apply(from..to, change);
                    if covers_mark {
                        change.apply(&mut p.end);
                    }
                }
            }
            start = end + 1;
        }
    }

    /// The format of what a range has in common: a flag is on if every
    /// character has it, a value is kept if they all share it.
    fn common_format(&self, range: Range<usize>) -> CharacterFormat {
        let mut common: Option<CharacterFormat> = None;
        let mut start = 0;
        for p in &self.paragraphs {
            let mut at = start;
            for run in &p.runs {
                if at < range.end && at + run.len > range.start {
                    intersect(&mut common, &run.format);
                }
                at += run.len;
            }
            start = at + 1;
        }
        common.unwrap_or_else(|| self.format_before(range.start))
    }

    /// The format typing at `offset` takes: the previous character's, else the
    /// next one's, else the paragraph mark's.
    fn format_before(&self, offset: usize) -> CharacterFormat {
        let (i, col) = self.locate(offset);
        let p = &self.paragraphs[i];
        p.format_at(col.saturating_sub(1)).clone()
    }

    fn format_at(&self, offset: usize) -> CharacterFormat {
        let (i, col) = self.locate(offset);
        self.paragraphs[i].format_at(col).clone()
    }

    fn utf16_from(&self, offset: usize) -> usize {
        let (i, col) = self.locate(offset);
        let before: usize = self.paragraphs[..i].iter().map(|p| p.text.encode_utf16().count() + 1).sum();
        before + self.paragraphs[i].text[..col].encode_utf16().count()
    }

    fn utf16_to(&self, offset: usize) -> usize {
        let mut left = offset;
        let mut start = 0;
        for p in &self.paragraphs {
            let units = p.text.encode_utf16().count();
            if left <= units {
                let mut seen = 0;
                let col = p.text.char_indices().find(|(_, c)| {
                    seen += c.len_utf16();
                    seen > left
                });
                return start + col.map_or(p.text.len(), |(i, _)| i);
            }
            left -= units + 1;
            start += p.text.len() + 1;
        }
        self.len()
    }

    /// Every place `query` occurs, ignoring case.
    fn find(&self, query: &str) -> Vec<Range<usize>> {
        let needle: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
        let text = self.text();
        let mut found = Vec::new();
        let mut at = 0;
        while at < text.len() && !needle.is_empty() {
            let end = match_end(&text[at..], &needle).map(|len| at + len);
            match end {
                Some(end) => {
                    found.push(at..end);
                    at = end;
                }
                None => at += text[at..].chars().next().map_or(1, char::len_utf8),
            }
        }
        found
    }

    fn next(&self, offset: usize) -> usize {
        let (i, col) = self.locate(offset);
        let text = &self.paragraphs[i].text;
        if col == text.len() {
            return (offset + 1).min(self.len());
        }
        offset - col + next_cluster(text, col)
    }

    fn previous(&self, offset: usize) -> usize {
        let (i, col) = self.locate(offset);
        if col == 0 {
            return offset.saturating_sub(1);
        }
        let text = &self.paragraphs[i].text;
        let mut at = 0;
        while next_cluster(text, at) < col {
            at = next_cluster(text, at);
        }
        offset - col + at
    }

    /// Ctrl+Right: past the word and the spaces after it.
    fn next_word(&self, offset: usize) -> usize {
        let (i, col) = self.locate(offset);
        let text = &self.paragraphs[i].text;
        if col == text.len() {
            return (offset + 1).min(self.len());
        }
        let rest = &text[col..];
        let class = class_of(rest.chars().next().unwrap_or(' '));
        let after = rest
            .trim_start_matches(|c| class_of(c) == class)
            .trim_start_matches(|c| class_of(c) == Class::Space);
        offset + rest.len() - after.len()
    }

    /// Ctrl+Left: to the start of this word, or of the one before.
    fn previous_word(&self, offset: usize) -> usize {
        let (i, col) = self.locate(offset);
        if col == 0 {
            return offset.saturating_sub(1);
        }
        let before = self.paragraphs[i].text[..col].trim_end_matches(|c| class_of(c) == Class::Space);
        let class = before.chars().next_back().map(class_of);
        let start = before.trim_end_matches(|c| Some(class_of(c)) == class).len();
        offset - (col - start)
    }

    /// The word a double click at `offset` selects, with the spaces after it.
    fn word_at(&self, offset: usize) -> Range<usize> {
        let (i, col) = self.locate(offset);
        let text = &self.paragraphs[i].text;
        let start = offset - col;
        let is_space = |c: char| class_of(c) == Class::Space;
        // at the end, or on spaces: the word before them
        let mut at = col;
        if text[at..].chars().next().is_none_or(is_space) {
            let before = text[..at].trim_end_matches(is_space);
            at = before.len() - before.chars().next_back().map_or(0, char::len_utf8);
        }
        let Some(class) = text[at..].chars().next().map(class_of) else {
            return offset..offset;
        };
        let from = text[..at].trim_end_matches(|c| class_of(c) == class).len();
        let after = text[at..].trim_start_matches(|c| class_of(c) == class).trim_start_matches(is_space);
        start + from..start + text.len() - after.len()
    }

    /// The paragraph around `offset`, with its break.
    fn paragraph_at(&self, offset: usize) -> Range<usize> {
        let (i, col) = self.locate(offset);
        let start = offset - col;
        start..(start + self.paragraphs[i].text.len() + 1).min(self.len())
    }
}

fn intersect(common: &mut Option<CharacterFormat>, with: &CharacterFormat) {
    let Some(common) = common else {
        *common = Some(with.clone());
        return;
    };
    common.bold &= with.bold;
    common.italic &= with.italic;
    common.underline &= with.underline;
    common.strikethrough &= with.strikethrough;
    common.foreground = common.foreground.filter(|c| Some(*c) == with.foreground);
    common.background = common.background.filter(|c| Some(*c) == with.background);
    common.font_size = common.font_size.filter(|s| Some(*s) == with.font_size);
    common.font_family = common.font_family.take().filter(|f| Some(f) == with.font_family.as_ref());
}

/// The bytes of `text` that lower-case to `needle`, from its start.
fn match_end(text: &str, needle: &[char]) -> Option<usize> {
    let mut matched = 0;
    for (i, c) in text.char_indices() {
        for low in c.to_lowercase() {
            if needle.get(matched) != Some(&low) {
                return None;
            }
            matched += 1;
        }
        if matched == needle.len() {
            return Some(i + c.len_utf8());
        }
    }
    None
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    Space,
    Word,
    Ideograph,
    Punctuation,
}

fn is_ideograph(c: char) -> bool {
    matches!(c, '\u{2e80}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ff60}' | '\u{20000}'..='\u{3ffff}')
}

fn class_of(c: char) -> Class {
    if c.is_whitespace() {
        Class::Space
    } else if is_ideograph(c) {
        Class::Ideograph
    } else if c.is_alphanumeric() || matches!(c, '_' | '\'' | '\u{2019}') || is_extension(c) {
        Class::Word
    } else {
        Class::Punctuation
    }
}

fn is_extension(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{200d}' | '\u{20d0}'..='\u{20ff}'
        | '\u{fe00}'..='\u{fe0f}' | '\u{fe20}'..='\u{fe2f}' | '\u{1f3fb}'..='\u{1f3ff}' | '\u{e0020}'..='\u{e007f}')
}

/// The end of the character the caret treats as one, starting at `at`:
/// accents, emoji sequences and flags stay whole.
fn next_cluster(text: &str, at: usize) -> usize {
    let mut chars = text[at..].chars();
    let Some(first) = chars.next() else { return at };
    let mut end = at + first.len_utf8();
    let is_flag = |c: char| matches!(c, '\u{1f1e6}'..='\u{1f1ff}');
    let mut joined = first == '\u{200d}';
    let mut pair = is_flag(first);
    for c in chars {
        if !(joined || is_extension(c) || pair && is_flag(c)) {
            break;
        }
        pair = false;
        joined = c == '\u{200d}';
        end += c.len_utf8();
    }
    end
}

// ---------------------------------------------------------------- editing

/// What an edit is, so that a run of the same one undoes in one step.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Typing,
    Backspace,
    Delete,
    Other,
}

#[derive(Clone, Debug)]
struct Snapshot {
    document: Document,
    anchor: usize,
    head: usize,
}

#[derive(Default)]
struct Editor {
    document: Document,
    anchor: usize,
    head: usize,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// The last edit and where the next one has to be to join its undo step.
    last: Option<(Kind, usize)>,
    /// The text an input method is composing.
    marked: Option<Range<usize>>,
    /// The format picked for what is typed next, until the caret moves.
    typing: Option<CharacterFormat>,
    /// A colour all typed text takes.
    ink: Option<Hsla>,
    /// Counts changes to the document.
    revision: u64,
}

impl Editor {
    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    fn select(&mut self, anchor: usize, head: usize) {
        let (anchor, head) = (self.document.clamp(anchor), self.document.clamp(head));
        if (anchor, head) != (self.anchor, self.head) {
            (self.anchor, self.head) = (anchor, head);
            self.typing = None;
            self.last = None;
        }
    }

    fn move_to(&mut self, head: usize, extend: bool) {
        self.select(if extend { self.anchor } else { head }, head);
    }

    fn typing_format(&self) -> CharacterFormat {
        let selection = self.selection();
        let mut format = match &self.typing {
            Some(format) => format.clone(),
            None if selection.is_empty() => self.document.format_before(self.head),
            None => self.document.format_at(selection.start),
        };
        if self.typing.is_none() && self.ink.is_some() {
            format.foreground = self.ink;
        }
        format
    }

    fn selection_format(&self) -> CharacterFormat {
        if self.selection().is_empty() {
            self.typing_format()
        } else {
            self.document.common_format(self.selection())
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            document: self.document.clone(),
            anchor: self.anchor,
            head: self.head,
        }
    }

    fn record(&mut self) {
        self.undo.push(self.snapshot());
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.revision += 1;
    }

    /// Replaces `range`, leaving the caret after what went in.
    fn replace(&mut self, range: Range<usize>, text: &str, kind: Kind) {
        let text = normalize_breaks(text);
        if range.is_empty() && text.is_empty() {
            return;
        }
        let joins = self.last.is_some_and(|(last, at)| {
            last == kind
                && match kind {
                    Kind::Typing => range.is_empty() && range.start == at,
                    Kind::Backspace => range.end == at,
                    Kind::Delete => range.start == at,
                    Kind::Other => false,
                }
        });
        if joins {
            self.revision += 1;
        } else {
            self.record();
        }
        let format = self.typing_format();
        let with = if text.is_empty() { Vec::new() } else { fragment(&text, &format) };
        let end = range.start + text.len();
        self.document.replace(range.clone(), with);
        (self.anchor, self.head) = (end, end);
        self.last = Some((kind, if kind == Kind::Typing { end } else { range.start }));
    }

    fn insert(&mut self, text: &str, kind: Kind) {
        self.replace(self.selection(), text, kind);
    }

    fn delete(&mut self, to: impl Fn(&Document, usize) -> usize, kind: Kind) {
        let selection = self.selection();
        if !selection.is_empty() {
            self.replace(selection, "", Kind::Other);
            return;
        }
        let other = to(&self.document, self.head);
        self.replace(other.min(self.head)..other.max(self.head), "", kind);
    }

    fn format(&mut self, change: FormatChange) {
        let selection = self.selection();
        if selection.is_empty() {
            let mut format = self.typing_format();
            change.apply(&mut format);
            self.typing = Some(format);
            return;
        }
        self.record();
        self.last = None;
        self.document.format(selection, &change);
    }

    /// `FormatEffect.Toggle`: off only if the whole selection has it.
    fn toggle(&mut self, has: fn(&CharacterFormat) -> bool, change: fn(bool) -> FormatChange) {
        let on = has(&self.selection_format());
        self.format(change(!on));
    }

    fn step(&mut self, back: bool) {
        let (from, to) = if back {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        let Some(snapshot) = from.pop() else { return };
        to.push(Snapshot {
            document: std::mem::replace(&mut self.document, snapshot.document),
            anchor: self.anchor,
            head: self.head,
        });
        (self.anchor, self.head) = (snapshot.anchor, snapshot.head);
        (self.typing, self.last, self.marked) = (None, None, None);
        self.revision += 1;
    }

    fn load(&mut self, document: Document) {
        let (ink, revision) = (self.ink, self.revision);
        *self = Editor {
            document,
            ink,
            revision: revision + 1,
            ..Editor::default()
        };
    }

    /// Marks `text` as being composed, in place of the composition so far.
    fn compose(&mut self, range: Option<Range<usize>>, text: &str, selected: Option<Range<usize>>) {
        let composing = self.marked.clone();
        let range = range.or(composing.clone()).unwrap_or_else(|| self.selection());
        if composing.is_none() {
            self.record();
        } else {
            self.revision += 1;
        }
        let text = normalize_breaks(text);
        let format = self.typing_format();
        let with = if text.is_empty() { Vec::new() } else { fragment(&text, &format) };
        self.document.replace(range.clone(), with);
        self.marked = (!text.is_empty()).then(|| range.start..range.start + text.len());
        let selected = selected.unwrap_or(text.len()..text.len());
        (self.anchor, self.head) = (
            self.document.clamp(range.start + selected.start),
            self.document.clamp(range.start + selected.end),
        );
        self.last = None;
    }

    /// Text from the keyboard or an input method, which ends a composition.
    fn commit(&mut self, range: Option<Range<usize>>, text: &str) {
        match self.marked.take() {
            Some(marked) => {
                // the composition already has its undo step
                let range = range.unwrap_or(marked);
                let text = normalize_breaks(text);
                let format = self.typing_format();
                self.document
                    .replace(range.clone(), if text.is_empty() { Vec::new() } else { fragment(&text, &format) });
                (self.anchor, self.head) = (range.start + text.len(), range.start + text.len());
                self.revision += 1;
                self.last = None;
            }
            None => {
                let range = range.unwrap_or_else(|| self.selection());
                self.replace(range, text, Kind::Typing);
            }
        }
    }
}

// ---------------------------------------------------------------- RTF

mod rtf {
    //! The part of RTF that carries what [`CharacterFormat`](super::CharacterFormat) holds.

    use super::{CharacterFormat, Document, Paragraph, Rc, rgb};
    use gpui_kit::{Hsla, SharedString};

    // half points in a pixel: 72 / 96 * 2
    const HALF_POINTS: f32 = 1.5;

    fn rgb_of(color: Hsla) -> (u8, u8, u8) {
        let c = color.to_rgb();
        let byte = |v: f32| (v * 255.).round().clamp(0., 255.) as u8;
        (byte(c.r), byte(c.g), byte(c.b))
    }

    fn position<T: PartialEq>(table: &mut Vec<T>, value: T) -> usize {
        table.iter().position(|v| *v == value).unwrap_or_else(|| {
            table.push(value);
            table.len() - 1
        })
    }

    fn escape(text: &str, out: &mut String) {
        for c in text.chars() {
            match c {
                '\\' | '{' | '}' => {
                    out.push('\\');
                    out.push(c);
                }
                '\t' => out.push_str("\\tab "),
                c if c.is_ascii() => out.push(c),
                c => {
                    let mut units = [0; 2];
                    for unit in c.encode_utf16(&mut units) {
                        out.push_str(&format!("\\u{}?", *unit as i16));
                    }
                }
            }
        }
    }

    pub(super) fn write(document: &Document, font: &str, font_size: f32) -> String {
        let mut fonts = vec![font.to_string()];
        let mut colors: Vec<(u8, u8, u8)> = Vec::new();
        let mut body = String::new();
        for paragraph in &document.paragraphs {
            let mut at = 0;
            for run in &paragraph.runs {
                let f = &run.format;
                let family = f.font_family.as_ref().map_or(0, |name| position(&mut fonts, name.to_string()));
                let size = (f.font_size.unwrap_or(font_size) * HALF_POINTS).round() as i32;
                body.push_str(&format!("{{\\f{family}\\fs{size}"));
                for (on, word) in [
                    (f.bold, "\\b"),
                    (f.italic, "\\i"),
                    (f.underline, "\\ul"),
                    (f.strikethrough, "\\strike"),
                ] {
                    if on {
                        body.push_str(word);
                    }
                }
                for (color, word) in [(f.foreground, "cf"), (f.background, "highlight")] {
                    if let Some(color) = color {
                        body.push_str(&format!("\\{word}{}", position(&mut colors, rgb_of(color)) + 1));
                    }
                }
                body.push(' ');
                escape(&paragraph.text[at..at + run.len], &mut body);
                body.push('}');
                at += run.len;
            }
            body.push_str("\\par\r\n");
        }
        let fonts: String = fonts
            .iter()
            .enumerate()
            .map(|(i, name)| format!("{{\\f{i}\\fnil {name};}}"))
            .collect();
        let colors: String = colors.iter().map(|(r, g, b)| format!("\\red{r}\\green{g}\\blue{b};")).collect();
        format!("{{\\rtf1\\ansi\\ansicpg1252\\deff0{{\\fonttbl{fonts}}}{{\\colortbl ;{colors}}}\r\n\\viewkind4\\uc1\\pard {body}}}")
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Destination {
        Text,
        Fonts,
        Colors,
        Skip,
    }

    #[derive(Clone)]
    struct Group {
        format: CharacterFormat,
        destination: Destination,
        unicode_skip: usize,
    }

    struct Reader {
        group: Group,
        stack: Vec<Group>,
        fonts: Vec<(i32, String)>,
        default_font: i32,
        colors: Vec<Option<Hsla>>,
        color: (u8, u8, u8, bool),
        paragraphs: Vec<Paragraph>,
        text: String,
        /// Fallback characters after a `\u` still to drop.
        skip: usize,
        surrogate: Option<u16>,
        font_size: f32,
    }

    impl Reader {
        fn flush(&mut self) {
            if self.text.is_empty() {
                return;
            }
            let part = Paragraph::new(std::mem::take(&mut self.text), self.group.format.clone());
            if let Some(last) = self.paragraphs.last_mut() {
                last.append(&part);
            }
        }

        fn put(&mut self, c: char) {
            if self.skip > 0 {
                self.skip -= 1;
                return;
            }
            match self.group.destination {
                Destination::Text => self.text.push(c),
                Destination::Fonts => match (c, self.fonts.last_mut()) {
                    (';', _) | (_, None) => {}
                    (c, Some((_, name))) => name.push(c),
                },
                Destination::Colors if c == ';' => {
                    let (r, g, b, set) = std::mem::take(&mut self.color);
                    self.colors.push(set.then(|| rgb(u32::from_be_bytes([0, r, g, b])).into()));
                }
                _ => {}
            }
        }

        fn end_paragraph(&mut self) {
            if self.group.destination == Destination::Text {
                self.flush();
                self.paragraphs.push(Paragraph::new("", self.group.format.clone()));
            }
        }

        fn family(&self, index: i32) -> Option<SharedString> {
            (index != self.default_font)
                .then(|| self.fonts.iter().find(|(i, _)| *i == index))
                .flatten()
                .map(|(_, name)| name.trim().to_string().into())
        }

        fn word(&mut self, word: &str, value: Option<i32>) {
            let on = value != Some(0);
            let n = value.unwrap_or(0);
            match word {
                "fonttbl" => self.group.destination = Destination::Fonts,
                "colortbl" => self.group.destination = Destination::Colors,
                "stylesheet" | "info" | "pict" | "object" | "header" | "footer" | "footnote" => self.group.destination = Destination::Skip,
                "red" => (self.color.0, self.color.3) = (n as u8, true),
                "green" => (self.color.1, self.color.3) = (n as u8, true),
                "blue" => (self.color.2, self.color.3) = (n as u8, true),
                "deff" => self.default_font = n,
                "uc" => self.group.unicode_skip = n.max(0) as usize,
                "u" => self.unicode(n as u16),
                "par" | "line" => self.end_paragraph(),
                "tab" => self.put('\t'),
                "emdash" => self.put('\u{2014}'),
                "endash" => self.put('\u{2013}'),
                "lquote" => self.put('\u{2018}'),
                "rquote" => self.put('\u{2019}'),
                "ldblquote" => self.put('\u{201c}'),
                "rdblquote" => self.put('\u{201d}'),
                "bullet" => self.put('\u{2022}'),
                "f" if self.group.destination == Destination::Fonts => self.fonts.push((n, String::new())),
                _ => {
                    self.flush();
                    self.format_word(word, n, on);
                }
            }
        }

        fn format_word(&mut self, word: &str, n: i32, on: bool) {
            let color = self.colors.get(n.max(0) as usize).copied().flatten();
            match word {
                "b" => self.group.format.bold = on,
                "i" => self.group.format.italic = on,
                "ul" => self.group.format.underline = on,
                "ulnone" => self.group.format.underline = false,
                "strike" => self.group.format.strikethrough = on,
                "cf" => self.group.format.foreground = color,
                "highlight" | "cb" => self.group.format.background = color,
                "fs" => {
                    let size = n as f32 / HALF_POINTS;
                    self.group.format.font_size = ((size - self.font_size).abs() > 0.5).then_some(size);
                }
                "f" => self.group.format.font_family = self.family(n),
                "plain" => self.group.format = CharacterFormat::default(),
                _ => {}
            }
        }

        fn unicode(&mut self, unit: u16) {
            self.skip = 0;
            if (0xd800..0xdc00).contains(&unit) {
                self.surrogate = Some(unit);
            } else {
                let units = self.surrogate.take().into_iter().chain([unit]);
                for c in char::decode_utf16(units).flatten() {
                    self.put(c);
                }
            }
            self.skip = self.group.unicode_skip;
        }
    }

    // the 0x80..0xA0 block of code page 1252
    const CP1252: &str = "\u{20ac}\u{81}\u{201a}\u{192}\u{201e}\u{2026}\u{2020}\u{2021}\u{2c6}\u{2030}\u{160}\u{2039}\u{152}\u{8d}\u{17d}\u{8f}\
        \u{90}\u{2018}\u{2019}\u{201c}\u{201d}\u{2022}\u{2013}\u{2014}\u{2dc}\u{2122}\u{161}\u{203a}\u{153}\u{9d}\u{17e}\u{178}";

    fn from_cp1252(byte: u8) -> char {
        match byte {
            0x80..=0x9f => CP1252.chars().nth((byte - 0x80) as usize).unwrap_or('?'),
            _ => byte as char,
        }
    }

    /// A control word or symbol, after its backslash. Returns what's left.
    fn control<'a>(reader: &mut Reader, rest: &'a str) -> &'a str {
        let Some(first) = rest.chars().next() else {
            return rest;
        };
        if !first.is_ascii_alphabetic() {
            let after = &rest[first.len_utf8()..];
            match first {
                '\'' => {
                    let code = after.get(..2).and_then(|hex| u8::from_str_radix(hex, 16).ok());
                    if let Some(code) = code {
                        reader.put(from_cp1252(code));
                        return &after[2..];
                    }
                }
                '*' => reader.group.destination = Destination::Skip,
                '~' => reader.put('\u{a0}'),
                '\n' | '\r' => reader.end_paragraph(),
                '\\' | '{' | '}' => reader.put(first),
                _ => {}
            }
            return after;
        }
        let word_end = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
        let (word, after) = rest.split_at(word_end);
        let digits = after.strip_prefix('-').unwrap_or(after);
        let count = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
        let length = if count == 0 { 0 } else { after.len() - digits.len() + count };
        let (number, after) = after.split_at(length);
        reader.word(word, number.parse().ok());
        after.strip_prefix(' ').unwrap_or(after)
    }

    /// The document an RTF file holds, or `None` if it isn't one. `font_size`
    /// is what text without its own size is drawn at.
    pub(super) fn read(source: &str, font_size: f32) -> Option<Document> {
        let mut rest = source.trim_start().strip_prefix("{\\rtf")?;
        rest = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        let group = Group {
            format: CharacterFormat::default(),
            destination: Destination::Text,
            unicode_skip: 1,
        };
        let mut reader = Reader {
            group,
            stack: Vec::new(),
            fonts: Vec::new(),
            default_font: 0,
            colors: Vec::new(),
            color: (0, 0, 0, false),
            paragraphs: vec![Paragraph::new("", CharacterFormat::default())],
            text: String::new(),
            skip: 0,
            surrogate: None,
            font_size,
        };
        while let Some(c) = rest.chars().next() {
            rest = &rest[c.len_utf8()..];
            match c {
                '{' => {
                    reader.flush();
                    reader.skip = 0;
                    reader.stack.push(reader.group.clone());
                }
                '}' => {
                    reader.flush();
                    reader.skip = 0;
                    match reader.stack.pop() {
                        Some(group) => reader.group = group,
                        None => break,
                    }
                }
                '\\' => rest = control(&mut reader, rest),
                '\r' | '\n' | '\0' => {}
                c => reader.put(c),
            }
        }
        reader.flush();
        // the last \par closes the last paragraph rather than opening another
        if reader.paragraphs.len() > 1 && reader.paragraphs.last().is_some_and(|p| p.text.is_empty()) {
            reader.paragraphs.pop();
        }
        Some(Document {
            paragraphs: reader.paragraphs.into_iter().map(Rc::new).collect(),
        })
    }
}

// ---------------------------------------------------------------- layout

/// The font text is drawn in where its format says nothing.
#[derive(Clone, PartialEq, Default)]
struct Base {
    family: SharedString,
    size: f32,
}

/// Text in one format, shaped, or a tab.
struct Segment {
    range: Range<usize>,
    x: f32,
    shaped: Option<Arc<LineLayout>>,
    ascent: f32,
    descent: f32,
}

/// A paragraph as one endless line.
struct Shaped {
    segments: Vec<Segment>,
    /// Where the caret can stand: the byte and its x.
    stops: Vec<(usize, f32)>,
    /// Ascent and descent of the paragraph mark.
    mark: (f32, f32),
}

impl Shaped {
    fn x_at(&self, col: usize) -> f32 {
        let i = self.stops.partition_point(|(at, _)| *at < col).min(self.stops.len() - 1);
        self.stops[i].1
    }
}

fn shape(paragraph: &Paragraph, base: &Base, window: &Window) -> Shaped {
    let text_system = window.text_system();
    let font_of = |format: &CharacterFormat| {
        let mut font = gpui_kit::font(format.font_family.clone().unwrap_or_else(|| base.family.clone()));
        if format.bold {
            font.weight = FontWeight::BOLD;
        }
        if format.italic {
            font.style = FontStyle::Italic;
        }
        (font, px(format.font_size.unwrap_or(base.size)))
    };
    let metrics = |format: &CharacterFormat| {
        let (font, size) = font_of(format);
        let id = text_system.resolve_font(&font);
        (text_system.ascent(id, size).as_f32(), text_system.descent(id, size).as_f32().abs())
    };
    let mut shaped = Shaped {
        segments: Vec::new(),
        stops: vec![(0, 0.)],
        mark: metrics(&paragraph.end),
    };
    let (mut at, mut x) = (0, 0.);
    for run in &paragraph.runs {
        let (font, size) = font_of(&run.format);
        let (ascent, descent) = metrics(&run.format);
        for piece in paragraph.text[at..at + run.len].split_inclusive('\t') {
            let words = piece.strip_suffix('\t').unwrap_or(piece);
            if !words.is_empty() {
                let text_run = TextRun {
                    len: words.len(),
                    font: font.clone(),
                    color: Hsla::default(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let line = text_system.layout_line(words, size, &[text_run], None);
                let mut col = 0;
                while col < words.len() {
                    col = next_cluster(words, col);
                    shaped.stops.push((at + col, x + line.x_for_index(col).as_f32()));
                }
                let width = line.width.as_f32();
                shaped.segments.push(Segment {
                    range: at..at + words.len(),
                    x,
                    shaped: Some(line),
                    ascent,
                    descent,
                });
                at += words.len();
                x += width;
            }
            if piece.ends_with('\t') {
                shaped.segments.push(Segment {
                    range: at..at + 1,
                    x,
                    shaped: None,
                    ascent,
                    descent,
                });
                at += 1;
                x = ((x / TAB_STOP).floor() + 1.) * TAB_STOP;
                shaped.stops.push((at, x));
            }
        }
    }
    shaped
}

/// Whether a line can end between two characters.
fn can_break(before: char, after: char) -> bool {
    !after.is_whitespace()
        && (before.is_whitespace()
            || matches!(before, '-' | '\u{2010}' | '\u{2013}' | '\u{2014}') && after.is_alphanumeric()
            || is_ideograph(before)
            || is_ideograph(after))
}

/// The byte ranges of the lines `text` wraps to in `width`. Words stay whole
/// unless one is wider than a line; spaces at a line's end hang over it.
fn wrap(text: &str, stops: &[(usize, f32)], width: f32) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let (mut start, mut start_x, mut chance) = (0, 0., None);
    let mut i = 0;
    while i + 1 < stops.len() {
        let (at, x) = stops[i];
        let c = text[at..].chars().next().unwrap_or(' ');
        if at > start && can_break(text[..at].chars().next_back().unwrap_or(' '), c) {
            chance = Some((i, at, x));
        }
        if at > start && !c.is_whitespace() && stops[i + 1].1 - start_x > width + 0.01 {
            let (index, offset, offset_x) = chance.unwrap_or((i, at, x));
            lines.push(start..offset);
            (start, start_x, chance, i) = (offset, offset_x, None, index);
            continue;
        }
        i += 1;
    }
    lines.push(start..text.len());
    lines
}

struct Line {
    range: Range<usize>,
    top: f32,
    height: f32,
    baseline: f32,
    /// Where the line starts in its paragraph's endless one.
    x0: f32,
    width: f32,
}

struct Block {
    paragraph: Rc<Paragraph>,
    shaped: Rc<Shaped>,
    lines: Vec<Line>,
    /// The offset of its first byte in the document.
    start: usize,
}

struct TextLayout {
    blocks: Vec<Block>,
    height: f32,
    /// The widest line.
    natural: f32,
}

impl TextLayout {
    fn lines(&self) -> impl Iterator<Item = (&Block, &Line)> {
        self.blocks
            .iter()
            .flat_map(|block| block.lines.iter().map(move |line| (block, line)))
    }

    /// The number of the line the caret is on. `at_end` picks the line it
    /// ends where one wraps.
    fn line_of(&self, offset: usize, at_end: bool) -> usize {
        let mut found = 0;
        for (i, (block, line)) in self.lines().enumerate() {
            let from = block.start + line.range.start;
            if from < offset || from == offset && !(at_end && line.range.start > 0) {
                found = i;
            }
        }
        found
    }

    fn line(&self, index: usize) -> Option<(&Block, &Line)> {
        self.lines().nth(index)
    }

    /// The caret's x, top and height.
    fn caret(&self, offset: usize, at_end: bool) -> (f32, f32, f32) {
        let Some((block, line)) = self.line(self.line_of(offset, at_end)) else {
            return (0., 0., 0.);
        };
        let col = offset.saturating_sub(block.start).clamp(line.range.start, line.range.end);
        (block.shaped.x_at(col) - line.x0, line.top, line.height)
    }

    /// The offset nearest `x` on a line, and whether it is the end of a wrap.
    fn offset_on(&self, block: &Block, line: &Line, x: f32) -> (usize, bool) {
        let stops = block
            .shaped
            .stops
            .iter()
            .filter(|(at, _)| line.range.contains(at) || *at == line.range.end);
        let target = x + line.x0;
        let col = stops
            .min_by(|a, b| (a.1 - target).abs().total_cmp(&(b.1 - target).abs()))
            .map_or(line.range.start, |(at, _)| *at);
        (block.start + col, col == line.range.end && col < block.paragraph.text.len())
    }

    fn hit(&self, x: f32, y: f32) -> (usize, bool) {
        let found = self.lines().find(|(_, line)| y < line.top + line.height);
        match found.or_else(|| self.lines().last()) {
            Some((block, line)) => self.offset_on(block, line, x),
            None => (0, false),
        }
    }
}

/// Shaped paragraphs kept by their versions.
#[derive(Default)]
struct Cache {
    base: Base,
    shaped: HashMap<u64, Rc<Shaped>>,
    /// The last layout, for the revision and width it was made for.
    last: Option<(u64, f32, Rc<TextLayout>)>,
}

impl Cache {
    fn layout(&mut self, document: &Document, revision: u64, width: f32, window: &Window) -> Rc<TextLayout> {
        if let Some((r, w, layout)) = &self.last
            && *r == revision
            && *w == width
        {
            return layout.clone();
        }
        let mut shaped = HashMap::with_capacity(document.paragraphs.len());
        let mut layout = TextLayout {
            blocks: Vec::new(),
            height: 0.,
            natural: 0.,
        };
        let mut start = 0;
        for paragraph in &document.paragraphs {
            let one = self
                .shaped
                .remove(&paragraph.version)
                .unwrap_or_else(|| Rc::new(shape(paragraph, &self.base, window)));
            shaped.insert(paragraph.version, one.clone());
            let mut lines = Vec::new();
            for range in wrap(&paragraph.text, &one.stops, width) {
                let line = make_line(&one, range, layout.height);
                layout.height += line.height;
                layout.natural = layout.natural.max(line.width);
                lines.push(line);
            }
            layout.blocks.push(Block {
                paragraph: paragraph.clone(),
                shaped: one,
                lines,
                start,
            });
            start += paragraph.text.len() + 1;
        }
        self.shaped = shaped;
        let layout = Rc::new(layout);
        self.last = Some((revision, width, layout.clone()));
        layout
    }

    fn set_base(&mut self, base: Base) {
        if self.base != base {
            *self = Cache { base, ..Cache::default() };
        }
    }
}

fn make_line(shaped: &Shaped, range: Range<usize>, top: f32) -> Line {
    let inside = shaped
        .segments
        .iter()
        .filter(|s| s.range.start < range.end && s.range.end > range.start);
    let (ascent, descent) = inside
        .map(|s| (s.ascent, s.descent))
        .reduce(|a, b| (a.0.max(b.0), a.1.max(b.1)))
        .unwrap_or(shaped.mark);
    let height = (ascent + descent - 0.01).ceil();
    let x0 = shaped.x_at(range.start);
    Line {
        top,
        height,
        baseline: ascent + (height - ascent - descent) / 2.,
        x0,
        width: shaped.x_at(range.end) - x0,
        range,
    }
}

// ---------------------------------------------------------------- state

/// What a [`RichEditState`] reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RichEditEvent {
    /// The text or its formatting changed.
    TextChanged,
    SelectionChanged,
}

#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Character,
    Word,
    Paragraph,
}

struct Drag {
    unit: Unit,
    /// What the press selected: it stays selected.
    origin: Range<usize>,
    moved: bool,
}

/// The document and selection of a [`RichEditBox`], held by the view.
///
/// Offsets are bytes of [`RichEditState::text`].
pub struct RichEditState {
    editor: Editor,
    focus: FocusHandle,
    cache: Cache,
    scroll: ScrollHandle,
    /// Where the text is in the window, as last drawn.
    bounds: Bounds<Pixels>,
    /// Padding over and under the text, inside the scroller.
    padding: (f32, f32),
    read_only: bool,
    /// The caret is at the end of a wrapped line, not the start of the next.
    at_end: bool,
    /// The x that moving up and down aims for.
    goal: Option<f32>,
    drag: Option<Drag>,
    highlights: Vec<Range<usize>>,
    flyout: Entity<CommandBarFlyoutState>,
    /// The flyout is the context menu rather than the selection's.
    context: bool,
    touch: bool,
    can_paste: bool,
    caret_shown: bool,
    painted: bool,
    blink: Option<Task<()>>,
    reported: (u64, usize, usize),
}

impl EventEmitter<RichEditEvent> for RichEditState {}

impl Focusable for RichEditState {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl RichEditState {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            editor: Editor::default(),
            focus: cx.focus_handle().tab_stop(true),
            cache: Cache::default(),
            scroll: ScrollHandle::new(),
            bounds: Bounds::default(),
            padding: (0., 0.),
            read_only: false,
            at_end: false,
            goal: None,
            drag: None,
            highlights: Vec::new(),
            flyout: cx.new(CommandBarFlyoutState::new),
            context: false,
            touch: false,
            can_paste: false,
            caret_shown: true,
            painted: false,
            blink: None,
            reported: (0, 0, 0),
        }
    }

    pub fn text(&self) -> String {
        self.editor.document.text()
    }

    /// Replaces the document with plain text and forgets the undo history.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.editor.load(Document::from_text(text));
        self.changed(cx);
    }

    /// The document as RTF.
    pub fn to_rtf(&self) -> String {
        let base = &self.cache.base;
        let (family, size) = if base.size > 0. {
            (base.family.to_string(), base.size)
        } else {
            ("Segoe UI".into(), 14.)
        };
        rtf::write(&self.editor.document, &family, size)
    }

    /// Replaces the document with an RTF file's. False, changing nothing, if
    /// `source` isn't RTF.
    pub fn load_rtf(&mut self, source: &str, cx: &mut Context<Self>) -> bool {
        let size = if self.cache.base.size > 0. { self.cache.base.size } else { 14. };
        let Some(document) = rtf::read(source, size) else {
            return false;
        };
        self.editor.load(document);
        self.changed(cx);
        true
    }

    pub fn selection(&self) -> Range<usize> {
        self.editor.selection()
    }

    pub fn selected_text(&self) -> String {
        self.editor.document.slice(self.editor.selection())
    }

    pub fn set_selection(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        self.editor.select(range.start, range.end);
        self.changed(cx);
    }

    /// What the whole selection has in common, or what typing would take.
    pub fn selection_format(&self) -> CharacterFormat {
        self.editor.selection_format()
    }

    /// Sets a property on the selection, or on what is typed next.
    pub fn format_selection(&mut self, change: FormatChange, cx: &mut Context<Self>) {
        if !self.read_only {
            self.editor.format(change);
            self.changed(cx);
        }
    }

    pub fn toggle_bold(&mut self, cx: &mut Context<Self>) {
        self.toggle(|f| f.bold, FormatChange::Bold, cx);
    }

    pub fn toggle_italic(&mut self, cx: &mut Context<Self>) {
        self.toggle(|f| f.italic, FormatChange::Italic, cx);
    }

    pub fn toggle_underline(&mut self, cx: &mut Context<Self>) {
        self.toggle(|f| f.underline, FormatChange::Underline, cx);
    }

    pub fn toggle_strikethrough(&mut self, cx: &mut Context<Self>) {
        self.toggle(|f| f.strikethrough, FormatChange::Strikethrough, cx);
    }

    fn toggle(&mut self, has: fn(&CharacterFormat) -> bool, change: fn(bool) -> FormatChange, cx: &mut Context<Self>) {
        if !self.read_only {
            self.editor.toggle(has, change);
            self.changed(cx);
        }
    }

    /// A colour that everything typed from now on takes.
    pub fn set_typing_foreground(&mut self, color: Option<Hsla>, cx: &mut Context<Self>) {
        self.editor.ink = color;
        if let Some(typing) = &mut self.editor.typing {
            typing.foreground = color;
        }
        cx.notify();
    }

    pub fn can_undo(&self) -> bool {
        !self.editor.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.editor.redo.is_empty()
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) {
        self.editor.step(true);
        self.changed(cx);
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) {
        self.editor.step(false);
        self.changed(cx);
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.editor.select(0, self.editor.document.len());
        self.changed(cx);
    }

    pub fn copy(&self, cx: &mut Context<Self>) {
        let text = self.selected_text();
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    pub fn cut(&mut self, cx: &mut Context<Self>) {
        self.copy(cx);
        if !self.read_only && !self.selection().is_empty() {
            self.editor.insert("", Kind::Other);
            self.changed(cx);
        }
    }

    /// Pastes the clipboard's plain text.
    pub fn paste_clipboard(&mut self, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.editor.insert(&text, Kind::Other);
            self.changed(cx);
        }
    }

    /// Where `query` occurs, ignoring case.
    pub fn find(&self, query: &str) -> Vec<Range<usize>> {
        self.editor.document.find(query)
    }

    /// Marks ranges in the system highlight colours without touching the
    /// document, until it next changes.
    pub fn set_highlights(&mut self, ranges: Vec<Range<usize>>, cx: &mut Context<Self>) {
        if self.highlights != ranges {
            self.highlights = ranges;
            cx.notify();
        }
    }

    /// Reports what changed since the last time and redraws.
    fn changed(&mut self, cx: &mut Context<Self>) {
        let now = (self.editor.revision, self.editor.anchor, self.editor.head);
        if now.0 != self.reported.0 {
            self.highlights.clear();
            cx.emit(RichEditEvent::TextChanged);
        }
        if (now.1, now.2) != (self.reported.1, self.reported.2) {
            cx.emit(RichEditEvent::SelectionChanged);
        }
        self.reported = now;
        // the caret stays lit while it's being used
        (self.caret_shown, self.blink) = (true, None);
        cx.notify();
    }

    fn keep_blinking(&mut self, cx: &mut Context<Self>) {
        self.painted = true;
        if self.blink.is_some() {
            return;
        }
        self.blink = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(BLINK).await;
                let going = this.update(cx, |s, cx| {
                    // no longer drawn: stop asking for frames
                    if !std::mem::take(&mut s.painted) {
                        s.blink = None;
                        return false;
                    }
                    s.caret_shown = !s.caret_shown;
                    cx.notify();
                    true
                });
                if !going.unwrap_or(false) {
                    break;
                }
            }
        }));
    }

    fn layout(&mut self, width: f32, window: &Window) -> Rc<TextLayout> {
        self.cache.layout(&self.editor.document, self.editor.revision, width, window)
    }

    fn current_layout(&mut self, window: &Window) -> Rc<TextLayout> {
        self.layout(self.bounds.size.width.as_f32(), window)
    }

    fn hit(&mut self, at: Point<Pixels>, window: &Window) -> (usize, bool) {
        let at = at - self.bounds.origin;
        self.current_layout(window).hit(at.x.as_f32(), at.y.as_f32())
    }

    /// The caret's rectangle in the window.
    fn caret_bounds(&mut self, offset: usize, window: &Window) -> Bounds<Pixels> {
        let (x, y, height) = self.current_layout(window).caret(offset, self.at_end);
        Bounds::new(self.bounds.origin + point(px(x), px(y)), size(px(CARET_WIDTH), px(height)))
    }

    fn scroll_to_caret(&mut self, window: &Window) {
        let viewport = self.scroll.bounds().size.height.as_f32();
        if viewport <= 0. {
            return;
        }
        let (_, top, height) = self.current_layout(window).caret(self.editor.head, self.at_end);
        let (above, below) = self.padding;
        let offset = self.scroll.offset();
        let scrolled = -offset.y.as_f32();
        let to = scrolled.min(top).max(top + height + above + below - viewport).max(0.);
        if to != scrolled {
            self.scroll.set_offset(point(offset.x, px(-to)));
        }
    }

    // ---- the pointer

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.flyout.update(cx, |f, cx| f.hide(cx));
        let (offset, at_end) = self.hit(event.position, window);
        let document = &self.editor.document;
        let (unit, range) = match event.click_count.saturating_sub(1) % 3 {
            0 => (Unit::Character, offset..offset),
            1 => (Unit::Word, document.word_at(offset)),
            _ => (Unit::Paragraph, document.paragraph_at(offset)),
        };
        if unit == Unit::Character && event.modifiers.shift {
            let anchor = self.editor.anchor;
            self.editor.select(anchor, offset);
        } else {
            self.editor.select(range.start, range.end);
        }
        (self.at_end, self.goal) = (at_end, None);
        let origin = if event.modifiers.shift {
            self.editor.anchor..self.editor.anchor
        } else {
            range
        };
        self.drag = Some(Drag {
            unit,
            origin,
            moved: unit != Unit::Character,
        });
        self.changed(cx);
    }

    fn drag_to(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let (offset, at_end) = self.hit(at, window);
        let Some(drag) = &self.drag else { return };
        let (unit, origin) = (drag.unit, drag.origin.clone());
        let document = &self.editor.document;
        let over = match unit {
            Unit::Character => offset..offset,
            Unit::Word => document.word_at(offset),
            Unit::Paragraph => document.paragraph_at(offset),
        };
        let (anchor, head) = if offset < origin.start {
            (origin.end, over.start)
        } else {
            (origin.start, over.end.max(origin.end))
        };
        if (anchor, head) == (self.editor.anchor, self.editor.head) {
            return;
        }
        self.editor.select(anchor, head);
        self.at_end = at_end;
        if let Some(drag) = &mut self.drag {
            drag.moved = true;
        }
        self.scroll_to_caret(window);
        self.changed(cx);
    }

    fn release(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else { return };
        let selection = self.selection();
        if !drag.moved || selection.is_empty() {
            return;
        }
        // TextBoxBase::UpdateSelectionFlyoutVisibility: at the pointer, level with the selection's top
        let top = self.caret_bounds(selection.start, window).top();
        let bottom = self.caret_bounds(selection.end, window).bottom();
        let target = Bounds::new(point(at.x, top), size(px(0.), bottom - top));
        self.touch = window.last_input_was_touch();
        // without formatting a mouse selection has no primary commands to show
        if !self.read_only || self.touch {
            self.show_flyout(target, false, FlyoutShowMode::TransientWithDismissOnPointerMoveAway, cx);
        }
    }

    fn show_flyout(&mut self, target: Bounds<Pixels>, context: bool, mode: FlyoutShowMode, cx: &mut Context<Self>) {
        self.context = context;
        self.can_paste = !self.read_only && cx.read_from_clipboard().and_then(|item| item.text()).is_some();
        self.flyout.update(cx, |f, cx| f.show_at(target, mode, cx));
        cx.notify();
    }

    /// A right press moves the caret unless it lands in the selection.
    fn context_press(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let (offset, at_end) = self.hit(at, window);
        if !self.selection().contains(&offset) {
            self.editor.select(offset, offset);
            self.at_end = at_end;
            self.changed(cx);
        }
    }

    fn context_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.touch = window.last_input_was_touch();
        self.show_flyout(Bounds::new(at, size(px(0.), px(0.))), true, FlyoutShowMode::Standard, cx);
    }

    // ---- the keyboard

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        // ctrl+alt is AltGr, which types
        if modifiers.alt {
            return;
        }
        let (command, shift) = (modifiers.secondary(cx), modifiers.shift);
        if key == "menu" || key == "f10" && shift {
            let at = self.caret_bounds(self.editor.head, window).bottom_left();
            self.context_menu(at, window, cx);
        } else if self.navigate(key, command, shift, window) || self.edit(key, command, shift, cx) {
            self.flyout.update(cx, |f, cx| f.hide(cx));
            self.scroll_to_caret(window);
            self.changed(cx);
        } else if !(command && self.shortcut(key, shift, window, cx)) {
            return;
        }
        cx.stop_propagation();
    }

    fn navigate(&mut self, key: &str, command: bool, shift: bool, window: &mut Window) -> bool {
        let (head, selection) = (self.editor.head, self.editor.selection());
        let document = &self.editor.document;
        // without shift, an arrow first drops the selection at that side
        let collapse = !shift && !command && !selection.is_empty();
        let to = match key {
            "left" if collapse => selection.start,
            "right" if collapse => selection.end,
            "left" if command => document.previous_word(head),
            "right" if command => document.next_word(head),
            "left" => document.previous(head),
            "right" => document.next(head),
            "home" if command => 0,
            "end" if command => document.len(),
            "up" if command => {
                let start = document.paragraph_at(head).start;
                if start < head {
                    start
                } else {
                    document.paragraph_at(head.saturating_sub(1)).start
                }
            }
            "down" if command => document.paragraph_at(head).end,
            "up" | "down" | "pageup" | "pagedown" => return self.move_lines(key, shift, window),
            "home" | "end" => return self.move_in_line(key == "end", shift, window),
            _ => return false,
        };
        self.editor.move_to(to, shift);
        (self.at_end, self.goal) = (false, None);
        true
    }

    fn move_in_line(&mut self, to_end: bool, shift: bool, window: &mut Window) -> bool {
        let layout = self.current_layout(window);
        let Some((block, line)) = layout.line(layout.line_of(self.editor.head, self.at_end)) else {
            return true;
        };
        let col = if to_end { line.range.end } else { line.range.start };
        self.at_end = to_end && col < block.paragraph.text.len();
        self.goal = None;
        self.editor.move_to(block.start + col, shift);
        true
    }

    fn move_lines(&mut self, key: &str, shift: bool, window: &mut Window) -> bool {
        let layout = self.current_layout(window);
        let index = layout.line_of(self.editor.head, self.at_end);
        let count = layout.lines().count();
        let (x, _, height) = layout.caret(self.editor.head, self.at_end);
        let goal = *self.goal.get_or_insert(x);
        let page = (self.scroll.bounds().size.height.as_f32() / height.max(1.)).floor().max(1.) as usize;
        let step = if key.starts_with("page") { page } else { 1 };
        let down = matches!(key, "down" | "pagedown");
        let target = if down { index + step } else { index.wrapping_sub(step) };
        let (offset, at_end) = match layout.line(target) {
            Some((block, line)) => layout.offset_on(block, line, goal),
            // past the first or last line: to that end of the document
            None if down && target >= count => (self.editor.document.len(), false),
            None => (0, false),
        };
        self.at_end = at_end;
        self.editor.move_to(offset, shift);
        true
    }

    fn edit(&mut self, key: &str, command: bool, shift: bool, cx: &mut Context<Self>) -> bool {
        // the clipboard's older keys
        match key {
            "insert" if command => self.copy(cx),
            "insert" if shift => self.paste_clipboard(cx),
            "delete" if shift && !self.selection().is_empty() => self.cut(cx),
            "enter" | "backspace" | "delete" if self.read_only => {}
            "enter" if !command => self.editor.insert("\n", Kind::Typing),
            "backspace" if command => self.editor.delete(Document::previous_word, Kind::Other),
            "backspace" => self.editor.delete(Document::previous, Kind::Backspace),
            "delete" if command => self.editor.delete(Document::next_word, Kind::Other),
            "delete" => self.editor.delete(Document::next, Kind::Delete),
            _ => return false,
        }
        (self.at_end, self.goal) = (false, None);
        true
    }

    fn shortcut(&mut self, key: &str, shift: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match key {
            "a" => self.select_all(cx),
            "c" => self.copy(cx),
            "x" => self.cut(cx),
            "v" => self.paste_clipboard(cx),
            "z" if shift => self.redo(cx),
            "z" => self.undo(cx),
            "y" => self.redo(cx),
            "b" => self.toggle_bold(cx),
            "i" => self.toggle_italic(cx),
            "u" => self.toggle_underline(cx),
            _ => return false,
        }
        self.flyout.update(cx, |f, cx| f.hide(cx));
        self.scroll_to_caret(window);
        true
    }
}

impl EntityInputHandler for RichEditState {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let document = &self.editor.document;
        let bytes = document.utf16_to(range.start)..document.utf16_to(range.end);
        adjusted.replace(document.utf16_from(bytes.start)..document.utf16_from(bytes.end));
        Some(document.slice(bytes))
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        let selection = self.editor.selection();
        let document = &self.editor.document;
        Some(UTF16Selection {
            range: document.utf16_from(selection.start)..document.utf16_from(selection.end),
            reversed: self.editor.head < self.editor.anchor,
        })
    }

    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        !self.read_only
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let document = &self.editor.document;
        self.editor
            .marked
            .as_ref()
            .map(|m| document.utf16_from(m.start)..document.utf16_from(m.end))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.editor.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        // a stray control character mustn't replace the selection
        if self.read_only || !text.is_empty() && normalize_breaks(text).is_empty() {
            return;
        }
        let document = &self.editor.document;
        let range = range.map(|r| document.utf16_to(r.start)..document.utf16_to(r.end));
        self.editor.commit(range, text);
        (self.at_end, self.goal) = (false, None);
        self.flyout.update(cx, |f, cx| f.hide(cx));
        self.scroll_to_caret(window);
        self.changed(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only {
            return;
        }
        let document = &self.editor.document;
        let range = range.map(|r| document.utf16_to(r.start)..document.utf16_to(r.end));
        // the selection is in UTF-16 units of the new text
        let inner = Document::from_text(new_text);
        let selected = selected.map(|s| inner.utf16_to(s.start)..inner.utf16_to(s.end));
        self.editor.compose(range, new_text, selected);
        self.scroll_to_caret(window);
        self.changed(cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let offset = self.editor.document.utf16_to(range.start);
        Some(self.caret_bounds(offset, window))
    }

    fn character_index_for_point(&mut self, at: Point<Pixels>, window: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let (offset, _) = self.hit(at, window);
        Some(self.editor.document.utf16_from(offset))
    }
}

// ---------------------------------------------------------------- element

#[derive(Clone, Copy)]
struct Palette {
    text: Hsla,
    selection: Hsla,
    selected_text: Hsla,
    highlight: Hsla,
    highlighted_text: Hsla,
}

/// The text, its highlights and the caret.
struct TextElement {
    state: Entity<RichEditState>,
    palette: Palette,
    disabled: bool,
}

struct Frame {
    layout: Rc<TextLayout>,
    hitbox: Hitbox,
    pen: Pen,
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = Frame;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let state = self.state.clone();
        let id = window.request_measured_layout(style, move |known, available, window, cx| {
            let width = known.width.or(match available.width {
                AvailableSpace::Definite(width) => Some(width),
                AvailableSpace::MinContent => Some(px(0.)),
                AvailableSpace::MaxContent => None,
            });
            state.update(cx, |s, _| {
                let layout = s.layout(width.map_or(f32::MAX, |w| w.as_f32()), window);
                Size {
                    width: width.unwrap_or(px(layout.natural.ceil())),
                    height: px(layout.height),
                }
            })
        });
        (id, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Frame {
        let layout = self.state.update(cx, |s, _| {
            s.bounds = bounds;
            s.layout(bounds.size.width.as_f32(), window)
        });
        Frame {
            layout,
            hitbox: window.insert_hitbox(bounds, HitboxBehavior::Normal),
            pen: Pen::new(),
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        frame: &mut Frame,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.disabled {
            paint_text(&frame.layout, bounds.origin, &self.palette, &Marks::default(), frame.pen, window, cx);
            return;
        }
        let state = self.state.clone();
        let s = state.read(cx);
        let focus = s.focus.clone();
        let focused = focus.is_focused(window) && window.is_window_active();
        let selection = s.selection();
        let marks = Marks {
            // a flyout takes the focus, but the selection stays
            selection: (focused || s.flyout.read(cx).is_open()).then_some(selection),
            highlights: s.highlights.clone(),
            composing: s.editor.marked.clone(),
        };
        let caret = (focused && s.caret_shown && !s.read_only).then(|| frame.layout.caret(s.editor.head, s.at_end));
        let blinking = focused && !s.read_only;
        paint_text(&frame.layout, bounds.origin, &self.palette, &marks, frame.pen, window, cx);
        if let Some((x, y, height)) = caret {
            let at = bounds.origin + point(px(x), px(y));
            frame.pen.quad(fill(Bounds::new(at, size(px(CARET_WIDTH), px(height))), self.palette.text), window);
        }
        if blinking {
            state.update(cx, |s, cx| s.keep_blinking(cx));
        }
        window.set_cursor_style(CursorStyle::IBeam, &frame.hitbox);
        window.handle_input(&focus, ElementInputHandler::new(bounds, state.clone()), cx);
        listen_for_drag(state, window);
    }
}

/// A drag goes on outside the box. Always listening: a press can be let go
/// before the next frame.
fn listen_for_drag(state: Entity<RichEditState>, window: &mut Window) {
    let moving = state.clone();
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture && e.pressed_button == Some(MouseButton::Left) && moving.read(cx).drag.is_some() {
            moving.update(cx, |s, cx| s.drag_to(e.position, window, cx));
        }
    });
    window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture && e.button == MouseButton::Left && state.read(cx).drag.is_some() {
            state.update(cx, |s, cx| s.release(e.position, window, cx));
        }
    });
}

/// The ranges, in document offsets, drawn differently.
#[derive(Default)]
struct Marks {
    selection: Option<Range<usize>>,
    highlights: Vec<Range<usize>>,
    composing: Option<Range<usize>>,
}

fn paint_text(layout: &TextLayout, origin: Point<Pixels>, palette: &Palette, marks: &Marks, pen: Pen, window: &mut Window, cx: &App) {
    let visible = window.content_mask().bounds;
    for (block, line) in layout.lines() {
        let at = origin + point(px(0.), px(line.top));
        if pen.at(at).y > visible.bottom() || pen.at(at).y + px(line.height * pen.scale()) < visible.top() {
            continue;
        }
        paint_backgrounds(block, line, at, palette, marks, pen, window);
        paint_glyphs(block, line, at, palette, marks, pen, window, cx);
        paint_decorations(block, line, at, palette, marks, pen, window);
    }
}

/// Fills the part of `range` (document offsets) that is on a line.
fn fill_range(block: &Block, line: &Line, at: Point<Pixels>, range: &Range<usize>, color: Hsla, pen: Pen, window: &mut Window) {
    let from = range.start.saturating_sub(block.start).max(line.range.start);
    let to = range.end.saturating_sub(block.start).min(line.range.end);
    let last_line = line.range.end == block.paragraph.text.len();
    let takes_break = last_line && range.start <= block.start + line.range.end && range.end > block.start + line.range.end;
    if from >= to && !takes_break {
        return;
    }
    let from = from.min(line.range.end);
    let (left, mut right) = (block.shaped.x_at(from) - line.x0, block.shaped.x_at(to.max(from)) - line.x0);
    if takes_break {
        right += BREAK_WIDTH;
    }
    pen.quad(fill(Bounds::new(at + point(px(left), px(0.)), size(px(right - left), px(line.height))), color), window);
}

fn paint_backgrounds(block: &Block, line: &Line, at: Point<Pixels>, palette: &Palette, marks: &Marks, pen: Pen, window: &mut Window) {
    let mut start = block.start;
    for run in &block.paragraph.runs {
        if let Some(color) = run.format.background {
            fill_range(block, line, at, &(start..start + run.len), color, pen, window);
        }
        start += run.len;
    }
    for range in &marks.highlights {
        fill_range(block, line, at, range, palette.highlight, pen, window);
    }
    if let Some(selection) = marks.selection.as_ref().filter(|s| !s.is_empty()) {
        fill_range(block, line, at, selection, palette.selection, pen, window);
    }
}

fn color_of(format: &CharacterFormat, offset: usize, palette: &Palette, marks: &Marks) -> Hsla {
    if marks.selection.as_ref().is_some_and(|s| s.contains(&offset)) {
        palette.selected_text
    } else if marks.highlights.iter().any(|r| r.contains(&offset)) {
        palette.highlighted_text
    } else {
        format.foreground.unwrap_or(palette.text)
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_glyphs(block: &Block, line: &Line, at: Point<Pixels>, palette: &Palette, marks: &Marks, pen: Pen, window: &mut Window, cx: &App) {
    let mut glyphs = Vec::new();
    let baseline = at + point(px(-line.x0), px(line.baseline));
    for segment in &block.shaped.segments {
        let Some(shaped) = &segment.shaped else {
            continue;
        };
        if segment.range.start >= line.range.end || segment.range.end <= line.range.start {
            continue;
        }
        for run in &shaped.runs {
            for glyph in run.glyphs.iter() {
                let col = segment.range.start + glyph.index;
                if !line.range.contains(&col) {
                    continue;
                }
                glyphs.push(Glyph {
                    font: run.font_id,
                    id: glyph.id,
                    at: baseline + point(px(segment.x), px(0.)) + glyph.position,
                    size: shaped.font_size,
                    color: color_of(block.paragraph.format_at(col), block.start + col, palette, marks),
                    emoji: glyph.is_emoji,
                });
            }
        }
    }
    let width = block.shaped.x_at(line.range.end) - line.x0;
    pen.glyphs(glyphs, Bounds::new(at, size(px(width), px(line.height))), window, cx);
}

/// Underlines, strikethroughs and the line under a composition.
fn paint_decorations(block: &Block, line: &Line, at: Point<Pixels>, palette: &Palette, marks: &Marks, pen: Pen, window: &mut Window) {
    let mut rule = |from: usize, to: usize, below: f32, color: Hsla| {
        let (from, to) = (from.max(line.range.start), to.min(line.range.end));
        if from >= to {
            return;
        }
        let left = block.shaped.x_at(from) - line.x0;
        let width = block.shaped.x_at(to) - line.x0 - left;
        let top = at + point(px(left), px((line.baseline + below).round()));
        pen.quad(fill(Bounds::new(top, size(px(width), px(1.))), color), window);
    };
    let mut col = 0;
    for run in &block.paragraph.runs {
        let size = run.format.font_size.unwrap_or(14.);
        let color = color_of(&run.format, block.start + col, palette, marks);
        if run.format.underline {
            rule(col, col + run.len, size * 0.1, color);
        }
        if run.format.strikethrough {
            rule(col, col + run.len, size * -0.3, color);
        }
        col += run.len;
    }
    if let Some(composing) = &marks.composing {
        rule(
            composing.start.saturating_sub(block.start),
            composing.end.saturating_sub(block.start),
            2.,
            palette.text,
        );
    }
}

// ---------------------------------------------------------------- control

type Commands = Rc<dyn Fn() -> Vec<AppBarCommand>>;

/// A WinUI 3 RichEditBox: an editor of formatted text. The view owns its
/// [`RichEditState`]:
///
/// ```ignore
/// let state = cx.new(RichEditState::new);
/// RichEditBox::new(&state).placeholder("Write something").h(px(200.))
/// ```
#[derive(IntoElement)]
pub struct RichEditBox {
    state: Entity<RichEditState>,
    header: Option<SharedString>,
    placeholder: Option<SharedString>,
    read_only: bool,
    disabled: bool,
    font_size: Option<f32>,
    font_family: Option<SharedString>,
    commands: Option<Commands>,
    style: StyleRefinement,
}

impl RichEditBox {
    pub fn new(state: &Entity<RichEditState>) -> Self {
        Self {
            state: state.clone(),
            header: None,
            placeholder: None,
            read_only: false,
            disabled: false,
            font_size: None,
            font_family: None,
            commands: None,
            style: StyleRefinement::default(),
        }
    }

    /// Text above the box.
    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// `IsReadOnly`: the text can be selected and copied, not changed.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The size of text that sets none of its own.
    pub fn font_size(mut self, size: f32) -> Self {
        self.font_size = Some(size);
        self
    }

    /// The font of text that sets none of its own.
    pub fn font_family(mut self, family: impl Into<SharedString>) -> Self {
        self.font_family = Some(family.into());
        self
    }

    /// Commands added to the primary ones of the selection flyout and the
    /// context menu, built each time they show.
    pub fn primary_commands(mut self, commands: impl Fn() -> Vec<AppBarCommand> + 'static) -> Self {
        self.commands = Some(Rc::new(commands));
        self
    }
}

impl Styled for RichEditBox {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// A command of the flyout: what it does, then the focus is back in the text.
fn invoke(
    state: &WeakEntity<RichEditState>,
    action: fn(&mut RichEditState, &mut Context<RichEditState>),
) -> impl Fn(&mut Window, &mut App) + 'static {
    let state = state.clone();
    move |window, cx| {
        state
            .update(cx, |s, cx| {
                action(s, cx);
                s.scroll_to_caret(window);
                s.focus.focus(window, cx);
            })
            .ok();
    }
}

type Action = fn(&mut RichEditState, &mut Context<RichEditState>);

/// `TextCommandBarFlyout` for a RichEditBox.
fn text_flyout(owner: &ElementId, state: &Entity<RichEditState>, extra: Option<Commands>, cx: &App) -> CommandBarFlyout {
    let s = state.read(cx);
    let weak = state.downgrade();
    let id = |name: &'static str| ElementId::NamedChild(Arc::new(owner.clone()), name.into());
    let format = s.selection_format();
    let selected = !s.selection().is_empty();
    let writable = !s.read_only;
    let placement = if s.context {
        CommandBarFlyoutPlacement::BottomEdgeAlignedLeft
    } else {
        CommandBarFlyoutPlacement::TopEdgeAlignedLeft
    };
    let mut flyout = CommandBarFlyout::new(&s.flyout).placement(placement);

    let button = |name: &'static str, label: &'static str, glyph: &'static str, action: Action| {
        let run = invoke(&weak, action);
        AppBarButton::new(id(name))
            .label(label)
            .icon(glyph)
            .on_click(move |_, window, cx| run(window, cx))
    };
    // cut, copy and paste lead for touch and follow in the menu for a mouse
    let clipboard = [
        (writable && selected).then(|| (button("cut", "Cut", "\u{e8c6}", |s, cx| s.cut(cx)), "Cut (Ctrl+X)")),
        selected.then(|| (button("copy", "Copy", "\u{e8c8}", |s, cx| s.copy(cx)), "Copy (Ctrl+C)")),
        (writable && s.can_paste).then(|| {
            (
                button("paste", "Paste", "\u{e77f}", |s, cx| s.paste_clipboard(cx)),
                "Paste (Ctrl+V)",
            )
        }),
    ];
    let mut secondary = Vec::new();
    for (command, tip) in clipboard.into_iter().flatten() {
        if s.touch {
            flyout = flyout.primary_command_with_tooltip(command, tip);
        } else {
            secondary.push(command);
        }
    }
    if writable {
        let toggle = |name: &'static str, label: &'static str, glyph: &'static str, on: bool, action: Action| {
            let run = invoke(&weak, action);
            AppBarToggleButton::new(id(name))
                .label(label)
                .icon(glyph)
                .checked(on)
                .on_click(move |_, window, cx| run(window, cx))
        };
        flyout = flyout
            .primary_command_with_tooltip(
                toggle("bold", "Bold", "\u{e8dd}", format.bold, |s, cx| s.toggle_bold(cx)),
                "Bold (Ctrl+B)",
            )
            .primary_command_with_tooltip(
                toggle("italic", "Italic", "\u{e8db}", format.italic, |s, cx| s.toggle_italic(cx)),
                "Italic (Ctrl+I)",
            )
            .primary_command_with_tooltip(
                toggle("underline", "Underline", "\u{e8dc}", format.underline, |s, cx| {
                    s.toggle_underline(cx)
                }),
                "Underline (Ctrl+U)",
            );
    }
    for command in extra.iter().flat_map(|commands| commands()) {
        flyout = flyout.primary_command(command);
    }
    let history = [
        (writable && s.can_undo()).then(|| button("undo", "Undo", "\u{e7a7}", |s, cx| s.undo(cx))),
        (writable && s.can_redo()).then(|| button("redo", "Redo", "\u{e7a6}", |s, cx| s.redo(cx))),
        (!s.editor.document.is_empty()).then(|| button("select-all", "Select all", "\u{e8b3}", |s, cx| s.select_all(cx))),
    ];
    for command in secondary.into_iter().chain(history.into_iter().flatten()) {
        flyout = flyout.secondary_command(command);
    }
    flyout
}

/// The padded, scrolling inside of the box.
fn content(
    id: &ElementId,
    state: &Entity<RichEditState>,
    palette: Palette,
    padding: [Pixels; 4],
    placeholder: Option<(SharedString, Hsla)>,
    disabled: bool,
    cx: &App,
) -> ScrollViewer {
    let [left, top, right, bottom] = padding;
    let text = div()
        .relative()
        .pl(left)
        .pt(top)
        .pr(right)
        .pb(bottom)
        .when_some(placeholder, |d, (placeholder, color)| {
            d.child(
                div()
                    .absolute()
                    .left(left)
                    .top(top)
                    .right(right)
                    .text_color(color)
                    .child(placeholder),
            )
        })
        .child(TextElement {
            state: state.clone(),
            palette,
            disabled,
        });
    let scroll = ElementId::NamedChild(Arc::new(id.clone()), "scroll".into());
    ScrollViewer::new(scroll)
        .track_scroll(&state.read(cx).scroll)
        .flex_grow(1.)
        .min_h_0()
        .child(text)
}

impl RenderOnce for RichEditBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let template = Template::get(styles::DEFAULT_RICH_EDIT_BOX_STYLE).expect("unknown rich edit box template");
        let id = ElementId::from(("winui-rich-edit", self.state.entity_id()));
        let visual = VisualState::of(&id, window, cx);
        let (focus, flyout) = {
            let s = self.state.read(cx);
            (s.focus.clone(), s.flyout.clone())
        };
        let flyout_open = flyout.read(cx).is_open();
        let disabled = self.disabled;
        let common = if disabled {
            "Disabled"
        } else if focus.is_focused(window) || flyout_open {
            "Focused"
        } else if visual.read(cx).is_hovered() {
            "PointerOver"
        } else {
            "Normal"
        };
        let look = Look::new(template, &[common], None, cx);
        let chrome = Chrome {
            fill: look.color(BORDER, "Background"),
            stroke: look.stroke(BORDER, "BorderBrush"),
            widths: look.edges(BORDER, "BorderThickness"),
            radius: look.px(BORDER, "CornerRadius"),
            inner_fill: look.text(CONTROL, "BackgroundSizing").as_deref() == Some("InnerBorderEdge"),
        };
        let radius = chrome.radius;
        let padding = look.edges(CONTROL, "Padding");
        // ContentElement's margin is the control's border, so the focused border doesn't move the text
        let [border_l, border_t, border_r, border_b] = look.edges(CONTROL, "BorderThickness");
        let foreground = look.color(CONTENT, "Foreground");
        let palette = Palette {
            text: foreground,
            selection: look.color(CONTROL, "SelectionHighlightColor"),
            selected_text: look.theme.color(keys::TEXT_ON_ACCENT_FILL_COLOR_SELECTED_TEXT_BRUSH),
            highlight: look.theme.color(keys::SYSTEM_COLOR_HIGHLIGHT_COLOR_BRUSH),
            highlighted_text: look.theme.color(keys::SYSTEM_COLOR_HIGHLIGHT_TEXT_COLOR_BRUSH),
        };
        let placeholder_color = look.color(PLACEHOLDER, "Foreground");
        let header_color = look.color(HEADER, "Foreground");
        let [_, header_top, _, header_bottom] = look.edges(HEADER, "Margin");
        let min_w = look.px(BORDER, "MinWidth");
        let min_h = look.px(BORDER, "MinHeight");
        let font_size = self.font_size.unwrap_or_else(|| look.px(CONTROL, "FontSize").as_f32());
        let ui_family = look.theme.font_family.clone();
        let family = self.font_family.unwrap_or_else(|| ui_family.clone());

        let empty = self.state.update(cx, |s, _| {
            s.read_only = self.read_only;
            s.padding = (padding[1].as_f32(), padding[3].as_f32());
            s.cache.set_base(Base {
                family: family.clone(),
                size: font_size,
            });
            s.editor.document.is_empty()
        });
        let placeholder = self.placeholder.filter(|_| empty).map(|text| (text, placeholder_color));
        let inside = content(&id, &self.state, palette, padding, placeholder, disabled, cx);

        let field = div()
            .id(id.clone())
            .relative()
            .flex()
            .flex_col()
            .flex_grow(1.)
            .min_w(min_w)
            .min_h(min_h)
            .pl(border_l)
            .pt(border_t)
            .pr(border_r)
            .pb(border_b)
            .rounded(radius)
            .children(chrome.layers())
            .child(inside);
        let field = if disabled {
            field
        } else {
            interactive(field.track_focus(&focus).cursor_text(), &self.state)
        };
        let field = track_pointer(field, &visual);

        let commands = text_flyout(&id, &self.state, self.commands, cx);
        if flyout_open {
            let flyout = flyout.clone();
            crate::visual::on_deactivate(&id, window, cx, move |_, cx| flyout.update(cx, |f, cx| f.hide(cx)));
        }
        let mut root = div()
            .flex()
            .flex_col()
            .font_family(ui_family)
            .text_size(px(font_size))
            .line_height(px(19.))
            .text_color(foreground)
            .when_some(self.header, |d, header| {
                d.child(
                    div()
                        .pt(header_top)
                        .pb(header_bottom)
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .text_color(header_color)
                        .child(header),
                )
            })
            .child(field)
            .child(commands);
        root.style().refine(&self.style);
        root
    }
}

/// The box's keyboard and pointer handling.
fn interactive<E: gpui_kit::InteractiveElement>(field: E, state: &Entity<RichEditState>) -> E {
    let (keys, press, right, menu) = (state.clone(), state.clone(), state.clone(), state.clone());
    field
        .on_key_down(move |event, window, cx| keys.update(cx, |s, cx| s.key_down(event, window, cx)))
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            press.update(cx, |s, cx| {
                s.focus.focus(window, cx);
                s.press(event, window, cx);
            })
        })
        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
            right.update(cx, |s, cx| {
                s.focus.focus(window, cx);
                s.context_press(event.position, window, cx);
            })
        })
        .on_mouse_up(MouseButton::Right, move |event, window, cx| {
            menu.update(cx, |s, cx| s.context_menu(event.position, window, cx))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor(text: &str) -> Editor {
        let mut e = Editor::default();
        e.load(Document::from_text(text));
        e
    }

    fn runs(e: &Editor, paragraph: usize) -> Vec<(usize, bool)> {
        e.document.paragraphs[paragraph]
            .runs
            .iter()
            .map(|r| (r.len, r.format.bold))
            .collect()
    }

    fn bold(e: &mut Editor, range: Range<usize>) {
        e.select(range.start, range.end);
        e.toggle(|f| f.bold, FormatChange::Bold);
    }

    #[test]
    fn formatting_splits_and_merges_runs() {
        let mut e = editor("hello world");
        bold(&mut e, 2..7);
        assert_eq!(runs(&e, 0), [(2, false), (5, true), (4, false)]);
        // a mixed selection turns on, a whole one off
        bold(&mut e, 0..4);
        assert_eq!(runs(&e, 0), [(7, true), (4, false)]);
        bold(&mut e, 0..7);
        assert_eq!(runs(&e, 0), [(11, false)]);
    }

    #[test]
    fn typed_text_takes_the_previous_characters_format() {
        let mut e = editor("abcd");
        bold(&mut e, 0..2);
        e.select(2, 2);
        e.insert("x", Kind::Typing);
        assert_eq!(runs(&e, 0), [(3, true), (2, false)]);
        e.select(5, 5);
        e.toggle(|f| f.bold, FormatChange::Bold);
        e.insert("y", Kind::Typing);
        assert_eq!(runs(&e, 0), [(3, true), (2, false), (1, true)]);
    }

    #[test]
    fn deleting_across_runs_and_paragraphs() {
        let mut e = editor("one\ntwo\nthree");
        bold(&mut e, 4..7);
        e.select(2, 9);
        e.insert("", Kind::Other);
        assert_eq!(e.document.text(), "onhree");
        assert_eq!((e.head, e.document.paragraphs.len()), (2, 1));
        assert_eq!(runs(&e, 0), [(6, false)]);
    }

    #[test]
    fn enter_splits_and_backspace_merges_keeping_formats() {
        let mut e = editor("abcd");
        bold(&mut e, 2..4);
        e.select(3, 3);
        e.insert("\n", Kind::Typing);
        assert_eq!(e.document.text(), "abc\nd");
        assert_eq!(runs(&e, 0), [(2, false), (1, true)]);
        assert_eq!(runs(&e, 1), [(1, true)]);
        e.delete(Document::previous, Kind::Backspace);
        assert_eq!(e.document.text(), "abcd");
        assert_eq!(runs(&e, 0), [(2, false), (2, true)]);
    }

    #[test]
    fn an_emptied_paragraph_keeps_its_format() {
        let mut e = editor("ab");
        bold(&mut e, 0..2);
        e.insert("", Kind::Other);
        e.insert("z", Kind::Typing);
        assert_eq!(runs(&e, 0), [(1, true)]);
    }

    #[test]
    fn a_run_of_typing_undoes_at_once() {
        let mut e = editor("");
        for c in ["a", "b", "c"] {
            e.insert(c, Kind::Typing);
        }
        e.delete(Document::previous, Kind::Backspace);
        e.delete(Document::previous, Kind::Backspace);
        assert_eq!(e.document.text(), "a");
        e.step(true);
        assert_eq!(e.document.text(), "abc");
        e.step(true);
        assert_eq!(e.document.text(), "");
        e.step(false);
        assert_eq!((e.document.text().as_str(), e.head), ("abc", 3));
        e.insert("d", Kind::Typing);
        assert!(e.redo.is_empty());
    }

    #[test]
    fn formatting_is_undone() {
        let mut e = editor("abc");
        bold(&mut e, 0..3);
        e.step(true);
        assert_eq!(runs(&e, 0), [(3, false)]);
        assert_eq!(e.selection(), 0..3);
    }

    #[test]
    fn utf16_offsets_cross_paragraphs_and_surrogates() {
        let d = Document::from_text("é😀\nx");
        assert_eq!(d.utf16_from(2), 1);
        assert_eq!(d.utf16_from(6), 3);
        assert_eq!(d.utf16_from(8), 5);
        for byte in [0, 2, 6, 7, 8] {
            assert_eq!(d.utf16_to(d.utf16_from(byte)), byte);
        }
    }

    #[test]
    fn composing_is_one_undo_step() {
        let mut e = editor("a");
        e.select(1, 1);
        e.compose(None, "n", None);
        e.compose(None, "に", None);
        assert_eq!(e.marked, Some(1..4));
        e.commit(None, "日");
        assert_eq!((e.document.text().as_str(), e.marked.clone()), ("a日", None));
        e.step(true);
        assert_eq!(e.document.text(), "a");
    }

    #[test]
    fn the_caret_keeps_clusters_whole() {
        let text = "e\u{301}👨\u{200d}👩🇮🇳x";
        let d = Document::from_text(text);
        let a = d.next(0);
        let b = d.next(a);
        let c = d.next(b);
        assert_eq!((&text[..a], &text[a..b], &text[b..c]), ("e\u{301}", "👨\u{200d}👩", "🇮🇳"));
        assert_eq!(d.previous(c), b);
    }

    #[test]
    fn words_move_as_in_windows() {
        let d = Document::from_text("one, two  three\nfour");
        assert_eq!(d.next_word(0), 3);
        assert_eq!(d.next_word(3), 5);
        assert_eq!(d.next_word(5), 10);
        assert_eq!(d.next_word(15), 16);
        assert_eq!(d.previous_word(10), 5);
        assert_eq!(d.previous_word(16), 15);
        assert_eq!(d.word_at(6), 5..10);
        assert_eq!(d.word_at(9), 5..10);
        assert_eq!(d.paragraph_at(2), 0..16);
    }

    #[test]
    fn find_ignores_case() {
        let d = Document::from_text("Tea, TEA\ntéa tea");
        assert_eq!(d.find("tea"), [0..3, 5..8, 14..17]);
        assert!(d.find("").is_empty());
    }

    #[test]
    fn words_stay_whole_when_lines_wrap() {
        let text = "aaa bb cccccccc";
        // every character is 10 wide
        let stops: Vec<(usize, f32)> = (0..=text.len()).map(|i| (i, i as f32 * 10.)).collect();
        assert_eq!(wrap(text, &stops, 60.), [0..7, 7..13, 13..15]);
        assert_eq!(wrap(text, &stops, 45.), [0..4, 4..7, 7..11, 11..15]);
        assert_eq!(wrap(text, &stops, 1000.), std::slice::from_ref(&(0..15)));
        assert_eq!(wrap("", &[(0, 0.)], 10.), std::slice::from_ref(&(0..0)));
    }

    #[test]
    fn rtf_keeps_the_formats() {
        let mut e = editor("plain {bold}\ttab\n\nünï 😀");
        bold(&mut e, 6..12);
        e.select(0, 5);
        e.format(FormatChange::Foreground(Some(rgb(0xff0000).into())));
        e.format(FormatChange::FontSize(Some(20.)));
        e.format(FormatChange::Underline(true));
        let written = rtf::write(&e.document, "Segoe UI", 14.);
        let read = rtf::read(&written, 14.).expect("rtf");
        assert_eq!(read.text(), e.document.text());
        assert!(read.paragraphs[0].format_at(6).bold);
        let first = read.paragraphs[0].format_at(0);
        assert!(first.underline && !first.bold);
        assert_eq!(first.font_size, Some(20.));
        assert!(first.foreground.is_some());
    }

    #[test]
    fn rtf_from_wordpad_is_read() {
        let source = "{\\rtf1\\ansi\\deff0\\nouicompat{\\fonttbl{\\f0\\fnil\\fcharset0 Calibri;}}\r\n\
                      {\\*\\generator Riched20}\\viewkind4\\uc1\r\n\\pard\\f0\\fs22 caf\\'e9 \\b bold\\b0\\par\r\n}\r\n";
        let d = rtf::read(source, 14.).expect("rtf");
        assert_eq!(d.text(), "café bold");
        assert!(d.paragraphs[0].format_at(6).bold);
        assert!(rtf::read("not rtf", 14.).is_none());
    }
}
