//! `TextBlock`, `RichTextBlock` and `RichTextBlockOverflow`.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::panic::Location;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AvailableSpace, Bounds, ClipboardItem, Context, CursorStyle, DispatchPhase, Element, ElementId, Entity, FocusHandle, Font, FontId, GlobalElementId,
    GlyphId, Hitbox, HitboxBehavior, Hsla, InspectorElementId, InteractiveElement as _, IntoElement, KeyDownEvent, LayoutId, LineLayout, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Refineable as _, RenderOnce, SharedString, Size, StrikethroughStyle, Style,
    StyleRefinement, Styled, TextAlign, TextRun, TextStyle, TextStyleRefinement, UnderlineStyle, Window, fill, point, px, relative, rems, size,
};

use crate::tokens::{ActiveWinUiTheme as _, ThemeVariant, keys};
use crate::flyout::{self, FlyoutState};
use crate::{MenuFlyout, MenuFlyoutItem};
use crate::zoom_text;
use crate::zoom::{Pen, div};

/// Text with its own look, set with gpui's text styling (`Run`, `Bold`, `Italic`, `Underline`).
///
/// ```ignore
/// Run::new("bold").font_weight(FontWeight::BOLD)
/// ```
pub struct Run {
    text: SharedString,
    style: Box<StyleRefinement>,
    spacing: Option<f32>,
}

impl Run {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into(), style: Box::default(), spacing: None }
    }

    /// The space after each character, in thousandths of the font size.
    pub fn character_spacing(mut self, spacing: f32) -> Self {
        self.spacing = Some(spacing);
        self
    }
}

impl Styled for Run {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

type LinkHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// A link inside a text block.
pub struct Hyperlink {
    text: SharedString,
    on_click: LinkHandler,
}

impl Hyperlink {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into(), on_click: Rc::new(|_, _| {}) }
    }

    /// Opens `url` in the browser when clicked.
    pub fn navigate_uri(self, url: impl Into<SharedString>) -> Self {
        let url = url.into();
        self.on_click(move |_, cx| cx.open_url(&url))
    }

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Rc::new(handler);
        self
    }
}

/// What a text block is made of.
pub enum Inline {
    Run(Run),
    Hyperlink(Hyperlink),
    LineBreak,
}

impl From<Run> for Inline {
    fn from(run: Run) -> Self {
        Self::Run(run)
    }
}

impl From<Hyperlink> for Inline {
    fn from(link: Hyperlink) -> Self {
        Self::Hyperlink(link)
    }
}

impl From<&'static str> for Inline {
    fn from(text: &'static str) -> Self {
        Self::Run(Run::new(text))
    }
}

impl From<String> for Inline {
    fn from(text: String) -> Self {
        Self::Run(Run::new(text))
    }
}

impl From<SharedString> for Inline {
    fn from(text: SharedString) -> Self {
        Self::Run(Run::new(text))
    }
}

/// How text that is wider than its block goes on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextWrapping {
    /// On one line, cut off at the block's edge.
    #[default]
    NoWrap,
    /// On the next line. A word wider than a line is broken.
    Wrap,
    /// On the next line, words kept whole.
    WrapWholeWords,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlignment {
    #[default]
    Left,
    Center,
    Right,
    /// Lines stretched to the block's width, but for a paragraph's last.
    Justify,
}

/// Colours a part of the text (`TextHighlighter`).
#[derive(Clone, Debug)]
pub struct TextHighlighter {
    ranges: Vec<Range<usize>>,
    foreground: Option<Hsla>,
    background: Option<Hsla>,
}

impl TextHighlighter {
    /// `range` is in bytes of the block's text, as gpui's highlights are.
    pub fn new(range: Range<usize>) -> Self {
        Self { ranges: vec![range], foreground: None, background: None }
    }

    pub fn range(mut self, range: Range<usize>) -> Self {
        self.ranges.push(range);
        self
    }

    pub fn foreground(mut self, color: impl Into<Hsla>) -> Self {
        self.foreground = Some(color.into());
        self
    }

    pub fn background(mut self, color: impl Into<Hsla>) -> Self {
        self.background = Some(color.into());
        self
    }
}

/// What both blocks take.
struct Block {
    id: ElementId,
    paragraphs: Vec<Vec<Inline>>,
    style: StyleRefinement,
    spacing: f32,
    wrapping: TextWrapping,
    alignment: Option<TextAlignment>,
    selectable: bool,
    selection_color: Option<Hsla>,
    highlighters: Vec<TextHighlighter>,
    chain: Rc<Chain>,
}

impl Block {
    fn new(id: ElementId, wrapping: TextWrapping, selectable: bool) -> Self {
        Self {
            id,
            paragraphs: Vec::new(),
            style: StyleRefinement::default(),
            spacing: 0.,
            wrapping,
            alignment: None,
            selectable,
            selection_color: None,
            highlighters: Vec::new(),
            chain: Rc::default(),
        }
    }
}

macro_rules! block_properties {
    ($block:ident) => {
        impl $block {
            /// The space after each character, in thousandths of the font size.
            pub fn character_spacing(mut self, spacing: f32) -> Self {
                self.0.spacing = spacing;
                self
            }

            pub fn text_wrapping(mut self, wrapping: TextWrapping) -> Self {
                self.0.wrapping = wrapping;
                self
            }

            pub fn text_alignment(mut self, alignment: TextAlignment) -> Self {
                self.0.alignment = Some(alignment);
                self
            }

            /// Lets the text be selected and copied (`IsTextSelectionEnabled`).
            pub fn selectable(mut self, selectable: bool) -> Self {
                self.0.selectable = selectable;
                self
            }

            pub fn selection_highlight_color(mut self, color: impl Into<Hsla>) -> Self {
                self.0.selection_color = Some(color.into());
                self
            }

            /// Later highlighters are drawn over earlier ones.
            pub fn text_highlighter(mut self, highlighter: TextHighlighter) -> Self {
                self.0.highlighters.push(highlighter);
                self
            }
        }

        impl Styled for $block {
            fn style(&mut self) -> &mut StyleRefinement {
                &mut self.0.style
            }
        }

        impl RenderOnce for $block {
            fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
                self.0.render(window, cx)
            }
        }
    };
}

/// WinUI's `TextBlock`: a little text, styled with gpui's text styling.
///
/// ```ignore
/// TextBlock::new("I am ").child(Run::new("bold").font_weight(FontWeight::BOLD))
/// ```
#[derive(IntoElement)]
pub struct TextBlock(Block);

impl TextBlock {
    #[track_caller]
    pub fn new(text: impl Into<SharedString>) -> Self {
        let mut block = Block::new(ElementId::CodeLocation(*Location::caller()), TextWrapping::NoWrap, false);
        block.paragraphs.push(vec![Inline::from(text.into())]);
        Self(block)
    }

    /// Where the selection is kept: the place in the code by default, so blocks
    /// made in a loop that can be selected or have links each need their own.
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.0.id = id.into();
        self
    }

    pub fn child(mut self, inline: impl Into<Inline>) -> Self {
        self.0.paragraphs[0].push(inline.into());
        self
    }

    pub fn line_break(self) -> Self {
        self.child(Inline::LineBreak)
    }
}

block_properties!(TextBlock);

/// WinUI's `RichTextBlock`: paragraphs that wrap, can be selected and can go on
/// in other boxes.
///
/// ```ignore
/// RichTextBlock::new("about").paragraph(["Read the ".into(), Hyperlink::new("docs").navigate_uri(URL).into()])
/// ```
#[derive(IntoElement)]
pub struct RichTextBlock(Block);

impl RichTextBlock {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self(Block::new(id.into(), TextWrapping::Wrap, true))
    }

    pub fn paragraph(mut self, inlines: impl IntoIterator<Item = Inline>) -> Self {
        self.0.paragraphs.push(inlines.into_iter().collect());
        self
    }

    /// Another box for the text to go on in when this one, and those asked for
    /// before, are full. They need a height, and come after this block in the window.
    pub fn overflow(&self) -> RichTextBlockOverflow {
        let index = self.0.chain.boxes.get() + 1;
        self.0.chain.boxes.set(index);
        RichTextBlockOverflow { chain: self.0.chain.clone(), index, style: StyleRefinement::default() }
    }
}

block_properties!(RichTextBlock);

/// Shows what doesn't fit in a [`RichTextBlock`]; made by [`RichTextBlock::overflow`].
#[derive(IntoElement)]
pub struct RichTextBlockOverflow {
    chain: Rc<Chain>,
    index: usize,
    style: StyleRefinement,
}

impl Styled for RichTextBlockOverflow {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for RichTextBlockOverflow {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut root = div().size_full();
        root.style().refine(&self.style);
        root.child(TextView { chain: self.chain, index: self.index })
    }
}

/// The boxes one text runs through, in the frame being drawn.
#[derive(Default)]
struct Chain {
    /// How many there are after the first.
    boxes: Cell<usize>,
    content: RefCell<Option<Rc<Content>>>,
    source: RefCell<Option<Source>>,
    /// Where each box's text ends.
    ends: RefCell<Vec<usize>>,
}

/// What the first box resolves once the text style around it is known.
struct Source {
    paragraphs: Vec<Vec<Inline>>,
    spacing: f32,
    wrapping: TextWrapping,
    alignment: Option<TextAlignment>,
    highlighters: Vec<TextHighlighter>,
    selection_color: Option<Hsla>,
    selectable: bool,
    state: Option<Entity<TextState>>,
    menu: Option<Entity<FlyoutState>>,
}

#[derive(Clone)]
struct RunStyle {
    font: Font,
    size: Pixels,
    color: Hsla,
    spacing: Pixels,
    underline: Option<UnderlineStyle>,
    strikethrough: Option<StrikethroughStyle>,
    link: Option<usize>,
}

impl RunStyle {
    fn new(style: &TextStyle, spacing: f32, window: &Window) -> Self {
        let size = style.font_size.to_pixels(window.rem_size());
        Self {
            font: style.font(),
            size,
            color: style.color,
            spacing: size * (spacing / 1000.),
            underline: style.underline,
            strikethrough: style.strikethrough,
            link: None,
        }
    }

    fn metrics(&self, window: &Window) -> (Pixels, Pixels) {
        let text = window.text_system();
        let font = text.resolve_font(&self.font);
        (text.ascent(font, self.size), text.descent(font, self.size).abs())
    }
}

/// The text with everything it needs to be laid out and drawn.
struct Content {
    /// All of it, with a newline between paragraphs and for each line break.
    text: SharedString,
    runs: Vec<(Range<usize>, RunStyle)>,
    base: RunStyle,
    wrapping: TextWrapping,
    alignment: TextAlignment,
    /// Text drawn in other colours, later ones on top: the foreground, if it changes, and the background.
    highlights: Vec<(Range<usize>, Option<Hsla>, Hsla)>,
    selectable: bool,
    links: Vec<LinkHandler>,
    state: Option<Entity<TextState>>,
    menu: Option<Entity<FlyoutState>>,
}

impl Content {
    fn resolve(source: Source, window: &Window, cx: &App) -> Self {
        let base_style = window.text_style();
        let base = RunStyle::new(&base_style, source.spacing, window);
        let theme = cx.winui();
        let state = source.state.as_ref().map(|s| s.read(cx));
        let mut text = String::new();
        let mut runs = Vec::new();
        let mut links = Vec::new();
        for (i, paragraph) in source.paragraphs.into_iter().enumerate() {
            if i > 0 {
                text.push('\n');
            }
            for inline in paragraph {
                let (added, style) = match inline {
                    Inline::LineBreak => {
                        text.push('\n');
                        continue;
                    }
                    Inline::Run(run) => {
                        let mut style = base_style.clone();
                        style.refine(&run.style.text);
                        (run.text, RunStyle::new(&style, run.spacing.unwrap_or(source.spacing), window))
                    }
                    Inline::Hyperlink(link) => {
                        let index = Some(links.len());
                        links.push(link.on_click);
                        let pressed = state.is_some_and(|s| s.pressed == index && s.hovered == index);
                        let hovered = state.is_some_and(|s| s.hovered == index);
                        let color = theme.color(match () {
                            _ if pressed => keys::HYPERLINK_BUTTON_FOREGROUND_PRESSED,
                            _ if hovered => keys::HYPERLINK_BUTTON_FOREGROUND_POINTER_OVER,
                            _ => keys::HYPERLINK_BUTTON_FOREGROUND,
                        });
                        // HyperlinkUnderlineVisible is false: only links at rest are underlined
                        let underlined = !hovered || theme.variant == ThemeVariant::HighContrast;
                        let underline = underlined.then(|| UnderlineStyle { thickness: px(1.), ..Default::default() });
                        (link.text, RunStyle { color, underline, link: index, ..base.clone() })
                    }
                };
                let start = text.len();
                text.push_str(&added.replace("\r\n", "\n").replace('\r', "\n"));
                if text.len() > start {
                    runs.push((start..text.len(), style));
                }
            }
        }
        let mut highlights = Vec::new();
        for highlighter in source.highlighters {
            let foreground = highlighter.foreground.unwrap_or(gpui_kit::black());
            let background = highlighter.background.unwrap_or_else(|| theme.color(keys::ACCENT_FILL_COLOR_SELECTED_TEXT_BACKGROUND_BRUSH));
            highlights.extend(highlighter.ranges.into_iter().map(|range| (range, Some(foreground), background)));
        }
        // the menu takes the focus, but the selection stays
        let menu_open = source.menu.as_ref().is_some_and(|menu| flyout::is_open(menu, cx));
        if let Some(s) = state.filter(|s| source.selectable && (menu_open || s.focus.is_focused(window)))
            && !s.selection().is_empty()
        {
            let background = source.selection_color.unwrap_or_else(|| theme.color(keys::TEXT_CONTROL_SELECTION_HIGHLIGHT_COLOR));
            highlights.push((s.selection(), Some(theme.color(keys::TEXT_ON_ACCENT_FILL_COLOR_SELECTED_TEXT_BRUSH)), background));
        }
        let alignment = source.alignment.unwrap_or(match base_style.text_align {
            TextAlign::Left => TextAlignment::Left,
            TextAlign::Center => TextAlignment::Center,
            TextAlign::Right => TextAlignment::Right,
        });
        Self {
            text: text.into(),
            runs,
            base,
            wrapping: source.wrapping,
            alignment,
            highlights,
            selectable: source.selectable,
            links,
            state: source.state,
            menu: source.menu,
        }
    }

    fn shape(&self, range: Range<usize>, style: &RunStyle, window: &Window) -> Arc<LineLayout> {
        let run = TextRun {
            len: range.len(),
            font: style.font.clone(),
            color: style.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        window.text_system().layout_line(&self.text[range], style.size, &[run], None)
    }

    fn runs_in(&self, range: Range<usize>) -> impl Iterator<Item = (Range<usize>, &RunStyle)> {
        self.runs
            .iter()
            .map(move |(run, style)| (run.start.max(range.start)..run.end.min(range.end), style))
            .filter(|(run, _)| !run.is_empty())
    }

    /// Lays out the text from `start` on in lines of `width`, as many as fit in `height`.
    fn layout(&self, start: usize, width: Option<Pixels>, height: Option<Pixels>, window: &Window) -> TextLayout {
        let mut layout = TextLayout { lines: Vec::new(), size: Size::default(), end: start };
        let strut = self.base.metrics(window);
        let mut from = start;
        loop {
            // what's left of the paragraph, or of the line up to a break
            let to = self.text[from..].find('\n').map_or(self.text.len(), |at| from + at);
            let mut chars = Vec::new();
            for (run, style) in self.runs_in(from..to) {
                let shaped = self.shape(run.clone(), style, window);
                let mut boxes = char_boxes(&shaped, run);
                boxes.sort_by_key(|b| b.start);
                chars.extend(boxes.into_iter().map(|b| (b.start, b.right - b.left + style.spacing)));
            }
            let wrap = width.filter(|_| self.wrapping != TextWrapping::NoWrap);
            let breaks = break_lines(&self.text[..to], &chars, wrap, self.wrapping == TextWrapping::Wrap);
            for (i, line_start) in breaks.iter().copied().enumerate() {
                let line_end = breaks.get(i + 1).copied().unwrap_or(to);
                let last = i + 1 == breaks.len();
                let line_start = if i == 0 { from } else { line_start };
                let line = self.line(line_start..line_end, last, width, strut, layout.size.height, window);
                // the first line always goes in, or the text would never get on
                if height.is_some_and(|h| line.top + line.height > h + px(0.5)) && !layout.lines.is_empty() {
                    return layout;
                }
                layout.size.width = layout.size.width.max(line.width);
                layout.size.height += line.height;
                layout.end = if last { (to + 1).min(self.text.len()) } else { line_end };
                layout.lines.push(line);
            }
            if to == self.text.len() {
                return layout;
            }
            from = to + 1;
        }
    }

    fn line(&self, range: Range<usize>, last: bool, width: Option<Pixels>, strut: (Pixels, Pixels), top: Pixels, window: &Window) -> Line {
        // only an empty line takes the block's own height
        let (mut ascent, mut descent) = if self.text[range.clone()].trim_end_matches('\n').is_empty() { strut } else { (px(0.), px(0.)) };
        // spaces at the end hang over the edge
        let visible = range.start + self.text[range.clone()].trim_end_matches(is_space).len();
        let mut boxes = Vec::new();
        let mut glyphs = Vec::new();
        let mut decorations = Vec::new();
        let mut x = px(0.);
        let mut seen = px(0.);
        for (run, style) in self.runs_in(range.clone()) {
            let shaped = self.shape(run.clone(), style, window);
            let (a, d) = style.metrics(window);
            ascent = ascent.max(a);
            descent = descent.max(d);
            let left = x;
            let first = boxes.len();
            for (i, b) in char_boxes(&shaped, run.clone()).into_iter().enumerate() {
                let offset = style.spacing * i as f32;
                boxes.push(CharBox { left: left + b.left + offset, right: left + b.right + offset + style.spacing, ..b });
            }
            let placed = &boxes[first..];
            for shaped_run in &shaped.runs {
                glyphs.extend(shaped_run.glyphs.iter().map(|glyph| {
                    let index = run.start + glyph.index;
                    let at = first + placed.iter().position(|b| b.start == index).unwrap_or(0);
                    let offset = style.spacing * (at - first) as f32;
                    Glyph {
                        at: point(left + glyph.position.x + offset, glyph.position.y),
                        char_box: at,
                        font: shaped_run.font_id,
                        id: glyph.id,
                        emoji: glyph.is_emoji,
                        size: style.size,
                        color: style.color,
                    }
                }));
            }
            x = placed.last().map_or(left, |b| b.right);
            seen = placed.iter().filter(|b| b.start < visible).map(|b| b.right).fold(seen, Pixels::max);
            if style.underline.is_some() || style.strikethrough.is_some() || style.link.is_some() {
                decorations.push(Decoration {
                    boxes: first..boxes.len(),
                    size: style.size,
                    color: style.color,
                    underline: style.underline,
                    strikethrough: style.strikethrough,
                    link: style.link,
                });
            }
        }
        let mut line_width = seen;
        let free = width.map_or(px(0.), |w| (w - seen).max(px(0.)));
        let shift = match self.alignment {
            TextAlignment::Left => px(0.),
            TextAlignment::Center => free / 2.,
            TextAlignment::Right => free,
            TextAlignment::Justify => {
                let spaces = boxes.iter().filter(|b| b.start < visible && self.is_space(b)).count();
                if !last && spaces > 0 {
                    let extra = free / spaces as f32;
                    let mut offset = px(0.);
                    let mut offsets = Vec::with_capacity(boxes.len());
                    for b in &mut boxes {
                        offsets.push(offset);
                        b.left += offset;
                        if b.start < visible && self.is_space(b) {
                            offset += extra;
                        }
                        b.right += offset;
                    }
                    for glyph in &mut glyphs {
                        glyph.at.x += offsets[glyph.char_box];
                    }
                    line_width += free;
                }
                px(0.)
            }
        };
        Line { range, boxes, glyphs, decorations, shift, width: line_width, top, height: ascent + descent, ascent }
    }

    fn is_space(&self, b: &CharBox) -> bool {
        self.text[b.start..b.end].chars().all(is_space)
    }
}

/// A character, or several drawn as one, between two places on its line.
#[derive(Clone, Copy, Debug, PartialEq)]
struct CharBox {
    start: usize,
    end: usize,
    left: Pixels,
    right: Pixels,
}

/// The characters of a shaped `run`, from left to right.
fn char_boxes(shaped: &LineLayout, run: Range<usize>) -> Vec<CharBox> {
    let mut starts: Vec<(Pixels, usize)> =
        shaped.runs.iter().flat_map(|r| r.glyphs.iter()).map(|glyph| (glyph.position.x, run.start + glyph.index)).collect();
    starts.sort_by(|a, b| a.0.as_f32().total_cmp(&b.0.as_f32()));
    starts.dedup_by_key(|(_, start)| *start);
    let mut order: Vec<usize> = starts.iter().map(|(_, start)| *start).collect();
    order.sort_unstable();
    order.dedup();
    (0..starts.len())
        .map(|i| {
            let (left, start) = starts[i];
            let next = order.partition_point(|s| *s <= start);
            CharBox {
                start,
                end: order.get(next).copied().unwrap_or(run.end),
                left,
                right: starts.get(i + 1).map_or(shaped.width, |(x, _)| *x),
            }
        })
        .collect()
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\u{2000}'..='\u{2006}' | '\u{2008}'..='\u{200b}' | '\u{3000}')
}

fn is_ideograph(c: char) -> bool {
    matches!(c, '\u{2e80}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ff60}' | '\u{20000}'..='\u{3ffff}')
}

/// Whether a line can end between two characters.
fn can_break(before: char, after: char) -> bool {
    if is_space(after) {
        return false;
    }
    let opens = "([{「『【〈《（［｛";
    let closes = ")]}、。，．：；？！」』】〉》）］｝ー々";
    is_space(before)
        || matches!(before, '-' | '\u{2010}' | '\u{2013}' | '\u{2014}') && after.is_alphanumeric()
        || (is_ideograph(before) || is_ideograph(after)) && !opens.contains(before) && !closes.contains(after)
}

/// Where the lines of `chars` (their place in `text` and width) start.
fn break_lines(text: &str, chars: &[(usize, Pixels)], width: Option<Pixels>, break_words: bool) -> Vec<usize> {
    let mut lines = vec![chars.first().map_or(text.len(), |(start, _)| *start)];
    let Some(width) = width else { return lines };
    let char_at = |i: usize| text[chars[i].0..].chars().next().unwrap_or(' ');
    let (mut first, mut i, mut x, mut chance) = (0, 0, px(0.), None);
    while i < chars.len() {
        let c = char_at(i);
        if i > first {
            let before = text[..chars[i].0].chars().next_back().unwrap_or(' ');
            if can_break(before, c) {
                chance = Some(i);
            }
        }
        if i > first && !is_space(c) && x + chars[i].1 > width + px(0.01)
            && let Some(at) = chance.or(break_words.then_some(i))
        {
            lines.push(chars[at].0);
            (first, i, x, chance) = (at, at, px(0.), None);
            continue;
        }
        x += chars[i].1;
        i += 1;
    }
    lines
}

struct Glyph {
    at: Point<Pixels>,
    char_box: usize,
    font: FontId,
    id: GlyphId,
    emoji: bool,
    size: Pixels,
    color: Hsla,
}

struct Decoration {
    boxes: Range<usize>,
    size: Pixels,
    color: Hsla,
    underline: Option<UnderlineStyle>,
    strikethrough: Option<StrikethroughStyle>,
    link: Option<usize>,
}

struct Line {
    range: Range<usize>,
    boxes: Vec<CharBox>,
    glyphs: Vec<Glyph>,
    decorations: Vec<Decoration>,
    /// How far its alignment moves it.
    shift: Pixels,
    width: Pixels,
    top: Pixels,
    height: Pixels,
    ascent: Pixels,
}

struct TextLayout {
    lines: Vec<Line>,
    size: Size<Pixels>,
    /// Where the text goes on.
    end: usize,
}

impl TextLayout {
    /// The place in the text nearest `at`, from the layout's top left corner.
    fn offset_at(&self, at: Point<Pixels>) -> usize {
        let Some(line) = self.lines.iter().rev().find(|line| line.top <= at.y).or(self.lines.first()) else { return self.end };
        let x = at.x - line.shift;
        let Some(first) = line.boxes.first() else { return line.range.start };
        if x < first.left {
            return line.range.start;
        }
        let Some(i) = line.boxes.iter().position(|b| x < b.right) else { return line.range.end };
        let b = line.boxes[i];
        let right_to_left = line.boxes.get(i + 1).is_some_and(|next| next.start < b.start);
        if (x < (b.left + b.right) / 2.) != right_to_left { b.start } else { b.end }
    }

    fn link_at(&self, at: Point<Pixels>) -> Option<usize> {
        let line = self.lines.iter().find(|line| line.top <= at.y && at.y < line.top + line.height)?;
        let x = at.x - line.shift;
        line.decorations.iter().find(|d| line.boxes[d.boxes.clone()].iter().any(|b| b.left <= x && x < b.right))?.link
    }
}

/// The word around `at`, with the spaces after it.
fn word_at(text: &str, at: usize) -> Range<usize> {
    let is_word = |c: char| c.is_alphanumeric() || c == '_' || c == '\'';
    let Some(c) = text[at..].chars().next().filter(|c| *c != '\n') else { return at..at };
    if !is_word(c) && !is_space(c) {
        return at..at + c.len_utf8();
    }
    let before = text[..at].trim_end_matches(if is_space(c) { is_space } else { |_| false });
    let start = before.trim_end_matches(is_word).len();
    let word = text[start..].trim_start_matches(is_word);
    start..text.len() - word.trim_start_matches(is_space).len()
}

/// The selection and the links' state, kept between frames.
struct TextState {
    focus: FocusHandle,
    link_focus: Vec<FocusHandle>,
    anchor: usize,
    head: usize,
    dragging: bool,
    /// A press inside the selection, which only clears it once let go.
    held: Option<usize>,
    hovered: Option<usize>,
    pressed: Option<usize>,
    /// The boxes the text is in, as last drawn.
    boxes: Vec<(Bounds<Pixels>, Rc<TextLayout>)>,
}

impl TextState {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(false),
            link_focus: Vec::new(),
            anchor: 0,
            head: 0,
            dragging: false,
            held: None,
            hovered: None,
            pressed: None,
            boxes: Vec::new(),
        }
    }

    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    fn select(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        (self.anchor, self.head) = (range.start, range.end);
        cx.notify();
    }

    /// The place in the text nearest `at`, in whichever box that is.
    fn offset_at(&self, at: Point<Pixels>) -> usize {
        let distance = |bounds: &Bounds<Pixels>| {
            let outside = |v: Pixels, from: Pixels, to: Pixels| (from - v).max(v - to).max(px(0.)).as_f32();
            outside(at.x, bounds.left(), bounds.right()).powi(2) + outside(at.y, bounds.top(), bounds.bottom()).powi(2)
        };
        let nearest = self.boxes.iter().min_by(|a, b| distance(&a.0).total_cmp(&distance(&b.0)));
        nearest.map_or(0, |(bounds, layout)| layout.offset_at(at - bounds.origin))
    }
}

fn copy(state: &Entity<TextState>, text: &SharedString, cx: &mut App) {
    if let Some(selected) = text.get(state.read(cx).selection()).filter(|t| !t.is_empty()) {
        cx.write_to_clipboard(ClipboardItem::new_string(selected.to_owned()));
    }
}

impl Block {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let links: Vec<LinkHandler> = (self.paragraphs.iter().flatten())
            .filter_map(|inline| match inline {
                Inline::Hyperlink(link) => Some(link.on_click.clone()),
                _ => None,
            })
            .collect();
        let state = (self.selectable || !links.is_empty())
            .then(|| window.use_keyed_state(ElementId::NamedChild(Arc::new(self.id.clone()), "text".into()), cx, |_, cx| TextState::new(cx)));
        if let Some(state) = &state
            && state.read(cx).link_focus.len() != links.len()
        {
            state.update(cx, |s, cx| s.link_focus.resize_with(links.len(), || cx.focus_handle().tab_stop(true)));
        }

        let owner = ElementId::NamedChild(Arc::new(self.id.clone()), "menu".into());
        let menu = (state.is_some() && self.selectable).then(|| flyout::state(&owner, window, cx));
        let chain = self.chain.clone();
        *chain.source.borrow_mut() = Some(Source {
            paragraphs: self.paragraphs,
            spacing: self.spacing,
            wrapping: self.wrapping,
            alignment: self.alignment,
            highlighters: self.highlighters,
            selection_color: self.selection_color,
            selectable: self.selectable,
            state: state.clone(),
            menu: menu.clone(),
        });

        let mut root = div()
            .relative()
            .when(chain.boxes.get() > 0, |d| d.size_full())
            // XAML's default size, unless something around it sets another
            .when(window.text_style().font_size == rems(1.).into(), |d| d.text_size(px(14.)));
        root.style().refine(&self.style);
        let mut root = root.child(TextView { chain: chain.clone(), index: 0 });
        let Some(state) = state else { return root.into_any_element() };

        // the links' tab stops; the text draws their focus
        for (link, on_click) in state.read(cx).link_focus.clone().into_iter().zip(links) {
            root = root.child(div().absolute().size_0().track_focus(&link).on_key_down(move |event, window, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                    on_click(window, cx);
                }
            }));
        }
        let Some(menu) = menu else { return root.into_any_element() };

        let text = {
            let chain = chain.clone();
            move || chain.content.borrow().as_ref().map(|content| content.text.clone()).unwrap_or_default()
        };
        let focus = state.read(cx).focus.clone();
        let root = root.track_focus(&focus).on_key_down({
            let (state, menu, text) = (state.clone(), menu.clone(), text.clone());
            move |event: &KeyDownEvent, window, cx| {
                let modifiers = event.keystroke.modifiers;
                match event.keystroke.key.as_str() {
                    "c" if modifiers.secondary(cx) => copy(&state, &text(), cx),
                    "a" if modifiers.secondary(cx) => state.update(cx, |s, cx| s.select(0..text().len(), cx)),
                    "f10" if modifiers.shift && !state.read(cx).selection().is_empty() => {
                        let at = state.read(cx).boxes.first().map(|(bounds, _)| bounds.origin).unwrap_or_default();
                        flyout::open_at(&menu, at, window, cx);
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }
        });
        // back to the text, whose selection shows only while it has the focus
        if !flyout::is_open(&menu, cx) && flyout::focus_handle(&menu, cx).contains_focused(window, cx) {
            focus.focus(window, cx);
        }
        if !flyout::is_visible(&menu, cx) {
            return root.into_any_element();
        }
        let items = MenuFlyout::new()
            .item(MenuFlyoutItem::new("Copy").icon("\u{E8C8}").accelerator_text("Ctrl+C").on_click({
                let (state, text) = (state.clone(), text.clone());
                move |_, cx| copy(&state, &text(), cx)
            }))
            .item(MenuFlyoutItem::new("Select all").icon("\u{E8B3}").accelerator_text("Ctrl+A").on_click(move |window, cx| {
                state.update(cx, |s, cx| s.select(0..text().len(), cx));
                focus.focus(window, cx);
            }));
        // inside the block, so opening it leaves the layout alone, but in the text style around the block
        let around = window.text_style();
        let mut host = div().absolute().size_0();
        host.style().text = TextStyleRefinement {
            color: Some(around.color),
            font_family: Some(around.font_family),
            font_features: Some(around.font_features),
            font_size: Some(around.font_size),
            line_height: Some(around.line_height),
            font_weight: Some(around.font_weight),
            font_style: Some(around.font_style),
            white_space: Some(around.white_space),
            text_align: Some(around.text_align),
            ..Default::default()
        };
        root.child(host.children(flyout::popup(&owner, items.into(), menu, window, cx))).into_any_element()
    }
}

/// One of the boxes a text is drawn in.
struct TextView {
    chain: Rc<Chain>,
    index: usize,
}

struct Placed {
    layout: Rc<TextLayout>,
    content: Rc<Content>,
    hitbox: Option<Hitbox>,
    pen: Pen,
}

impl Element for TextView {
    type RequestLayoutState = ();
    type PrepaintState = Option<Placed>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        if let Some(source) = self.chain.source.take() {
            *self.chain.content.borrow_mut() = Some(Rc::new(Content::resolve(source, window, cx)));
        }
        let mut style = Style::default();
        if self.chain.boxes.get() > 0 {
            // the boxes share the text by their heights, so those can't come from it
            style.size = size(relative(1.).into(), relative(1.).into());
            return (window.request_layout(style, [], cx), ());
        }
        let content = self.chain.content.borrow().clone();
        let id = window.request_measured_layout(style, move |known, available, window, _| {
            let Some(content) = &content else { return Size::default() };
            let width = known.width.or(match available.width {
                AvailableSpace::Definite(width) => Some(width),
                AvailableSpace::MinContent => Some(px(0.)),
                AvailableSpace::MaxContent => None,
            });
            let natural = content.layout(0, width, None, window).size;
            // WinUI's layout rounds text up to whole pixels
            let ceil = |v: Pixels| px((v.as_f32() * window.scale_factor() - 0.01).ceil() / window.scale_factor());
            size(known.width.unwrap_or(ceil(natural.width)), known.height.unwrap_or(ceil(natural.height)))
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
    ) -> Option<Placed> {
        let content = self.chain.content.borrow().clone()?;
        let mut ends = self.chain.ends.borrow_mut();
        let start = self.index.checked_sub(1).map_or(0, |before| ends.get(before).copied().unwrap_or(content.text.len()));
        let layout = if self.index > 0 && start == content.text.len() {
            TextLayout { lines: Vec::new(), size: Size::default(), end: start }
        } else {
            let height = (self.chain.boxes.get() > 0).then_some(bounds.size.height);
            content.layout(start, Some(bounds.size.width), height, window)
        };
        ends.truncate(self.index);
        ends.push(layout.end);
        let layout = Rc::new(layout);
        let hitbox = content.state.as_ref().map(|state| {
            state.update(cx, |s, _| {
                s.boxes.truncate(self.index);
                s.boxes.push((bounds, layout.clone()));
            });
            window.insert_hitbox(bounds, HitboxBehavior::Normal)
        });
        Some(Placed { layout, content, hitbox, pen: Pen::new() })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        placed: &mut Option<Placed>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(Placed { layout, content, hitbox, pen }) = placed.take() else { return };
        let mask = (layout.size.width > bounds.size.width + px(0.5) && content.wrapping == TextWrapping::NoWrap)
            .then(|| pen.mask(bounds));
        window.with_content_mask(mask, |window| {
            let visible = window.content_mask().bounds;
            for line in &layout.lines {
                let origin = bounds.origin + point(line.shift, line.top);
                if pen.at(origin).y > visible.bottom() || pen.at(origin).y + line.height * pen.scale() < visible.top() {
                    continue;
                }
                paint_line(line, origin, &content, pen, window, cx);
            }
        });
        if let (Some(state), Some(hitbox)) = (&content.state, hitbox) {
            self.listen(state.clone(), content.clone(), layout, bounds, hitbox, window, cx);
        }
    }
}

fn paint_line(line: &Line, origin: Point<Pixels>, content: &Content, pen: Pen, window: &mut Window, cx: &mut App) {
    let highlight_of = |b: &CharBox| content.highlights.iter().rposition(|(range, ..)| range.contains(&b.start));
    let highlights: Vec<Option<usize>> =
        if content.highlights.is_empty() { Vec::new() } else { line.boxes.iter().map(highlight_of).collect() };
    let mut i = 0;
    while i < highlights.len() {
        let run = highlights[i..].iter().take_while(|h| **h == highlights[i]).count();
        if let Some(h) = highlights[i] {
            let (left, right) = (line.boxes[i].left, line.boxes[i + run - 1].right);
            let bounds = Bounds::new(origin + point(left, px(0.)), size(right - left, line.height));
            pen.quad(fill(bounds, content.highlights[h].2), window);
        }
        i += run;
    }
    let foreground = |b: usize| highlights.get(b).copied().flatten().and_then(|h| content.highlights[h].1);

    let baseline = origin + point(px(0.), line.ascent);
    let glyphs = line.glyphs.iter().map(|glyph| zoom_text::Glyph {
        font: glyph.font,
        id: glyph.id,
        at: baseline + glyph.at,
        size: glyph.size,
        color: foreground(glyph.char_box).unwrap_or(glyph.color),
        emoji: glyph.emoji,
    });
    let width = line.boxes.last().map_or(px(0.), |b| b.right);
    pen.glyphs(glyphs.collect(), Bounds::new(origin, size(width, line.height)), window, cx);
    for decoration in &line.decorations {
        let boxes = &line.boxes[decoration.boxes.clone()];
        let (Some(first), Some(last)) = (boxes.first(), boxes.last()) else { continue };
        let left = baseline + point(first.left, px(0.));
        let long = (last.right - first.left) * pen.scale();
        let color = foreground(decoration.boxes.start).unwrap_or(decoration.color);
        if let Some(underline) = decoration.underline {
            let style = UnderlineStyle { color: Some(underline.color.unwrap_or(color)), thickness: underline.thickness * pen.scale(), ..underline };
            window.paint_underline(pen.at(left + point(px(0.), decoration.size * UNDERLINE_OFFSET)), long, &style);
        }
        if let Some(strikethrough) = decoration.strikethrough {
            let style = StrikethroughStyle { color: Some(strikethrough.color.unwrap_or(color)), ..strikethrough };
            window.paint_strikethrough(pen.at(left - point(px(0.), decoration.size * STRIKETHROUGH_OFFSET)), long, &style);
        }
        if let (Some(link), Some(state)) = (decoration.link, &content.state)
            && window.last_input_was_keyboard()
            && state.read(cx).link_focus.get(link).is_some_and(|focus| focus.is_focused(window))
        {
            let theme = cx.winui();
            let bounds = Bounds::new(origin + point(first.left, px(0.)), size(last.right - first.left, line.height));
            let (outer, inner) =
                (theme.color(keys::SYSTEM_CONTROL_FOCUS_VISUAL_PRIMARY_BRUSH), theme.color(keys::SYSTEM_CONTROL_FOCUS_VISUAL_SECONDARY_BRUSH));
            for (grow, width, color) in [(px(3.), px(2.), outer), (px(1.), px(1.), inner)] {
                let ring = gpui_kit::quad(bounds.dilate(grow), px(3.) + grow, gpui_kit::transparent_black(), width, color, Default::default());
                pen.quad(ring, window);
            }
        }
    }
}

/// How far under the baseline Segoe UI's underline is, and how far over it its
/// strikethrough, for a font size of 1.
const UNDERLINE_OFFSET: f32 = 0.11;
const STRIKETHROUGH_OFFSET: f32 = 0.28;

impl TextView {
    #[allow(clippy::too_many_arguments)]
    fn listen(
        &self,
        state: Entity<TextState>,
        content: Rc<Content>,
        layout: Rc<TextLayout>,
        bounds: Bounds<Pixels>,
        hitbox: Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let selectable = content.selectable;
        if state.read(cx).hovered.is_some() {
            window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
        } else if selectable {
            window.set_cursor_style(CursorStyle::IBeam, &hitbox);
        }

        window.on_mouse_event({
            let (state, hitbox, layout, content) = (state.clone(), hitbox.clone(), layout.clone(), content.clone());
            move |event: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
                    return;
                }
                let at = event.position - bounds.origin;
                if event.button == MouseButton::Left {
                    state.update(cx, |s, cx| {
                        s.pressed = layout.link_at(at);
                        s.hovered = s.pressed.or(s.hovered);
                        cx.notify();
                    });
                }
                // a finger scrolls
                if !selectable || window.last_input_was_touch() {
                    return;
                }
                let focus = state.read(cx).focus.clone();
                let focused = focus.is_focused(window);
                focus.focus(window, cx);
                window.prevent_default();
                if event.button == MouseButton::Right
                    && let Some(menu) = content.menu.as_ref().filter(|_| !state.read(cx).selection().is_empty())
                {
                    flyout::open_at(menu, event.position, window, cx);
                }
                if event.button != MouseButton::Left {
                    return;
                }
                state.update(cx, |s, cx| {
                    let offset = layout.offset_at(at);
                    s.held = None;
                    if event.click_count.is_multiple_of(2) {
                        // the character under the pointer, not the nearest gap
                        let line = layout.lines.iter().rev().find(|line| line.top <= at.y);
                        let under = line.and_then(|line| line.boxes.iter().find(|b| at.x - line.shift < b.right));
                        return s.select(word_at(&content.text, under.map_or(offset, |b| b.start)), cx);
                    }
                    if event.modifiers.shift {
                        s.head = offset;
                    } else if focused && s.selection().contains(&offset) {
                        s.held = Some(offset);
                        return;
                    } else {
                        (s.anchor, s.head) = (offset, offset);
                    }
                    s.dragging = true;
                    cx.notify();
                });
            }
        });

        window.on_mouse_event({
            let (state, first) = (state.clone(), self.index == 0);
            move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                let s = state.read(cx);
                if first && s.dragging {
                    let head = s.offset_at(event.position);
                    if head != s.head {
                        state.update(cx, |s, cx| {
                            s.head = head;
                            cx.notify();
                        });
                    }
                }
                let over = hitbox.is_hovered(window);
                let hovered = over.then(|| layout.link_at(event.position - bounds.origin)).flatten();
                let s = state.read(cx);
                // a box the pointer isn't over leaves the others' links alone
                if hovered != s.hovered && (over || first && !s.boxes.iter().any(|(b, _)| b.contains(&event.position))) {
                    state.update(cx, |s, cx| {
                        s.hovered = hovered;
                        cx.notify();
                    });
                }
            }
        });

        if self.index > 0 {
            return;
        }
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            let s = state.read(cx);
            if phase != DispatchPhase::Capture || event.button != MouseButton::Left || !(s.dragging || s.held.is_some() || s.pressed.is_some()) {
                return;
            }
            let clicked = state.update(cx, |s, cx| {
                s.dragging = false;
                if let Some(offset) = s.held.take() {
                    (s.anchor, s.head) = (offset, offset);
                }
                cx.notify();
                s.pressed.take().filter(|link| s.hovered == Some(*link) && s.selection().is_empty())
            });
            if let Some(on_click) = clicked.and_then(|link| content.links.get(link)) {
                on_click(window, cx);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines of `text` where every character is 10 wide.
    fn lines(text: &str, width: f32, break_words: bool) -> Vec<&str> {
        let chars: Vec<_> = text.char_indices().map(|(i, _)| (i, px(10.))).collect();
        let starts = break_lines(text, &chars, Some(px(width)), break_words);
        (0..starts.len()).map(|i| &text[starts[i]..starts.get(i + 1).copied().unwrap_or(text.len())]).collect()
    }

    #[test]
    fn lines_break_between_words() {
        assert_eq!(lines("one two three", 70., true), ["one two ", "three"]);
        // the space after a word hangs over the edge
        assert_eq!(lines("one two", 30., true), ["one ", "two"]);
        assert_eq!(lines("well-known", 60., true), ["well-", "known"]);
        assert_eq!(lines("", 60., true), [""]);
    }

    #[test]
    fn long_words_break_only_when_asked() {
        assert_eq!(lines("a wonderful day", 40., true), ["a ", "wond", "erfu", "l ", "day"]);
        assert_eq!(lines("a wonderful day", 40., false), ["a ", "wonderful ", "day"]);
        assert_eq!(lines("wide", 0., true), ["w", "i", "d", "e"]);
    }

    #[test]
    fn ideographs_break_anywhere_but_before_their_punctuation() {
        assert_eq!(lines("日本語。日本", 30., true), ["日本", "語。日", "本"]);
    }

    #[test]
    fn a_double_click_takes_the_word_and_its_spaces() {
        let text = "one two  three, 'four'";
        let word = |at| &text[word_at(text, at)];
        assert_eq!((word(0), word(3), word(5), word(8)), ("one ", "one ", "two  ", "two  "));
        assert_eq!((word(9), word(14), word(text.len())), ("three", ",", ""));
    }
}
