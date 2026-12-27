use gpui_kit::{AnyElement, Context, ParentElement as _, Styled as _, Window};
use gpui_kit_winui::{Date, DatePicker};

use crate::{Gallery, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames.
pub(crate) struct State {
    today: Date,
    /// Two months from now.
    date: Date,
    /// Five years from now.
    max_year: Date,
}

impl State {
    pub(crate) fn new(_window: &mut Window, _cx: &mut Context<Gallery>) -> Self {
        let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
        let today = Date::new(now.year() as i16, u8::from(now.month()) as i8, now.day() as i8).expect("today is a date");
        Self {
            today,
            date: months_later(today, 2),
            max_year: months_later(today, 5 * 12),
        }
    }
}

/// `DateTimeOffset.AddMonths`: the same day, or the month's last.
fn months_later(date: Date, months: i32) -> Date {
    let total = i32::from(date.year()) * 12 + i32::from(date.month()) - 1 + months;
    let start = Date::new((total / 12) as i16, (total % 12) as i8 + 1, 1).expect("a month near today");
    Date::new(start.year(), start.month(), date.day().min(start.days_in_month())).expect("a day of that month")
}

impl Gallery {
    pub(crate) fn date_picker_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let simple = self.example(
            "date-picker-simple",
            sample(include_str!("../../samples/SimpleDatepickerHeader.txt"), &[]),
            div().flex().child(DatePicker::new("date-picker-control1").header("Pick a date")),
            None,
            None,
            cx,
        );
        let state = &self.date_picker;
        let control = DatePicker::new("date-picker-control2")
            .day_format("{day.integer} ({dayofweek.abbreviated})")
            .year_visible(false)
            .date(Some(state.date))
            .min_year(state.today)
            .max_year(state.max_year);
        let formatted = self.example(
            "date-picker-formatted",
            sample(include_str!("../../samples/DatepickerDayFormattedYear.txt"), &[]),
            div().flex().items_center().child(control),
            None,
            None,
            cx,
        );
        vec![simple, formatted]
    }
}
