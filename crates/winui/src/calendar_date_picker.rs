//! WinUI's CalendarDatePicker.

use std::rc::Rc;
use std::sync::Arc;

use jiff::civil::Date;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ElementId, FocusHandle, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, px,
};

use crate::calendar_view::date_range;
use crate::globalization::{Calendar, CalendarIdentifier, user_language};
use crate::templates::{CONTROL, Look, Template, styles};
use crate::tokens::keys;
use crate::visual::{Chrome, VisualState, focus_rect, track_pointer};
use crate::{ActiveWinUiTheme as _, CalendarView, Flyout, FlyoutPlacement, flyout};
use crate::zoom::div;

const CALENDAR_GLYPH: &str = "\u{e787}";
const GLYPH_COLUMN: f32 = 32.; // the template's third column

type DateHandler = Rc<dyn Fn(&Option<Date>, &mut Window, &mut App)>;

/// WinUI's CalendarDatePicker: a button showing a date, which drops a
/// [`CalendarView`] to pick one.
#[derive(IntoElement)]
pub struct CalendarDatePicker {
    id: ElementId,
    header: Option<SharedString>,
    // TEXT_CALENDARDATEPICKER_DEFAULT_PLACEHOLDER_TEXT in English
    placeholder: SharedString,
    date: Option<Option<Date>>,
    on_change: Option<DateHandler>,
    date_format: Option<SharedString>,
    min_date: Option<Date>,
    max_date: Option<Date>,
    identifier: CalendarIdentifier,
    language: SharedString,
    group_label: bool,
    disabled: bool,
}

impl CalendarDatePicker {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            header: None,
            placeholder: "select a date".into(),
            date: None,
            on_change: None,
            date_format: None,
            min_date: None,
            max_date: None,
            identifier: CalendarIdentifier::default(),
            language: user_language(),
            group_label: false,
            disabled: false,
        }
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// The chosen date. Left unset, the picker keeps its own.
    pub fn date(mut self, date: Option<Date>) -> Self {
        self.date = Some(date);
        self
    }

    pub fn on_date_change(mut self, handler: impl Fn(&Option<Date>, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    /// A `DateTimeFormatter` template such as "day month year"; the short date unless set.
    pub fn date_format(mut self, template: impl Into<SharedString>) -> Self {
        self.date_format = Some(template.into());
        self
    }

    /// The first day offered; 1 January 100 years ago unless set.
    pub fn min_date(mut self, date: Date) -> Self {
        self.min_date = Some(date);
        self
    }

    /// The last day offered; 31 December 100 years ahead unless set.
    pub fn max_date(mut self, date: Date) -> Self {
        self.max_date = Some(date);
        self
    }

    pub fn calendar_identifier(mut self, identifier: CalendarIdentifier) -> Self {
        self.identifier = identifier;
        self
    }

    /// A BCP-47 tag for the date text and the calendar.
    pub fn language(mut self, language: impl Into<SharedString>) -> Self {
        self.language = language.into();
        self
    }

    /// The calendar's `IsGroupLabelVisible`.
    pub fn group_label_visible(mut self, visible: bool) -> Self {
        self.group_label = visible;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

struct PickerState {
    date: Option<Date>,
    focus: FocusHandle,
    was_open: bool,
    calendar: Calendar,
    identifier: CalendarIdentifier,
    language: SharedString,
}

impl RenderOnce for CalendarDatePicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let child = |name: &'static str| ElementId::NamedChild(Arc::new(self.id.clone()), name.into());
        let (identifier, language) = (self.identifier, self.language.clone());
        let state = window.use_keyed_state(child("winui-date-picker"), cx, |_, cx| PickerState {
            date: None,
            focus: cx.focus_handle().tab_stop(true),
            was_open: false,
            calendar: Calendar::new(identifier, &language),
            identifier,
            language: language.clone(),
        });
        let fly = flyout::state(&self.id, window, cx);
        if self.disabled && flyout::is_open(&fly, cx) {
            flyout::close(&fly, cx);
        }
        let open = flyout::is_open(&fly, cx);
        let (min, max) = date_range(identifier, self.min_date, self.max_date);
        let (date, focus, was_open) = state.update(cx, |s, _| {
            if (s.identifier, &s.language) != (identifier, &language) {
                s.calendar = Calendar::new(identifier, &language);
                (s.identifier, s.language) = (identifier, language.clone());
            }
            if let Some(date) = self.date {
                s.date = date;
            }
            s.date = s.date.map(|d| d.clamp(min, max));
            (s.date, s.focus.clone(), std::mem::replace(&mut s.was_open, open))
        });
        // focus goes back to the button unless something else has taken it
        if was_open && !open && (flyout::focus_handle(&fly, cx).contains_focused(window, cx) || window.focused(cx).is_none()) {
            window.focus(&focus, cx);
        }

        let visual = VisualState::of(&self.id, window, cx);
        let common = visual.read(cx).common(self.disabled).name();
        let mut states = vec![common];
        // the hover and pressed storyboards begin after Selected's and win over it
        if date.is_some() && common == "Normal" {
            states.push("Selected");
        }
        let template = Template::get(styles::DEFAULT_CALENDAR_DATE_PICKER).expect("calendar date picker template");
        let look = Look::new(template, &states, None, cx);
        let theme = look.theme.clone();

        let radius = look.px("Background", "CornerRadius");
        let chrome = Chrome {
            fill: look.color("Background", "Background"),
            stroke: look.stroke("Background", "BorderBrush"),
            widths: look.edges("Background", "BorderThickness"),
            radius,
            inner_fill: true,
        };
        let min_h = look.px("Background", "MinHeight");
        let text_fg = if look.value("DateText", "Foreground").is_some() {
            look.color("DateText", "Foreground")
        } else {
            look.color(CONTROL, "Foreground")
        };
        let [pad_l, pad_t, pad_r, pad_b] = look.edges("DateText", "Padding");
        let glyph_fg = look.color("CalendarGlyph", "Foreground");
        let glyph_size = look.px("CalendarGlyph", "FontSize");
        let header_fg = look.color("HeaderContentPresenter", "Foreground");
        let [_, _, _, header_gap] = look.edges("HeaderContentPresenter", "Margin");

        let text = match date {
            Some(date) => state.read(cx).calendar.format(self.date_format.as_deref().unwrap_or("shortdate"), date),
            None => self.placeholder.clone(),
        };
        let focused = !self.disabled && focus.is_focused(window) && window.last_input_was_keyboard();

        let button = div()
            .id("date")
            .relative()
            .flex()
            .items_center()
            .min_h(min_h)
            .rounded(radius)
            .children(chrome.layers())
            .child(
                div()
                    .relative()
                    .flex_1()
                    .pl(pad_l)
                    .pt(pad_t)
                    .pr(pad_r)
                    .pb(pad_b)
                    .whitespace_nowrap()
                    .text_color(text_fg)
                    .child(text),
            )
            .child(
                div()
                    .relative()
                    .flex_none()
                    .w(px(GLYPH_COLUMN))
                    .flex()
                    .justify_center()
                    .font_family(theme.symbol_font())
                    .text_size(glyph_size)
                    .line_height(glyph_size)
                    .text_color(glyph_fg)
                    .child(CALENDAR_GLYPH),
            )
            // FocusVisualMargin -3
            .when(focused, |d| d.child(focus_rect([px(3.); 4], radius + px(3.), cx)))
            .when(!self.disabled, |d| {
                let (click, fly) = (fly.clone(), fly.clone());
                // gpui clicks a focused element on Enter and Space too
                d.track_focus(&focus).on_click(move |_, window, cx| flyout::toggle(&click, window, cx)).on_key_down({
                    move |event, window, cx| {
                        let key = &event.keystroke;
                        if key.key == "down" && key.modifiers.alt && !flyout::is_open(&fly, cx) {
                            flyout::toggle(&fly, window, cx);
                            cx.stop_propagation();
                        }
                    }
                })
            });
        // the header is outside the pointer states
        let button = track_pointer(button, &visual);

        let control = div()
            .id(self.id.clone())
            .flex()
            .flex_col()
            .font_family(theme.font_family.clone())
            .text_size(px(14.))
            .line_height(px(flyout::LINE))
            .when_some(self.header.clone(), |d, header| {
                let fly = fly.clone();
                d.child(
                    div()
                        .id("header")
                        .mb(header_gap)
                        .line_height(px(20.))
                        .text_color(header_fg)
                        .child(header)
                        .on_mouse_down(MouseButton::Left, move |_, _, cx| flyout::close(&fly, cx)),
                )
            })
            .child(button)
            .into_any_element();

        let picker = child("winui-date-calendar");
        let display = date;
        let (min_date, max_date, group_label) = (self.min_date, self.max_date, self.group_label);
        let on_change = self.on_change.clone();
        let language = self.language.clone();
        let state = state.clone();
        let calendar = Flyout::new(move |handle, window, cx| {
            let overlay = cx.winui().radius(keys::OVERLAY_CORNER_RADIUS);
            // the presenter has no border of its own: the calendar's covers the default one
            let [border, ..] = flyout::device_border([px(1.); 4], window);
            let view = CalendarView::new(picker)
                .selected_dates(display)
                .calendar_identifier(identifier)
                .language(language)
                .group_label_visible(group_label)
                .corner_radius(overlay)
                .focus_on_show()
                .when_some(display, |v, d| v.display_date(d))
                .when_some(min_date, |v, d| v.min_date(d))
                .when_some(max_date, |v, d| v.max_date(d))
                .on_selected_dates_changed(move |dates, window, cx| {
                    let date = dates.first().copied();
                    // picking closes; clicking the chosen day again clears it and stays open
                    if date.is_some() {
                        handle.hide(cx);
                    }
                    state.update(cx, |s, cx| {
                        s.date = date;
                        cx.notify();
                    });
                    if let Some(handler) = &on_change {
                        handler(&date, window, cx);
                    }
                });
            div().m(-border).child(view)
        })
        .placement(FlyoutPlacement::Bottom)
        .padding([px(0.); 4]);
        let element = flyout::host(control, &self.id, calendar.into(), fly, window, cx);
        // HorizontalAlignment="Left": the flyout centres on the control, not on its container
        div().flex().items_start().child(element)
    }
}
