//! Part of a window in another theme, drawn in gpui's headless window.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::base::{Theme, ThemeAppearance};
use gpui_kit::{App, Context, IntoElement, ParentElement as _, Render, RenderOnce, TestAppContext, Window, canvas, deferred, div};
use gpui_kit_winui::{ActiveWinUiTheme as _, RequestedTheme, ThemeVariant, WinUiTheme};

type Seen = Rc<RefCell<Vec<(&'static str, bool)>>>;

/// Notes whether it renders and paints dark.
#[derive(IntoElement)]
struct Probe(&'static str, Seen);

impl RenderOnce for Probe {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Probe(name, seen) = self;
        let text = window.text_style().color;
        let theme = cx.winui();
        assert_eq!(theme.is_dark(), text.l > 0.5, "{name}: the inherited text colour");
        seen.borrow_mut().push((name, theme.is_dark()));
        canvas(
            |_, _, _| (),
            move |_, _, _, cx| {
                assert_eq!(cx.winui().is_dark(), Theme::global(cx).appearance == ThemeAppearance::Dark, "{name}: gpui-base's theme");
                seen.borrow_mut().push((name, cx.winui().is_dark()));
            },
        )
    }
}

struct Page(Seen);

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let probe = |name| Probe(name, self.0.clone());
        div()
            .child(RequestedTheme::new(
                ThemeVariant::Dark,
                div()
                    .child(probe("dark"))
                    .child(RequestedTheme::new(ThemeVariant::Light, probe("light in dark")))
                    .child(RequestedTheme::new(None, probe("default in dark")))
                    .child(deferred(div().child(probe("popup"))))
            ))
            .child(probe("after"))
    }
}

#[gpui_kit::test]
fn only_the_part_asked_for_changes_theme(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit_winui::init(cx);
        WinUiTheme::set_variant(ThemeVariant::Light, cx);
    });
    let seen = Seen::default();
    let (_, cx) = cx.add_window_view(|_, _| Page(seen.clone()));
    cx.run_until_parked();
    let seen = seen.borrow();
    for (name, dark) in [("dark", true), ("light in dark", false), ("default in dark", true), ("popup", true), ("after", false)] {
        let of: Vec<bool> = seen.iter().filter(|(n, _)| *n == name).map(|(_, dark)| *dark).collect();
        // the first is what its colours are read in; a popup paints later, on its own
        assert_eq!(of.first(), Some(&dark), "{name}");
        assert!(name == "popup" || of.iter().all(|d| *d == dark), "{name}");
    }
    cx.update(|_, cx| assert!(!cx.winui().is_dark() && Theme::global(cx).appearance == ThemeAppearance::Light));
}
