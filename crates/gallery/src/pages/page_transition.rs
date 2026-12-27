//! WinUI Gallery's Page Transitions page, and the two sample pages its frames show.
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, FontWeight, SharedString, Window, px, rgb};
use gpui_kit_winui::tokens::AccentShade;
use gpui_kit_winui::{ActiveWinUiTheme as _, Button, Frame, FrameState, NavigationTransition, RadioButton, ScrollViewer};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::{Div, div};

const MODES: [(&str, NavigationTransition); 8] = [
    ("Default", NavigationTransition::Default),
    ("Entrance", NavigationTransition::Entrance),
    ("DrillIn", NavigationTransition::DrillIn),
    ("Suppress", NavigationTransition::Suppress),
    ("Slide from Right", NavigationTransition::SlideFromRight),
    ("Slide from Left", NavigationTransition::SlideFromLeft),
    ("Common", NavigationTransition::Common),
    ("Continuum", NavigationTransition::Continuum),
];

pub(super) const LOREM: &str = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat. Duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla pariatur. Excepteur sint occaecat cupidatat non proident, sunt in culpa qui officia deserunt mollit anim id est laborum.";

#[derive(Clone, Copy, PartialEq)]
pub(super) enum SamplePage {
    One,
    Two,
}

/// SamplePage1.xaml, with `block` for its accent rectangle and every size times `scale`.
pub(super) fn sample_page_1(scale: f32, block: AnyElement) -> AnyElement {
    let u = |v: f32| px(v * scale);
    let tile = |color| div().flex_1().min_w_0().h(u(150.)).m(u(6.)).child(div().size_full().bg(rgb(color)));
    let (dark, light) = (0xa9a9a9, 0xd3d3d3);
    // on a phone the accent rectangle leaves the tiles some room
    let tiles = div()
        .flex_1()
        .min_w(u(120.))
        .child(div().flex().child(tile(dark)).child(tile(light)))
        .child(div().flex().child(tile(light)).child(tile(dark)));
    // scaled text comes out a little wider, which could add a line in flight
    let room = if scale == 1. { 0. } else { 3. };
    let page = div()
        .child(div().flex().child(div().min_w_0().w(u(250.)).h(u(314.)).m(u(5.)).child(block)).child(tiles))
        .child(div().ml(u(6.)).mr(u(6. - room)).my(u(12.)).text_size(u(14.)).line_height(u(20.)).child(LOREM));
    ScrollViewer::new("SamplePage1").size_full().child(page).into_any_element()
}

/// SamplePage2.xaml: its accent rectangle is `block`, beside `panel`.
pub(super) fn sample_page_2(scale: f32, block: AnyElement, panel: AnyElement) -> AnyElement {
    let u = |v: f32| px(v * scale);
    let page = div()
        .flex()
        .items_start()
        .child(div().flex_none().w(u(150.)).h(u(200.)).m(u(12.)).child(block))
        .child(div().flex_1().min_w_0().m(u(12.)).child(panel));
    ScrollViewer::new("SamplePage2").size_full().child(page).into_any_element()
}

/// SamplePage2's ContentPanel.
pub(super) fn content_panel(scale: f32) -> Div {
    let u = |v: f32| px(v * scale);
    div()
        .child(
            div()
                .mb(u(12.))
                .text_size(u(28.))
                .line_height(u(36.))
                .font_weight(FontWeight::SEMIBOLD)
                .child("Lorem ipsum dolor sit amet, consectetur adipiscing elit"),
        )
        .child(div().mr(u(if scale == 1. { 0. } else { -3. })).text_size(u(14.)).line_height(u(19.)).child(LOREM))
}

/// State the page's samples keep between frames.
pub(crate) struct State {
    frame: Entity<FrameState<SamplePage>>,
    mode: usize,
}

impl State {
    pub(crate) fn new(_: &mut Window, cx: &mut Context<Gallery>) -> Self {
        Self { frame: cx.new(|_| FrameState::new(SamplePage::One)), mode: 0 }
    }
}

impl Gallery {
    pub(crate) fn page_transition_samples(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let state = &self.page_transition;
        let accent = rgb(cx.winui().accent.shade(AccentShade::Base));
        let (mode, transition) = (state.mode, MODES[state.mode].1);
        let frame = Frame::new("ContentFrame", &state.frame, move |page, scale, _, _| {
            let block = div().size_full().bg(accent).into_any_element();
            match page {
                SamplePage::One => sample_page_1(scale, block),
                SamplePage::Two => sample_page_2(scale, block, content_panel(scale).into_any_element()),
            }
        })
        .h(px(600.));

        let radios = MODES.iter().enumerate().map(|(i, (label, _))| {
            let this = this.clone();
            RadioButton::new(SharedString::from(format!("page-transition-{i}"))).label(*label).checked(mode == i).on_click(move |_, cx| {
                this.update(cx, |g, cx| {
                    g.page_transition.mode = i;
                    cx.notify();
                })
                .ok();
            })
        });
        let (forward, back) = (state.frame.clone(), state.frame.clone());
        let options = div()
            .flex()
            .flex_col()
            .child(body("Transition modes").mb(px(8.)))
            .child(div().flex().flex_col().items_start().gap(px(8.)).children(radios))
            .child(body("Navigate").mt(px(12.)).mb(px(8.)))
            .child(Button::new("ForwardButton1").label("Navigate Forward").mb(px(8.)).on_click(move |_, _, cx| {
                forward.update(cx, |frame, cx| {
                    let next = if frame.back_stack_depth() % 2 == 1 { SamplePage::One } else { SamplePage::Two };
                    frame.navigate(next, transition, cx);
                });
            }))
            .child(Button::new("BackwardButton1").label("Navigate Backward").on_click(move |_, _, cx| {
                back.update(cx, |frame, cx| frame.go_back(cx));
            }));
        let source = sample(include_str!("../../samples/PageTransitions.txt"), &[("Transition", format!("{transition:?}"))]);
        vec![self.example("page-transitions", source, frame, None, Some(options.into_any_element()), cx)]
    }
}
