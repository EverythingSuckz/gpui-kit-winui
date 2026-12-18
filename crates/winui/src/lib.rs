//! WinUI 3 (Windows 11) controls for [GPUI Kit](https://github.com/longbridge/gpui-kit).
//!
//! Behaviour (input, focus, keyboard, accessibility) comes from `gpui-base`; this
//! crate supplies the look, with every colour, size and radius generated from
//! WinUI's own theme resources.
//!
//! ```ignore
//! gpui_kit::application().run(|cx| {
//!     gpui_kit::init(cx);
//!     gpui_kit_winui::init(cx);
//!     // open windows with gpui_kit::open_window
//! });
//! ```

mod auto_suggest_box;
mod backdrop;
mod base_tokens;
#[cfg(feature = "buttons")]
mod button;
#[cfg(feature = "toggles")]
mod checkbox;
#[cfg(feature = "inputs")]
mod color_picker;
#[cfg(feature = "inputs")]
mod combo_box;
mod expander;
mod flip_view;
mod flyout;
mod grid_view;
mod items_repeater;
mod items_view;
mod tree_view;
mod list_view;
mod navigation_view;
#[cfg(feature = "inputs")]
mod number_box;
#[cfg(feature = "toggles")]
mod radio;
mod progress_ring;
mod rating;
mod refresh_container;
mod scroll_viewer;
mod settings_card;
#[cfg(feature = "inputs")]
mod slider;
#[cfg(feature = "buttons")]
mod split_button;
mod title_bar;
mod info_badge;
mod info_bar;
mod progress_bar;
mod person_picture;
mod pips_pager;
mod breadcrumb_bar;
mod selector_bar;
mod app_bar_button;
mod command_bar;
mod tool_tip;
#[cfg(feature = "inputs")]
mod text_box;
#[cfg(feature = "toggles")]
mod toggle_switch;
pub mod templates;
pub mod tokens;
pub mod visual;

#[cfg(feature = "buttons")]
pub use button::{Button, ButtonVariant, ButtonVariants, RepeatButton, ToggleButton};
#[cfg(feature = "toggles")]
pub use checkbox::{CheckBox, Checkbox};
#[cfg(feature = "inputs")]
pub use combo_box::{ComboBox, Select};
#[cfg(feature = "inputs")]
pub use color_picker::{ColorChanged, ColorPicker, ColorPickerState, ColorSpectrumShape};
#[cfg(feature = "toggles")]
pub use radio::{Radio, RadioButton};
pub use backdrop::{BACKDROP, sync_window_frame};
pub use expander::Expander;
pub use flyout::{AnyFlyout, Flyout, FlyoutHandle, FlyoutPlacement, MenuFlyout, MenuFlyoutItem};
pub use grid_view::GridView;
pub use refresh_container::{RefreshContainer, RefreshDeferral};
pub use items_repeater::{Arranged, FlowAlignment, ItemsRepeater, RepeaterLayout};
pub use items_view::{ItemsLayout, ItemsView};
pub use flip_view::FlipView;
pub use tree_view::{TreeDrop, TreeView, TreeViewNode};
pub use list_view::{ListView, SelectionMode};
pub use navigation_view::{NavDisplayMode, NavItem, NavigationView, PaneDisplayMode};
#[cfg(feature = "inputs")]
pub use number_box::{NumberBox, NumberBoxChanged, NumberBoxState};
pub use progress_ring::ProgressRing;
pub use rating::RatingControl;
pub use scroll_viewer::{ScrollBarVisibility, ScrollViewer};
pub use settings_card::{SettingsCard, SettingsExpander};
#[cfg(feature = "inputs")]
pub use slider::{Slider, TickPlacement};
#[cfg(feature = "inputs")]
pub use gpui_kit::base::slider::{SliderEvent, SliderState, SliderValue};
#[cfg(feature = "buttons")]
pub use split_button::{SplitButton, ToggleSplitButton};
pub use title_bar::{TitleBar, titlebar_options};
#[allow(unused_imports)]
pub use info_badge::*;
#[allow(unused_imports)]
pub use info_bar::*;
#[allow(unused_imports)]
pub use progress_bar::*;
#[allow(unused_imports)]
pub use person_picture::*;
#[allow(unused_imports)]
pub use pips_pager::*;
#[allow(unused_imports)]
pub use breadcrumb_bar::*;
#[allow(unused_imports)]
pub use selector_bar::*;
#[allow(unused_imports)]
pub use app_bar_button::*;
#[allow(unused_imports)]
pub use command_bar::*;
pub use tool_tip::tool_tip;
#[cfg(feature = "inputs")]
pub use text_box::TextBox;
pub use auto_suggest_box::{AutoSuggestBox, QuerySubmitted, TextChangeReason};
#[cfg(feature = "toggles")]
pub use toggle_switch::{Switch, ToggleSwitch};
pub use tokens::{ActiveWinUiTheme, WinUiTheme, ThemeVariant};

use gpui_kit::App;

#[cfg(target_family = "wasm")]
mod web;

/// Installs the WinUI theme, following the system light/dark setting. Call it
/// once, after `gpui_kit::init`.
pub fn init(cx: &mut App) {
    #[cfg(target_family = "wasm")]
    web::load_fonts(cx);
    let variant = ThemeVariant::from_appearance(cx.window_appearance());
    WinUiTheme::set_variant(variant, cx);
}
