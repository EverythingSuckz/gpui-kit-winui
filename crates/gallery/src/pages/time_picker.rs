use gpui_kit::{AnyElement, Context, ParentElement as _, Styled as _, Window, px};
use gpui_kit_winui::{ClockIdentifier, Time, TimePicker};

use crate::{Gallery, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames.
pub(crate) struct State {
    /// `DateTime.Now.TimeOfDay`.
    now: Time,
}

impl State {
    pub(crate) fn new(_window: &mut Window, _cx: &mut Context<Gallery>) -> Self {
        let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
        Self {
            now: Time::new(now.hour() as i8, now.minute() as i8, 0, 0).expect("now is a time"),
        }
    }
}

impl Gallery {
    pub(crate) fn time_picker_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let simple = self.example(
            "time-picker-simple",
            sample(include_str!("../../samples/SimpleTimepicker.txt"), &[]),
            div().flex().child(TimePicker::new("time-picker-1")),
            None,
            None,
            cx,
        );
        let increments = self.example(
            "time-picker-increments",
            sample(include_str!("../../samples/TimepickerHeaderMinuteIncrements.txt"), &[]),
            div()
                .flex()
                .child(TimePicker::new("time-picker-2").header("Arrival time").minute_increment(15)),
            None,
            None,
            cx,
        );
        let now = self.time_picker.now;
        let picker = |id: &'static str, clock, header| TimePicker::new(id).clock_identifier(clock).header(header).time(Some(now));
        let clocks = self.example(
            "time-picker-clocks",
            sample(include_str!("../../samples/TimepickerClockIdentifiers.txt"), &[]),
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(picker("time-picker-3", ClockIdentifier::TwelveHour, "12-hour clock"))
                .child(picker("time-picker-4", ClockIdentifier::TwentyFourHour, "24-hour clock")),
            None,
            None,
            cx,
        );
        vec![simple, increments, clocks]
    }
}
