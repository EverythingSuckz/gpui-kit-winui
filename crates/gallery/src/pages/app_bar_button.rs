use std::sync::{Arc, OnceLock};

use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Image, ImageFormat, IntoElement, ParentElement, PathBuilder, Styled, WeakEntity, Window, canvas,
    img, point, px,
};
use gpui_kit_winui::{AppBarButton, AppBarSeparator, AppBarToggleButton, CommandBar, Flyout, TextBox};

use crate::{Gallery, family, sample};
use gpui_kit_winui::zoom::{self, div};

/// State the page's samples keep between frames.
pub(crate) struct State {
    /// The name of each AppBarButton sample's last click.
    last_click: [Option<&'static str>; 4],
    /// Each AppBarToggleButton sample's `IsChecked` (`None` = indeterminate), and
    /// whether it was clicked yet (the output stays empty until then).
    checked: [Option<bool>; 4],
    toggled: [bool; 4],
}

impl Default for State {
    fn default() -> Self {
        Self { last_click: [None; 4], checked: [Some(false); 4], toggled: [false; 4] }
    }
}

/// The PathIcon's `F1 M 20,20 L 24,10 L 24,24 L 5,24` on a 24 unit grid, drawn at the icon size
/// in the text colour.
fn path_icon() -> impl IntoElement {
    const SIZE: f32 = 20.;
    canvas(
        |bounds, _, _| zoom::place(bounds),
        |_, (bounds, zoom), window, _| {
            let scale = SIZE / 24. * zoom;
            let at = |x: f32, y: f32| bounds.origin + point(px(x * scale), px(y * scale));
            let mut path = PathBuilder::fill();
            path.move_to(at(20., 20.));
            path.line_to(at(24., 10.));
            path.line_to(at(24., 24.));
            path.line_to(at(5., 24.));
            path.close();
            if let Ok(path) = path.build() {
                let colour = window.text_style().color;
                window.paint_path(path, colour);
            }
        },
    )
    .size(px(SIZE))
}

/// A BitmapIcon: the gallery's Slices.png, which stands in for the sample's Slices2.png.
fn bitmap_icon() -> impl IntoElement {
    static SLICES: OnceLock<Arc<Image>> = OnceLock::new();
    let slices = SLICES.get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Png, include_bytes!("../../assets/Slices.png").to_vec())));
    img(slices.clone()).size(px(20.))
}

/// A FontIcon in Candara, as WinUI Gallery's sample uses.
fn font_icon() -> impl IntoElement {
    div().font_family(family("Candara")).text_size(px(20.)).line_height(px(20.)).child("\u{3a3}")
}

fn clicked(this: &WeakEntity<Gallery>, i: usize, name: &'static str) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let this = this.clone();
    move |_, _, cx| {
        this.update(cx, |g, cx| {
            g.app_bar_button.last_click[i] = Some(name);
            cx.notify();
        })
        .ok();
    }
}

fn toggled(this: &WeakEntity<Gallery>, i: usize) -> impl Fn(&Option<bool>, &mut Window, &mut App) + 'static {
    let this = this.clone();
    move |state, _, cx| {
        let state = *state;
        this.update(cx, |g, cx| {
            g.app_bar_button.checked[i] = state;
            g.app_bar_button.toggled[i] = true;
            cx.notify();
        })
        .ok();
    }
}

/// The samples' StackPanel: the button, then the output TextBlock 8px to its right.
fn with_output(button: impl IntoElement, text: Option<String>) -> AnyElement {
    div().flex().items_center().child(button).children(text.map(|text| div().ml(px(8.)).child(text))).into_any_element()
}

impl Gallery {
    pub(crate) fn app_bar_button_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let last = self.app_bar_button.last_click;
        let said = |i: usize| last[i].map(|name| format!("You clicked: {name}"));
        let symbol = self.example(
            "app-bar-button-symbol",
            sample(include_str!("../../samples/AppBarButtonSymbolIcon.txt"), &[]),
            with_output(AppBarButton::new("AppBarButton1").label("SymbolIcon").icon("\u{e8e1}").on_click(clicked(&this, 0, "Button1")), said(0)),
            None,
            None,
            cx,
        );
        let bitmap = self.example(
            "app-bar-button-bitmap",
            sample(include_str!("../../samples/AppBarButtonBitmapIcon.txt"), &[]),
            with_output(AppBarButton::new("AppBarButton2").label("BitmapIcon").content(bitmap_icon()).on_click(clicked(&this, 1, "Button2")), said(1)),
            None,
            None,
            cx,
        );
        let font = self.example(
            "app-bar-button-font",
            sample(include_str!("../../samples/AppBarButtonFontIcon.txt"), &[]),
            with_output(AppBarButton::new("AppBarButton3").label("FontIcon").content(font_icon()).on_click(clicked(&this, 2, "Button3")), said(2)),
            None,
            None,
            cx,
        );
        let path = self.example(
            "app-bar-button-path",
            sample(include_str!("../../samples/AppBarButtonPathIcon.txt"), &[]),
            with_output(AppBarButton::new("AppBarButton4").label("PathIcon").content(path_icon()).on_click(clicked(&this, 3, "Button4")), said(3)),
            None,
            None,
            cx,
        );
        let flyout = self.example(
            "app-bar-button-flyout",
            sample(include_str!("../../samples/AppBarButtonFlyout.txt"), &[]),
            AppBarButton::new("AppBarButtonFlyout").label("Edit").icon("\u{e70f}").flyout(Flyout::new(|_, window, cx| {
                let input = window.use_keyed_state("app-bar-button-flyout-input", cx, |window, cx| {
                    TextBox::state(window, cx).placeholder("Input text here")
                });
                TextBox::new(&input).w(px(240.))
            })),
            None,
            None,
            cx,
        );
        vec![symbol, bitmap, font, path, flyout]
    }

    pub(crate) fn app_bar_toggle_button_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let (checked, touched) = (self.app_bar_button.checked, self.app_bar_button.toggled);
        // IsChecked.ToString(): an indeterminate (null) state prints nothing
        let state = |i: usize| {
            touched[i].then(|| format!("IsChecked = {}", checked[i].map_or("", |on| if on { "True" } else { "False" })))
        };
        let toggle = |id: &'static str, label: &'static str, i: usize| {
            AppBarToggleButton::new(id)
                .label(label)
                .checked(checked[i] == Some(true))
                .indeterminate(checked[i].is_none())
                .on_state_change(toggled(&this, i))
        };
        let symbol = self.example(
            "app-bar-toggle-symbol",
            sample(include_str!("../../samples/AppBarToggleButtonSymbolIcon.txt"), &[]),
            with_output(toggle("AppBarToggleButton1", "SymbolIcon", 0).icon("\u{e8b1}"), state(0)),
            None,
            None,
            cx,
        );
        let bitmap = self.example(
            "app-bar-toggle-bitmap",
            sample(include_str!("../../samples/AppBarToggleButtonBitmapIcon.txt"), &[]),
            with_output(toggle("AppBarToggleButton2", "BitmapIcon", 1).content(bitmap_icon()), state(1)),
            None,
            None,
            cx,
        );
        let font = self.example(
            "app-bar-toggle-font",
            sample(include_str!("../../samples/AppBarToggleButtonFontIcon.txt"), &[]),
            with_output(toggle("AppBarToggleButton3", "FontIcon", 2).content(font_icon()), state(2)),
            None,
            None,
            cx,
        );
        let three = self.example(
            "app-bar-toggle-three-state",
            sample(include_str!("../../samples/AppBarToggleButtonThreeState.txt"), &[]),
            with_output(toggle("AppBarToggleButton4", "PathIcon", 3).content(path_icon()).three_state(true), state(3)),
            None,
            None,
            cx,
        );
        vec![symbol, bitmap, font, three]
    }

    pub(crate) fn app_bar_separator_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let row = CommandBar::new("AppBarSeparatorBar")
            .primary_command(AppBarButton::new("AppBarSeparatorAttach").label("Attach Camera").icon("\u{e8a2}"))
            .primary_command(AppBarSeparator::new())
            .primary_command(AppBarButton::new("AppBarSeparatorLike").label("Like").icon("\u{e8e1}"))
            .primary_command(AppBarButton::new("AppBarSeparatorDislike").label("Dislike").icon("\u{e8e0}"))
            .primary_command(AppBarSeparator::new())
            .primary_command(AppBarButton::new("AppBarSeparatorOrientation").label("Orientation").icon("\u{e8b4}"));
        vec![self.example("app-bar-separator", sample(include_str!("../../samples/AppBarSeparatorButtons.txt"), &[]), row, None, None, cx)]
    }
}
