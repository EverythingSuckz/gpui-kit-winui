use gpui_kit::{AnyElement, App, ClickEvent, Context, IntoElement as _, SharedString, Window};
use gpui_kit_winui::{BreadcrumbBar, Button};

use crate::{Gallery, sample};

/// State the page's samples keep between frames.
#[derive(Default)]
pub(crate) struct State {
    /// The custom-template sample's items after clicks; `None` is the starting list.
    folders: Option<Vec<SharedString>>,
}

const PATH: [&str; 8] = [
    "Home",
    "Documents",
    "Design",
    "Northwind",
    "Images",
    "Folder1",
    "Folder2",
    "Folder3",
];

fn starting_folders() -> Vec<SharedString> {
    ["Home", "Folder1", "Folder2", "Folder3"].map(SharedString::from).to_vec()
}

impl Gallery {
    pub(crate) fn breadcrumb_bar_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let folders = self.breadcrumb_bar.folders.clone().unwrap_or_else(starting_folders);
        let on_click = {
            let this = this.clone();
            move |index: usize, _: &mut Window, cx: &mut App| {
                this.update(cx, |g, cx| {
                    g.breadcrumb_bar.folders.get_or_insert_with(starting_folders).truncate(index + 1);
                    cx.notify();
                })
                .ok();
            }
        };
        let reset = {
            let this = this.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                this.update(cx, |g, cx| {
                    g.breadcrumb_bar.folders = None;
                    cx.notify();
                })
                .ok();
            }
        };
        let control = self.example(
            "breadcrumb-bar-control",
            sample(include_str!("../../samples/BreadcrumbBarControl.txt"), &[]),
            BreadcrumbBar::new("breadcrumb-bar-control").items(PATH),
            None,
            None,
            cx,
        );
        let template = self.example(
            "breadcrumb-bar-template",
            sample(include_str!("../../samples/BreadcrumbBarCustomTemplate.txt"), &[]),
            BreadcrumbBar::new("breadcrumb-bar-template").items(folders).on_item_click(on_click),
            None,
            Some(
                Button::new("breadcrumb-bar-reset")
                    .label("Reset sample")
                    .on_click(reset)
                    .into_any_element(),
            ),
            cx,
        );
        vec![control, template]
    }
}
