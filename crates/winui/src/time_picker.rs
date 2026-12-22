//! WinUI's TimePicker.
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{App, ElementId, IntoElement, RenderOnce, SharedString, StyleRefinement, Styled, Window};
pub use jiff::civil::Time;

use crate::globalization::{ClockIdentifier, DEFAULT_LANGUAGE, hour_text, period_text};
use crate::looping_selector::{self as selector, Column, Field, FieldKeys, FieldText};
use crate::tokens::keys;

// TimePickerThemeMinWidth
const MIN_WIDTH: f32 = 242.;

type TimeHandler = Rc<dyn Fn(&Time, &mut Window, &mut App)>;

/// WinUI's `TimePicker`: a button split into hour, minute and AM/PM that opens
/// looping wheels over itself.
#[derive(IntoElement)]
pub struct TimePicker {
    id: ElementId,
    header: Option<SharedString>,
    time: Option<Option<Time>>,
    minute_increment: u8,
    clock: Option<ClockIdentifier>,
    disabled: bool,
    on_time_change: Option<TimeHandler>,
    style: StyleRefinement,
}

impl TimePicker {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            header: None,
            time: None,
            minute_increment: 1,
            clock: None,
            disabled: false,
            on_time_change: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    /// The chosen time (`SelectedTime`). A new value replaces what was picked.
    pub fn time(mut self, time: Option<Time>) -> Self {
        self.time = Some(time);
        self
    }

    /// The step between the minutes offered, up to 59; 0 offers only :00.
    pub fn minute_increment(mut self, increment: u8) -> Self {
        self.minute_increment = increment.min(59);
        self
    }

    /// 12 or 24 hours; the user's setting by default.
    pub fn clock_identifier(mut self, clock: ClockIdentifier) -> Self {
        self.clock = Some(clock);
        self
    }

    /// Called when the flyout's accept button changes the time.
    pub fn on_time_change(mut self, handler: impl Fn(&Time, &mut Window, &mut App) + 'static) -> Self {
        self.on_time_change = Some(Rc::new(handler));
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Styled for TimePicker {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

struct Data {
    selected: Option<Time>,
    given: Option<Option<Time>>,
    /// What the wheels show, until accepted.
    pending: Time,
    clock: ClockIdentifier,
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Hour,
    Minute,
    Period,
}

/// The time on the minute increment (`CheckAndCoerceTime`).
fn coerce(time: Time, step: i8) -> Time {
    Time::constant(time.hour(), time.minute() - time.minute() % step, 0, 0)
}

fn now() -> Time {
    jiff::ZonedDateTime::now().time()
}

impl RenderOnce for TimePicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = ElementId::NamedChild(Arc::new(self.id.clone()), "winui-time-picker".into());
        let data = window.use_keyed_state(id, cx, |_, _| Data {
            selected: None,
            given: None,
            pending: Time::midnight(),
            clock: ClockIdentifier::user(),
        });
        let given = self.time;
        data.update(cx, |d, _| {
            if given.is_some() && d.given != given {
                d.given = given;
                d.selected = given.flatten();
            }
        });
        let flyout = selector::state(&self.id, window, cx);
        let (selected, pending, user_clock) = {
            let d = data.read(cx);
            (d.selected, d.pending, d.clock)
        };
        let clock = self.clock.unwrap_or(user_clock);
        let twelve = clock == ClockIdentifier::TwelveHour;
        // an increment of 0 offers one minute, 00
        let step = if self.minute_increment == 0 {
            60
        } else {
            self.minute_increment as i8
        };
        let parts: &[Part] = if twelve {
            &[Part::Hour, Part::Minute, Part::Period]
        } else {
            &[Part::Hour, Part::Minute]
        };
        let period = move |pm: bool| SharedString::from(period_text(DEFAULT_LANGUAGE, Time::constant(if pm { 12 } else { 0 }, 0, 0, 0)));
        let text = move |part: Part, time: Time| -> SharedString {
            match part {
                Part::Hour => hour_text(time.hour(), clock).into(),
                Part::Minute => format!("{:02}", time.minute()).into(),
                Part::Period => period(time.hour() >= 12),
            }
        };

        let shown = selected.map(|time| if self.minute_increment == 0 { time } else { coerce(time, step) });
        let texts = parts
            .iter()
            .map(|&part| FieldText {
                weight: 1.,
                month: false,
                text: match shown {
                    Some(time) => text(part, time),
                    None => match part {
                        Part::Hour => "hour".into(),
                        Part::Minute => "minute".into(),
                        Part::Period => period(false),
                    },
                },
            })
            .collect();

        let columns: Vec<Column> = parts
            .iter()
            .map(|&part| {
                let (count, selected, looping) = match part {
                    Part::Hour if twelve => (12, pending.hour() % 12, true),
                    Part::Hour => (24, pending.hour(), true),
                    Part::Minute => (
                        60_usize.div_ceil(step as usize),
                        pending.minute() / step,
                        self.minute_increment != 0,
                    ),
                    Part::Period => (2, pending.hour() / 12, false),
                };
                Column {
                    weight: 1.,
                    month: false,
                    count,
                    selected: selected as usize,
                    looping,
                    label: Rc::new(move |i| match part {
                        Part::Hour => hour_text(i as i8, clock).into(),
                        Part::Minute => format!("{:02}", i * step as usize).into(),
                        Part::Period => period(i == 1),
                    }),
                }
            })
            .collect();

        let on_select = {
            let data = data.clone();
            let parts = parts.to_vec();
            Rc::new(move |column: usize, item: usize, _: &mut Window, cx: &mut App| {
                let part = parts[column];
                data.update(cx, |d, cx| {
                    let (hour, minute, item) = (d.pending.hour(), d.pending.minute(), item as i8);
                    d.pending = match part {
                        Part::Hour if twelve => Time::constant(hour / 12 * 12 + item, minute, 0, 0),
                        Part::Hour => Time::constant(item, minute, 0, 0),
                        Part::Minute => Time::constant(hour, item * (step % 60), 0, 0),
                        Part::Period => Time::constant(hour % 12 + item * 12, minute, 0, 0),
                    };
                    cx.notify();
                });
            })
        };
        let on_accept = {
            let (data, handler) = (data.clone(), self.on_time_change.clone());
            Rc::new(move |window: &mut Window, cx: &mut App| {
                let changed = data.update(cx, |d, cx| {
                    let changed = d.selected != Some(d.pending);
                    d.selected = Some(d.pending);
                    cx.notify();
                    changed.then_some(d.pending)
                });
                if let (Some(time), Some(handler)) = (changed, &handler) {
                    handler(&time, window, cx);
                }
            })
        };
        let on_open = {
            let (data, flyout) = (data.clone(), flyout.clone());
            Rc::new(move |window: &mut Window, cx: &mut App| {
                data.update(cx, |d, _| d.pending = coerce(d.selected.unwrap_or_else(now), step));
                selector::open(&flyout, window, cx);
            })
        };
        let popup = selector::flyout(&self.id, &flyout, columns, [2., 4., 4., 4.], on_select, on_accept, window, cx);
        let field = Field {
            id: self.id,
            keys: FieldKeys {
                header: keys::TIME_PICKER_HEADER_FOREGROUND,
                header_disabled: keys::TIME_PICKER_HEADER_FOREGROUND_DISABLED,
                spacer: keys::TIME_PICKER_SPACER_FILL,
                spacer_disabled: keys::TIME_PICKER_SPACER_FILL_DISABLED,
                foreground: [
                    keys::TIME_PICKER_BUTTON_FOREGROUND,
                    keys::TIME_PICKER_BUTTON_FOREGROUND_POINTER_OVER,
                    keys::TIME_PICKER_BUTTON_FOREGROUND_PRESSED,
                    keys::TIME_PICKER_BUTTON_FOREGROUND_DISABLED,
                    keys::TIME_PICKER_BUTTON_FOREGROUND_DEFAULT,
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
