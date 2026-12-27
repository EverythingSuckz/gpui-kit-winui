//! WinUI Gallery's AppWindow page.
use std::time::Duration;

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, DevicePixels, Entity, FontWeight, InteractiveElement as _, IntoElement as _,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, WindowBounds, WindowKind, px, size,
};
use gpui_kit::base::input::InputState;
use gpui_kit_winui::tokens::keys;
use gpui_kit_winui::{
    ActiveWinUiTheme as _, AppWindow, Button, ButtonVariants as _, ComboBox, CompactOverlaySize, InfoBar, InfoBarSeverity, NumberBox,
    NumberBoxState, OverlappedPresenter, RichTextBlock, Run, SizeLimits, Symbol, TextBox, ToggleSwitch, tool_tip,
};

use crate::pages::windowing::{centred, launch, sample_window};
use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

const AFTER: Duration = Duration::from_secs(3);
const SIZES: [(&str, CompactOverlaySize); 3] =
    [("Small", CompactOverlaySize::Small), ("Medium", CompactOverlaySize::Medium), ("Large", CompactOverlaySize::Large)];
const OVERLAPPED: &str = "OverlappedPresenter is the default presenter for AppWindow, providing a standard resizable window with system \
                          buttons. It is used for typical app windows and can be customized to control resizing and button visibility.";
const WARNING: &str = "For an *AppWindow* with *OverlappedPresenter*, if the title bar (*HasTitleBar = true*) is enabled, the window must \
                       have a border (*HasBorder = true*). Setting *HasBorder* to *false* while *HasTitleBar* is *true* will \
                       result in a fatal error.";
const LIMITS: &str = "The minimum and maximum width and height can be set on an AppWindow. When setting the maximum width or height, it's \
                      recommended to disable the window maximization.";
const MODAL: &str = "A modal window is a separate window that blocks interaction with its owner window until it is closed, often used for \
                     critical actions like confirmations, authentication, or settings. Unlike a ContentDialog, which is a lightweight \
                     pop-up within the same window, a modal window is a fully independent window, making it suitable for multi-window \
                     applications or scenarios requiring more flexibility in layout and behavior.";
const FULL_SCREEN: &str = "The FullScreenPresenter makes an AppWindow cover the entire screen, removing the title bar and system UI to \
                           create an immersive experience. To ensure usability, an exit mechanism, such as handling the Escape key or \
                           close button, should be included, and fullscreen mode should be used in scenarios like media playback or \
                           focused tasks.";
const COMPACT: &str = "CompactOverlayPresenter (Picture-in-Picture mode) keeps an AppWindow always on top while using minimal screen \
                       space. To ensure a good user experience, the window should have a small yet functional size (e.g., for media \
                       players or floating tools).";

// label, default, minimum, maximum
const NUMBERS: [(&str, f64, f64, f64); 8] = [
    ("Width", 800., 200., 1000.),
    ("Height", 500., 200., 700.),
    ("X", 50., 0., 800.),
    ("Y", 50., 0., 300.),
    ("PreferredMinimumWidth", 400., 1., 10_000.),
    ("PreferredMinimumHeight", 400., 1., 10_000.),
    ("PreferredMaximumWidth", 1000., 1., 10_000.),
    ("PreferredMaximumHeight", 1000., 1., 10_000.),
];

/// The toggles of the overlapped presenter sample.
#[derive(Clone, Copy)]
enum Flag {
    AlwaysOnTop,
    Maximizable,
    Minimizable,
    Resizable,
    Border,
    TitleBar,
}

const FLAGS: [(Flag, &str, &str); 6] = [
    (Flag::AlwaysOnTop, "IsAlwaysOnTop", "Keeps the window above all other windows when enabled."),
    (Flag::Maximizable, "IsMaximizable", "Controls the visibility and enable state of the maximize button."),
    (Flag::Minimizable, "IsMinimizable", "Controls the visibility and enable state of the minimize button."),
    (Flag::Resizable, "IsResizable", "Allows resizing the window by dragging its edges."),
    (Flag::Border, "HasBorder", "Determines if the window has a visible outer border."),
    (Flag::TitleBar, "HasTitleBar", "Specifies whether the window includes a system title bar."),
];

impl Flag {
    fn get(self, p: &OverlappedPresenter) -> bool {
        match self {
            Self::AlwaysOnTop => p.is_always_on_top,
            Self::Maximizable => p.is_maximizable,
            Self::Minimizable => p.is_minimizable,
            Self::Resizable => p.is_resizable,
            Self::Border => p.has_border(),
            Self::TitleBar => p.has_title_bar(),
        }
    }

    fn set(self, p: &mut OverlappedPresenter, on: bool) {
        match self {
            Self::AlwaysOnTop => p.is_always_on_top = on,
            Self::Maximizable => p.is_maximizable = on,
            Self::Minimizable => p.is_minimizable = on,
            Self::Resizable => p.is_resizable = on,
            Self::Border => p.set_border(on),
            Self::TitleBar => p.set_title_bar(on),
        }
    }
}

/// State the page's samples keep between frames.
pub(crate) struct State {
    title: Entity<InputState>,
    numbers: Vec<Entity<NumberBoxState>>,
    presenter: OverlappedPresenter,
    compact_size: usize,
}

impl State {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let title = cx.new(|cx| TextBox::state(window, cx).default_value("This is a title").placeholder("Enter window title"));
        let numbers = NUMBERS
            .iter()
            .map(|&(_, value, min, max)| {
                cx.new(|cx| NumberBoxState::new(window, cx).range(min, max).small_change(10.).large_change(100.).with_value(value, window, cx))
            })
            .collect();
        Self {
            title,
            numbers,
            presenter: OverlappedPresenter::default(),
            compact_size: 0,
        }
    }
}

fn close_button(id: &'static str, cx: &App) -> Button {
    let critical = cx.winui().color(keys::SYSTEM_FILL_COLOR_CRITICAL);
    let symbols = cx.winui().symbol_font();
    let icon = div().font_family(symbols).text_size(px(16.)).line_height(px(16.)).child(Symbol::Cancel.glyph().to_string());
    Button::new(id)
        .accessibility_label("Close")
        .w(px(200.))
        .child(div().flex().items_center().gap(px(4.)).text_color(critical).child(icon).child("Close"))
        .on_click(|_, window, _| window.remove_window())
}

fn wide_button(id: &'static str, label: &'static str, on_click: impl Fn(&mut Window, &mut App) + 'static) -> Button {
    Button::new(id).label(label).w(px(200.)).on_click(move |_, window, cx| on_click(window, cx))
}

fn wrapped_button(id: &'static str, label: &'static str, on_click: impl Fn(&mut Window, &mut App) + 'static) -> Button {
    Button::new(id)
        .accessibility_label(label)
        .w(px(200.))
        .child(div().w_full().min_w_0().text_center().child(label))
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// The buttons of SampleWindow3 and 4; only 3 has Maximize.
fn presenter_buttons(maximize: bool, window: &Window, cx: &App) -> AnyElement {
    let maximized = window.is_maximized();
    centred()
        .gap(px(10.))
        .children(maximize.then(|| {
            wide_button("app-window-maximize", if maximized { "Restore" } else { "Maximize" }, |window, cx| {
                if window.is_maximized() {
                    AppWindow::of(window).restore(cx);
                } else {
                    window.zoom_window();
                }
            })
        }))
        .child(wide_button("app-window-minimize", "Minimize", |window, _| window.minimize_window()))
        .child(wrapped_button("app-window-minimize-restore", "Minimize and restore the window after 3 seconds", |window, cx| {
            window.minimize_window();
            AppWindow::of(window).restore_after(AFTER, cx);
        }))
        .child(close_button("app-window-close", cx).mt(px(16.)))
        .into_any_element()
}

/// SampleWindow1's buttons.
fn hide_buttons(cx: &App) -> AnyElement {
    centred()
        .child(
            wide_button("app-window-hide", "Hide", |window, cx| AppWindow::of(window).hide(cx))
                .tooltip("Hides the window from all UX representations in the system but keeps the object alive."),
        )
        .child(
            wrapped_button("app-window-hide-show", "Hide and show the window after 3 seconds", |window, cx| {
                AppWindow::of(window).hide_for(AFTER, cx)
            })
            .tooltip("Hides and then shows the window and activates it after 3 seconds."),
        )
        .child(close_button("app-window-close", cx).mt(px(16.)).tooltip("Closes the window and releases all resources."))
        .into_any_element()
}

fn title_text(text: &'static str) -> gpui_kit_winui::zoom::Div {
    div().text_size(px(28.)).line_height(px(36.)).font_weight(FontWeight::SEMIBOLD).text_center().child(text)
}

fn section(text: &'static str) -> gpui_kit_winui::zoom::Div {
    div().flex_1().flex().flex_col().items_start().w_full().gap(px(8.)).child(body(text))
}

fn heading(text: &'static str, top: f32) -> AnyElement {
    div().mt(px(top)).mb(px(-16.)).text_size(px(20.)).line_height(px(28.)).font_weight(FontWeight::SEMIBOLD).child(text).into_any_element()
}

impl Gallery {
    fn app_window_value(&self, index: usize, cx: &App) -> i32 {
        let (_, default, ..) = NUMBERS[index];
        let value = self.app_window.numbers[index].read(cx).value();
        if value.is_finite() { value as i32 } else { default as i32 }
    }

    fn open_custom_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let [width, height, x, y] = [0, 1, 2, 3].map(|i| self.app_window_value(i, cx));
        let title = self.app_window.title.read(cx).value();
        // Resize and Move are in screen pixels; gpui opens in logical ones, so place it again once open
        let client = size(px(width as f32), px(height as f32)).map(|d| d / window.scale_factor());
        sample_window(window, title, client, |_, cx| hide_buttons(cx), cx)
            .setup(move |window, cx| AppWindow::of(window).set_bounds(x, y, size(DevicePixels(width), DevicePixels(height)), cx))
            .open(cx, |_, _, _, _| {});
    }

    fn open_centred_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let content = |_: &mut Window, _: &mut App| centred().child(title_text("This is a centered sample window")).into_any_element();
        let mut sample = sample_window(window, "Centered window", size(px(640.), px(400.)), content, cx);
        if let Some(display) = window.display(cx) {
            let area = display.visible_bounds();
            let at = area.center() - gpui_kit::point(px(320.), px(200.));
            sample.options.window_bounds = Some(WindowBounds::Windowed(gpui_kit::Bounds::new(at, size(px(640.), px(400.)))));
        }
        sample.open(cx, |_, _, _, _| {});
    }

    fn open_overlapped_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let presenter = self.app_window.presenter;
        let content = |window: &mut Window, cx: &mut App| presenter_buttons(true, window, cx);
        sample_window(window, "OverlappedPresenter", size(px(640.), px(400.)), content, cx)
            .setup(move |window, cx| presenter.apply(window, cx))
            .open(cx, |_, _, _, _| {});
    }

    fn open_limited_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let [min_width, min_height, max_width, max_height] = [4, 5, 6, 7].map(|i| self.app_window_value(i, cx));
        let device = |w: i32, h: i32| Some(size(DevicePixels(w), DevicePixels(h)));
        let limits = SizeLimits { min: device(min_width, min_height), max: device(max_width, max_height), client: false };
        let client = size(px(800.), px(500.)).map(|d| d / window.scale_factor());
        let content = |window: &mut Window, cx: &mut App| presenter_buttons(false, window, cx);
        sample_window(window, "Minimum and maximum size", client, content, cx)
            .setup(move |window, cx| {
                let mut presenter = OverlappedPresenter::default();
                presenter.is_maximizable = false;
                presenter.apply(window, cx);
                AppWindow::of(window).set_size_limits(limits, cx);
            })
            .open(cx, |_, _, _, _| {});
    }

    fn open_modal_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let content = |_: &mut Window, _: &mut App| {
            let buttons = div()
                .flex()
                .gap(px(8.))
                .child(Button::new("modal-ok").label("OK").accent().w(px(80.)).on_click(|_, window, _| window.remove_window()))
                .child(Button::new("modal-cancel").label("Cancel").w(px(80.)).on_click(|_, window, _| window.remove_window()));
            centred()
                .px(px(24.))
                .child(title_text("Modal Window"))
                .child(div().text_center().child("This is a modal window created using AppWindow with OverlappedPresenter."))
                .child(buttons)
                .into_any_element()
        };
        let mut sample = sample_window(window, "Modal Window", size(px(400.), px(300.)), content, cx);
        // owned by the active window, which it disables until it closes
        sample.options.kind = WindowKind::Dialog;
        sample.options.is_resizable = false;
        sample.options.is_minimizable = false;
        sample.open(cx, |_, _, _, _| {});
    }

    fn open_full_screen_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let content = |_: &mut Window, cx: &mut App| {
            centred()
                .child(title_text("This window is running in Fullscreen mode"))
                .child(close_button("full-screen-close", cx))
                .into_any_element()
        };
        sample_window(window, "Fullscreen", size(px(800.), px(500.)), content, cx)
            .setup(|window, _| window.toggle_fullscreen())
            .escape_closes()
            .open(cx, |_, _, _, _| {});
    }

    fn open_compact_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let area = window.display(cx).map_or(window.viewport_size(), |d| d.visible_bounds().size);
        let client = SIZES[self.app_window.compact_size].1.size_in(area);
        let content = |_: &mut Window, _: &mut App| {
            centred()
                .px(px(12.))
                .child(div().text_center().child("This window is set to CompactOverlay (Picture-in-Picture) mode."))
                .into_any_element()
        };
        sample_window(window, "CompactOverlay", client, content, cx)
            .setup(|window, cx| {
                let mut presenter = OverlappedPresenter::default();
                presenter.is_always_on_top = true;
                presenter.is_maximizable = false;
                presenter.is_minimizable = false;
                presenter.apply(window, cx);
            })
            .open(cx, |_, _, _, _| {});
    }

    fn app_window_number(&self, index: usize) -> NumberBox {
        let (name, ..) = NUMBERS[index];
        NumberBox::new(name, &self.app_window.numbers[index]).header(name)
    }

    fn custom_window_options(&self) -> AnyElement {
        let label = |text: &'static str| div().font_weight(FontWeight::SEMIBOLD).child(body(text));
        let pair = |a: usize, b: usize| {
            div().flex().gap(px(8.)).children([a, b].map(|i| div().w(px(120.)).child(self.app_window_number(i).inline_spin_buttons())))
        };
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .w(px(248.))
            .child(label("Window title"))
            .child(TextBox::new(&self.app_window.title))
            .child(label("Window size"))
            .child(pair(0, 1))
            .child(label("Window position"))
            .child(pair(2, 3))
            .into_any_element()
    }

    fn presenter_options(&self, this: &WeakEntity<Gallery>) -> AnyElement {
        let toggles = FLAGS.map(|(flag, name, tip)| {
            let this = this.clone();
            let toggle = ToggleSwitch::new(name)
                .header(name)
                .on_content("true")
                .off_content("false")
                .checked(flag.get(&self.app_window.presenter))
                .on_click(move |on, _, cx| {
                    let on = *on;
                    this.update(cx, |g, cx| {
                        flag.set(&mut g.app_window.presenter, on);
                        cx.notify();
                    })
                    .ok();
                });
            div().id(SharedString::from(format!("{name}-tip"))).tooltip(tool_tip(tip)).child(toggle)
        });
        div().flex().flex_col().gap(px(8.)).children(toggles).into_any_element()
    }

    pub(crate) fn app_window_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let mut samples = vec![heading("General usage of AppWindow", 16.)];

        let code = sample(include_str!("../../samples/AppWindowCreate.txt"), &[]);
        let show = div().flex_1().child(launch("app-window-show", "Show window", Self::open_custom_window, cx));
        let options = self.custom_window_options();
        samples.push(self.example("app-window-create", code, show, None, Some(options), cx));

        let show = launch("app-window-centre", "Show centered sample window", Self::open_centred_window, cx);
        let code = sample(include_str!("../../samples/AppWindowCentre.txt"), &[]);
        samples.push(self.example("app-window-centre", code, show, None, None, cx));

        samples.push(heading("AppWindow Presenters", 24.));
        // "*" marks what is semibold
        let runs = WARNING.split('*').enumerate().map(|(i, text)| match i % 2 {
            0 => text.into(),
            _ => Run::new(text).font_weight(FontWeight::SEMIBOLD).into(),
        });
        let warning = RichTextBlock::new("app-window-warning-text").selectable(false).paragraph(runs);
        let warning = InfoBar::new("app-window-warning")
            .title("Warning")
            .child(div().mt(px(-16.)).mr(px(16.)).mb(px(16.)).child(warning))
            .severity(InfoBarSeverity::Warning)
            .closable(false);
        let content = section(OVERLAPPED)
            .child(warning)
            .child(launch("app-window-overlapped", "Show window", Self::open_overlapped_window, cx));
        let options = self.presenter_options(&this);
        let code = sample(include_str!("../../samples/AppWindowOverlapped.txt"), &[]);
        samples.push(self.example("app-window-overlapped", code, content, None, Some(options), cx));

        let content = section(LIMITS).child(launch("app-window-limits", "Show window", Self::open_limited_window, cx));
        let options = div().flex().flex_col().gap(px(8.)).w(px(166.)).children([4, 5, 6, 7].map(|i| self.app_window_number(i).hide_spin_buttons()));
        let code = sample(include_str!("../../samples/AppWindowSizeLimits.txt"), &[]);
        samples.push(self.example("app-window-limits", code, content, None, Some(options.into_any_element()), cx));

        let content = section(MODAL)
            .child(launch("app-window-modal", "Show modal window", Self::open_modal_window, cx));
        let code = sample(include_str!("../../samples/AppWindowModal.txt"), &[]);
        samples.push(self.example("app-window-modal", code, content, None, None, cx));

        let content = section(FULL_SCREEN).child(launch(
            "app-window-full-screen",
            "Show window (Fullscreen mode)",
            Self::open_full_screen_window,
            cx,
        ));
        let code = sample(include_str!("../../samples/AppWindowFullScreen.txt"), &[]);
        samples.push(self.example("app-window-full-screen", code, content, None, None, cx));

        let (name, size_choice) = SIZES[self.app_window.compact_size];
        let content = section(COMPACT).child(launch(
            "app-window-compact",
            "Show window (Picture-in-Picture mode)",
            Self::open_compact_window,
            cx,
        ));
        let combo = ComboBox::new("app-window-compact-size")
            .header("InitialSize")
            .items(SIZES.map(|(name, _)| name))
            .selected_index(Some(self.app_window.compact_size))
            .w(px(150.))
            .on_change(move |i, _, cx| {
                let i = *i;
                this.update(cx, |g, cx| {
                    g.app_window.compact_size = i;
                    cx.notify();
                })
                .ok();
            });
        let note = format!(
            "{name}: Window size is approximately {:.0}% of the display's work area.",
            size_choice.fraction() * 100.
        );
        let options = div().flex().flex_col().gap(px(8.)).w(px(254.)).child(combo).child(body(note));
        let code = sample(include_str!("../../samples/AppWindowCompactOverlay.txt"), &[]);
        samples.push(self.example("app-window-compact", code, content, None, Some(options.into_any_element()), cx));
        samples
    }
}
