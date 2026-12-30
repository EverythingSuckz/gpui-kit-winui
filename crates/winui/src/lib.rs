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
mod menu_flyout;
mod globalization;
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
mod requested_theme;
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
mod content_dialog;
mod teaching_tip;
mod tab_view;
mod command_bar_flyout;
mod menu_bar;
#[cfg(feature = "inputs")]
mod password_box;
mod calendar_view;
mod calendar_date_picker;
mod date_picker;
mod time_picker;
mod split_view;
mod pager_control;
mod swipe_control;
mod pivot;
mod popup;
mod grid;
mod panel;
mod relative_panel;
mod variable_sized_wrap_grid;
mod wrap_panel;
mod layout_panel;
mod viewbox;
mod icon_element;
mod image;
mod easing;
mod table_view;
mod chart;
mod scroll_view;
mod annotated_scroll_bar;
mod semantic_zoom;
mod rich_edit_box;
mod app_window;
mod storage_pickers;
mod shell;
// browsers have no text boxes, lists or sounds in notifications
#[cfg_attr(not(windows), allow(dead_code))]
mod app_notification;
mod badge_notification;
mod jump_list;
mod frame;
pub mod zoom;
mod zoom_text;
mod theme_transitions;
mod implicit_transitions;
mod connected_animation;
mod parallax_view;
mod text_block;
mod density;
pub mod shapes;
mod looping_selector;
mod tool_tip;
mod touch;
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
pub use backdrop::{BACKDROP, SystemBackdrop, sync_window_frame, sync_window_frame_to};
pub use expander::Expander;
pub use flyout::{AnyFlyout, Flyout, FlyoutHandle, FlyoutPlacement};
pub use menu_flyout::{MenuFlyout, MenuFlyoutEntry, MenuFlyoutItem, MenuFlyoutSubItem, RadioMenuFlyoutItem, SplitMenuFlyoutItem, ToggleMenuFlyoutItem};
pub use globalization::{CalendarIdentifier, ClockIdentifier};
pub use grid_view::GridView;
pub use refresh_container::{RefreshContainer, RefreshDeferral};
pub use requested_theme::{RequestedTheme, ThemeScope};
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
pub use info_badge::*;
pub use info_bar::*;
pub use progress_bar::*;
pub use person_picture::*;
pub use pips_pager::*;
pub use breadcrumb_bar::*;
pub use selector_bar::*;
pub use app_bar_button::*;
pub use command_bar::*;
pub use content_dialog::*;
pub use teaching_tip::*;
pub use tab_view::*;
pub use command_bar_flyout::*;
pub use menu_bar::*;
#[cfg(feature = "inputs")]
pub use password_box::*;
pub use calendar_view::*;
pub use calendar_date_picker::*;
pub use date_picker::*;
pub use time_picker::*;
pub use split_view::*;
pub use pager_control::*;
pub use swipe_control::*;
pub use pivot::*;
pub use popup::*;
pub use grid::*;
pub use relative_panel::*;
pub use variable_sized_wrap_grid::*;
pub use wrap_panel::*;
pub use layout_panel::*;
pub use viewbox::*;
pub use icon_element::*;
pub use image::*;
pub use easing::*;
pub use text_block::*;
pub use density::*;
pub use table_view::*;
pub use chart::*;
pub use scroll_view::*;
pub use annotated_scroll_bar::*;
pub use semantic_zoom::*;
pub use rich_edit_box::*;
pub use app_window::*;
pub use storage_pickers::*;
pub use shell::register_app;
pub use app_notification::*;
pub use badge_notification::*;
pub use jump_list::*;
pub use frame::*;
pub use theme_transitions::*;
pub use implicit_transitions::*;
pub use connected_animation::*;
pub use parallax_view::*;
pub use tool_tip::{ToolTip, ToolTipPlacement, tool_tip};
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
    // or the first page with a date on it would wait
    #[cfg(windows)]
    cx.background_executor().spawn(async { globalization::warm_up() }).detach();
    let variant = ThemeVariant::from_appearance(cx.window_appearance());
    WinUiTheme::set_variant(variant, cx);
}
