//! WinUI's CalendarView.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use jiff::ToSpan as _;
use jiff::civil::{Date, Weekday};
use web_time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Bounds, DispatchPhase, ElementId, Entity, FocusHandle, FontWeight, HitboxBehavior, Hsla,
    InteractiveElement as _, IntoElement, ParentElement, Pixels, RenderOnce, ScrollEvent, ScrollSource, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled, Window, canvas, px,
};

use crate::ActiveWinUiTheme as _;
use crate::globalization::{Calendar, CalendarIdentifier, today, user_language};
use crate::tokens::keys;
use crate::touch::Pan;
use crate::visual::{Ease, focus_rect, motion_ms};
use crate::zoom::{Div, div};

/// Which days a [`CalendarView`] lets the user select.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CalendarViewSelectionMode {
    None,
    #[default]
    Single,
    Multiple,
}

type DatesHandler = Rc<dyn Fn(&[Date], &mut Window, &mut App)>;

// CalendarViewDayItem style: MinWidth/MinHeight 40 and Margin 1
const DAY_SLOT: f32 = 42.;
const DAY_ITEM: f32 = 40.;
const DAY_PADDING_BOTTOM: f32 = 4.;
// CalendarViewGeneratorHost::GetItemMargin for rounded month and year items
const ITEM_MARGIN: f32 = 9.;
const ITEM_BORDER: f32 = 1.; // CalendarItemBorderThickness
const WEEK: usize = 7;
const COLS: usize = 4; // m_colsInYearDecadeView
const ROWS: usize = 4; // m_rowsInYearDecadeView
const VIEW_MARGIN: f32 = 2.; // the ScrollViewers' and WeekDayNames' margin
// CaptionTextBlockStyle's 16px line in CalendarViewWeekDayPadding and CalendarViewWeekDayMargin
const WEEKDAY_ROW: f32 = 16. + 2. * 12. + 2. * 1.;
// the header button: a 19px line, padding 7 + 8, border 2, margin 6 + 7
const HEADER_BUTTON: f32 = 36.;
const HEADER: f32 = 49.;
// how much lower WinUI's text sits than centred, measured
const TEXT_DROP: f32 = 1.6;
const WEEKDAY_DROP: f32 = 0.8;
const NAV_WIDTH: f32 = 34.; // padding 12 + 12, the 8px glyph, border 2
const PREVIOUS_GLYPH: &str = "\u{eddb}";
const NEXT_GLYPH: &str = "\u{eddc}";

// DisplayModeStates transitions
const OUT_MS: f32 = 150.;
const IN_END_MS: f32 = 500.;
const ZOOMED_OUT: f32 = 0.84;
const ZOOMED_IN: f32 = 1.29;
const SPLINE: Ease = Ease::Bezier([0., 0., 0., 1.]); // ControlFastOutSlowInKeySpline
const HEADER_FADE_MS: u32 = 167;

// the wheel as measured for ScrollViewer (DirectManipulation): a line is 5% of the viewport
const VIEWPORT_PER_LINE: f32 = 0.05;
const WHEEL_MS: u32 = 220;
const WHEEL_EASE: Ease = Ease::Bezier([0.1, 0.3, 0.5, 0.9]);
// DirectManipulation's animated ChangeView, for the previous and next buttons
const NAV_MS: u32 = 300;
const NAV_EASE: Ease = Ease::Bezier([0.1, 0.9, 0.2, 1.]);
const HEAD_START: Duration = Duration::from_millis(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Month,
    Year,
    Decade,
}

/// WinUI's CalendarView: a month of days that scrolls through the months, with
/// year and decade views above it.
#[derive(IntoElement)]
pub struct CalendarView {
    id: ElementId,
    selection_mode: CalendarViewSelectionMode,
    selected: Option<Vec<Date>>,
    on_change: Option<DatesHandler>,
    identifier: CalendarIdentifier,
    language: SharedString,
    min_date: Option<Date>,
    max_date: Option<Date>,
    display_date: Option<Date>,
    first_day_of_week: Weekday,
    weeks: usize,
    group_label: bool,
    out_of_scope: bool,
    today_highlighted: bool,
    disabled: bool,
    borderless: bool,
    corner_radius: Option<Pixels>,
    focus_on_show: bool,
}

impl CalendarView {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            selection_mode: CalendarViewSelectionMode::default(),
            selected: None,
            on_change: None,
            identifier: CalendarIdentifier::default(),
            language: user_language(),
            min_date: None,
            max_date: None,
            display_date: None,
            first_day_of_week: Weekday::Sunday,
            weeks: 6,
            group_label: false,
            out_of_scope: true,
            today_highlighted: true,
            disabled: false,
            borderless: false,
            corner_radius: None,
            focus_on_show: false,
        }
    }

    pub fn selection_mode(mut self, mode: CalendarViewSelectionMode) -> Self {
        self.selection_mode = mode;
        self
    }

    /// The selection. A new value replaces what the user picked.
    pub fn selected_dates(mut self, dates: impl IntoIterator<Item = Date>) -> Self {
        self.selected = Some(dates.into_iter().collect());
        self
    }

    pub fn on_selected_dates_changed(mut self, handler: impl Fn(&[Date], &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    pub fn calendar_identifier(mut self, identifier: CalendarIdentifier) -> Self {
        self.identifier = identifier;
        self
    }

    /// A BCP-47 tag for the month and day names.
    pub fn language(mut self, language: impl Into<SharedString>) -> Self {
        self.language = language.into();
        self
    }

    /// The first day shown; 1 January 100 years ago unless set.
    pub fn min_date(mut self, date: Date) -> Self {
        self.min_date = Some(date);
        self
    }

    /// The last day shown; 31 December 100 years ahead unless set.
    pub fn max_date(mut self, date: Date) -> Self {
        self.max_date = Some(date);
        self
    }

    /// Scrolls to `date` when first shown and whenever the value changes
    /// (WinUI's `SetDisplayDate`).
    pub fn display_date(mut self, date: Date) -> Self {
        self.display_date = Some(date);
        self
    }

    pub fn first_day_of_week(mut self, day: Weekday) -> Self {
        self.first_day_of_week = day;
        self
    }

    /// `NumberOfWeeksInView`, 2 to 8.
    pub fn number_of_weeks_in_view(mut self, weeks: usize) -> Self {
        self.weeks = weeks.clamp(2, 8);
        self
    }

    /// The month's name on its first day, the year's on its first month.
    pub fn group_label_visible(mut self, visible: bool) -> Self {
        self.group_label = visible;
        self
    }

    /// Whether days outside the month in the header are greyed.
    pub fn out_of_scope_enabled(mut self, enabled: bool) -> Self {
        self.out_of_scope = enabled;
        self
    }

    pub fn today_highlighted(mut self, highlighted: bool) -> Self {
        self.today_highlighted = highlighted;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Leaves the border and rounded corners to the host, e.g. a flyout.
    pub fn borderless(mut self, borderless: bool) -> Self {
        self.borderless = borderless;
        self
    }

    /// Takes the keyboard focus when first shown, as in a flyout.
    pub(crate) fn focus_on_show(mut self) -> Self {
        self.focus_on_show = true;
        self
    }

    /// `CornerRadius`; `ControlCornerRadius` unless set.
    pub fn corner_radius(mut self, radius: Pixels) -> Self {
        self.corner_radius = Some(radius);
        self
    }
}

#[derive(Clone, Copy, Default)]
struct Scroll {
    pos: f32,
    glide: Option<(f32, f32, Instant, u32, Ease)>,
}

impl Scroll {
    fn jump(&mut self, to: f32) {
        *self = Self { pos: to, glide: None };
    }

    fn target(&self) -> f32 {
        self.glide.map_or(self.pos, |g| g.1)
    }

    fn glide_to(&mut self, to: f32, ms: u32, ease: Ease, now: Instant) {
        self.glide = Some((self.pos, to, now.checked_sub(HEAD_START).unwrap_or(now), ms, ease));
    }

    /// Moves to where the glide is at `now`.
    fn step(&mut self, now: Instant) {
        let Some((from, to, start, ms, ease)) = self.glide else { return };
        let t = if ms == 0 { 1. } else { (now.saturating_duration_since(start).as_secs_f32() * 1000. / ms as f32).min(1.) };
        self.pos = from + (to - from) * ease.apply(t);
        if t >= 1. {
            self.jump(to);
        }
    }
}

/// What the items are made from: a change starts over.
#[derive(Clone, PartialEq)]
struct Config {
    identifier: CalendarIdentifier,
    language: SharedString,
    min: Date,
    max: Date,
    first_day: Weekday,
    weeks: usize,
    slot: f32,
}

impl Config {
    fn width(&self) -> f32 {
        self.slot * WEEK as f32 + 2. * VIEW_MARGIN
    }
}

struct CalendarState {
    config: Config,
    calendar: Calendar,
    /// The first day of every month, and of every year; built when a view needs them.
    months: Vec<Date>,
    years: Vec<Date>,
    mode: Mode,
    scroll: [Scroll; 3],
    /// `m_lastDisplayedDate`: the date the views keep and keyboard focus is on.
    last_displayed: Date,
    selected: Vec<Date>,
    passed_selected: Option<Vec<Date>>,
    passed_display: Option<Date>,
    /// The view being left, and when.
    transition: Option<(Mode, Instant)>,
    header_fade: Option<Instant>,
    views_focus: FocusHandle,
    button_focus: [FocusHandle; 3],
    was_focused: bool,
    shown: bool,
    pan: Pan,
}

/// `MinDate`/`MaxDate`, or CDependencyProperty's defaults for them: whole
/// Gregorian years, 100 either side of this one.
pub(crate) fn date_range(identifier: CalendarIdentifier, min: Option<Date>, max: Option<Date>) -> (Date, Date) {
    let year = today().year();
    let min = min.unwrap_or_else(|| Date::new(year - 100, 1, 1).unwrap_or(Date::MIN));
    let max = max.unwrap_or_else(|| Date::new(year + 100, 12, 31).unwrap_or(Date::MAX));
    limits(identifier, min, max)
}

/// `min`/`max`, within what Windows' calendar covers.
fn limits(identifier: CalendarIdentifier, min: Date, max: Date) -> (Date, Date) {
    let (low, high) = match identifier {
        CalendarIdentifier::Japanese => (Date::constant(1868, 9, 8), Date::MAX),
        CalendarIdentifier::Taiwan => (Date::constant(1912, 1, 1), Date::MAX),
        CalendarIdentifier::UmAlQura => (Date::constant(1900, 4, 30), Date::constant(2077, 11, 16)),
        _ => (Date::MIN, Date::MAX),
    };
    let min = min.clamp(low, high);
    (min, max.clamp(min, high))
}

impl CalendarState {
    fn new(config: Config, cx: &mut App) -> Self {
        let button = || cx.focus_handle().tab_stop(true);
        let button_focus = [button(), button(), button()];
        let views_focus = button();
        let last_displayed = today().clamp(config.min, config.max);
        let mut state = Self {
            calendar: Calendar::new(config.identifier, config.language.clone()),
            config,
            months: Vec::new(),
            years: Vec::new(),
            mode: Mode::Month,
            scroll: [Scroll::default(); 3],
            last_displayed,
            selected: Vec::new(),
            passed_selected: None,
            passed_display: None,
            transition: None,
            header_fade: None,
            views_focus,
            button_focus,
            was_focused: false,
            shown: false,
            pan: Pan::Free,
        };
        state.bring_into_view(last_displayed);
        state
    }

    fn configure(&mut self, config: Config) {
        if self.config == config {
            return;
        }
        self.calendar = Calendar::new(config.identifier, config.language.clone());
        self.months.clear();
        self.years.clear();
        self.transition = None;
        self.last_displayed = self.last_displayed.clamp(config.min, config.max);
        self.config = config;
        self.bring_into_view(self.last_displayed);
    }

    fn ensure(&mut self, mode: Mode) {
        if mode == Mode::Month {
            return;
        }
        let calendar = &self.calendar;
        if self.months.is_empty() {
            let mut at = calendar.month_start(self.config.min);
            while at <= self.config.max && self.months.len() < 20_000 {
                self.months.push(at);
                let next = calendar.add_days(at, calendar.days_in_month(at).max(1));
                if next <= at {
                    break;
                }
                at = next;
            }
        }
        if mode == Mode::Decade && self.years.is_empty() {
            let mut last = None;
            for &month in &self.months {
                let f = calendar.fields(month);
                if last != Some((f.era, f.year)) {
                    self.years.push(month);
                    last = Some((f.era, f.year));
                }
            }
        }
    }

    fn items(&self, mode: Mode) -> &[Date] {
        match mode {
            Mode::Year => &self.months,
            _ => &self.years,
        }
    }

    fn len(&self, mode: Mode) -> usize {
        match mode {
            Mode::Month => (self.config.max - self.config.min).get_days() as usize + 1,
            _ => self.items(mode).len().max(1),
        }
    }

    fn date_at(&self, mode: Mode, index: usize) -> Date {
        let index = index.min(self.len(mode) - 1);
        match mode {
            Mode::Month => self.config.min.saturating_add((index as i32).days()),
            _ => self.items(mode).get(index).copied().unwrap_or(self.config.min),
        }
    }

    fn index_of(&self, mode: Mode, date: Date) -> usize {
        match mode {
            Mode::Month => ((date.clamp(self.config.min, self.config.max) - self.config.min).get_days()).max(0) as usize,
            _ => self.items(mode).partition_point(|d| *d <= date).saturating_sub(1),
        }
    }

    /// The column the first item sits in.
    fn lead(&self, mode: Mode) -> usize {
        match mode {
            Mode::Month => {
                let day = |d: Weekday| d.to_sunday_zero_offset() as usize;
                (day(self.config.min.weekday()) + WEEK - day(self.config.first_day)) % WEEK
            }
            _ => 0,
        }
    }

    fn cols(mode: Mode) -> usize {
        if mode == Mode::Month { WEEK } else { COLS }
    }

    /// The scroll viewer's height.
    fn viewport(&self, mode: Mode) -> f32 {
        let month = self.config.weeks as f32 * self.config.slot;
        if mode == Mode::Month { month } else { WEEKDAY_ROW + VIEW_MARGIN + month }
    }

    fn row_height(&self, mode: Mode) -> f32 {
        if mode == Mode::Month { self.config.slot } else { self.viewport(mode) / ROWS as f32 }
    }

    fn max_offset(&self, mode: Mode) -> f32 {
        let rows = (self.lead(mode) + self.len(mode)).div_ceil(Self::cols(mode));
        (rows as f32 * self.row_height(mode) - self.viewport(mode)).max(0.)
    }

    fn offset_of(&self, mode: Mode, index: usize) -> f32 {
        let row = (index + self.lead(mode)) / Self::cols(mode);
        (row as f32 * self.row_height(mode)).min(self.max_offset(mode))
    }

    /// The first and last item even partly in view.
    fn visible(&self, mode: Mode, pos: f32) -> (usize, usize) {
        let (h, cols, lead) = (self.row_height(mode), Self::cols(mode), self.lead(mode));
        let first = ((pos + 0.5) / h).floor() as usize * cols;
        let end = ((pos + self.viewport(mode) - 0.5) / h).ceil() as usize * cols;
        let last = end.saturating_sub(lead + 1).min(self.len(mode) - 1);
        (first.saturating_sub(lead).min(last), last)
    }

    fn same_scope(&self, mode: Mode, a: usize, b: usize) -> bool {
        let (a, b) = (self.calendar.fields(self.date_at(mode, a)), self.calendar.fields(self.date_at(mode, b)));
        a.era == b.era
            && match mode {
                Mode::Month => a.year == b.year && a.month == b.month,
                Mode::Year => a.year == b.year,
                Mode::Decade => a.year / 10 == b.year / 10,
            }
    }

    /// The first and last item of the month, year or decade `index` is in.
    fn scope(&self, mode: Mode, index: usize) -> (usize, usize) {
        let (mut first, mut last) = (index, index);
        if mode == Mode::Month {
            let date = self.date_at(mode, index);
            let start = self.calendar.month_start(date);
            let end = self.calendar.add_days(start, self.calendar.days_in_month(date) - 1);
            return (self.index_of(mode, start), self.index_of(mode, end));
        }
        while first > 0 && self.same_scope(mode, first - 1, index) {
            first -= 1;
        }
        while last + 1 < self.len(mode) && self.same_scope(mode, last + 1, index) {
            last += 1;
        }
        (first, last)
    }

    /// The scope the header names (`CalendarViewGeneratorHost::UpdateScope`):
    /// of the first two in view, the one more of which shows.
    fn current_scope(&self, mode: Mode) -> (usize, usize) {
        let (first, last) = self.visible(mode, self.scroll[mode as usize].pos);
        let one = self.scope(mode, first);
        if one.1 >= last || one.1 + 1 >= self.len(mode) {
            return one;
        }
        let two = self.scope(mode, one.1 + 1);
        let share = |seen: usize, (a, b): (usize, usize)| seen as f32 / (b - a + 1) as f32;
        if share(one.1 - first + 1, one) < share(last.min(two.1) - two.0 + 1, two) { two } else { one }
    }

    fn full_scope(&self, mode: Mode) -> bool {
        match mode {
            Mode::Month => (self.config.weeks - 1) * WEEK + 1 >= 31,
            // 13 months, or the 10 years of a decade, always fit 4 x 4
            _ => true,
        }
    }

    /// Jumps the current view so `date` shows: its whole month, year or decade
    /// from the top where that fits.
    fn bring_into_view(&mut self, date: Date) {
        let mode = self.mode;
        self.ensure(mode);
        self.last_displayed = date.clamp(self.config.min, self.config.max);
        let mut index = self.index_of(mode, self.last_displayed);
        if self.full_scope(mode) {
            index = self.scope(mode, index).0;
        }
        let to = self.offset_of(mode, index);
        self.scroll[mode as usize].jump(to);
    }

    /// `CopyDate`: takes from `item` only what a view of `mode` distinguishes.
    fn copy(&self, mode: Mode, item: Date, into: Date) -> Date {
        let c = &self.calendar;
        let day = c.fields(into).day;
        let on_day = |month: Date| c.add_days(month, day.min(c.days_in_month(month)) - 1);
        match mode {
            Mode::Month => item,
            Mode::Year => on_day(c.month_start(item)),
            Mode::Decade => {
                let start = c.year_start(item);
                let month = (c.fields(into).month - 1).min(c.months_in_year(start) - 1);
                on_day(c.add_months(start, month))
            }
        }
        .clamp(self.config.min, self.config.max)
    }

    fn set_mode(&mut self, mode: Mode, now: Instant) {
        if mode == self.mode {
            return;
        }
        let old = self.mode;
        let (first, last) = self.visible(old, self.scroll[old as usize].pos);
        let kept = self.index_of(old, self.last_displayed);
        if kept < first || kept > last {
            let in_scope = self.current_scope(old).0.max(first);
            self.last_displayed = self.copy(old, self.date_at(old, in_scope), self.last_displayed);
        }
        self.mode = mode;
        self.bring_into_view(self.last_displayed);
        self.transition = Some((old, now));
        self.header_fade = Some(now);
    }

    /// The previous and next buttons: to the neighbouring month, year or decade,
    /// or by a page where the view can't hold one.
    fn navigate(&mut self, forward: bool, ms: u32, now: Instant) {
        let mode = self.mode;
        let first = self.visible(mode, self.scroll[mode as usize].pos).0;
        let scope = self.current_scope(mode);
        let target = if !self.full_scope(mode) {
            let page = Self::cols(mode) * self.config.weeks;
            if forward { first + page } else { first.saturating_sub(page) }
        } else if forward {
            scope.1 + 1
        } else if scope.0 >= first {
            self.scope(mode, scope.0.saturating_sub(1)).0
        } else {
            scope.0
        };
        let to = self.offset_of(mode, target.min(self.len(mode) - 1));
        self.scroll[mode as usize].glide_to(to, ms, NAV_EASE, now);
    }

    /// `OnSelectDayItem`; true when the selection changed.
    fn select(&mut self, date: Date, mode: CalendarViewSelectionMode) -> bool {
        if mode == CalendarViewSelectionMode::None {
            return false;
        }
        if let Some(at) = self.selected.iter().position(|d| *d == date) {
            self.selected.remove(at);
        } else {
            if mode == CalendarViewSelectionMode::Single {
                self.selected.clear();
            }
            self.selected.push(date);
        }
        true
    }

    /// `OnSelectionModeChanged`; true when the selection had to shrink.
    fn limit_selection(&mut self, mode: CalendarViewSelectionMode) -> bool {
        let keep = match mode {
            CalendarViewSelectionMode::None => 0,
            CalendarViewSelectionMode::Single => 1,
            CalendarViewSelectionMode::Multiple => return false,
        };
        let changed = self.selected.len() > keep;
        self.selected.truncate(keep);
        changed
    }

    /// An item clicked, or Enter/Space on it; true when the selection changed.
    fn activate(&mut self, date: Date, selection: CalendarViewSelectionMode, now: Instant) -> bool {
        match self.mode {
            Mode::Month => {
                self.last_displayed = date;
                self.select(date, selection)
            }
            mode => {
                self.last_displayed = self.copy(mode, date, self.last_displayed);
                self.set_mode(if mode == Mode::Year { Mode::Month } else { Mode::Year }, now);
                false
            }
        }
    }

    /// Arrows, Home/End and PageUp/PageDown (`OnKeyboardNavigation`).
    fn move_focus(&mut self, key: &str, right_to_left: bool) -> bool {
        let mode = self.mode;
        let index = self.index_of(mode, self.last_displayed);
        let cols = Self::cols(mode) as isize;
        let side = if right_to_left { -1 } else { 1 };
        let step = |by: isize| index.checked_add_signed(by).filter(|i| *i < self.len(mode)).unwrap_or(index);
        let c = &self.calendar;
        let date = match key {
            "left" => self.date_at(mode, step(-side)),
            "right" => self.date_at(mode, step(side)),
            "up" => self.date_at(mode, step(-cols)),
            "down" => self.date_at(mode, step(cols)),
            "home" => self.date_at(mode, self.current_scope(mode).0),
            "end" => self.date_at(mode, self.current_scope(mode).1),
            "pageup" | "pagedown" => {
                let by = if key == "pageup" { -1 } else { 1 };
                match mode {
                    Mode::Month => c.add_months(self.last_displayed, by),
                    Mode::Year => c.add_years(self.last_displayed, by),
                    Mode::Decade => c.add_years(self.last_displayed, by * 10),
                }
            }
            _ => return false,
        };
        let new = self.index_of(mode, date);
        if new != index {
            let date = self.copy(mode, self.date_at(mode, new), self.last_displayed);
            self.bring_into_view(date);
        }
        true
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Pointer {
    Rest,
    Over,
    Pressed,
}

/// What a day, month or year looks like.
#[derive(Clone, Copy, Default)]
struct Item {
    today: bool,
    selected: bool,
    out_of_scope: bool,
}

#[derive(Clone, Copy)]
struct Paint {
    fill: Hsla,
    border: Option<Hsla>,
    text: Hsla,
}

/// `CCalendarViewBaseItemChrome`'s brushes (`GetItemBackgroundBrush`,
/// `GetItemBorderBrush`, `GetTextBlockForeground`).
fn paint(item: Item, pointer: Pointer, disabled: bool, cx: &App) -> Paint {
    use Pointer::{Over, Pressed, Rest};
    let t = cx.winui();
    let Item { today, selected, out_of_scope } = item;
    let fill = match (disabled, today, pointer) {
        (true, true, _) => keys::CALENDAR_VIEW_TODAY_DISABLED_BACKGROUND,
        (true, false, _) => keys::CALENDAR_VIEW_CALENDAR_ITEM_DISABLED_BACKGROUND,
        (false, true, Pressed) => keys::CALENDAR_VIEW_TODAY_PRESSED_BACKGROUND,
        (false, true, Over) => keys::CALENDAR_VIEW_TODAY_HOVER_BACKGROUND,
        (false, true, Rest) => keys::CALENDAR_VIEW_TODAY_BACKGROUND,
        (false, false, Pressed) => keys::CALENDAR_VIEW_CALENDAR_ITEM_PRESSED_BACKGROUND,
        (false, false, Over) => keys::CALENDAR_VIEW_CALENDAR_ITEM_HOVER_BACKGROUND,
        (false, false, Rest) if out_of_scope => keys::CALENDAR_VIEW_OUT_OF_SCOPE_BACKGROUND,
        (false, false, Rest) => keys::CALENDAR_VIEW_CALENDAR_ITEM_BACKGROUND,
    };
    let border = if today {
        disabled.then_some(keys::CALENDAR_VIEW_SELECTED_DISABLED_BORDER_BRUSH)
    } else {
        Some(match (selected, pointer) {
            (true, _) if disabled => keys::CALENDAR_VIEW_SELECTED_DISABLED_BORDER_BRUSH,
            (true, Pressed) => keys::CALENDAR_VIEW_SELECTED_PRESSED_BORDER_BRUSH,
            (true, Over) => keys::CALENDAR_VIEW_SELECTED_HOVER_BORDER_BRUSH,
            (true, Rest) => keys::CALENDAR_VIEW_SELECTED_BORDER_BRUSH,
            (false, Pressed) => keys::CALENDAR_VIEW_PRESSED_BORDER_BRUSH,
            (false, Over) => keys::CALENDAR_VIEW_HOVER_BORDER_BRUSH,
            (false, Rest) => keys::CALENDAR_VIEW_CALENDAR_ITEM_BORDER_BRUSH,
        })
    };
    let text = if disabled {
        if today {
            keys::CALENDAR_VIEW_TODAY_FOREGROUND
        } else if selected {
            keys::CALENDAR_VIEW_SELECTED_DISABLED_FOREGROUND
        } else {
            keys::CALENDAR_VIEW_DISABLED_FOREGROUND
        }
    } else if today {
        keys::CALENDAR_VIEW_TODAY_FOREGROUND
    } else {
        match (selected, pointer) {
            (true, Pressed) => keys::CALENDAR_VIEW_SELECTED_PRESSED_FOREGROUND,
            (true, Over) => keys::CALENDAR_VIEW_SELECTED_HOVER_FOREGROUND,
            (true, Rest) => keys::CALENDAR_VIEW_SELECTED_FOREGROUND,
            (false, Pressed) if out_of_scope => keys::CALENDAR_VIEW_OUT_OF_SCOPE_PRESSED_FOREGROUND,
            (false, Pressed) => keys::CALENDAR_VIEW_PRESSED_FOREGROUND,
            (false, Over) if out_of_scope => keys::CALENDAR_VIEW_OUT_OF_SCOPE_HOVER_FOREGROUND,
            (false, Rest) if out_of_scope => keys::CALENDAR_VIEW_OUT_OF_SCOPE_FOREGROUND,
            _ => keys::CALENDAR_VIEW_CALENDAR_ITEM_FOREGROUND,
        }
    };
    Paint { fill: t.color(fill), border: border.map(|key| t.color(key)), text: t.color(text) }
}

const GROUP: &str = "winui-calendar-item";

/// One round day, month or year, `zoom` times its size, centred in `rect`.
/// Font size and line height of the two texts are unzoomed.
struct Cell {
    rect: [f32; 4],
    zoom: f32,
    item: Item,
    main: SharedString,
    main_font: f32,
    /// The main text's box: its top and bottom insets.
    main_inset: (f32, f32),
    label: Option<(SharedString, f32, f32)>,
}

fn text_row(text: SharedString, [top, bottom, drop]: [f32; 3], size: f32, line: f32) -> Div {
    div()
        .absolute()
        .left_0()
        .right_0()
        .top(px(top + drop))
        .bottom(px(bottom - drop))
        .flex()
        .items_center()
        .justify_center()
        .whitespace_nowrap()
        .text_size(px(size))
        .line_height(px(line))
        .child(text)
}

impl Cell {
    fn build(self, id: ElementId, live: bool, disabled: bool, cx: &App) -> Stateful<Div> {
        let [x, y, w, h] = self.rect;
        let z = self.zoom;
        let rest = paint(self.item, Pointer::Rest, disabled, cx);
        let over = paint(self.item, Pointer::Over, disabled, cx);
        let pressed = paint(self.item, Pointer::Pressed, disabled, cx);
        // an outgoing view and a disabled control take no pointer
        let live = live && !disabled;
        let radius = w.min(h) / 2.;
        let edge = if rest.border.is_some() { ITEM_BORDER } else { 0. };
        let clear = gpui_kit::transparent_black();

        // group_active needs an element with an id
        let ring = div()
            .id("ring")
            .absolute()
            .inset_0()
            .rounded(px(radius))
            .when_some(rest.border, |d, color| d.border_1().border_color(color))
            .when(live, |d| {
                d.group_hover(GROUP, |s| s.border_color(over.border.unwrap_or(clear)))
                    .group_active(GROUP, |s| s.border_color(pressed.border.unwrap_or(clear)))
            });
        let fill = div()
            .id("fill")
            .absolute()
            .top(px(edge))
            .left(px(edge))
            .right(px(edge))
            .bottom(px(edge))
            .rounded(px(radius - edge))
            .bg(rest.fill)
            .when(live, |d| d.group_hover(GROUP, |s| s.bg(over.fill)).group_active(GROUP, |s| s.bg(pressed.fill)));
        // Today + Selected: a second ring inside
        let inner = (self.item.today && self.item.selected).then(|| {
            div()
                .absolute()
                .top(px(ITEM_BORDER))
                .left(px(ITEM_BORDER))
                .right(px(ITEM_BORDER))
                .bottom(px(ITEM_BORDER))
                .rounded(px(radius - ITEM_BORDER))
                .border_1()
                .border_color(cx.winui().color(keys::CALENDAR_VIEW_TODAY_SELECTED_INNER_BORDER_BRUSH))
        });
        let (top, bottom) = self.main_inset;
        let texts = div()
            .id("texts")
            .absolute()
            .inset_0()
            .text_color(rest.text)
            .when(live, |d| d.group_hover(GROUP, |s| s.text_color(over.text)).group_active(GROUP, |s| s.text_color(pressed.text)))
            .child(text_row(self.main, [top * z, bottom * z, TEXT_DROP * z], self.main_font * z, 19. * z))
            .children(self.label.map(|(text, label_top, size)| {
                // TextBlock's line for the 8px label
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(label_top * z))
                    .flex()
                    .justify_center()
                    .whitespace_nowrap()
                    .text_size(px(size * z))
                    .line_height(px(11. * z))
                    .child(text)
            }));
        div()
            .id(id)
            .group(GROUP)
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .h(px(h))
            .child(ring)
            .child(fill)
            .children(inner)
            .child(texts)
    }
}

/// Everything a frame's views are drawn from.
struct Frame<'a> {
    view: &'a CalendarView,
    state: &'a Entity<CalendarState>,
    today: Date,
    height: f32,
}

impl Frame<'_> {
    /// One view, `zoom`ed about the middle of the views.
    fn layer(&self, mode: Mode, zoom: f32, opacity: f32, live: bool, cx: &App) -> Div {
        let t = cx.winui();
        let s = self.state.read(cx);
        let calendar = &s.calendar;
        let view_width = s.config.width();
        let centre = (view_width / 2., self.height / 2.);
        let map = |x: f32, y: f32| (centre.0 + (x - centre.0) * zoom, centre.1 + (y - centre.1) * zoom);
        let right_to_left = calendar.right_to_left();
        let cols = CalendarState::cols(mode);
        let width = view_width - 2. * VIEW_MARGIN;
        let cell_w = width / cols as f32;
        let column = |col: usize| if right_to_left { cols - 1 - col } else { col } as f32 * cell_w;
        let mut layer = div().absolute().inset_0().opacity(opacity);

        let top = if mode == Mode::Month {
            let (x, y) = map(VIEW_MARGIN, VIEW_MARGIN);
            let color = t.color(if self.view.disabled {
                keys::CALENDAR_VIEW_WEEK_DAY_FOREGROUND_DISABLED
            } else {
                keys::CALENDAR_VIEW_CALENDAR_ITEM_FOREGROUND
            });
            let names = (0..WEEK).map(|i| {
                let day = s.config.first_day.wrapping_add(i as i64);
                text_row(calendar.weekday_short_text(day), [0., 0., WEEKDAY_DROP * zoom], 12. * zoom, 16. * zoom)
                    .left(px(column(i) * zoom))
                    .w(px(cell_w * zoom))
                    .font_weight(FontWeight::SEMIBOLD)
            });
            layer = layer.child(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(width * zoom))
                    .h(px(WEEKDAY_ROW * zoom))
                    .bg(t.color(keys::CALENDAR_VIEW_BACKGROUND))
                    .text_color(color)
                    .children(names),
            );
            VIEW_MARGIN + WEEKDAY_ROW + VIEW_MARGIN
        } else {
            VIEW_MARGIN
        };

        let scroll = s.scroll[mode as usize];
        let viewport = s.viewport(mode);
        let (x, y) = map(VIEW_MARGIN, top);
        let mut port = div().absolute().left(px(x)).top(px(y)).w(px(width * zoom)).h(px(viewport * zoom)).overflow_hidden();

        let (row_h, lead) = (s.row_height(mode), s.lead(mode));
        let first_row = ((scroll.pos / row_h).floor() as usize).saturating_sub(1);
        let end_row = ((scroll.pos + viewport) / row_h).ceil() as usize + 1;
        let from = (first_row * cols).saturating_sub(lead);
        let to = (end_row * cols).saturating_sub(lead).min(s.len(mode));
        let (scope_first, scope_last) = s.current_scope(mode);
        // everything counts as in scope while the view scrolls
        let greys = self.view.out_of_scope && scroll.glide.is_none();
        let item_of = |date: Date| match mode {
            Mode::Month => date,
            _ => s.date_at(mode, s.index_of(mode, date)),
        };
        let today = item_of(self.today);

        for index in from..to {
            let date = s.date_at(mode, index);
            let slot = index + lead;
            let slot_x = column(slot % cols);
            let slot_y = (slot / cols) as f32 * row_h - scroll.pos;
            let item = Item {
                today: self.view.today_highlighted && date == today,
                selected: mode == Mode::Month && s.selected.contains(&date),
                out_of_scope: greys && (index < scope_first || index > scope_last),
            };
            let group = self.view.group_label;
            let (w, h, main, label) = match mode {
                Mode::Month => {
                    let label = (group && calendar.month_start(date) == date)
                        // FirstOfMonthLabelMargin below the border
                        .then(|| (calendar.month_short_text(date), ITEM_BORDER + 2., 8.));
                    (DAY_ITEM, DAY_ITEM, calendar.day_text(date), label)
                }
                _ => {
                    // the static 9px margins give way until the item is round (CalendarViewBaseItem::OnSizeChanged)
                    let (w, h) = (cell_w - 2. * ITEM_MARGIN, row_h - 2. * ITEM_MARGIN);
                    let side = w.max(h).min(w.min(h) + 2. * (ITEM_MARGIN - 1.));
                    let year = mode == Mode::Year;
                    let text = if year { calendar.month_short_text(date) } else { calendar.year_text(date) };
                    let first_of_year = year && group && (index == 0 || !s.same_scope(mode, index - 1, index));
                    let label = first_of_year.then(|| (calendar.year_text(date), ITEM_BORDER + 9., 8.));
                    (side, side, text, label)
                }
            };
            let day = mode == Mode::Month;
            let cell = Cell {
                rect: [(slot_x + (cell_w - w) / 2.) * zoom, (slot_y + (row_h - h) / 2.) * zoom, w * zoom, h * zoom],
                zoom,
                item,
                main,
                main_font: t.number(if day { keys::CALENDAR_VIEW_DAY_ITEM_FONT_SIZE } else { keys::CALENDAR_VIEW_MONTH_YEAR_ITEM_FONT_SIZE }),
                // DayItemMargin's 3 on top, the item's padding below
                main_inset: if day { (ITEM_BORDER + 3., ITEM_BORDER + DAY_PADDING_BOTTOM) } else { (ITEM_BORDER, ITEM_BORDER) },
                label,
            };
            let name = match mode {
                Mode::Month => "day",
                Mode::Year => "month",
                Mode::Decade => "year",
            };
            let element = cell.build((name, index).into(), live, self.view.disabled, cx);
            let element = element.when(live && !self.view.disabled, |e| {
                let state = self.state.clone();
                let selection = self.view.selection_mode;
                let handler = self.view.on_change.clone();
                e.on_click(move |_, window, cx| {
                    activate(&state, date, selection, &handler, window, cx);
                })
            });
            port = port.child(element);
        }
        layer.child(port)
    }

    /// The keyboard focus rect, over the views so their clip doesn't cut it.
    fn focus(&self, cx: &App) -> Option<Div> {
        let s = self.state.read(cx);
        let mode = s.mode;
        let index = s.index_of(mode, s.last_displayed);
        let (cols, row_h) = (CalendarState::cols(mode), s.row_height(mode));
        let slot = index + s.lead(mode);
        let y = (slot / cols) as f32 * row_h - s.scroll[mode as usize].pos;
        if y < -0.5 || y + row_h > s.viewport(mode) + 0.5 {
            return None;
        }
        let cell_w = (s.config.width() - 2. * VIEW_MARGIN) / cols as f32;
        let col = if s.calendar.right_to_left() { cols - 1 - slot % cols } else { slot % cols };
        let side = if mode == Mode::Month {
            DAY_ITEM
        } else {
            let (w, h) = (cell_w - 2. * ITEM_MARGIN, row_h - 2. * ITEM_MARGIN);
            w.max(h).min(w.min(h) + 2. * (ITEM_MARGIN - 1.))
        };
        let top = if mode == Mode::Month { 2. * VIEW_MARGIN + WEEKDAY_ROW } else { VIEW_MARGIN };
        Some(
            div()
                .absolute()
                .left(px(VIEW_MARGIN + col as f32 * cell_w + (cell_w - side) / 2.))
                .top(px(top + y + (row_h - side) / 2.))
                .size(px(side))
                // FocusVisualMargin -3
                .child(focus_rect([px(3.); 4], px(side / 2. + 3.), cx)),
        )
    }
}

fn changed(state: &Entity<CalendarState>, handler: &Option<DatesHandler>, window: &mut Window, cx: &mut App) {
    let dates = state.read(cx).selected.clone();
    if let Some(handler) = handler {
        handler(&dates, window, cx);
    }
}

fn activate(
    state: &Entity<CalendarState>,
    date: Date,
    selection: CalendarViewSelectionMode,
    handler: &Option<DatesHandler>,
    window: &mut Window,
    cx: &mut App,
) {
    let selected = state.update(cx, |s, cx| {
        cx.notify();
        s.activate(date, selection, Instant::now())
    });
    if selected {
        changed(state, handler, window, cx);
    }
}

/// The header button and the previous and next buttons.
struct NavButton {
    name: &'static str,
    rect: [f32; 2],
    enabled: bool,
}

impl NavButton {
    fn build(&self, focus: &FocusHandle, header: bool, window: &Window, cx: &App) -> Stateful<Div> {
        let t = cx.winui();
        let [x, width] = self.rect;
        let radius = t.radius(keys::CONTROL_CORNER_RADIUS);
        // the previous and next buttons only set a foreground when hovered, pressed or disabled
        let (rest, over, pressed, disabled) = if header {
            (
                keys::CALENDAR_VIEW_FOREGROUND,
                keys::CALENDAR_VIEW_HEADER_NAVIGATION_BUTTON_FOREGROUND_POINTER_OVER,
                keys::CALENDAR_VIEW_HEADER_NAVIGATION_BUTTON_FOREGROUND_PRESSED,
                keys::CALENDAR_VIEW_HEADER_NAVIGATION_BUTTON_FOREGROUND_DISABLED,
            )
        } else {
            (
                keys::CALENDAR_VIEW_FOREGROUND,
                keys::CALENDAR_VIEW_NAVIGATION_BUTTON_FOREGROUND_POINTER_OVER,
                keys::CALENDAR_VIEW_NAVIGATION_BUTTON_FOREGROUND_PRESSED,
                keys::CALENDAR_VIEW_NAVIGATION_BUTTON_FOREGROUND_DISABLED,
            )
        };
        let (over, pressed) = (t.color(over), t.color(pressed));
        let over_bg = t.color(keys::CALENDAR_VIEW_NAVIGATION_BUTTON_BACKGROUND_POINTER_OVER);
        let pressed_bg = t.color(keys::CALENDAR_VIEW_NAVIGATION_BUTTON_BACKGROUND_PRESSED);
        let focused = self.enabled && focus.is_focused(window) && window.last_input_was_keyboard();
        div()
            .id(self.name)
            .absolute()
            .left(px(x))
            .top(px(6.)) // CalendarViewHeaderNavigationButtonMargin's top
            .w(px(width))
            .h(px(HEADER_BUTTON))
            .rounded(radius)
            .bg(t.color(keys::CALENDAR_VIEW_NAVIGATION_BUTTON_BACKGROUND))
            .flex()
            .items_center()
            .whitespace_nowrap()
            .text_color(t.color(if self.enabled { rest } else { disabled }))
            .when(self.enabled, |d| {
                d.track_focus(focus).hover(|s| s.bg(over_bg).text_color(over)).active(|s| s.bg(pressed_bg).text_color(pressed))
            })
            .when(focused, |d| d.child(focus_rect([px(2.); 4], radius + px(2.), cx)))
    }
}

impl RenderOnce for CalendarView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = Instant::now();
        let today_date = today();
        let (min, max) = date_range(self.identifier, self.min_date, self.max_date);
        let scale = window.scale_factor();
        let config = Config {
            identifier: self.identifier,
            language: self.language.clone(),
            min,
            max,
            first_day: self.first_day_of_week,
            weeks: self.weeks,
            // WinUI rounds an item up to whole device pixels
            slot: (DAY_SLOT * scale).ceil() / scale,
        };
        let view_width = config.width();
        let key = ElementId::NamedChild(Arc::new(self.id.clone()), "winui-calendar".into());
        let state = window.use_keyed_state(key, cx, |_, cx| CalendarState::new(config.clone(), cx));
        let trimmed = state.update(cx, |s, _| {
            s.configure(config);
            if self.display_date != s.passed_display {
                s.passed_display = self.display_date;
                if let Some(date) = self.display_date {
                    s.bring_into_view(date);
                }
            }
            if self.selected != s.passed_selected {
                s.passed_selected = self.selected.clone();
                if let Some(dates) = &self.selected {
                    s.selected = dates.clone();
                }
            }
            s.limit_selection(self.selection_mode)
        });
        if trimmed {
            let (state, handler) = (state.clone(), self.on_change.clone());
            window.defer(cx, move |window, cx| changed(&state, &handler, window, cx));
        }

        if self.focus_on_show && !state.read(cx).shown {
            let focus = state.read(cx).views_focus.clone();
            state.update(cx, |s, _| s.shown = true);
            window.defer(cx, move |window, cx| window.focus(&focus, cx));
        }

        // a Tab into the views scrolls the focused date into sight
        let focused = state.read(cx).views_focus.is_focused(window);
        let keyboard = focused && window.last_input_was_keyboard();
        state.update(cx, |s, _| {
            if keyboard && !s.was_focused {
                let (first, last) = s.visible(s.mode, s.scroll[s.mode as usize].pos);
                let index = s.index_of(s.mode, s.last_displayed);
                if index < first || index > last {
                    s.bring_into_view(s.last_displayed);
                }
            }
            s.was_focused = focused;
        });

        let fade_ms = motion_ms(HEADER_FADE_MS, cx) as f32;
        let zoom_ms = motion_ms(IN_END_MS as u32, cx) as f32;
        let since = |at: Instant| now.saturating_duration_since(at).as_secs_f32() * 1000.;
        let animating = state.update(cx, |s, _| {
            s.scroll.iter_mut().for_each(|scroll| scroll.step(now));
            if s.transition.is_some_and(|(_, at)| since(at) >= zoom_ms) {
                s.transition = None;
            }
            if s.header_fade.is_some_and(|at| since(at) >= fade_ms) {
                s.header_fade = None;
            }
            s.transition.is_some() || s.header_fade.is_some() || s.scroll.iter().any(|x| x.glide.is_some())
        });
        if animating {
            window.request_animation_frame();
        }

        let t = cx.winui();
        let radius = self.corner_radius.unwrap_or_else(|| t.radius(keys::CONTROL_CORNER_RADIUS));
        let background = t.color(keys::CALENDAR_VIEW_BACKGROUND);
        let border = t.color(keys::CALENDAR_VIEW_BORDER_BRUSH);
        let symbol_font = t.symbol_font();
        let header_size = t.number(keys::CALENDAR_VIEW_HEADER_NAVIGATION_BUTTON_FONT_SIZE);
        let glyph_size = t.number(keys::CALENDAR_VIEW_NAVIGATION_BUTTON_FONT_SIZE);

        let (mode, header, before, after, header_opacity, buttons_focus, views_focus, height) = {
            let s = state.read(cx);
            let calendar = &s.calendar;
            let (first, last) = s.current_scope(s.mode);
            let (a, b) = (s.date_at(s.mode, first), s.date_at(s.mode, last));
            let header: SharedString = match s.mode {
                Mode::Month => calendar.format("month year", a),
                Mode::Year => calendar.format("year", b),
                Mode::Decade => format!("{} - {}", calendar.year_text(a), calendar.year_text(b)).into(),
            };
            let (first, last) = s.visible(s.mode, s.scroll[s.mode as usize].pos);
            let opacity = s.header_fade.map_or(1., |at| (since(at) / fade_ms.max(1.)).min(1.));
            let height = WEEKDAY_ROW + VIEW_MARGIN + s.viewport(Mode::Month) + 2. * VIEW_MARGIN;
            (s.mode, header, first > 0, last + 1 < s.len(s.mode), opacity, s.button_focus.clone(), s.views_focus.clone(), height)
        };

        // the columns: the header fills what the buttons and their margins (3,34,3 and 3,34,7) leave
        let next_x = view_width - 7. - NAV_WIDTH;
        let previous_x = next_x - 3. - 3. - NAV_WIDTH;
        let header_button = NavButton {
            name: "header",
            rect: [7., previous_x - 3. - 3. - 7.],
            enabled: !self.disabled && mode != Mode::Decade,
        };
        let header_button = header_button
            .build(&buttons_focus[0], true, window, cx)
            // border and CalendarViewHeaderNavigationButtonPadding
            .pl(px(9.))
            .pr(px(9.))
            .pb(px(1.))
            .text_size(px(header_size))
            .line_height(px(19.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(div().relative().top(px(TEXT_DROP)).opacity(header_opacity).child(header))
            .when(header_button.enabled, |d| {
                let state = state.clone();
                d.on_click(move |_, _, cx| {
                    state.update(cx, |s, cx| {
                        let up = if s.mode == Mode::Month { Mode::Year } else { Mode::Decade };
                        s.set_mode(up, Instant::now());
                        cx.notify();
                    })
                })
            });
        let nav_ms = motion_ms(NAV_MS, cx);
        let nav = |name, x, enabled: bool, glyph: &'static str, forward: bool, focus: &FocusHandle, window: &Window, cx: &App| {
            let button = NavButton { name, rect: [x, NAV_WIDTH], enabled };
            let state = state.clone();
            button
                .build(focus, false, window, cx)
                .justify_center()
                .font_family(symbol_font.clone())
                .text_size(px(glyph_size))
                .line_height(px(glyph_size))
                .child(div().relative().top(px(TEXT_DROP)).child(glyph))
                .when(enabled, |d| {
                    d.on_click(move |_, _, cx| {
                        state.update(cx, |s, cx| {
                            s.navigate(forward, nav_ms, Instant::now());
                            cx.notify();
                        })
                    })
                })
        };
        let previous = nav("previous", previous_x, before && !self.disabled, PREVIOUS_GLYPH, false, &buttons_focus[1], window, cx);
        let next = nav("next", next_x, after && !self.disabled, NEXT_GLYPH, true, &buttons_focus[2], window, cx);

        let frame = Frame { view: &self, state: &state, today: today_date, height };
        let transition = state.read(cx).transition;
        let mut views = div()
            .id("views")
            .relative()
            .w(px(view_width))
            .h(px(height))
            .overflow_hidden()
            .when(!self.disabled, |d| d.track_focus(&views_focus));
        match transition {
            Some((old, at)) => {
                let ms = since(at) * IN_END_MS / zoom_ms.max(1.);
                let out = SPLINE.apply((ms / OUT_MS).min(1.));
                let incoming = SPLINE.apply(((ms - OUT_MS) / (IN_END_MS - OUT_MS)).clamp(0., 1.));
                // going up the old view shrinks and the new one comes down from a larger size
                let (to, from) = if (mode as usize) > (old as usize) { (ZOOMED_OUT, ZOOMED_IN) } else { (ZOOMED_IN, ZOOMED_OUT) };
                if out < 1. && ms < OUT_MS {
                    views = views.child(frame.layer(old, 1. + (to - 1.) * out, 1. - out, false, cx));
                }
                if ms >= OUT_MS {
                    views = views.child(frame.layer(mode, from + (1. - from) * incoming, incoming, true, cx));
                }
            }
            None => views = views.child(frame.layer(mode, 1., 1., true, cx)),
        }
        if focused && window.last_input_was_keyboard() && transition.is_none() {
            views = views.children(frame.focus(cx));
        }

        if !self.disabled {
            views = views.child(wheel(state.clone(), motion_ms(WHEEL_MS, cx))).on_key_down({
                let state = state.clone();
                let selection = self.selection_mode;
                let handler = self.on_change.clone();
                move |event, window, cx| {
                    let key = event.keystroke.key.as_str();
                    let modifiers = event.keystroke.modifiers;
                    if modifiers.control && !modifiers.alt && !modifiers.shift {
                        let mode = state.read(cx).mode;
                        let to = match (key, mode) {
                            ("up", Mode::Month) | ("down", Mode::Decade) => Mode::Year,
                            ("up", Mode::Year) => Mode::Decade,
                            ("down", Mode::Year) => Mode::Month,
                            _ => return,
                        };
                        state.update(cx, |s, cx| {
                            s.set_mode(to, Instant::now());
                            cx.notify();
                        });
                    } else if modifiers.modified() {
                        return;
                    } else if key == "enter" || key == "space" {
                        let (date, mode) = {
                            let s = state.read(cx);
                            (s.last_displayed, s.mode)
                        };
                        let date = match mode {
                            Mode::Month => date,
                            _ => {
                                let s = state.read(cx);
                                s.date_at(mode, s.index_of(mode, date))
                            }
                        };
                        activate(&state, date, selection, &handler, window, cx);
                    } else {
                        let used = state.update(cx, |s, cx| {
                            let right_to_left = s.calendar.right_to_left();
                            cx.notify();
                            s.move_focus(key, right_to_left)
                        });
                        if !used {
                            return;
                        }
                    }
                    cx.stop_propagation();
                }
            });
        }

        div()
            .id(self.id.clone())
            .flex_none()
            .flex()
            .flex_col()
            .bg(background)
            .when(!self.borderless, |d| d.rounded(radius).border_1().border_color(border))
            .child(div().relative().w(px(view_width)).h(px(HEADER)).child(header_button).child(previous).child(next))
            .child(div().h(px(1.)).w(px(view_width)).bg(border))
            .child(views)
    }
}

/// Scrolls the current view with the wheel, ahead of the page's ScrollViewer.
fn wheel(state: Entity<CalendarState>, ms: u32) -> impl IntoElement {
    let slot: Rc<RefCell<Option<gpui_kit::Hitbox>>> = Rc::default();
    let painted = slot.clone();
    canvas(
        move |bounds: Bounds<Pixels>, window, _| *slot.borrow_mut() = Some(window.insert_hitbox(bounds, HitboxBehavior::Normal)),
        move |_, _, window, _| {
            let Some(hitbox) = painted.borrow_mut().take() else { return };
            window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                let over = hitbox.is_hovered(window);
                if event.source == ScrollSource::Touch {
                    if phase != DispatchPhase::Bubble || state.update(cx, |s, _| s.pan.follow(event, over, |d| d.y != px(0.))).is_none() {
                        return;
                    }
                    cx.stop_propagation();
                } else if phase != DispatchPhase::Capture || !over || event.modifiers.control {
                    return;
                }
                let delta = event.delta.pixel_delta(px(1.)).y.as_f32();
                if delta == 0. {
                    return;
                }
                state.update(cx, |s, cx| {
                    let mode = s.mode;
                    let (max, viewport) = (s.max_offset(mode), s.viewport(mode));
                    let scroll = &mut s.scroll[mode as usize];
                    if event.delta.precise() {
                        scroll.jump((scroll.pos - delta).clamp(0., max));
                    } else {
                        let to = (scroll.target() - delta * VIEWPORT_PER_LINE * viewport).clamp(0., max);
                        if to != scroll.pos {
                            scroll.glide_to(to, ms, WHEEL_EASE, Instant::now());
                        }
                    }
                    cx.notify();
                });
                // at an end WinUI keeps the wheel
                cx.stop_propagation();
                window.refresh();
            });
        },
    )
    .absolute()
    .inset_0()
}
