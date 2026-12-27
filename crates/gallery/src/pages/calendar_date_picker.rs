//! WinUI's CalendarDatePicker.

use gpui_kit::{AnyElement, Context, ParentElement, Styled, Window};
use gpui_kit_winui::CalendarDatePicker;

use crate::{Gallery, sample};
use gpui_kit_winui::zoom::div;

impl Gallery {
    pub(crate) fn calendar_date_picker_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![self.example(
            "calendar-date-picker",
            sample(include_str!("../../samples/CalendardatepickerHeaderPlaceholderText.txt"), &[]),
            div().flex_1().child(CalendarDatePicker::new("CalendarDatePicker").header("Calendar").placeholder("Pick a date")),
            None,
            None,
            cx,
        )]
    }
}
