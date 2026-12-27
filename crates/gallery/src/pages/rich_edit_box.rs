use gpui_kit::base::input::{InputEvent, InputState};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, SharedString, Styled as _, Window, px, rgb,
};
use gpui_kit_winui::tokens::keys;
use gpui_kit_winui::{
    ActiveWinUiTheme as _, AppBarButton, Button, ButtonVariants as _, Flyout, FlyoutHandle, FlyoutPlacement, FormatChange, Hyperlink,
    RichEditBox, RichEditState, RichTextBlock, Run, TextBox,
};

use crate::{Gallery, body, family, sample};
use gpui_kit_winui::zoom::div;

const NO_MATH: &str = "Math mode isn't supported: gpui-kit-winui has no math renderer, so this box edits ordinary text.";
const NEPTM: &str = "https://www.unicode.org/notes/tn28/";
const MATHML: &str = "https://www.w3.org/Math/";
// the colour buttons' XAML named colours, in rows of three
const COLORS: [(&str, u32); 8] = [
    ("Red", 0xff0000),
    ("Orange", 0xffa500),
    ("Yellow", 0xffff00),
    ("Green", 0x008000),
    ("Blue", 0x0000ff),
    ("Indigo", 0x4b0082),
    ("Violet", 0xee82ee),
    ("Gray", 0x808080),
];
// `currentColor` as the page starts
const FIRST_COLOR: u32 = 0x008000;

/// State the page's samples keep between frames.
pub(crate) struct State {
    simple: Entity<RichEditState>,
    share: Entity<RichEditState>,
    editor: Entity<RichEditState>,
    math: Entity<RichEditState>,
    mathml: Entity<RichEditState>,
    find: Entity<InputState>,
    /// What went wrong with the last open or save.
    file_error: Option<SharedString>,
}

impl State {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let editor = cx.new(|cx| {
            let mut editor = RichEditState::new(cx);
            editor.set_typing_foreground(Some(rgb(FIRST_COLOR).into()), cx);
            editor
        });
        let find = cx.new(|cx| TextBox::state(window, cx).placeholder("Enter search text"));
        cx.subscribe(&find, |g: &mut Gallery, find, event: &InputEvent, cx| {
            let searching = match event {
                InputEvent::Change | InputEvent::Focus => true,
                InputEvent::Blur => false,
                _ => return,
            };
            let editor = g.rich_edit_box.editor.clone();
            // the box is read once it's done reporting
            cx.defer(move |cx| highlight(&find, &editor, searching, cx));
        })
        .detach();
        Self {
            simple: cx.new(RichEditState::new),
            share: cx.new(RichEditState::new),
            editor,
            math: cx.new(RichEditState::new),
            mathml: cx.new(RichEditState::new),
            find,
            file_error: None,
        }
    }
}

/// `FindBoxHighlightMatches`. WinUI paints the matches into the document and
/// then resets every colour in it; highlights leave the text's colours alone.
fn highlight(find: &Entity<InputState>, editor: &Entity<RichEditState>, searching: bool, cx: &mut App) {
    let query = if searching {
        find.read(cx).value().to_string()
    } else {
        String::new()
    };
    editor.update(cx, |editor, cx| {
        let matches = editor.find(&query);
        editor.set_highlights(matches, cx);
    });
}

fn glyph_button(id: &'static str, name: &'static str, glyph: &'static str, cx: &App) -> Button {
    let symbol = cx.winui().symbol_font();
    Button::new(id)
        .subtle()
        .tooltip(name)
        .accessibility_label(name)
        .child(div().font_family(symbol).text_size(px(20.)).line_height(px(20.)).child(glyph))
}

/// The font colour flyout's grid.
fn color_grid(editor: &Entity<RichEditState>, handle: FlyoutHandle) -> impl IntoElement + use<> {
    div().flex().flex_col().children(COLORS.chunks(3).map(|row| {
        div().flex().children(row.iter().map(|&(name, color)| {
            let (editor, handle) = (editor.clone(), handle.clone());
            Button::new(SharedString::from(format!("rich-edit-color-{name}")))
                .accessibility_label(name)
                .p(px(0.))
                .min_w(px(0.))
                .min_h(px(0.))
                .m(px(6.))
                .child(div().size(px(32.)).bg(rgb(color)))
                .on_click(move |_, window, cx| {
                    handle.hide(cx);
                    editor.update(cx, |editor, cx| {
                        editor.format_selection(FormatChange::Foreground(Some(rgb(color).into())), cx);
                        editor.set_typing_foreground(Some(rgb(color).into()), cx);
                        window.focus(&gpui_kit::Focusable::focus_handle(editor, cx), cx);
                    });
                })
        }))
    }))
}

#[cfg(not(target_family = "wasm"))]
mod files {
    use std::path::PathBuf;

    use gpui_kit::{App, Entity, PathPromptOptions};
    use gpui_kit_winui::RichEditState;

    use crate::Gallery;

    fn report(gallery: &gpui_kit::WeakEntity<Gallery>, error: Option<String>, cx: &mut App) {
        gallery
            .update(cx, |g, cx| {
                g.rich_edit_box.file_error = error.map(Into::into);
                cx.notify();
            })
            .ok();
    }

    pub(super) fn open(editor: Entity<RichEditState>, gallery: gpui_kit::WeakEntity<Gallery>, cx: &mut App) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let file = path.clone();
            let read = cx.background_executor().spawn(async move { std::fs::read(file) }).await;
            cx.update(|cx| match read {
                Ok(bytes) => {
                    let source = String::from_utf8_lossy(&bytes);
                    // anything that isn't RTF opens as plain text
                    editor.update(cx, |editor, cx| {
                        if !editor.load_rtf(&source, cx) {
                            editor.set_text(&source, cx);
                        }
                    });
                    report(&gallery, None, cx);
                }
                Err(error) => report(&gallery, Some(format!("{} couldn't be opened: {error}", path.display())), cx),
            });
        })
        .detach();
    }

    pub(super) fn save(editor: Entity<RichEditState>, gallery: gpui_kit::WeakEntity<Gallery>, cx: &mut App) {
        // PickerLocationId.DocumentsLibrary
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
        let documents = home.map_or_else(|| PathBuf::from("."), |home| PathBuf::from(home).join("Documents"));
        let picked = cx.prompt_for_new_path(&documents, Some("New Document.rtf"));
        cx.spawn(async move |cx| {
            let Ok(Ok(Some(path))) = picked.await else {
                return;
            };
            let text = cx.update(|cx| editor.read(cx).to_rtf());
            let file = path.clone();
            let written = cx.background_executor().spawn(async move { std::fs::write(file, text) }).await;
            cx.update(|cx| {
                let error = written
                    .err()
                    .map(|error| format!("File {} couldn't be saved: {error}", path.display()));
                report(&gallery, error, cx);
            });
        })
        .detach();
    }
}

impl Gallery {
    pub(crate) fn rich_edit_box_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            self.simple_editor(cx),
            self.share_editor(cx),
            self.custom_editor(cx),
            self.math_editor(cx),
            self.mathml_editor(cx),
        ]
    }

    fn simple_editor(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let editor = RichEditBox::new(&self.rich_edit_box.simple).w_full();
        let source = sample(include_str!("../../samples/RichEditBoxSimple.txt"), &[]);
        self.example("rich-edit-simple", source, editor, None, None, cx)
    }

    fn share_editor(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let editor = RichEditBox::new(&self.rich_edit_box.share)
            .primary_commands(|| {
                // StandardUICommandKind.Share
                vec![AppBarButton::new("rich-edit-share").label("Share").icon("\u{e72d}").into()]
            })
            .w(px(800.))
            .max_w_full()
            .h(px(200.));
        let source = sample(include_str!("../../samples/RichEditBoxShare.txt"), &[]);
        self.example("rich-edit-share", source, editor, None, None, cx)
    }

    fn custom_editor(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let editor = self.rich_edit_box.editor.clone();
        let find = self.rich_edit_box.find.clone();
        let gallery = cx.entity().downgrade();

        let file_button = |id, name, glyph, save: bool, cx: &App| {
            let (editor, gallery) = (editor.clone(), gallery.clone());
            glyph_button(id, name, glyph, cx).mr(px(8.)).on_click(move |_, _, cx| {
                #[cfg(not(target_family = "wasm"))]
                if save {
                    files::save(editor.clone(), gallery.clone(), cx);
                } else {
                    files::open(editor.clone(), gallery.clone(), cx);
                }
                #[cfg(target_family = "wasm")]
                {
                    let _ = (&editor, save);
                    gallery
                        .update(cx, |g, cx| {
                            g.rich_edit_box.file_error = Some("Opening and saving files isn't available in the browser.".into());
                            cx.notify();
                        })
                        .ok();
                }
            })
        };
        let format_button = |id, name, glyph, toggle: fn(&mut RichEditState, &mut Context<RichEditState>), cx: &App| {
            let editor = editor.clone();
            glyph_button(id, name, glyph, cx)
                .mr(px(8.))
                .on_click(move |_, _, cx| editor.update(cx, toggle))
        };
        let colored = editor.clone();
        let color = glyph_button("rich-edit-font-color", "Font color", "\u{e8d3}", cx)
            .drop_down()
            .flyout(Flyout::new(move |handle, _, _| color_grid(&colored, handle)).placement(FlyoutPlacement::Bottom));
        let toolbar = div()
            .flex()
            .child(file_button("rich-edit-open", "Open file", "\u{e8e5}", false, cx))
            .child(file_button("rich-edit-save", "Save file", "\u{e74e}", true, cx))
            .child(div().flex_1())
            .child(format_button("rich-edit-bold", "Bold", "\u{e8dd}", |e, cx| e.toggle_bold(cx), cx))
            .child(format_button(
                "rich-edit-italic",
                "Italic",
                "\u{e8db}",
                |e, cx| e.toggle_italic(cx),
                cx,
            ))
            .child(color);
        let search = div()
            .mt(px(10.))
            .flex()
            .items_center()
            .child(body("Find:").mb(px(4.)))
            .child(TextBox::new(&find).w(px(224.)).ml(px(10.)));
        let example = div()
            .w_full()
            .flex()
            .flex_col()
            // the RelativePanel's margin
            .pb(px(20.))
            .child(toolbar)
            .child(RichEditBox::new(&editor).w_full().min_w(px(300.)).h(px(200.)))
            .child(search);
        let output = self.rich_edit_box.file_error.clone().map(|error| body(error).into_any_element());
        let source = sample(include_str!("../../samples/RichEditBoxCustomEditor.txt"), &[]);
        self.example("rich-edit-custom", source, example, output, None, cx)
    }

    fn math_editor(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let paragraphs = [
            RichTextBlock::new("rich-edit-math-1").paragraph([
                "Math mode enables users to have input automatically recognized and converted to math expressions while \
                             being received."
                    .into(),
            ]),
            RichTextBlock::new("rich-edit-math-2").paragraph([
                "It uses ".into(),
                Hyperlink::new("Unicode Nearly Plain-Text Encoding of Mathematics")
                    .navigate_uri(NEPTM)
                    .into(),
                ", which allows mathematical notation to be represented in a linear format and automatically converted into proper \
                 math equations."
                    .into(),
            ]),
            RichTextBlock::new("rich-edit-math-3")
                .paragraph(["For example, \"4^2\" is converted to \"4\u{b2}\", and \"\\pi\" is converted to \"\u{3c0}\".".into()]),
            RichTextBlock::new("rich-edit-math-4").paragraph([
                "Enabling math mode in a RichEditBox automatically switches the input font \
                             to Cambria Math. Additionally, toggling math mode clears any existing content and undo stack."
                    .into(),
            ]),
        ];
        let example = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().flex().flex_col().gap(px(4.)).children(paragraphs))
            .child(math_box(&self.rich_edit_box.math))
            .child(note(cx));
        let source = sample(include_str!("../../samples/RichEditBoxMath.txt"), &[]);
        self.example("rich-edit-math", source, example, None, None, cx)
    }

    fn mathml_editor(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.winui();
        let card = t.color(keys::CARD_BACKGROUND_FILL_COLOR_DEFAULT);
        let comment = if t.is_dark() { rgb(0x6a8e23) } else { rgb(0x008000) };
        let strong = |text: &'static str| Run::new(text).font_weight(gpui_kit::FontWeight::SEMIBOLD).into();
        let paragraphs = [
            RichTextBlock::new("rich-edit-mathml-1").paragraph([
                "The ".into(),
                strong("SetMathML"),
                " method takes a ".into(),
                Hyperlink::new("MathML").navigate_uri(MATHML).into(),
                " string and displays the equation in the ".into(),
                strong("RichEditBox"),
                " . It replaces any existing equation with the new one.".into(),
            ]),
            RichTextBlock::new("rich-edit-mathml-2").paragraph([
                "The ".into(),
                strong("GetMathML"),
                " method retrieves the MathML string of the equation from the ".into(),
                strong("RichEditBox"),
                " . However, it only works if the equation is in a single line. If the text spans multiple lines, it returns an empty \
                 string, but the equation will still be rendered correctly."
                    .into(),
            ]),
            RichTextBlock::new("rich-edit-mathml-3").paragraph([
                "Setting the math mode in the ".into(),
                strong("RichEditBox"),
                " is necessary to use these methods. it can be enabled using ".into(),
                Run::new("SetMathMode(RichEditMathMode.MathOnly)")
                    .font_family(family("Consolas"))
                    .into(),
                " .".into(),
            ]),
            RichTextBlock::new("rich-edit-mathml-4").paragraph([
                strong("SetMathML"),
                " and ".into(),
                strong("GetMathML"),
                " can be used to restore and save equations.".into(),
            ]),
        ];
        let code = div()
            .w_full()
            .rounded(px(4.))
            .bg(card)
            .py(px(10.))
            .font_family(family("Consolas"))
            .text_size(px(14.))
            .line_height(px(18.))
            .text_color(comment)
            .child("<!-- No MathML content -->");
        let example = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(div().flex().flex_col().gap(px(4.)).children(paragraphs))
            .child(math_box(&self.rich_edit_box.mathml))
            .child(note(cx))
            .child(body("MathML Code").font_weight(gpui_kit::FontWeight::SEMIBOLD).mb(px(-8.)))
            .child(code);
        let options = Button::new("rich-edit-set-formula")
            .accent()
            .label("Set sample formula")
            .disabled(true);
        let source = sample(include_str!("../../samples/RichEditBoxMathMl.txt"), &[]);
        self.example("rich-edit-mathml", source, example, None, Some(options.into_any_element()), cx)
    }
}

/// The math samples' 724 by 80 box.
fn math_box(state: &Entity<RichEditState>) -> impl IntoElement {
    RichEditBox::new(state)
        .font_size(16.)
        .font_family(family("Cambria Math"))
        .w(px(724.))
        .max_w_full()
        .h(px(80.))
}

fn note(cx: &App) -> impl IntoElement {
    let color = cx.winui().color(keys::TEXT_FILL_COLOR_SECONDARY);
    body(NO_MATH).text_color(color)
}
