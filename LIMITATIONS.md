# Known limitations

Where gpui-kit-winui differs from WinUI 3, and why. The gallery's home page shows this list too.

## Missing in gpui

- **Popups stay inside the window.** gpui has no popup windows on Windows, so menus, flyouts, tooltips and combo box lists can't reach past the window's edge as WinUI's do. They flip, shift or scroll to fit.
- **No acrylic.** gpui can't blur what is behind an element, so menus and flyouts use WinUI's solid fallback colours. The window itself does get Mica.
- **Elements can't be scaled.** Zoom animations lay the control out at each size instead. In a TeachingTip, your own content and hero image are cut to the growing tip rather than shrunk.
- **No radial gradients.** WinUI's RadialGradientBrush has no counterpart.
- **One window in the browser.** Samples that open a second window only work on the desktop.
- **Some controls have nothing to run on.** WebView2, MapControl, InkCanvas, MediaPlayerElement, CaptureElement and Lottie animations need engines gpui doesn't have. Their gallery pages suggest alternatives.

## Not done here yet

- **TabView:** Tabs can't be torn out into a window of their own or dragged between windows, and can't be disabled.
- **MenuBar:** No Alt access keys. Arrow keys, Enter and Escape work.
- **ContentDialog:** Content taller than the window doesn't scroll, and there are no Closing or button-click deferrals.
- **PasswordBox:** No context menu or Description.
- **ToolTip:** Opens on hover only, not on keyboard focus.
- **PullToRefresh:** Pulls with a mouse drag, where WinUI takes touch only. Touch isn't tested.
- **Still to port:** Controls marked TODO in the [README](README.md#controls).

Found another difference? [Open an issue](https://github.com/EverythingSuckz/gpui-kit-winui/issues).
