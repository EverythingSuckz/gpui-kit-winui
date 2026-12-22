//! WinUI's DatePicker.
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{App, ElementId, Entity, IntoElement, RenderOnce, SharedString, StyleRefinement, Styled, Window};
pub use jiff::civil::Date;

use crate::globalization::{Calendar, CalendarIdentifier, today, user_language};
use crate::looping_selector::{self as selector, Column, Field, FieldKeys, FieldText};
use crate::tokens::keys;

// DatePickerThemeMinWidth
const MIN_WIDTH: f32 = 296.;
// DATEPICKER_MIN_MAX_YEAR_DEAFULT_OFFSET
const YEAR_OFFSET: i32 = 100;

type DateHandler = Rc<dyn Fn(&Date, &mut Window, &mut App)>;

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Day,
    Month,
    Year,
}

/// WinUI's `DatePicker`: a button split into month, day and year that opens
/// looping wheels over itself.
#[derive(IntoElement)]
pub struct DatePicker {
    id: ElementId,
    header: Option<SharedString>,
    date: Option<Option<Date>>,
    min_year: Option<Date>,
    max_year: Option<Date>,
    day_format: Option<SharedString>,
    month_format: Option<SharedString>,
    year_format: Option<SharedString>,
    day_visible: bool,
    month_visible: bool,
    year_visible: bool,
    calendar: CalendarIdentifier,
    language: SharedString,
    disabled: bool,
    on_date_change: Option<DateHandler>,
    style: StyleRefinement,
}

impl DatePicker {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            header: None,
            date: None,
            min_year: None,
            max_year: None,
            day_format: None,
            month_format: None,
            year_format: None,
            day_visible: true,
            month_visible: true,
            year_visible: true,
            calendar: CalendarIdentifier::Gregorian,
            language: user_language(),
            disabled: false,
            on_date_change: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    /// The chosen date (`SelectedDate`). A new value replaces what was picked.
    pub fn date(mut self, date: Option<Date>) -> Self {
        self.date = Some(date);
        self
    }

    /// Called when the flyout's accept button changes the date.
    pub fn on_date_change(mut self, handler: impl Fn(&Date, &mut Window, &mut App) + 'static) -> Self {
        self.on_date_change = Some(Rc::new(handler));
        self
    }

    /// The first year offered; 100 years ago by default.
    pub fn min_year(mut self, date: Date) -> Self {
        self.min_year = Some(date);
        self
    }

    /// The last year offered; 100 years ahead by default.
    pub fn max_year(mut self, date: Date) -> Self {
        self.max_year = Some(date);
        self
    }

    /// A `DateTimeFormatter` template, e.g. `"{day.integer} ({dayofweek.abbreviated})"`.
    pub fn day_format(mut self, format: impl Into<SharedString>) -> Self {
        self.day_format = Some(format.into());
        self
    }

    pub fn month_format(mut self, format: impl Into<SharedString>) -> Self {
        self.month_format = Some(format.into());
        self
    }

    pub fn year_format(mut self, format: impl Into<SharedString>) -> Self {
        self.year_format = Some(format.into());
        self
    }

    pub fn day_visible(mut self, visible: bool) -> Self {
        self.day_visible = visible;
        self
    }

    pub fn month_visible(mut self, visible: bool) -> Self {
        self.month_visible = visible;
        self
    }

    pub fn year_visible(mut self, visible: bool) -> Self {
        self.year_visible = visible;
        self
    }

    pub fn calendar_identifier(mut self, calendar: CalendarIdentifier) -> Self {
        self.calendar = calendar;
        self
    }

    /// A BCP-47 tag; it names the months and orders the columns.
    pub fn language(mut self, language: impl Into<SharedString>) -> Self {
        self.language = language.into();
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Styled for DatePicker {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// A calendar's answers about the years offered.
struct Dates {
    calendar: Calendar,
    /// The first day of each year from `min_year` to `max_year`.
    years: Vec<Date>,
    order: [Part; 3],
}

impl Dates {
    fn new(calendar: Calendar, min: Date, max: Date) -> Self {
        let last = calendar.year_start(max);
        let mut years = vec![calendar.year_start(min.min(max))];
        while let Some(&year) = years.last() {
            let next = calendar.year_start(calendar.add_years(year, 1));
            if next <= year || next > last {
                break;
            }
            years.push(next);
        }
        let order = order(&calendar);
        Self { calendar, years, order }
    }

    fn clamp(&self, date: Date) -> Date {
        let first = self.years[0];
        let last = self.years[self.years.len() - 1];
        let end = self
            .calendar
            .add_days(self.calendar.year_start(self.calendar.add_years(last, 1)), -1);
        date.max(first).min(end.max(last))
    }

    fn months(&self, date: Date) -> Vec<Date> {
        let start = self.calendar.year_start(date);
        (0..self.calendar.months_in_year(date))
            .map(|i| self.calendar.add_months(start, i))
            .collect()
    }

    fn year_index(&self, date: Date) -> usize {
        let at = self.calendar.year_start(date);
        self.years.iter().position(|y| *y >= at).unwrap_or(self.years.len() - 1)
    }

    fn month_index(&self, date: Date) -> usize {
        let month = self.calendar.fields(date).month;
        self.months(date)
            .iter()
            .position(|m| self.calendar.fields(*m).month == month)
            .unwrap_or(0)
    }

    fn day_index(&self, date: Date) -> usize {
        let first = self.calendar.fields(self.calendar.month_start(date)).day;
        (self.calendar.fields(date).day - first).max(0) as usize
    }

    /// The date with one wheel moved to `item`, the others kept as near as the calendar allows.
    fn pick(&self, date: Date, part: Part, item: usize) -> Date {
        let calendar = &self.calendar;
        let day = self.day_index(date);
        let in_month = |start: Date, day: usize| calendar.add_days(start, day.min(calendar.days_in_month(start) as usize - 1) as i32);
        let picked = match part {
            Part::Day => in_month(calendar.month_start(date), item),
            Part::Month => in_month(calendar.add_months(calendar.year_start(date), item as i32), day),
            Part::Year => {
                let year = self.years[item.min(self.years.len() - 1)];
                let month = self.month_index(date).min(calendar.months_in_year(year) as usize - 1);
                in_month(calendar.add_months(year, month as i32), day)
            }
        };
        self.clamp(picked)
    }
}

/// `GetOrder`: where "day month.full year" puts each part in the language.
fn order(calendar: &Calendar) -> [Part; 3] {
    let date = Date::constant(2011, 11, 22);
    let text = calendar.format("day month.full year", date);
    let mut parts = [
        (text.find(calendar.month_text(date).as_ref()), Part::Month),
        (text.find(calendar.day_text(date).as_ref()), Part::Day),
        (text.find(calendar.year_text(date).as_ref()), Part::Year),
    ];
    if parts.iter().all(|(at, _)| at.is_some()) {
        parts.sort_by_key(|(at, _)| *at);
    }
    let mut order = parts.map(|(_, part)| part);
    if calendar.right_to_left() {
        order.reverse();
    }
    order
}

#[derive(Clone, PartialEq)]
struct Formats([Option<SharedString>; 3]);

impl Formats {
    fn text(&self, calendar: &Calendar, part: Part, date: Date) -> SharedString {
        match (&self.0[part as usize], part) {
            (Some(format), _) => calendar.format(format, date),
            (None, Part::Day) => calendar.day_text(date),
            (None, Part::Month) => calendar.month_text(date),
            (None, Part::Year) => calendar.year_text(date),
        }
    }
}

struct Data {
    dates: Rc<Dates>,
    key: (CalendarIdentifier, SharedString, Date, Date),
    selected: Option<Date>,
    given: Option<Option<Date>>,
    /// What the wheels show, until accepted.
    pending: Date,
}

fn dates(key: &(CalendarIdentifier, SharedString, Date, Date)) -> Rc<Dates> {
    Rc::new(Dates::new(Calendar::new(key.0, key.1.clone()), key.2, key.3))
}

fn data(picker: &DatePicker, window: &mut Window, cx: &mut App) -> Entity<Data> {
    let now = today();
    let offset = |years: i32, fallback: Date| Date::new((i32::from(now.year()) + years) as i16, now.month(), 1).unwrap_or(fallback);
    let key = (
        picker.calendar,
        picker.language.clone(),
        picker.min_year.unwrap_or_else(|| offset(-YEAR_OFFSET, now)),
        picker.max_year.unwrap_or_else(|| offset(YEAR_OFFSET, now)),
    );
    let id = ElementId::NamedChild(Arc::new(picker.id.clone()), "winui-date-picker".into());
    let data = window.use_keyed_state(id, cx, |_, _| Data {
        dates: dates(&key),
        key: key.clone(),
        selected: None,
        given: None,
        pending: now,
    });
    let given = picker.date;
    data.update(cx, |d, _| {
        if d.key != key {
            d.dates = dates(&key);
            d.key = key;
        }
        if given.is_some() && d.given != given {
            d.given = given;
            d.selected = given.flatten();
        }
    });
    data
}

impl RenderOnce for DatePicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let data = data(&self, window, cx);
        let flyout = selector::state(&self.id, window, cx);
        let (dates, selected, pending) = {
            let d = data.read(cx);
            (d.dates.clone(), d.selected, d.pending)
        };
        let formats = Formats([self.day_format.clone(), self.month_format.clone(), self.year_format.clone()]);
        let visible = [self.day_visible, self.month_visible, self.year_visible];
        let parts: Vec<Part> = dates.order.iter().copied().filter(|p| visible[*p as usize]).collect();
        // the template's columns: 78*, 132*, 78*
        let weight = |part| if part == Part::Month { 132. } else { 78. };

        let shown = selected.map(|date| dates.clamp(date));
        let texts = parts
            .iter()
            .map(|&part| FieldText {
                weight: weight(part),
                month: part == Part::Month,
                text: match shown {
                    Some(date) => formats.text(&dates.calendar, part, date),
                    None => match part {
                        Part::Day => "day".into(),
                        Part::Month => "month".into(),
                        Part::Year => "year".into(),
                    },
                },
            })
            .collect();

        let columns: Vec<Column> = parts
            .iter()
            .map(|&part| {
                let (count, selected, items) = match part {
                    Part::Day => {
                        let start = dates.calendar.month_start(pending);
                        (
                            dates.calendar.days_in_month(pending) as usize,
                            dates.day_index(pending),
                            vec![start],
                        )
                    }
                    Part::Month => {
                        let months = dates.months(pending);
                        (months.len(), dates.month_index(pending), months)
                    }
                    Part::Year => (dates.years.len(), dates.year_index(pending), Vec::new()),
                };
                let (dates, formats) = (dates.clone(), formats.clone());
                Column {
                    weight: weight(part),
                    month: part == Part::Month,
                    count,
                    selected,
                    // the year wheel is the one that doesn't loop
                    looping: part != Part::Year,
                    label: Rc::new(move |i| {
                        let date = match part {
                            Part::Day => dates.calendar.add_days(items[0], i as i32),
                            Part::Month => items[i],
                            Part::Year => dates.years[i],
                        };
                        formats.text(&dates.calendar, part, date)
                    }),
                }
            })
            .collect();

        let on_select = {
            let (data, parts) = (data.clone(), parts.clone());
            Rc::new(move |column: usize, item: usize, _: &mut Window, cx: &mut App| {
                let part = parts[column];
                data.update(cx, |d, cx| {
                    d.pending = d.dates.pick(d.pending, part, item);
                    cx.notify();
                });
            })
        };
        let on_accept = {
            let (data, handler) = (data.clone(), self.on_date_change.clone());
            Rc::new(move |window: &mut Window, cx: &mut App| {
                let changed = data.update(cx, |d, cx| {
                    let changed = d.selected != Some(d.pending);
                    d.selected = Some(d.pending);
                    cx.notify();
                    changed.then_some(d.pending)
                });
                if let (Some(date), Some(handler)) = (changed, &handler) {
                    handler(&date, window, cx);
                }
            })
        };
        let on_open = {
            let (data, flyout) = (data.clone(), flyout.clone());
            Rc::new(move |window: &mut Window, cx: &mut App| {
                data.update(cx, |d, _| d.pending = d.dates.clamp(d.selected.unwrap_or_else(today)));
                selector::open(&flyout, window, cx);
            })
        };
        let popup = if columns.is_empty() {
            None
        } else {
            selector::flyout(&self.id, &flyout, columns, [4., 4., 2., 4.], on_select, on_accept, window, cx)
        };
        let field = Field {
            id: self.id,
            keys: FieldKeys {
                header: keys::DATE_PICKER_HEADER_FOREGROUND,
                header_disabled: keys::DATE_PICKER_HEADER_FOREGROUND_DISABLED,
                spacer: keys::DATE_PICKER_SPACER_FILL,
                spacer_disabled: keys::DATE_PICKER_SPACER_FILL_DISABLED,
                foreground: [
                    keys::DATE_PICKER_BUTTON_FOREGROUND,
                    keys::DATE_PICKER_BUTTON_FOREGROUND_POINTER_OVER,
                    keys::DATE_PICKER_BUTTON_FOREGROUND_PRESSED,
                    keys::DATE_PICKER_BUTTON_FOREGROUND_DISABLED,
                    keys::DATE_PICKER_BUTTON_FOREGROUND_DEFAULT,
                ],
            },
            header: self.header,
            texts,
            has_value: selected.is_some(),
            disabled: self.disabled,
            min_width: MIN_WIDTH,
            style: self.style,
        };
        selector::field(field, &flyout, on_open, popup, window, cx)
    }
}
