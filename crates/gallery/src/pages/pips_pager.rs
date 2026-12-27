use gpui_kit::{AnyElement, App, Context, IntoElement, ObjectFit, ParentElement, Styled, StyledImage as _, WeakEntity, img, px};
use gpui_kit_winui::{ComboBox, FlipView, PipsPager, PipsPagerButtonVisibility, PipsPagerWrapMode};

use crate::{Gallery, landscape, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames.
#[derive(Default)]
pub(crate) struct State {
    /// The page the FlipView-integrated pager shows.
    selected: usize,
    /// The page of the options sample's pager.
    selected2: usize,
    /// Index into the orientation list.
    orientation: usize,
    /// Indices into the visibility list.
    previous: usize,
    next: usize,
    /// Index into the wrap list.
    wrap: usize,
}

const ORIENTATIONS: [&str; 2] = ["Horizontal", "Vertical"];
const VISIBILITIES: [(&str, PipsPagerButtonVisibility); 3] = [
    ("Visible", PipsPagerButtonVisibility::Visible),
    ("VisibleOnPointerOver", PipsPagerButtonVisibility::VisibleOnPointerOver),
    ("Collapsed", PipsPagerButtonVisibility::Collapsed),
];
const WRAP_MODES: [(&str, PipsPagerWrapMode); 2] = [("None", PipsPagerWrapMode::None), ("Wrap", PipsPagerWrapMode::Wrap)];

fn update(this: &WeakEntity<Gallery>, cx: &mut App, f: impl FnOnce(&mut State)) {
    this.update(cx, |g, cx| {
        f(&mut g.pips_pager);
        cx.notify();
    })
    .ok();
}

impl Gallery {
    pub(crate) fn pips_pager_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let s = &self.pips_pager;
        // the page's Pictures: LandscapeImage1-8, more than the 5 visible pips
        let photos: Vec<_> = (1..=8).map(landscape).collect();

        let flip = FlipView::new("pips-flip")
            .items(photos.iter().map(|image| img(image.clone()).size_full().object_fit(ObjectFit::Contain)))
            .selected_index(s.selected)
            .on_selection_change({
                let this = this.clone();
                move |i: &usize, _, cx| {
                    let i = *i;
                    update(&this, cx, |s| s.selected = i)
                }
            })
            .w_full()
            .max_w(px(400.))
            .h(px(270.));
        let pager = PipsPager::new("pips-flip-pager")
            .number_of_pages(photos.len())
            .selected_index(s.selected)
            .on_change({
                let this = this.clone();
                move |i: &usize, _, cx| {
                    let i = *i;
                    update(&this, cx, |s| s.selected = i)
                }
            })
            .mt(px(12.));
        // the StackPanel sizes to the FlipView's MaxWidth, so the pips centre under it
        let integrated = div()
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(400.))
            .child(flip)
            .child(div().flex().justify_center().child(pager));

        let orientation = s.orientation;
        let (previous, next, wrap) = (s.previous, s.next, s.wrap);
        let pips = PipsPager::new("pips-options")
            .number_of_pages(10)
            .selected_index(s.selected2)
            .previous_button_visibility(VISIBILITIES[previous].1)
            .next_button_visibility(VISIBILITIES[next].1)
            .wrap_mode(WRAP_MODES[wrap].1)
            .on_change({
                let this = this.clone();
                move |i: &usize, _, cx| {
                    let i = *i;
                    update(&this, cx, |s| s.selected2 = i)
                }
            });
        let pips = if orientation == 1 { pips.vertical() } else { pips };

        let combo = |id: &'static str, header: &'static str, items: Vec<String>, selected: usize, apply: fn(&mut State, usize)| {
            let this = this.clone();
            ComboBox::new(id)
                .header(header)
                .items(items)
                .selected_index(Some(selected))
                .on_change(move |i: &usize, _, cx| {
                    let i = *i;
                    update(&this, cx, |s| apply(s, i))
                })
                .w(px(200.))
        };
        let options = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(combo(
                "PipsOrientation",
                "Orientation",
                ORIENTATIONS.map(String::from).to_vec(),
                orientation,
                |s, i| s.orientation = i,
            ))
            .child(combo(
                "PipsPreviousVisibility",
                "Previous Button Visibility",
                VISIBILITIES.map(|(name, _)| name.to_string()).to_vec(),
                previous,
                |s, i| s.previous = i,
            ))
            .child(combo(
                "PipsNextVisibility",
                "Next Button Visibility",
                VISIBILITIES.map(|(name, _)| name.to_string()).to_vec(),
                next,
                |s, i| s.next = i,
            ))
            .child(combo(
                "PipsWrapMode",
                "Wrap Mode",
                WRAP_MODES.map(|(name, _)| name.to_string()).to_vec(),
                wrap,
                |s, i| s.wrap = i,
            ));

        let integrated_sample = sample(include_str!("../../samples/PipsPagerIntegratedFlipview.txt"), &[]);
        let options_sample = sample(
            include_str!("../../samples/PipsPagerOptionsChangeOrientation.txt"),
            &[
                ("Orientation", ORIENTATIONS[orientation].to_string()),
                ("PrevButton", VISIBILITIES[previous].0.to_string()),
                ("NextButton", VISIBILITIES[next].0.to_string()),
                ("WrapMode", WRAP_MODES[wrap].0.to_string()),
            ],
        );
        vec![
            self.example("pips-pager-flipview", integrated_sample, integrated, None, None, cx),
            self.example("pips-pager-options", options_sample, div().flex().items_center().child(pips), None, Some(options.into_any_element()), cx),
        ]
    }
}
