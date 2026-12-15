# AGENTS.md

gpui-kit-winui gives [GPUI Kit](https://github.com/longbridge/gpui-kit) apps the WinUI 3 / Windows 11 look. Behaviour (input, focus, keyboard, accessibility) comes from `gpui-base`; this crate draws the controls, with colours, sizes and radii generated from WinUI's own XAML.

## Layout

- `crates/winui`: the library (`gpui-kit-winui`). One file per control. `tokens/` and `templates/` hold the theme resources and control styles; `tokens/generated.rs` and `templates/generated.rs` are generated, never edit them by hand.
- `crates/gallery`: a WinUI Gallery look-alike that shows every control. `samples/` holds the WinUI Gallery XAML/C# shown on each page; `assets/` its images and data.
- `crates/xtask`: the generator. Reads the vendored XAML in `third_party/microsoft-ui-xaml`.

## Build and run

On Windows, run cargo through `scripts/cargo.ps1`: it loads the MSVC environment (Git Bash's `link.exe` breaks plain cargo).

```powershell
powershell -NoProfile -File scripts/cargo.ps1 build -p gpui-kit-winui-gallery
powershell -NoProfile -File scripts/cargo.ps1 clippy --workspace --all-targets
powershell -NoProfile -File scripts/cargo.ps1 test --workspace
powershell -NoProfile -File scripts/cargo.ps1 run -p xtask -- generate
```

`target\debug\gpui-kit-winui-gallery.exe ListView` opens the gallery on a page (the argument is the page id, e.g. `Button`, `ComboBox`). Stop a running gallery before rebuilding; Windows locks the exe.

## Working on controls

- Match WinUI exactly. Read the control's XAML template and theme resources (and the microsoft-ui-xaml C++ source for behaviour and animation timings) rather than guessing. Compare against the installed WinUI 3 Gallery (`winui3gallery://item/<Page>`); at the same display scale the pixels line up 1:1.
- Read colours and sizes through the template (`templates::Look`) or theme keys (`cx.winui().color(keys::...)`), not literals. Only numbers WinUI hardcodes in code get constants, with a comment naming where they come from.
- gpui `div()` is block layout and adjacent vertical margins collapse: lists whose rows carry WinUI item margins need `.flex().flex_col()`.
- Comments: lowercase `//`, only when the reason isn't obvious from the code. Public items get a short `///`.
- A new gallery page goes in `crates/gallery/src` and ports the matching WinUI Gallery page's samples, options panel included.

## Hooks and releases

- Run `git config core.hooksPath .githooks` once per clone. The pre-commit hook regenerates the README's controls list and `docs/progress.svg` (`cargo run -p xtask -- progress`) when a commit touches `crates/gallery/src` or `crates/xtask`; CI fails if they are stale.
- Commit messages follow Conventional Commits (`feat:`, `fix:`, `docs:` ...); release notes are built from them.
- To release: `scripts/release.ps1 0.2.0` bumps the version, then commit, tag `v0.2.0` and push the tag. `.github/workflows/release.yml` checks the tag matches the version, publishes to crates.io (trusted publishing, skipped if that version is already published) and creates the GitHub Release. No workflow commits to the repository.

## Using it in a GPUI app

```toml
[dependencies]
gpui-kit = "1"
gpui-kit-winui = { git = "https://github.com/EverythingSuckz/gpui-kit-winui" }
```

```rust
use gpui_kit_winui::{BACKDROP, TitleBar, titlebar_options};

gpui_kit::application().run(|cx| {
    gpui_kit::init(cx);
    gpui_kit_winui::init(cx); // WinUI theme, following the system light/dark setting
    let options = WindowOptions {
        titlebar: Some(titlebar_options("My app")), // the app draws the title bar
        window_background: BACKDROP,                // Mica; keep the root view transparent
        inactive_frame_interval: None,              // gpui caps unfocused windows at 30fps otherwise
        ..Default::default()
    };
    gpui_kit::open_window(options, cx, |window, cx| { /* root view */ });
});
```

- Put `TitleBar::new("My app")` at the top of the root view; it draws the caption buttons and syncs the window frame's dark mode with the WinUI theme (`sync_window_frame` does it without a TitleBar).
- Switch theme with `WinUiTheme::set_variant(ThemeVariant::Dark, cx)`; read colours with `cx.winui()` (`ActiveWinUiTheme`).
- Restyle one control with `.override_part(...)`, every control of a style with `templates::override_style`.
- Cargo features: `buttons`, `toggles`, `inputs` (all on by default via `full`).
