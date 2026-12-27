use std::sync::Arc;

use gpui_kit::base::input::InputState;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, FontWeight, Image, ImageFormat, ParentElement, SharedString, Styled, Window,
    img, px,
};
use gpui_kit_winui::{AutoSuggestBox, TextBox, TextChangeReason};

use crate::control_images::control_image;
use crate::{Gallery, body, home, output, sample};
use gpui_kit_winui::zoom::div;

const NO_RESULTS: &str = "No results found";

/// State the page's samples keep between frames.
pub(crate) struct State {
    cats: Entity<InputState>,
    cat_suggestions: Vec<SharedString>,
    chosen_cat: SharedString,
    controls: Entity<InputState>,
    /// None until the user has typed; empty is "No results found".
    hits: Option<Vec<&'static str>>,
    selected: Option<(&'static str, Option<Arc<Image>>)>,
}

impl State {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        Self {
            cats: cx.new(|cx| TextBox::state(window, cx)),
            cat_suggestions: Vec::new(),
            chosen_cat: SharedString::default(),
            controls: cx.new(|cx| TextBox::state(window, cx).placeholder("Type a control name")),
            hits: None,
            selected: None,
        }
    }
}

fn matching_cats(text: &str) -> Vec<SharedString> {
    let text = text.to_lowercase();
    let found: Vec<SharedString> = CATS
        .iter()
        .filter(|cat| {
            let cat = cat.to_lowercase();
            text.split(' ').all(|key| cat.contains(key))
        })
        .map(|cat| (*cat).into())
        .collect();
    if found.is_empty() { vec![NO_RESULTS.into()] } else { found }
}

fn select(state: &mut State, id: &'static str) {
    let image = control_image(id).map(|bytes| Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec())));
    state.selected = Some((id, image));
}

impl Gallery {
    pub(crate) fn auto_suggest_box_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let state = &self.auto_suggest_box;

        let basic = AutoSuggestBox::new("Control1", &state.cats)
            .suggestions(state.cat_suggestions.clone())
            .on_text_changed({
                let this = this.clone();
                move |text, reason, _, cx| {
                    if reason == TextChangeReason::UserInput {
                        let found = matching_cats(text);
                        this.update(cx, |g, cx| {
                            g.auto_suggest_box.cat_suggestions = found;
                            cx.notify();
                        })
                        .ok();
                    }
                }
            })
            .on_suggestion_chosen({
                let this = this.clone();
                move |index, _, cx| {
                    this.update(cx, |g, cx| {
                        let state = &mut g.auto_suggest_box;
                        state.chosen_cat = state.cat_suggestions.get(index).cloned().unwrap_or_default();
                        cx.notify();
                    })
                    .ok();
                }
            })
            .w(px(300.));

        let suggestions: Vec<SharedString> = match &state.hits {
            None => Vec::new(),
            Some(hits) if hits.is_empty() => vec![NO_RESULTS.into()],
            Some(hits) => hits.iter().filter_map(|id| home::title(id)).map(Into::into).collect(),
        };
        let search = AutoSuggestBox::new("Control2", &state.controls)
            .suggestions(suggestions)
            .query_icon("\u{e721}")
            .on_text_changed({
                let this = this.clone();
                move |text, reason, _, cx| {
                    if reason == TextChangeReason::UserInput {
                        let hits = home::search(text);
                        this.update(cx, |g, cx| {
                            g.auto_suggest_box.hits = Some(hits);
                            cx.notify();
                        })
                        .ok();
                    }
                }
            })
            .on_query_submitted({
                let this = this.clone();
                move |q, _, cx| {
                    this.update(cx, |g, cx| {
                        let state = &mut g.auto_suggest_box;
                        let id = match q.chosen {
                            Some(i) => state.hits.as_ref().and_then(|hits| hits.get(i)).copied(),
                            None if q.query.is_empty() => None,
                            None => home::search(&q.query).first().copied(),
                        };
                        if let Some(id) = id {
                            select(state, id);
                            cx.notify();
                        }
                    })
                    .ok();
                }
            })
            .w(px(300.));

        let details = state.selected.as_ref().and_then(|(id, image)| {
            let (_, title, description, _) = home::entry(id)?;
            let subtitle = SUBTITLES.iter().find(|(key, _)| key == id).map_or(description, |(_, s)| *s);
            Some(
                div()
                    .flex()
                    .items_start()
                    .mt(px(8.))
                    .when_some(image.clone(), |d, image| d.child(img(image).flex_none().size(px(75.))))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .ml(px(8.))
                            .child(body(title).font_weight(FontWeight::SEMIBOLD))
                            .child(body(subtitle)),
                    ),
            )
        });
        let chosen_cat = state.chosen_cat.to_string();

        vec![
            self.example(
                "auto-suggest-basic",
                sample(include_str!("../../samples/BasicAutosuggestBox.txt"), &[]),
                div().flex().items_start().child(basic).child(output(chosen_cat)),
                None,
                None,
                cx,
            ),
            self.example(
                "auto-suggest-search",
                sample(include_str!("../../samples/AutosuggestboxProvidesSearchboxExperience.txt"), &[]),
                div().flex().flex_col().items_start().child(search).children(details),
                None,
                None,
                cx,
            ),
        ]
    }
}

// the sample's list, from WinUI Gallery's AutoSuggestBoxPage (MIT)
#[rustfmt::skip]
const CATS: &[&str] = &[
    "Abyssinian", "Aegean", "American Bobtail", "American Curl", "American Ringtail", "American Shorthair", "American Wirehair",
    "Aphrodite Giant", "Arabian Mau", "Asian cat", "Asian Semi-longhair", "Australian Mist", "Balinese", "Bambino", "Bengal", "Birman",
    "Brazilian Shorthair", "British Longhair", "British Shorthair", "Burmese", "Burmilla", "California Spangled", "Chantilly-Tiffany",
    "Chartreux", "Chausie", "Colorpoint Shorthair", "Cornish Rex", "Cymric", "Cyprus", "Devon Rex", "Donskoy", "Dragon Li", "Dwelf",
    "Egyptian Mau", "European Shorthair", "Exotic Shorthair", "Foldex", "German Rex", "Havana Brown", "Highlander", "Himalayan",
    "Japanese Bobtail", "Javanese", "Kanaani", "Khao Manee", "Kinkalow", "Korat", "Korean Bobtail", "Korn Ja", "Kurilian Bobtail",
    "Lambkin", "LaPerm", "Lykoi", "Maine Coon", "Manx", "Mekong Bobtail", "Minskin", "Napoleon", "Munchkin", "Nebelung",
    "Norwegian Forest Cat", "Ocicat", "Ojos Azules", "Oregon Rex", "Persian (modern)", "Persian (traditional)", "Peterbald", "Pixie-bob",
    "Ragamuffin", "Ragdoll", "Raas", "Russian Blue", "Russian White", "Sam Sawet", "Savannah", "Scottish Fold", "Selkirk Rex", "Serengeti",
    "Serrade Petit", "Siamese", "Siberian or´Siberian Forest Cat", "Singapura", "Snowshoe", "Sokoke", "Somali", "Sphynx", "Suphalak",
    "Thai", "Thai Lilac", "Tonkinese", "Toyger", "Turkish Angora", "Turkish Van", "Turkish Vankedisi", "Ukrainian Levkoy", "Wila Krungthep",
    "York Chocolate",
];

// ControlInfoData.json's Subtitle for the catalog's items (WinUI Gallery, MIT)
#[rustfmt::skip]
const SUBTITLES: &[(&str, &str)] = &[
    ("AppBarButton", "A button that's styled for use in a CommandBar."),
    ("AppBarSeparator", "A vertical line that's used to visually separate groups of commands in an app bar."),
    ("AppBarToggleButton", "A button that can be on, off, or indeterminate like a CheckBox, and is styled for use in an app bar or other specialized UI."),
    ("CommandBar", "A toolbar for displaying application-specific commands that handles layout and resizing of its contents."),
    ("CommandBarFlyout", "A mini-toolbar displaying proactive commands, and an optional menu of commands."),
    ("MenuBar", "A classic menu, allowing the display of MenuItems containing MenuFlyoutItems."),
    ("MenuFlyout", "Shows a contextual list of simple commands or options."),
    ("SwipeControl", "Touch gesture for quick menu actions on items."),
    ("StandardUICommand", "A StandardUICommand is a built-in 'XamlUICommand' which represents a commonly used command, e.g. 'Save'."),
    ("XamlUICommand", "An object which is used to define the look and feel of a given command."),
    ("FlipView", "Presents a collection of items that the user can flip through, one item at a time."),
    ("GridView", "A control that presents a collection of items in rows and columns."),
    ("ItemsRepeater", "A flexible, primitive control for data-driven layouts."),
    ("ItemsView", "A control that presents a collection of items using various layouts."),
    ("ListView", "A control that presents a collection of items in a vertical list."),
    ("PullToRefresh", "Provides the ability to pull on a collection of items in a list/grid to refresh the contents of the collection."),
    ("TableView", "A preview control for presenting and editing virtualized tabular data."),
    ("TreeView", "The  TreeView control is a hierarchical list pattern with expanding and collapsing nodes that contain nested items."),
    ("CalendarDatePicker", "A control that lets users pick a date value using a calendar."),
    ("CalendarView", "A control that presents a calendar for a user to choose a date from."),
    ("DatePicker", "A control that lets a user pick a date value."),
    ("TimePicker", "A configurable control that lets a user pick a time value."),
    ("Button", "A control that responds to user input and raises a Click event."),
    ("DropDownButton", "A button that displays a flyout of choices when clicked."),
    ("HyperlinkButton", "A button that appears as hyperlink text, and can navigate to a URI or handle a Click event."),
    ("RepeatButton", "A button that raises its Click event repeatedly from the time it's pressed until it's released."),
    ("ToggleButton", "A button that can be switched between two states like a CheckBox."),
    ("SplitButton", "A two-part button that displays a flyout when its secondary part is clicked."),
    ("ToggleSplitButton", "A version of the SplitButton where the activation target toggles on/off."),
    ("CheckBox", "A control that a user can select or clear."),
    ("ColorPicker", "A control that displays a selectable color spectrum."),
    ("ComboBox", "A drop-down list of items a user can select from."),
    ("RadioButton", "A control that allows a user to select a single option from a group of options."),
    ("RatingControl", "Rate something 1 to 5 stars."),
    ("Slider", "A control that lets the user select from a range of values by moving a Thumb control along a track."),
    ("ToggleSwitch", "A switch that can be toggled between 2 states."),
    ("InfoBadge", "An non-intrusive UI to display notifications or bring focus to an area."),
    ("InfoBar", "An inline message to display app-wide status change information."),
    ("ProgressBar", "Shows the apps progress on a task, or that the app is performing ongoing work that doesn't block user interaction."),
    ("ProgressRing", "Shows the apps progress on a task, or that the app is performing ongoing work that does block user interaction."),
    ("ToolTip", "Displays information for an element in a pop-up window."),
    ("ContentDialog", "A dialog box that can be customized to contain any XAML content."),
    ("Flyout", "Shows contextual information and enables user interaction."),
    ("Popup", "A UI element displaying temporary content over existing interface."),
    ("TeachingTip", "A content-rich flyout for guiding users and enabling teaching moments."),
    ("AnnotatedScrollBar", "A control that extends a regular vertical scrollbar's functionality for an easy navigation through large collections."),
    ("PipsPager", "A control to let the user navigate through a paginated collection when the page numbers do not need to be visually known."),
    ("PagerControl", "A control that lets users navigate through a numbered collection of pages."),
    ("ScrollView", "A container control that lets the user pan and zoom its content."),
    ("ScrollViewer", "A container control that lets the user pan and zoom its content."),
    ("SemanticZoom", "Lets the user zoom between two different views of a collection, making it easier to navigate through large collections of items."),
    ("Border", "A container control that draws a boundary line, background, or both, around another object."),
    ("Canvas", "A layout panel that supports absolute positioning of child elements relative to the top left corner of the canvas."),
    ("Expander", "A container with a header that can be expanded to show a body with more content."),
    ("Grid", "A layout panel that supports arranging child elements in rows and columns. "),
    ("LayoutPanel", "A panel that uses a Layout object to measure and arrange its children."),
    ("RelativePanel", "A panel that uses relationships between elements to define layout."),
    ("SplitView", "A container that has 2 content areas, with multiple display options for the pane."),
    ("StackPanel", "A layout panel that arranges child elements into a single line that can be oriented horizontally or vertically."),
    ("VariableSizedWrapGrid", "A layout panel that supports arranging child elements in rows and columns. Each child element can span multiple rows and columns."),
    ("WrapPanel", "A layout panel that arranges child elements in rows or columns and automatically wraps them onto new lines."),
    ("Viewbox", "A container control that scales its content to a specified size."),
    ("BreadcrumbBar", "Shows the trail of navigation taken to the current location."),
    ("NavigationView", "Common vertical layout for top-level areas of your app via a collapsible navigation menu."),
    ("Pivot", "Presents information from different sources in a tabbed view."),
    ("SelectorBar", "Presents information from a small set of different sources. The user can pick one of them."),
    ("TabView", "A control that displays a collection of tabs that can be used to display several documents."),
    ("AnimatedVisualPlayer", "An element to render and control playback of motion graphics."),
    ("CaptureElementPreview", "A sample for doing a camera preview."),
    ("Chart", "A preview control for visualizing numeric, category, and date-time data."),
    ("Image", "A control to display image content."),
    ("InkCanvas", "Draw with pen, touch, or mouse and choose tools with an InkToolbar."),
    ("MapControl", "Displays a symbolic map of the Earth."),
    ("MediaPlayerElement", "A control to display video and image content."),
    ("PersonPicture", "Displays the picture of a person/contact."),
    ("Sound", "A code-behind only API that enables 2D and 3D UI sounds on all XAML controls."),
    ("WebView2", "A Microsoft Edge (Chromium) based control that hosts HTML content in an app."),
    ("Acrylic", "A translucent material recommended for panel backgrounds."),
    ("AnimatedIcon", "An element that displays and controls an icon that animates when the user interacts with the control."),
    ("CompactSizing", "How to use a Resource Dictionary to enable compact sizing."),
    ("IconElement", "Represents icon controls that use different image types as its content."),
    ("Line", "Draws a straight line between two points."),
    ("Shape", "How to draw shapes, such as ellipses, rectangles, and polygons."),
    ("RadialGradientBrush", "A brush to show radial gradients."),
    ("SystemBackdrops", "System backdrops, like Mica and Acrylic, for app windows."),
    ("SystemBackdropElement", "An element to host system backdrop materials."),
    ("ThemeShadow", "Adds a depth-aware shadow to UI elements using system lighting."),
    ("AutoSuggestBox", "A control to provide suggestions as a user is typing."),
    ("NumberBox", "A text control used for numeric input and evaluation of algebraic equations."),
    ("PasswordBox", "A control for entering passwords."),
    ("RichEditBox", "A rich text editing control that supports formatted text, hyperlinks, and other rich content."),
    ("RichTextBlock", "A control that displays formatted text, hyperlinks, inline images, and other rich content."),
    ("TextBlock", "A lightweight control for displaying small amounts of text."),
    ("TextBox", "A single-line or multi-line plain text field."),
    ("XamlCompInterop", "XAML and Composition interop allows you to animate elements using expressions, natural animations, and more."),
    ("Composition", "Connect XAML elements to the Visual layer and apply transforms and clips."),
    ("ConnectedAnimation", "Connected animations continue elements during page navigation and help the user maintain their context between views."),
    ("EasingFunction", "Easing is a way to manipulate the velocity of an object as it animates."),
    ("ImplicitTransition", "Use Implicit Transitions to automatically animate changes to properties."),
    ("PageTransition", "Page transitions provide visual feedback about the relationship between pages."),
    ("ThemeTransition", "Theme transitions are pre-packaged, easy-to-apply animations."),
    ("ParallaxView", "A container control that provides the parallax effect when scrolling."),
    ("AppWindow", "A flexible, customizable window management system for app development."),
    ("AppWindowTitleBar", "Provides control over the app window title bar."),
    ("TitleBar", "An example showing how to use the default TitleBar control."),
    ("Windowing", "Create top-level XAML windows and configure their client-area size."),
    ("Clipboard", "Copy and paste text, images, and files to and from the system Clipboard."),
    ("ContentIsland", "Create ContentIslands to host other frameworks in your app."),
    ("StoragePickers", "Select files and folders with modern system pickers."),
    ("AppNotification", "Send notifications that appear in the Action Center and as toast popups."),
    ("BadgeNotificationManager", "Show numeric or icon badges on your app’s taskbar icon."),
    ("JumpList", "Add custom tasks and groups to the app's taskbar jump list."),
];
