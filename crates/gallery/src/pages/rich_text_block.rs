use gpui_kit::{AnyElement, Context, FontWeight, IntoElement as _, ParentElement as _, Styled as _, Window, px, rgb};
use gpui_kit_winui::{ComboBox, Hyperlink, RichTextBlock, Run, TextAlignment, TextHighlighter};

use crate::{Gallery, sample};
use gpui_kit_winui::zoom::div;

const HIGHLIGHTS: [(&str, u32); 3] = [("Yellow", 0xffff00), ("Red", 0xff0000), ("Blue", 0x0000ff)];
const HYPERLINK_DOCS: &str = "https://learn.microsoft.com/windows/windows-app-sdk/api/winrt/microsoft.ui.xaml.Documents.Hyperlink";
const LOREM: &str = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua";
const LINKED: [&str; 2] = [
    "Linked text containers allow text which does not fit in one element to overflow into a different element on \
     the page. Creative use of linked text containers enables basic multicolumn support and other advanced page \
     layouts.",
    "Duis sed nulla metus, id hendrerit velit. Curabitur dolor purus, bibendum eu cursus lacinia, interdum vel \
     augue. Aenean euismod eros et sapien vehicula dictum. Duis ullamcorper, turpis nec feugiat tincidunt, dui erat \
     luctus risus, aliquam accumsan lacus est vel quam. Nunc lacus massa, varius eget accumsan id, congue sed orci. \
     Duis dignissim hendrerit egestas. Proin ut turpis magna, sit amet porta erat. Nunc semper metus nec magna \
     imperdiet nec vestibulum dui fringilla. Sed sed ante libero, nec porttitor mi. Ut luctus, neque vitae placerat \
     egestas, urna leo auctor magna, sit amet ultricies ipsum felis quis sapien. Proin eleifend varius dui, at \
     vestibulum nunc consectetur nec. Mauris nulla elit, ultrices a sodales non, aliquam ac est. Quisque sit amet \
     risus nulla. Quisque vestibulum posuere velit, vitae vestibulum eros scelerisque sit amet. In in risus est, at \
     laoreet dolor. Nullam aliquet pellentesque convallis. Ut vel tincidunt nulla. Mauris auctor tincidunt auctor. \
     Aenean orci ante, vulputate ac sagittis sit amet, consequat at mi. Morbi elementum purus consectetur nisi \
     adipiscing vitae blandit sapien placerat. Aliquam adipiscing tortor non sem lobortis consectetur mattis felis \
     rhoncus. Nunc eu nunc rhoncus arcu sollicitudin ultrices. In vulputate eros in mauris aliquam id dignissim \
     nisl laoreet.",
];

/// State the page's samples keep between frames.
pub(crate) struct State {
    highlight: usize,
}

impl State {
    pub(crate) fn new(_window: &mut Window, _cx: &mut Context<Gallery>) -> Self {
        Self { highlight: 0 }
    }
}

impl Gallery {
    pub(crate) fn rich_text_block_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let highlight = self.rich_text_block.highlight;
        let simple = self.example(
            "rich-text-simple",
            sample(include_str!("../../samples/SimpleRichtextblock.txt"), &[]),
            RichTextBlock::new("rich-text-simple").paragraph(["I am a RichTextBlock.".into()]),
            None,
            None,
            cx,
        );
        let selection = self.example(
            "rich-text-selection",
            sample(include_str!("../../samples/RichtextblockCustomSelectionHighlight.txt"), &[]),
            RichTextBlock::new("rich-text-selection")
                .selection_highlight_color(rgb(0x008000))
                .paragraph([
                    "RichTextBlock provides a rich text display container that supports ".into(),
                    Run::new("formatted text").font_weight(FontWeight::BOLD).italic().into(),
                    ", ".into(),
                    Hyperlink::new("hyperlinks").navigate_uri(HYPERLINK_DOCS).into(),
                    ", inline images, and other rich content.".into(),
                ])
                .paragraph(["RichTextBlock also supports a built-in overflow model.".into()]),
            None,
            None,
            cx,
        );
        let linked = LINKED
            .into_iter()
            .fold(RichTextBlock::new("rich-text-overflow").text_alignment(TextAlignment::Justify), |text, p| text.paragraph([p.into()]));
        let (second, third) = (linked.overflow(), linked.overflow());
        let column = || div().flex_1().min_w_0().h_full().px(px(12.));
        let overflow = self.example(
            "rich-text-overflow",
            sample(include_str!("../../samples/RichtextblockOverflow.txt"), &[]),
            div().w_full().h(px(300.)).flex().child(column().child(linked)).child(column().child(second)).child(column().child(third)),
            None,
            None,
            cx,
        );
        let this = cx.entity().downgrade();
        let colors = ComboBox::new("rich-text-highlight")
            .header("Text highlighting color")
            .items(HIGHLIGHTS.map(|(name, _)| name))
            .selected_index(Some(highlight))
            .on_change(move |i: &usize, _, cx| {
                let i = *i;
                this.update(cx, |g, cx| {
                    g.rich_text_block.highlight = i;
                    cx.notify();
                })
                .ok();
            });
        let (_, color) = HIGHLIGHTS[highlight];
        let highlighted = self.example(
            "rich-text-highlighters",
            sample(include_str!("../../samples/RichtextblockCustomTexthighlighting.txt"), &[("color", format!("0x{color:06x}"))]),
            RichTextBlock::new("rich-text-highlighters")
                .paragraph([LOREM.into()])
                .text_highlighter(TextHighlighter::new(28..39).background(rgb(color)))
                .mb_auto(),
            None,
            Some(colors.into_any_element()),
            cx,
        );
        vec![simple, selection, overflow, highlighted]
    }
}
