//! Opens every built page and clicks and types all over it: nothing may panic.

use std::sync::atomic::{AtomicUsize, Ordering};

use gpui_kit::base::Root;
use gpui_kit_winui::ThemeVariant;
use gpui_kit::{Modifiers, MouseButton, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px, size};

use crate::{Gallery, catalog, gallery};

const STEP_X: f32 = 96.;
const STEP_Y: f32 = 40.;
// the next page to try, for whichever worker is free
static NEXT: AtomicUsize = AtomicUsize::new(0);
const KEYS: [&str; 16] = [
    "a", "tab", "down", "enter", "right", "escape", "space", "up", "shift-tab", "left", "home", "end", "ctrl-n", "delete", "f4", "backspace",
];

fn stress(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        gpui_kit_winui::init(cx);
        crate::split::watch_states(cx);
        cx.set_reduce_motion(true);
    });
    let mut view = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let gallery = gallery(window, cx);
        view = Some(gallery.clone());
        Root::new(gallery, window, cx)
    });
    let view = view.expect("the window was built");
    cx.simulate_resize(size(px(1536.), px(808.)));
    let built = catalog::GROUPS.iter().flat_map(|g| g.items.iter().map(|i| i.id)).filter(|id| crate::home::is_built(id)).chain(crate::home::DESIGN);
    let only = std::env::var("STRESS_PAGES").unwrap_or_default();
    let pages: Vec<&str> =
        built.chain(["Home", "Settings"]).filter(|page| only.is_empty() || only.split(',').any(|o| o == *page)).collect();
    while let Some(&page) = pages.get(NEXT.fetch_add(1, Ordering::Relaxed)) {
        eprintln!("{page}");
        let began = std::time::Instant::now();
        let open = |cx: &mut VisualTestContext| {
            view.update(cx, |g: &mut Gallery, cx| g.navigate(page.into(), cx));
            cx.run_until_parked();
        };
        open(cx);
        let mut key = KEYS.iter().cycle();
        for _screen in 0..3 {
            let mut y = 60.;
            let mut row = 0;
            while y < 800. {
                // staggered, so a column of controls isn't missed
                let mut x = 340. + (row % 3) as f32 * STEP_X / 3.;
                while x < 1530. {
                    let at = point(px(x), px(y));
                    cx.simulate_mouse_move(at, None, Modifiers::default());
                    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
                    // every so often a drag
                    let to = if ((x + y) as u32).is_multiple_of(5) { point(px(x + 60.), px(y + 20.)) } else { at };
                    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
                    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
                    cx.simulate_keystrokes(key.next().expect("cycles"));
                    if view.read_with(cx, |g, _| g.page != page) {
                        open(cx);
                    }
                    x += STEP_X;
                }
                cx.deactivate_window();
                cx.update(|window, _| window.activate_window());
                y += STEP_Y;
                row += 1;
            }
            cx.simulate_event(ScrollEvent {
                position: point(px(900.), px(500.)),
                delta: ScrollDelta::Pixels(point(px(0.), px(-600.))),
                ..Default::default()
            });
        }
        eprintln!("took {:.1} {page}", began.elapsed().as_secs_f32());
    }
}

/// Goes through all pages and back with the transitions running, so that each is
/// drawn beside another.
#[gpui_kit::test]
fn pages_give_way_to_each_other(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        gpui_kit_winui::init(cx);
        crate::split::watch_states(cx);
    });
    let mut view = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let gallery = gallery(window, cx);
        view = Some(gallery.clone());
        Root::new(gallery, window, cx)
    });
    let view = view.expect("the window was built");
    let draw = |cx: &mut VisualTestContext| cx.update(|window, cx| window.draw(cx).clear(cx));
    let leaves = |cx: &mut VisualTestContext| view.read_with(cx, |g, cx| g.frame.read(cx).is_navigating());
    let built = catalog::GROUPS.iter().flat_map(|g| g.items.iter().map(|i| i.id)).filter(|id| crate::home::is_built(id)).chain(crate::home::DESIGN);
    // Home, or what a test filter makes of it: the first argument names the page
    let first = view.read_with(cx, |g, _| g.page.clone());
    let pages: Vec<_> = std::iter::once(first).chain(built.chain(["Settings"]).map(Into::into)).collect();
    for (i, page) in pages.iter().enumerate().skip(1) {
        view.update(cx, |g, cx| {
            // all but Suppress
            g.transition = crate::TRANSITIONS[i % 4].0;
            g.sample_theme = Some(ThemeVariant::Light);
            g.navigate(page.clone(), cx);
        });
        draw(cx);
        assert!(leaves(cx), "{page}");
        // the page that leaves keeps its theme, the new one starts without
        assert!(view.read_with(cx, |g, _| g.page == *page && g.sample_theme.is_none() && g.left.1.is_some()), "{page}");
    }
    for page in pages.iter().rev().skip(1) {
        view.update(cx, |g, cx| g.go_back(cx));
        draw(cx);
        assert!(leaves(cx) && view.read_with(cx, |g, _| g.page == *page), "{page}");
    }
    assert!(!view.read_with(cx, |g, cx| g.frame.read(cx).can_go_back()));
}

macro_rules! workers {
    ($($name:ident)*) => { $(
        #[gpui_kit::test]
        fn $name(cx: &mut TestAppContext) {
            stress(cx);
        }
    )* };
}

workers!(pages_1 pages_2 pages_3 pages_4 pages_5 pages_6 pages_7 pages_8 pages_9 pages_10 pages_11 pages_12);
