//! gpui loads every installed font for the first text in an SVG, which can hold a
//! window up for seconds. Drawn with Windows' own text system, that must not happen
//! while a page is drawn.
#![cfg(windows)]

use std::borrow::Cow;
use std::sync::{Arc, Mutex};

use gpui_kit::{AnyElement, AssetSource, Context, Image, ImageFormat, IntoElement, ParentElement as _, Render, Result, SharedString, Styled as _, TestApp, Window, div, px};
use gpui_kit_winui::{Chart, ChartAxis, ChartSeries, ImageIcon};

/// What was asked for. gpui asks for its own fonts whenever it loads the others.
#[derive(Default)]
struct Assets(Mutex<Vec<String>>);

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        self.0.lock().unwrap().push(path.into());
        Ok(None)
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

impl Assets {
    fn loaded_fonts(&self) -> bool {
        self.0.lock().unwrap().iter().any(|path| path.starts_with("fonts/"))
    }
}

struct Page<F> {
    shown: bool,
    build: F,
}

impl<F: Fn() -> AnyElement + 'static> Render for Page<F> {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(self.shown.then(|| (self.build)()))
    }
}

/// Whether drawing it loads the fonts, and whether what that leaves for later does.
fn loads_fonts(build: impl Fn() -> AnyElement + 'static) -> (bool, bool) {
    let assets = Arc::new(Assets::default());
    let text = gpui_kit::platform::current_platform(false).text_system();
    let mut app = TestApp::with_text_system_and_assets(text, assets.clone());
    app.update(gpui_kit_winui::init);
    let mut window = app.open_window(|_, _| Page { shown: false, build });
    window.update(|page, _, _| page.shown = true);
    window.draw();
    let at_once = assets.loaded_fonts();
    app.run_until_parked();
    (at_once, assets.loaded_fonts())
}

#[test]
fn a_y_axis_title_loads_no_fonts() {
    for title in ["Profit", "Profit & <loss>", "利益", "Прибыль العربية", "Profit 🎉"] {
        let chart = move || {
            Chart::new("chart")
                .size(px(400.))
                .x_values(["a", "b"])
                .y_axis(ChartAxis::linear().label(title))
                .series(ChartSeries::line("s").values(vec![1., 2.]))
                .into_any_element()
        };
        assert_eq!(loads_fonts(chart), (false, false), "{title}");
    }
}

#[test]
fn an_icon_with_text_loads_fonts_in_the_background() {
    let icon = |svg: &'static str| {
        let image = Arc::new(Image::from_bytes(ImageFormat::Svg, svg.as_bytes().to_vec()));
        move || ImageIcon::new(image.clone()).size(px(20.)).into_any_element()
    };
    let text = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><text y="15">A</text></svg>"#;
    assert_eq!(loads_fonts(icon(text)), (false, true));
    let shape = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><rect width="9" height="9"/></svg>"#;
    assert_eq!(loads_fonts(icon(shape)), (false, false));
}
