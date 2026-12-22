//! WinUI's Pivot.
use gpui_kit::{
    AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _, Window, px,
};
use gpui_kit_winui::{Pivot, PivotItem};

use crate::{Gallery, body, sample};

impl Gallery {
    pub(crate) fn pivot_samples(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let pivot = Pivot::new("Pivot")
            .title("EMAIL")
            .items(
                [
                    ("All", "all"),
                    ("Unread", "unread"),
                    ("Flagged", "flagged"),
                    ("Urgent", "urgent"),
                ]
                .map(|(header, kind)| {
                    PivotItem::new(header).child(body(format!("{kind} emails go here.")))
                }),
            )
            .flex_1()
            .min_h(px(400.));
        vec![
            self.example(
                "pivot-basic",
                sample(include_str!("../../samples/BasicPivot.txt"), &[]),
                pivot,
                None,
                None,
                cx,
            )
            .into_any_element(),
        ]
    }
}
