use std::sync::Arc;

use gpui_kit::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, Window, px};
use gpui_kit_winui::{SemanticZoom, SemanticZoomGroup};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

// every item is as large as the first: 300 of text and its margins, three lines
const ITEM_SIZE: (f32, f32) = (324., 69.);

/// The groups of WinUI Gallery's ControlInfoData.json: `# group`, then `title|subtitle` lines.
const DATA: &str = include_str!("../../samples/SemanticZoomData.txt");

struct Group {
    title: &'static str,
    items: Vec<(&'static str, &'static str)>,
}

fn parse(data: &'static str) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for line in data.lines() {
        if let Some(title) = line.strip_prefix("# ") {
            groups.push(Group { title, items: Vec::new() });
        } else if let (Some(group), Some(item)) = (groups.last_mut(), line.split_once('|')) {
            group.items.push(item);
        }
    }
    groups
}

/// State the page's samples keep between frames.
pub(crate) struct State {
    groups: Arc<Vec<Group>>,
}

impl State {
    pub(crate) fn new(_window: &mut Window, _cx: &mut Context<Gallery>) -> Self {
        Self { groups: Arc::new(parse(DATA)) }
    }
}

fn item_template((title, subtitle): (&'static str, &'static str), scale: f32) -> AnyElement {
    let line = |text| body(text).text_size(px(14. * scale)).line_height(px(19. * scale));
    div()
        .size_full()
        .px(px(12. * scale))
        .py(px(6. * scale))
        .flex()
        .flex_col()
        .justify_center()
        .child(line(title).font_weight(FontWeight::SEMIBOLD))
        // gpui counts the space a line ends in, so 300 would wrap sooner than WinUI
        .child(line(subtitle).w(px(304. * scale)).mr(px(-4. * scale)).max_h(px(38. * scale)).overflow_hidden())
        .into_any_element()
}

impl Gallery {
    pub(crate) fn semantic_zoom_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let groups = self.semantic_zoom.groups.clone();
        let headers: Vec<SemanticZoomGroup> = groups.iter().map(|g| SemanticZoomGroup::new(g.title, g.items.len())).collect();
        let zoom = SemanticZoom::new("semantic-zoom", headers, ITEM_SIZE, move |group, item, scale, _, _| {
            item_template(groups[group].items[item], scale)
        })
        .w_full()
        .h(px(500.));
        vec![self.example(
            "semantic-zoom",
            sample(include_str!("../../samples/SemanticZoomSimple.txt"), &[]),
            zoom,
            None,
            None,
            cx,
        )]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_groups_parse() {
        let groups = parse(DATA);
        assert_eq!((groups[0].title, groups[0].items.len()), ("Fundamentals", 7));
        assert_eq!(groups[1].title, "Design");
        assert!(groups.iter().all(|g| !g.items.is_empty()));
    }
}
