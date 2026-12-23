<p align="center">
  <img src="https://raw.githubusercontent.com/EverythingSuckz/gpui-kit-winui/main/docs/logo.svg" width="96" alt="gpui-kit-winui logo">
</p>

<h1 align="center">gpui-kit-winui</h1>

<p align="center">
  WinUI 3 controls for <a href="https://github.com/longbridge/gpui-kit">GPUI Kit</a>, true to the pixel.
</p>

<p align="center">
  <a href="https://crates.io/crates/gpui-kit-winui"><img src="https://img.shields.io/crates/v/gpui-kit-winui?color=0F6CBD" alt="Latest version on crates.io"></a>
  <img src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue" alt="license">
  <a href="https://gpui-kit-winui.wrench.rocks/"><img src="https://img.shields.io/badge/gallery-try_it_in_the_browser-0F6CBD" alt="Try the gallery in the browser"></a>
</p>

<p align="center">
  <img src="https://raw.githubusercontent.com/EverythingSuckz/gpui-kit-winui/main/docs/screenshot.png" alt="The gallery, showing the ColorPicker page">
</p>

> [!WARNING]
> gpui-kit-winui hasn't reached 1.0 yet. Expect missing controls and breaking API changes between releases; [LIMITATIONS.md](LIMITATIONS.md) lists where it still differs from WinUI, and why.

Every colour, size, radius and visual state comes from WinUI's own XAML, generated rather than eyeballed. Behaviour (input, focus, keyboard, accessibility) comes from `gpui-base`; animations follow WinUI's timings and curves. The bundled gallery mirrors WinUI 3 Gallery page by page, so the two can be compared side by side.

## Controls

<p align="center">
  <img src="https://raw.githubusercontent.com/EverythingSuckz/gpui-kit-winui/main/docs/progress.svg" alt="Port progress, one block per WinUI Gallery control">
</p>

<!-- controls -->
<details><summary><b>All controls</b></summary>

Generated from the gallery with `cargo run -p xtask -- progress`. "Not supported" controls need something gpui doesn't have, like a web engine or media playback.

<details><summary><b>Basic input</b> &nbsp;14 / 14</summary>

| Control | Status |
|---|---|
| Button | ✅ Done |
| DropDownButton | ✅ Done |
| HyperlinkButton | ✅ Done |
| RepeatButton | ✅ Done |
| ToggleButton | ✅ Done |
| SplitButton | ✅ Done |
| ToggleSplitButton | ✅ Done |
| CheckBox | ✅ Done |
| ColorPicker | ✅ Done |
| ComboBox | ✅ Done |
| RadioButton | ✅ Done |
| RatingControl | ✅ Done |
| Slider | ✅ Done |
| ToggleSwitch | ✅ Done |

</details>
<details><summary><b>Collections</b> &nbsp;7 / 8</summary>

| Control | Status |
|---|---|
| FlipView | ✅ Done |
| GridView | ✅ Done |
| ItemsRepeater | ✅ Done |
| ItemsView | ✅ Done |
| ListView | ✅ Done |
| PullToRefresh | ✅ Done |
| TableView | TODO |
| TreeView | ✅ Done |

</details>
<details><summary><b>Date & time</b> &nbsp;4 / 4</summary>

| Control | Status |
|---|---|
| CalendarDatePicker | ✅ Done |
| CalendarView | ✅ Done |
| DatePicker | ✅ Done |
| TimePicker | ✅ Done |

</details>
<details><summary><b>Dialogs & flyouts</b> &nbsp;4 / 4</summary>

| Control | Status |
|---|---|
| ContentDialog | ✅ Done |
| Flyout | ✅ Done |
| Popup | ✅ Done |
| TeachingTip | ✅ Done |

</details>
<details><summary><b>Layout</b> &nbsp;11 / 11</summary>

| Control | Status |
|---|---|
| Border | ✅ Done |
| Canvas | ✅ Done |
| Expander | ✅ Done |
| Grid | ✅ Done |
| LayoutPanel | ✅ Done |
| RelativePanel | ✅ Done |
| SplitView | ✅ Done |
| StackPanel | ✅ Done |
| VariableSizedWrapGrid | ✅ Done |
| WrapPanel | ✅ Done |
| Viewbox | ✅ Done |

</details>
<details><summary><b>Media</b> &nbsp;2 / 3</summary>

| Control | Status |
|---|---|
| AnimatedVisualPlayer | Not supported by gpui |
| Capture Element / Camera Preview | Not supported by gpui |
| Chart | TODO |
| Image | ✅ Done |
| InkCanvas / InkToolbar | Not supported by gpui |
| MapControl | Not supported by gpui |
| MediaPlayerElement | Not supported by gpui |
| PersonPicture | ✅ Done |
| Sound | Not supported by gpui |
| WebView2 | Not supported by gpui |

</details>
<details><summary><b>Menus & toolbars</b> &nbsp;8 / 10</summary>

| Control | Status |
|---|---|
| AppBarButton | ✅ Done |
| AppBarSeparator | ✅ Done |
| AppBarToggleButton | ✅ Done |
| CommandBar | ✅ Done |
| CommandBarFlyout | ✅ Done |
| MenuBar | ✅ Done |
| MenuFlyout | ✅ Done |
| SwipeControl | ✅ Done |
| StandardUICommand | TODO |
| XamlUICommand | TODO |

</details>
<details><summary><b>Motion</b> &nbsp;1 / 1</summary>

| Control | Status |
|---|---|
| Animation interop | Not supported by gpui |
| Composition | Not supported by gpui |
| Connected Animation | Not supported by gpui |
| Easing Functions | ✅ Done |
| Implicit Transitions | Not supported by gpui |
| Page Transitions | Not supported by gpui |
| Theme Transitions | Not supported by gpui |
| ParallaxView | Not supported by gpui |

</details>
<details><summary><b>Navigation</b> &nbsp;5 / 5</summary>

| Control | Status |
|---|---|
| BreadcrumbBar | ✅ Done |
| NavigationView | ✅ Done |
| Pivot | ✅ Done |
| SelectorBar | ✅ Done |
| TabView | ✅ Done |

</details>
<details><summary><b>Scrolling</b> &nbsp;3 / 6</summary>

| Control | Status |
|---|---|
| AnnotatedScrollBar | TODO |
| PipsPager | ✅ Done |
| PagerControl | ✅ Done |
| ScrollView | TODO |
| ScrollViewer | ✅ Done |
| SemanticZoom | TODO |

</details>
<details><summary><b>Shell</b> &nbsp;0 / 0</summary>

| Control | Status |
|---|---|
| App notifications | Not supported by gpui |
| Badge notifications | Not supported by gpui |
| JumpList | Not supported by gpui |

</details>
<details><summary><b>Status & info</b> &nbsp;5 / 5</summary>

| Control | Status |
|---|---|
| InfoBadge | ✅ Done |
| InfoBar | ✅ Done |
| ProgressBar | ✅ Done |
| ProgressRing | ✅ Done |
| ToolTip | ✅ Done |

</details>
<details><summary><b>Styles</b> &nbsp;4 / 4</summary>

| Control | Status |
|---|---|
| AcrylicBrush | Not supported by gpui |
| AnimatedIcon | Not supported by gpui |
| Compact Sizing | ✅ Done |
| IconElement | ✅ Done |
| Line | ✅ Done |
| Shape | ✅ Done |
| RadialGradientBrush | Not supported by gpui |
| System Backdrops (Mica/Acrylic) | Not supported by gpui |
| SystemBackdropElement | Not supported by gpui |
| ThemeShadow | Not supported by gpui |

</details>
<details><summary><b>System</b> &nbsp;0 / 0</summary>

| Control | Status |
|---|---|
| Clipboard | Not supported by gpui |
| ContentIsland | Not supported by gpui |
| Storage pickers | Not supported by gpui |

</details>
<details><summary><b>Text</b> &nbsp;6 / 7</summary>

| Control | Status |
|---|---|
| AutoSuggestBox | ✅ Done |
| NumberBox | ✅ Done |
| PasswordBox | ✅ Done |
| RichEditBox | TODO |
| RichTextBlock | ✅ Done |
| TextBlock | ✅ Done |
| TextBox | ✅ Done |

</details>
<details><summary><b>Windowing</b> &nbsp;1 / 4</summary>

| Control | Status |
|---|---|
| AppWindow | TODO |
| AppWindowTitleBar | TODO |
| TitleBar | ✅ Done |
| Window | TODO |

</details>

</details>
<!-- /controls -->

## Getting started

```toml
[dependencies]
gpui-kit = "1"
gpui-kit-winui = "0.4"
```

```rust
use gpui_kit_winui::{BACKDROP, titlebar_options};

gpui_kit::application().run(|cx| {
    gpui_kit::init(cx);
    gpui_kit_winui::init(cx);
    let options = WindowOptions {
        titlebar: Some(titlebar_options("My app")),
        window_background: BACKDROP,   // Mica
        inactive_frame_interval: None, // keep animating at full rate when unfocused
        ..Default::default()
    };
    gpui_kit::open_window(options, cx, |window, cx| { /* your root view */ });
});
```

Put a `TitleBar` at the top of the root view and leave the root background transparent so Mica shows through. The theme follows the system light/dark setting; `WinUiTheme::set_variant` switches it, high contrast included.

## Gallery

```sh
cargo run -p gpui-kit-winui-gallery            # opens on Button
cargo run -p gpui-kit-winui-gallery -- ListView
```

On Windows, `scripts/cargo.ps1 <args>` runs cargo inside the MSVC environment.

## License

MIT or Apache-2.0, at your option.

WinUI's theme resources ([microsoft-ui-xaml](https://github.com/microsoft/microsoft-ui-xaml)), the gallery's XAML samples, control images and media ([WinUI Gallery](https://github.com/microsoft/WinUI-Gallery)) and the progress chart's icons ([Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons)) are © Microsoft, used under the MIT license; see [`crates/winui/LICENSE-microsoft-ui-xaml`](crates/winui/LICENSE-microsoft-ui-xaml), [`crates/gallery/LICENSE-WinUI-Gallery`](crates/gallery/LICENSE-WinUI-Gallery) and [`crates/xtask/icons/LICENSE`](crates/xtask/icons/LICENSE). The browser build of the gallery draws text with [Selawik](https://github.com/microsoft/Selawik) and code with [Cascadia Mono](https://github.com/microsoft/cascadia-code) (both SIL OFL 1.1), and icons with a font built from Fluent UI System Icons (MIT); their licences sit next to them in [`crates/winui/assets/web`](crates/winui/assets/web) and [`crates/gallery/assets/web`](crates/gallery/assets/web). The IconElement sample's panorama icon comes from LibreICONS (© 2018 Diemen Design, MIT). The PersonPicture sample's photo comes from [Microsoft Learn](https://github.com/MicrosoftDocs/windows-dev-docs) (CC BY 4.0). Not affiliated with Microsoft.
