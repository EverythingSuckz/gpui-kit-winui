//! WinUI Gallery's Badge notifications page.
use std::io;

use gpui_kit::{AnyElement, AppContext as _, Context, Entity, IntoElement as _, ParentElement as _, SharedString, Styled as _, Subscription, Task, Window, px};
use gpui_kit_winui::zoom::div;
use gpui_kit_winui::{BadgeNotificationGlyph, BadgeNotificationManager, Button, ComboBox, InfoBar, NumberBox, NumberBoxChanged, NumberBoxState};

use crate::{Gallery, body, sample};

#[derive(Clone, Copy, PartialEq)]
enum Set {
    Count,
    Glyph,
}

/// State the page's samples keep between frames.
pub(crate) struct State {
    count: Entity<NumberBoxState>,
    glyph: usize,
    set: Option<Set>,
    failed: Option<(Set, SharedString)>,
    _changed: Subscription,
}

impl State {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let count = cx.new(|cx| NumberBoxState::new(window, cx).range(1., f64::MAX).large_change(10.).with_value(5., window, cx));
        let changed = cx.subscribe_in(&count, window, |g, _, _: &NumberBoxChanged, window, cx| {
            if g.badge_notification.set == Some(Set::Count) {
                g.set_badge(Set::Count, window, cx);
            }
            cx.notify();
        });
        Self { count, glyph: 1, set: None, failed: None, _changed: changed }
    }
}

impl Gallery {
    fn set_badge(&mut self, set: Set, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.badge_notification.count.read(cx).value();
        let glyph = BadgeNotificationGlyph::ALL[self.badge_notification.glyph];
        self.badge_notification.set = Some(set);
        // tests click everything, and the taskbar is the developer's own
        if cfg!(test) {
            return;
        }
        let done = match set {
            Set::Count => BadgeNotificationManager::set_badge_as_count(if count.is_nan() { 0 } else { count as u32 }, window, cx),
            Set::Glyph => BadgeNotificationManager::set_badge_as_glyph(glyph, window, cx),
        };
        self.badge_done(set, done, cx);
    }

    fn clear_badge(&mut self, set: Set, window: &mut Window, cx: &mut Context<Self>) {
        self.badge_notification.set = None;
        if !cfg!(test) {
            let done = BadgeNotificationManager::clear_badge(window, cx);
            self.badge_done(set, done, cx);
        }
    }

    fn badge_done(&mut self, set: Set, done: Task<io::Result<()>>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let failed = done.await.err().map(|error| (set, format!("The badge couldn't be changed: {error}.").into()));
            this.update(cx, |g, cx| {
                g.badge_notification.failed = failed;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn badge_notification_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let state = &self.badge_notification;
        let buttons = |set: Set, id: &'static str, label: &'static str| {
            let (put, clear) = (this.clone(), this.clone());
            let failed = state.failed.as_ref().filter(|(of, _)| *of == set).map(|(_, text)| body(text.clone()).max_w_full());
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(8.))
                .child(Button::new(id).label(label).w(px(160.)).on_click(move |_, window, cx| {
                    put.update(cx, |g, cx| g.set_badge(set, window, cx)).ok();
                }))
                .child(Button::new(SharedString::from(format!("{id}-clear"))).label("Clear badge").w(px(160.)).on_click(move |_, window, cx| {
                    clear.update(cx, |g, cx| g.clear_badge(set, window, cx)).ok();
                }))
                .children(failed)
        };
        let (title, message) = if cfg!(target_family = "wasm") {
            ("The badge is on the browser tab", "Browsers have no taskbar button to put it on. Once a page is installed as an app, its icon gets the badge too.")
        } else {
            ("No package needed", "The badge sits on the window's taskbar button, so it works for apps without a package (MSIX) too. WinUI's needs one.")
        };
        let note = InfoBar::new("badge-note").title(title).message(message).closable(false);

        let number = div().w(px(160.)).child(NumberBox::new("badge-count", &state.count).header("Badge count").inline_spin_buttons());
        let glyphs = this.clone();
        let glyph = ComboBox::new("badge-glyph")
            .header("BadgeNotificationGlyph")
            .items(BadgeNotificationGlyph::ALL.map(|glyph| SharedString::from(format!("{glyph:?}"))).to_vec())
            .selected_index(Some(state.glyph))
            .w(px(160.))
            .on_change(move |i, window, cx| {
                let i = *i;
                glyphs
                    .update(cx, |g, cx| {
                        g.badge_notification.glyph = i;
                        if g.badge_notification.set == Some(Set::Glyph) {
                            g.set_badge(Set::Glyph, window, cx);
                        }
                        cx.notify();
                    })
                    .ok();
            });
        let count_code = sample(include_str!("../../samples/BadgeNotificationCount.txt"), &[("BadgeCount", state.count.read(cx).value().to_string())]);
        let glyph_code = sample(
            include_str!("../../samples/BadgeNotificationGlyph.txt"),
            &[("SelectedGlyph", format!("{:?}", BadgeNotificationGlyph::ALL[state.glyph]))],
        );
        let count = buttons(Set::Count, "badge-set-count", "Set badge as count");
        let signs = buttons(Set::Glyph, "badge-set-glyph", "Set badge glyph");
        vec![
            div().mt(px(10.)).child(note).into_any_element(),
            self.example("badge-count", count_code, count, None, Some(number.into_any_element()), cx),
            self.example("badge-glyph", glyph_code, signs, None, Some(glyph.into_any_element()), cx),
        ]
    }
}
