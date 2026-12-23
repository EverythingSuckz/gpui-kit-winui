# Known limitations

Where gpui-kit-winui differs from WinUI 3, and why. The gallery's home page shows this list too.

## Missing in gpui

- **Popups stay inside the window.** gpui has no popup windows on Windows, so menus, flyouts, tooltips and combo box lists can't reach past the window's edge as WinUI's do. They flip, shift or scroll to fit.
- **No acrylic.** gpui can't blur what is behind an element, so menus and flyouts use WinUI's solid fallback colours. The window itself does get Mica.
- **Elements can't be scaled.** Zoom animations lay the control out at each size instead. In a TeachingTip, your own content and hero image are cut to the growing tip rather than shrunk.
- **Viewbox:** Content is built again for each scale, so you give it a function instead of an element. With Fill, text keeps its proportions.
- **No radial gradients.** WinUI's RadialGradientBrush has no counterpart.
- **Fewer languages in the browser.** The web build's font only has Latin letters, so calendars stick to those languages, and the Julian and Korean calendars show Gregorian dates.
- **One text font in the browser.** The web build ships a single typeface without italics, so TextBlock's samples look plainer there.
- **One window in the browser.** Samples that open a second window only work on the desktop.
- **Some controls have nothing to run on.** WebView2, MapControl, InkCanvas, MediaPlayerElement, CaptureElement and Lottie animations need engines gpui doesn't have. Their gallery pages suggest alternatives.

## Not done here yet

- **TabView:** Tabs can't be torn out into a window of their own or dragged between windows, and can't be disabled.
- **MenuBar:** No Alt access keys. Arrow keys, Enter and Escape work.
- **ContentDialog:** Content taller than the window doesn't scroll, and there are no Closing or button-click deferrals.
- **PasswordBox:** No context menu or Description.
- **ToolTip:** Opens on hover only, not on keyboard focus.
- **PullToRefresh:** Pulls with a mouse drag, where WinUI takes touch only. Touch isn't tested.
- **CalendarView:** No blackout dates, density bars, weekday formats or public display mode. Right-to-left languages reorder the days but don't mirror the header.
- **CalendarDatePicker:** Always opens on the chosen date's month, or today's, where WinUI keeps the view you left. No Description.
- **DatePicker and TimePicker:** The wheels stop where a drag ends instead of coasting on. TimePicker always says AM and PM.
- **SplitView:** A closed pane's lists start from the top when it opens again.
- **SwipeControl:** Swipes with the mouse too, where WinUI takes touch only. It stops at its limit instead of stretching past it. Touch isn't tested.
- **Pivot:** Swiping doesn't change the item; click a header or use the arrow keys.
- **TextBlock and RichTextBlock:** No TextTrimming or MaxLines, no images inside the text, and no touch selection handles.
- **Grid:** Rows and columns have no minimum or maximum size.
- **LayoutPanel:** Children are measured at the panel's width, not their column's.
- **Image:** Large pictures are always decoded at full size (no DecodePixelWidth or DecodePixelHeight).
- **Shapes:** No Stretch, dashes, line caps or line join settings.
- **Still to port:** Controls marked TODO in the [README](README.md#controls).

## Different on purpose

- **TabView:** Tabs open and close in one continuous movement, with their neighbours and the add button. WinUI fades a tab first and moves the rest afterwards.
- **PagerControl:** The current page is underlined from the start. WinUI's underline only appears once you change the page. The numbers glide to their new places; WinUI swaps them and moves only the underline.
- **Pivot:** The underline glides to the header you pick. In WinUI it jumps there halfway through the change of content.
- **NavigationView:** When the app changes the page itself, the menu opens its group, scrolls to it and glides the highlight there. WinUI leaves the opening and scrolling to the app.
- **WrapPanel:** A stretched last item stops at the padding. WinUI's runs over it to the panel's edge.

Found another difference? [Open an issue](https://github.com/EverythingSuckz/gpui-kit-winui/issues).
