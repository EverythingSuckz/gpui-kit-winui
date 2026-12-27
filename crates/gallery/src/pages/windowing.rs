//! WinUI Gallery's "Window" page, and the sample windows the AppWindow pages share.
use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AnyWindowHandle, App, AppContext as _, Bounds, Context, DevicePixels, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, Size, Styled as _, Window, WindowBounds, WindowOptions, point, px, size,
};
use gpui_kit_winui::tokens::{ThemeVariant, keys};
use gpui_kit_winui::{
    ActiveWinUiTheme as _, AppWindow, AppWindowTitleBar, BACKDROP, Button, InfoBar, InfoBarSeverity, NumberBox, NumberBoxState,
    OverlappedPresenter, RequestedTheme, SizeLimits, titlebar_options,
};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

pub(crate) const WEB_NOTE: &str = "This sample opens a second window, which a browser page can't. Run the gallery on the desktop to try it.";

type Content = Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;
type Setup = Box<dyn FnOnce(&mut Window, &mut App)>;

/// The root of a sample window: WinUI's text defaults over Mica.
pub(crate) struct SampleWindow {
    content: Content,
    focus: FocusHandle,
    escape_closes: bool,
    theme: Rc<Cell<Option<ThemeVariant>>>,
}

impl Render for SampleWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let variant = self.theme.get().unwrap_or(cx.winui().variant);
        gpui_kit_winui::sync_window_frame_to(variant, window, cx);
        let _scope = variant.enter(cx);
        let content = (self.content)(window, cx);
        let theme = cx.winui();
        let escape_closes = self.escape_closes;
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .font_family(theme.font_family.clone())
            .text_size(px(14.))
            .line_height(px(19.))
            .text_color(theme.color(keys::TEXT_FILL_COLOR_PRIMARY))
            .track_focus(&self.focus)
            .on_key_down(move |event, window, _| {
                if escape_closes && event.keystroke.key == "escape" {
                    window.remove_window();
                }
            })
            .child(RequestedTheme::new(self.theme.get(), content))
    }
}

/// What to open: the window's options, what runs on it, and what it shows.
pub(crate) struct Opening {
    pub(crate) options: WindowOptions,
    setup: Setup,
    content: Content,
    escape_closes: bool,
    theme: Rc<Cell<Option<ThemeVariant>>>,
}

/// A sample window with the system's title bar, centred over `from`.
pub(crate) fn sample_window(
    from: &Window,
    title: impl Into<gpui_kit::SharedString>,
    client: Size<Pixels>,
    content: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    cx: &App,
) -> Opening {
    let at = from.bounds().center() - point(client.width / 2., client.height / 2.);
    let mut titlebar = titlebar_options(title);
    titlebar.appears_transparent = false;
    Opening {
        options: WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(at, client))),
            display_id: from.display(cx).map(|d| d.id()),
            titlebar: Some(titlebar),
            window_background: BACKDROP,
            inactive_frame_interval: None,
            ..Default::default()
        },
        setup: Box::new(|_, _| {}),
        content: Box::new(content),
        escape_closes: false,
        theme: Rc::default(),
    }
}

impl Opening {
    pub(crate) fn setup(mut self, setup: impl FnOnce(&mut Window, &mut App) + 'static) -> Self {
        self.setup = Box::new(setup);
        self
    }

    pub(crate) fn escape_closes(mut self) -> Self {
        self.escape_closes = true;
        self
    }

    /// The window's own theme; None is the app's.
    pub(crate) fn theme(mut self, theme: Rc<Cell<Option<ThemeVariant>>>) -> Self {
        self.theme = theme;
        self
    }

    /// Opens it; `opened` runs on the gallery once it is there.
    pub(crate) fn open(
        self,
        cx: &mut Context<Gallery>,
        opened: impl FnOnce(&mut Gallery, AnyWindowHandle, Entity<SampleWindow>, &mut Context<Gallery>) + 'static,
    ) {
        let Opening { options, setup, content, escape_closes, theme } = self;
        let gallery = cx.entity();
        // gpui draws a window as it opens it, and the content may read the gallery, which this call is updating
        App::defer(cx, move |cx| {
            let watched = gallery.clone();
            let task = gpui_kit::open_window(options, cx, move |window: &mut Window, cx: &mut App| {
                setup(window, cx);
                cx.new(|cx: &mut Context<SampleWindow>| {
                    cx.observe(&watched, |_, _, cx| cx.notify()).detach();
                    let focus = cx.focus_handle();
                    window.focus(&focus, cx);
                    SampleWindow { content, focus, escape_closes, theme }
                })
            });
            cx.spawn(async move |cx| match task.await {
                Ok((handle, view)) => gallery.update(cx, |g, cx| opened(g, handle, view, cx)),
                Err(error) => eprintln!("couldn't open the sample window: {error:#}"),
            })
            .detach();
        });
    }
}

/// The sample's button; disabled in the browser, with the reason under it.
pub(crate) fn launch(
    id: &'static str,
    label: &'static str,
    open: impl Fn(&mut Gallery, &mut Window, &mut Context<Gallery>) + 'static,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    let web = cfg!(target_family = "wasm");
    let this = cx.entity().downgrade();
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(12.))
        .child(Button::new(id).label(label).disabled(web).on_click(move |_, window, cx| {
            this.update(cx, |g, cx| open(g, window, cx)).ok();
        }))
        .when(web, |d| d.child(body(WEB_NOTE)))
        .into_any_element()
}

/// A window's content centred in it.
pub(crate) fn centred() -> gpui_kit_winui::zoom::Div {
    div().size_full().flex().flex_col().items_center().justify_center().gap(px(8.))
}

/// The dimensions of the constraints sample, in the order it asks for them.
const DIMENSIONS: [(&str, f64); 6] =
    [("Width", 640.), ("Height", 480.), ("MinWidth", 320.), ("MinHeight", 240.), ("MaxWidth", 960.), ("MaxHeight", 720.)];

/// State the page's samples keep between frames.
pub(crate) struct State {
    dimensions: Vec<Entity<NumberBoxState>>,
    error: Option<&'static str>,
    placement: Rc<Cell<Option<WindowBounds>>>,
    placement_window: Option<AnyWindowHandle>,
}

impl State {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let dimensions = DIMENSIONS
            .iter()
            .map(|&(_, value)| cx.new(|cx| NumberBoxState::new(window, cx).range(1., 10_000.).small_change(10.).with_value(value, window, cx)))
            .collect();
        Self {
            dimensions,
            error: None,
            placement: Rc::default(),
            placement_window: None,
        }
    }
}

/// Width, height, then the minimum and maximum of each.
fn check(v: [f64; 6]) -> Result<(), &'static str> {
    let [width, height, min_width, min_height, max_width, max_height] = v;
    if v.iter().any(|d| !d.is_finite()) {
        Err("Enter a value for every dimension.")
    } else if !(min_width..=max_width).contains(&width) || !(min_height..=max_height).contains(&height) {
        Err("Width and Height must be within their minimum and maximum limits.")
    } else {
        Ok(())
    }
}

impl Gallery {
    fn open_child_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // AppWindow.ResizeClient takes physical pixels
        let client = size(px(500.), px(500.)).map(|d| d / window.scale_factor());
        let mut sample = sample_window(window, "WinUI Gallery", client, |_, _| {
            let bar = AppWindowTitleBar::new("").extends_content(true);
            div()
                .size_full()
                .child(centred().child("New child window!"))
                .child(div().absolute().top_0().left_0().right_0().child(bar))
                .into_any_element()
        }, cx);
        sample.options.titlebar = Some(titlebar_options("WinUI Gallery"));
        sample.open(cx, |_, _, _, _| {});
    }

    fn open_configured_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let values: [f64; 6] = std::array::from_fn(|i| self.windowing.dimensions[i].read(cx).value());
        self.windowing.error = check(values).err();
        cx.notify();
        if self.windowing.error.is_some() {
            return;
        }
        let [width, height, min_width, min_height, max_width, max_height] = values.map(|v| v as f32);
        let text = format!(
            "Initial client area: {width} by {height} DIPs. Width is constrained to {min_width} to {max_width} DIPs and height to \
             {min_height} to {max_height} DIPs. Try resizing this window."
        );
        let scale = window.scale_factor();
        let device = move |w: f32, h: f32| size(DevicePixels((w * scale) as i32), DevicePixels((h * scale) as i32));
        let limits = SizeLimits { min: Some(device(min_width, min_height)), max: Some(device(max_width, max_height)), client: true };
        let content = move |_: &mut Window, _: &mut App| div().m(px(24.)).child(text.clone()).into_any_element();
        sample_window(window, "Window client size and constraints", size(px(width), px(height)), content, cx)
            .setup(move |window, cx| {
                let mut presenter = OverlappedPresenter::default();
                presenter.is_maximizable = false;
                presenter.apply(window, cx);
                AppWindow::of(window).set_size_limits(limits, cx);
            })
            .open(cx, |_, _, _, _| {});
    }

    fn open_placement_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // one at a time, so there is one placement to remember
        if let Some(open) = self.windowing.placement_window.filter(|w| cx.windows().contains(w)) {
            open.update(cx, |_, window, _| window.activate_window()).ok();
            return;
        }
        let placement = self.windowing.placement.clone();
        let content = |_: &mut Window, _: &mut App| {
            centred().child("Move, resize, or maximize this window, then close it and open it again.").into_any_element()
        };
        let mut sample = sample_window(window, "Window placement", size(px(640.), px(480.)), content, cx);
        if let Some(bounds) = placement.get() {
            sample.options.window_bounds = Some(bounds);
            // the saved bounds say which display, and gpui checks them against it
            sample.options.display_id = cx.displays().iter().find(|d| d.bounds().contains(&bounds.get_bounds().center())).map(|d| d.id());
        }
        sample
            .setup(move |window, cx| {
                window.on_window_should_close(cx, move |window, _| {
                    placement.set(Some(window.window_bounds()));
                    true
                });
            })
            .open(cx, |g, handle, _, _| g.windowing.placement_window = Some(handle));
    }

    pub(crate) fn windowing_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let intro = "Create top-level XAML windows and configure their client-area size. Each example opens a separate window.";
        let section = |text: &'static str, button: AnyElement| {
            div().flex_1().flex().flex_col().items_start().w_full().gap(px(12.)).child(body(text)).child(button)
        };

        let create = section(
            "This stable example uses AppWindow.ResizeClient to request a 500 by 500 physical-pixel client area.",
            launch("windowing-create", "Create new Window", Self::open_child_window, cx),
        );
        let create = self.example("windowing-create", sample(include_str!("../../samples/WindowCreate.txt"), &[]), create, None, None, cx);

        let this = cx.entity().downgrade();
        let error = InfoBar::new("windowing-error")
            .title("Check the window dimensions")
            .message(self.windowing.error.unwrap_or_default())
            .severity(InfoBarSeverity::Error)
            .open(self.windowing.error.is_some())
            .on_close(move |_, _, cx| {
                this.update(cx, |g, cx| {
                    g.windowing.error = None;
                    cx.notify();
                })
                .ok();
            });
        // the closed bar still takes its place between the gaps
        let configure = section(
            "Configure the initial, minimum, and maximum client-area dimensions in device-independent pixels (DIPs). The initial \
             size must be within the minimum and maximum limits.",
            div().w_full().child(error).into_any_element(),
        )
        .child(launch("windowing-configure", "Open configured window", Self::open_configured_window, cx));
        let boxes = self.windowing.dimensions.iter().zip(DIMENSIONS).map(|(state, (name, _))| {
            NumberBox::new(name, state).header(name)
        });
        let mut boxes = boxes.collect::<Vec<_>>().into_iter();
        let mut columns = [Vec::new(), Vec::new()];
        while let (Some(width), Some(height)) = (boxes.next(), boxes.next()) {
            columns[0].push(width);
            columns[1].push(height);
        }
        let options =
            div().flex().gap(px(12.)).children(columns.map(|column| div().flex().flex_col().gap(px(12.)).children(column)));
        let subs = DIMENSIONS.iter().zip(&self.windowing.dimensions).map(|(&(name, _), state)| (name, state.read(cx).value().to_string()));
        let code = sample(include_str!("../../samples/WindowSizing.txt"), &subs.collect::<Vec<_>>());
        let configure = self.example("windowing-sizing", code, configure, None, Some(options.into_any_element()), cx);

        let remember = section(
            "Move, resize, or maximize the window, close it, and then open it again. The gallery restores where you left it for as \
             long as it runs.",
            launch("windowing-placement", "Open window", Self::open_placement_window, cx),
        );
        let remember =
            self.example("windowing-placement", sample(include_str!("../../samples/WindowPlacement.txt"), &[]), remember, None, None, cx);

        vec![body(intro).mt(px(16.)).mb(px(8.)).into_any_element(), create, configure, remember]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_initial_size_must_fit_its_limits() {
        assert!(check([640., 480., 320., 240., 960., 720.]).is_ok());
        assert!(check([200., 480., 320., 240., 960., 720.]).is_err());
        assert!(check([640., 480., 320., 240., 600., 720.]).is_err());
        assert_eq!(check([f64::NAN, 480., 320., 240., 960., 720.]), Err("Enter a value for every dimension."));
    }
}
