use gpui_kit::{AnyElement, Context, FontWeight, IntoElement as _, Styled as _, Window, px, rgb};
use gpui_kit_winui::{Run, TextBlock, TextWrapping, ToggleSwitch};

use crate::{Gallery, family, sample};

/// State the page's samples keep between frames.
pub(crate) struct State {
    selectable: bool,
}

impl State {
    pub(crate) fn new(_window: &mut Window, _cx: &mut Context<Gallery>) -> Self {
        Self { selectable: false }
    }
}

impl Gallery {
    pub(crate) fn text_block_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let selectable = self.text_block.selectable;
        let simple = self.example(
            "text-block-simple",
            sample(include_str!("../../samples/SimpleTextblock.txt"), &[]),
            TextBlock::new("I am a TextBlock."),
            None,
            None,
            cx,
        );
        let styled = self.example(
            "text-block-style",
            sample(include_str!("../../samples/TextblockStyleApplied.txt"), &[]),
            TextBlock::new("I am a styled TextBlock.").font_family(family("Comic Sans MS")).italic(),
            None,
            None,
            cx,
        );
        let various = self.example(
            "text-block-properties",
            sample(include_str!("../../samples/TextblockVariousProperties.txt"), &[]),
            TextBlock::new("I am super excited to be here!")
                .font_family(family("Arial"))
                .text_size(px(24.))
                .italic()
                .text_color(rgb(0x6495ed))
                .character_spacing(200.)
                .text_wrapping(TextWrapping::WrapWholeWords),
            None,
            None,
            cx,
        );
        let inlines = self.example(
            "text-block-inlines",
            sample(include_str!("../../samples/TextblockInlineTextElements.txt"), &[]),
            TextBlock::new("")
                .child(
                    Run::new("Text in a TextBlock doesn't have to be a simple string.")
                        .font_family(family("Times New Roman"))
                        .text_color(rgb(0xa9a9a9)),
                )
                .line_break()
                .child("Text can be ")
                .child(Run::new("bold").font_weight(FontWeight::BOLD))
                .child(", ")
                .child(Run::new("italic").italic())
                .child(", or ")
                .child(Run::new("underlined").underline())
                .child("."),
            None,
            None,
            cx,
        );
        let this = cx.entity().downgrade();
        let switch = ToggleSwitch::new("text-block-selection").header("IsTextSelectionEnabled").checked(selectable).on_click(move |on, _, cx| {
            let on = *on;
            this.update(cx, |g, cx| {
                g.text_block.selectable = on;
                cx.notify();
            })
            .ok();
        });
        let selecting = self.example(
            "text-block-selectable",
            sample(
                include_str!("../../samples/SelectableTextblock.txt"),
                &[("IsTextSelectionEnabled", if selectable { "True" } else { "False" }.into()), ("selectable", selectable.to_string())],
            ),
            TextBlock::new("I am a selectable TextBlock with custom SelectionHighlightColor.")
                .selectable(selectable)
                .selection_highlight_color(rgb(0xff8c00))
                .mb_auto(),
            None,
            Some(switch.into_any_element()),
            cx,
        );
        vec![simple, styled, various, inlines, selecting]
    }
}
