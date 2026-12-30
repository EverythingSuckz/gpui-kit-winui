# Known limitations

Where gpui-kit-winui differs from WinUI 3, and why. The gallery's home page shows this list too.

## Missing in gpui

- **Popups stay inside the window.** gpui has no popup windows on Windows, so menus, flyouts, tooltips and combo box lists can't reach past the window's edge as WinUI's do. They flip, shift or scroll to fit.
- **No acrylic.** gpui can't blur what is behind an element, so menus and flyouts use WinUI's solid fallback colours, and there is no SystemBackdropElement. The window itself does get Mica or acrylic.
- **Elements can't be scaled.** Zoom animations lay the control out at each size instead, so a SemanticZoom's items are built by a function that is given the scale. In a TeachingTip, your own content and hero image are cut to the growing tip rather than shrunk.
- **Page Transitions:** Common grows and shrinks a page from its left edge, where WinUI turns it like a door: gpui can't tilt what it draws.
- **Connected Animation:** What flies is drawn by a function that is given the size and scale, not a picture of the element.
- **Viewbox:** Content is built again for each scale, so you give it a function instead of an element. With Fill, text keeps its proportions.
- **No radial gradients.** WinUI's RadialGradientBrush has no counterpart.
- **Fewer languages in the browser.** The web build's font only has Latin letters, so calendars stick to those languages, and the Julian and Korean calendars show Gregorian dates.
- **One text font in the browser.** The web build ships a single typeface without italics, so TextBlock's samples look plainer there.
- **Fewer icons in the browser.** The web build can't ship Segoe Fluent Icons, so its Iconography page only lists the icons the gallery itself uses.
- **One window in the browser.** Samples that open a second window only work on the desktop.
- **The browser's own file pickers.** On the web they only take the file types, and a saved file is a download. Copying files, and the clipboard's history and roaming options, need Windows.
- **The browser's own notifications.** On the web they show text, pictures and buttons, but no sounds, lists, text boxes or moving progress bars. Badges go on the tab's icon, and there are no jump lists.
- **No math.** gpui can't lay out formulas, so RichEditBox has no math mode: it neither shows MathML nor turns what you type into formulas.
- **Some controls have nothing to run on.** WebView2, MapControl, InkCanvas, MediaPlayerElement, CaptureElement and Lottie animations need engines gpui doesn't have. Their gallery pages suggest alternatives.

## Not done yet

- **System backdrops:** Windows draws them, so their tint and opacity can't be changed. Acrylic is tinted to look like WinUI's, but over pure black or white it is a little off, and Thin is paler in the light theme.
- **TabView:** Tabs can't be torn out into a window of their own or dragged between windows, and can't be disabled.
- **MenuBar:** No Alt access keys. Arrow keys, Enter and Escape work.
- **ContentDialog:** Content taller than the window doesn't scroll, and there are no Closing or button-click deferrals.
- **PasswordBox:** No context menu or Description.
- **ToolTip:** Opens on hover only, not on keyboard focus.
- **PullToRefresh:** Pulls with a mouse drag too, where WinUI takes touch only.
- **CalendarView:** No blackout dates, density bars, weekday formats or public display mode. Right-to-left languages reorder the days but don't mirror the header.
- **CalendarDatePicker:** Always opens on the chosen date's month, or today's, where WinUI keeps the view you left. No Description.
- **DatePicker and TimePicker:** The wheels stop where a drag ends instead of coasting on. TimePicker always says AM and PM.
- **SplitView:** A closed pane's lists start from the top when it opens again.
- **SwipeControl:** Swipes with the mouse too, where WinUI takes touch only. It stops at its limit instead of stretching past it.
- **Pivot:** Swiping doesn't change the item; click a header or use the arrow keys.
- **TextBlock and RichTextBlock:** No TextTrimming or MaxLines, no images inside the text, and no touch selection handles.
- **Grid:** Rows and columns have no minimum or maximum size.
- **LayoutPanel:** Children are measured at the panel's width, not their column's.
- **Image:** Large pictures are always decoded at full size (no DecodePixelWidth or DecodePixelHeight).
- **Shapes:** No Stretch, dashes, line caps or line join settings.
- **TableView:** All rows share one height.
- **Chart:** One x and one y axis, with the same x values for every series. Screen readers get no name for it. In a font that only the app itself has, the y axis title lies flat.
- **RichEditBox:** No spell check, images, links or paragraph formatting. Copied text loses its formatting, and right-to-left text isn't handled.
- **ScrollView:** Zooms with Ctrl and the wheel or from code, not by pinching.
- **SemanticZoom:** Can't be pinched.
- **AnnotatedScrollBar:** No label templates and no way to cancel a scroll.
- **Iconography:** Icons can't be copied as SVG.
- **App notifications:** Clicks only reach the app while it runs, and there are no scheduled notifications.
- **Badge notifications:** The badge belongs to a window and goes when it closes.
- **JumpList:** An app can't read back the list it saved, so it saves the whole list each time.
- **AppWindow:** No SetIcon. A window's place is only remembered while the app runs.

## By design

- **StandardUICommand and XamlUICommand:** Left out. They bundle a label, icon, shortcut and handler for XAML; a Rust function that builds the button, or gpui's actions, does the same.
- **SemanticZoom:** The group names light up under the pointer, since clicking one opens it. WinUI Gallery's don't.
- **TabView:** Tabs open and close in one continuous movement, with their neighbours and the add button. WinUI fades a tab first and moves the rest afterwards.
- **PagerControl:** The current page is underlined from the start. WinUI's underline only appears once you change the page. The numbers glide to their new places; WinUI swaps them and moves only the underline.
- **Connected Animation:** What flies never turns see-through halfway, and Gravity goes straight there with a shadow. WinUI's dips on the way, which looks like a bounce.
- **Page Transitions:** A page grows and shrinks in a zoom only if it is built with `gpui_kit_winui::zoom::div`, as all the controls are. gpui's own `div` keeps its size, and so do crossed-out text and a text box with the focus.
- **Theme Transitions:** Rows close the gap as soon as one is removed. WinUI's wait a moment first.
- **Pivot:** The underline glides to the header you pick. In WinUI it jumps there halfway through the change of content.
- **NavigationView:** When the app changes the page itself, the menu opens its group, scrolls to it and glides the highlight there. WinUI leaves the opening and scrolling to the app. The arrow beside a group is a button of its own that only opens and closes it; in WinUI it belongs to the row and selects the page too.
- **Chart:** The first and last bars are drawn whole, where WinUI cuts them in half, and dates sit on their own day; WinUI's are a day early.
- **TableView:** Rows glide to their new places when they are sorted, grouped or updated. WinUI's jump.
- **WrapPanel:** A stretched last item stops at the padding. WinUI's runs over it to the panel's edge.

Found another difference? [Open an issue](https://github.com/EverythingSuckz/gpui-kit-winui/issues).
