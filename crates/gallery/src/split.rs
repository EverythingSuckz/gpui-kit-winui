//! The window splits into a cached shell (title bar and navigation pane), the
//! page, drawn into the shell's content area, and a layer over it for the
//! page's endless animations. While one runs, its frames redraw only the layer:
//! the shell and the page are replayed from the last frame, much as WinUI
//! animates a visual without laying the window out again.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui_kit::base::input::{InputState, TextareaState};
use gpui_kit::{
    AnyElement, App, AppContext as _, AvailableSpace, Bounds, ContentMask, Context, Div, Element, ElementId, Entity, EntityId, Global,
    GlobalElementId, InspectorElementId, IntoElement, LayoutId, ParentElement as _, Pixels, Point, Position, Render, Style, StyleRefinement,
    Styled as _, Subscription, WeakEntity, Window, canvas, div,
};
use gpui_kit_winui::{ColorPickerState, NumberBoxState, RequestedTheme, SliderState};

use crate::Gallery;

/// Where something drawn elsewhere belongs: its bounds and clip.
pub type Slot = Rc<Cell<Option<(Bounds<Pixels>, ContentMask<Pixels>)>>>;

type Lift = (Slot, Box<dyn Fn() -> AnyElement>);

/// The page's running animations, and the spots it keeps for them.
pub type Lifts = Rc<RefCell<Vec<Lift>>>;

struct PageId(EntityId);

impl Global for PageId {}

/// A cached view isn't told when a control state it reads changes: pass that on to the page.
pub fn watch_states(cx: &mut App) {
    fn watch<T: 'static>(cx: &mut App) {
        cx.observe_new(|_: &mut T, _, cx| {
            cx.observe_self(|_, cx| {
                if let Some(&PageId(page)) = cx.try_global() {
                    App::notify(cx, page);
                }
            })
            .detach();
        })
        .detach();
    }
    watch::<InputState>(cx);
    watch::<TextareaState>(cx);
    watch::<NumberBoxState>(cx);
    watch::<SliderState>(cx);
    watch::<ColorPickerState>(cx);
}

pub struct Views {
    shell: Entity<Shell>,
    page: Entity<PageHost>,
    layer: Entity<Layer>,
}

impl Views {
    pub fn new(search: &Entity<InputState>, cx: &mut Context<Gallery>) -> Self {
        let gallery = cx.entity();
        let weak = gallery.downgrade();
        let shell = cx.new(|cx| Shell {
            gallery: weak.clone(),
            _observe: [cx.observe(&gallery, |_, _, cx| cx.notify()), cx.observe(search, |_, _, cx| cx.notify())],
        });
        let page = cx.new(|cx| PageHost {
            gallery: weak.clone(),
            drawn_at: None,
            _observe: cx.observe(&gallery, |_, _, cx| cx.notify()),
        });
        cx.set_global(PageId(page.entity_id()));
        Self { shell, page, layer: cx.new(|_| Layer { gallery: weak }) }
    }

    pub fn shell(&self) -> AnyElement {
        self.shell.clone().cached(StyleRefinement::default().size_full()).into_any_element()
    }

    /// The page, replayed until something notifies or moves it while it has `lifts`.
    pub fn page(&self, slot: &Slot, lifts: &Lifts) -> Portal {
        let (page, lifts) = (self.page.clone(), lifts.clone());
        Portal::new(slot, move |bounds, cx| {
            if !lifts.borrow().is_empty() && page.read(cx).drawn_at == Some(bounds) {
                page.cached(StyleRefinement::default().size_full()).into_any_element()
            } else {
                page.into_any_element()
            }
        })
    }

    pub fn layer(&self, slot: &Slot) -> Portal {
        let layer = self.layer.clone();
        Portal::new(slot, move |_, _| layer.into_any_element())
    }
}

pub struct Shell {
    gallery: WeakEntity<Gallery>,
    _observe: [Subscription; 2],
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.gallery.update(cx, |g, cx| g.render_shell(window, cx)).unwrap_or_else(|_| gpui_kit::Empty.into_any_element())
    }
}

pub struct PageHost {
    gallery: WeakEntity<Gallery>,
    drawn_at: Option<Bounds<Pixels>>,
    _observe: Subscription,
}

impl Render for PageHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = self.gallery.update(cx, |g, cx| (g.page_slot.get(), g.render_page(window, cx))).ok();
        let (slot, page) = page.unwrap_or_else(|| (None, gpui_kit::Empty.into_any_element()));
        let bounds = slot.map(|(bounds, _)| bounds);
        self.drawn_at = bounds;
        placed(bounds.unwrap_or_default(), page)
    }
}

/// Draws the page's [`Lifts`]. It renders every frame the window draws, after the page.
pub struct Layer {
    gallery: WeakEntity<Gallery>,
}

impl Render for Layer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (lifts, opacity, theme) =
            self.gallery.read_with(cx, |g, _| (g.lifts.clone(), g.page_opacity, g.sample_theme)).unwrap_or_default();
        let lifts = lifts.borrow();
        div().absolute().opacity(opacity).children(lifts.iter().map(|(slot, build)| {
            let child = RequestedTheme::new(theme, build()).into_any_element();
            Portal::new(slot, move |bounds, _| placed(bounds, child).into_any_element())
        }))
    }
}

/// Keeps room for something a [`Portal`] draws, and records where that is.
pub fn placeholder(slot: &Slot) -> impl IntoElement {
    let slot = slot.clone();
    canvas(move |bounds, window, _| slot.set(Some((bounds, window.content_mask()))), |_, _, _, _| {}).size_full()
}

/// `child` at `bounds` in a window-sized box. gpui rounds to whole pixels from
/// the layout's corner, so only a layout from the window's rounds as in place.
fn placed(bounds: Bounds<Pixels>, child: AnyElement) -> Div {
    let (origin, size) = (bounds.origin, bounds.size);
    div().size_full().child(div().absolute().left(origin.x).top(origin.y).w(size.width).h(size.height).child(child))
}

type Build = Box<dyn FnOnce(Bounds<Pixels>, &mut App) -> AnyElement>;

/// Draws what `build` makes for the slot's bounds over the window, under the clip the slot had.
pub struct Portal {
    slot: Slot,
    build: Option<Build>,
}

impl Portal {
    fn new(slot: &Slot, build: impl FnOnce(Bounds<Pixels>, &mut App) -> AnyElement + 'static) -> Self {
        Self { slot: slot.clone(), build: Some(Box::new(build)) }
    }
}

impl Element for Portal {
    type RequestLayoutState = ();
    type PrepaintState = Option<(ContentMask<Pixels>, AnyElement)>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (window.request_layout(Style { position: Position::Absolute, ..Default::default() }, None, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<(ContentMask<Pixels>, AnyElement)> {
        let (bounds, mask) = self.slot.get()?;
        // an animation scrolled out of view would keep asking for frames
        if !mask.bounds.intersects(&bounds) {
            return None;
        }
        let mut child = self.build.take()?(bounds, cx);
        window.with_content_mask(Some(mask), |window| {
            child.layout_as_root(window.viewport_size().map(AvailableSpace::Definite), window, cx);
            child.prepaint_at(Point::default(), window, cx);
        });
        Some((mask, child))
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        drawn: &mut Option<(ContentMask<Pixels>, AnyElement)>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some((mask, child)) = drawn {
            window.with_content_mask(Some(*mask), |window| child.paint(window, cx));
        }
    }
}
