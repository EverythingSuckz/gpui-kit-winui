pub(crate) mod info_badge;
pub(crate) mod info_bar;
pub(crate) mod progress_bar;
pub(crate) mod person_picture;
pub(crate) mod pips_pager;
pub(crate) mod breadcrumb_bar;
pub(crate) mod selector_bar;
pub(crate) mod app_bar_button;
pub(crate) mod content_dialog;
pub(crate) mod teaching_tip;
pub(crate) mod tab_view;
pub(crate) mod command_bar;
pub(crate) mod command_bar_flyout;
pub(crate) mod menu_bar;
pub(crate) mod menu_flyout;
pub(crate) mod password_box;
pub(crate) mod auto_suggest_box;
pub(crate) mod tool_tip;
pub(crate) mod calendar_view;
pub(crate) mod calendar_date_picker;
pub(crate) mod date_picker;
pub(crate) mod time_picker;
pub(crate) mod split_view;
pub(crate) mod pager_control;
pub(crate) mod swipe_control;
pub(crate) mod pivot;
pub(crate) mod popup;
pub(crate) mod border;
pub(crate) mod canvas;
pub(crate) mod grid;
pub(crate) mod stack_panel;
pub(crate) mod relative_panel;
pub(crate) mod variable_sized_wrap_grid;
pub(crate) mod wrap_panel;
pub(crate) mod layout_panel;
pub(crate) mod viewbox;
pub(crate) mod text_block;
pub(crate) mod rich_text_block;
pub(crate) mod image;
pub(crate) mod icon_element;
pub(crate) mod line;
pub(crate) mod shape;
pub(crate) mod easing_function;
pub(crate) mod compact_sizing;
pub(crate) mod table_view;
pub(crate) mod chart;
pub(crate) mod scroll_view;
pub(crate) mod annotated_scroll_bar;
pub(crate) mod semantic_zoom;
pub(crate) mod rich_edit_box;
pub(crate) mod app_window;
pub(crate) mod app_window_title_bar;
pub(crate) mod windowing;
pub(crate) mod design;
pub(crate) mod color;
mod color_tiles;
pub(crate) mod geometry;
pub(crate) mod iconography;
pub(crate) mod spacing;
pub(crate) mod typography;

/// The files above, for the pages' links to their source.
pub(crate) const FILES: [&str; 58] = [
    "color",
    "geometry",
    "iconography",
    "spacing",
    "typography",
    "info_badge",
    "info_bar",
    "progress_bar",
    "person_picture",
    "pips_pager",
    "breadcrumb_bar",
    "selector_bar",
    "app_bar_button",
    "content_dialog",
    "teaching_tip",
    "tab_view",
    "command_bar",
    "command_bar_flyout",
    "menu_bar",
    "menu_flyout",
    "password_box",
    "auto_suggest_box",
    "tool_tip",
    "calendar_view",
    "calendar_date_picker",
    "date_picker",
    "time_picker",
    "split_view",
    "pager_control",
    "swipe_control",
    "pivot",
    "popup",
    "border",
    "canvas",
    "grid",
    "stack_panel",
    "relative_panel",
    "variable_sized_wrap_grid",
    "wrap_panel",
    "layout_panel",
    "viewbox",
    "text_block",
    "rich_text_block",
    "image",
    "icon_element",
    "line",
    "shape",
    "easing_function",
    "compact_sizing",
    "table_view",
    "chart",
    "scroll_view",
    "annotated_scroll_bar",
    "semantic_zoom",
    "rich_edit_box",
    "app_window",
    "app_window_title_bar",
    "windowing",
];
pub(crate) mod app_notification;
pub(crate) mod badge_notification;
pub(crate) mod clipboard;
pub(crate) mod storage_pickers;
pub(crate) mod system_backdrops;
pub(crate) mod connected_animation;
pub(crate) mod implicit_transition;
pub(crate) mod jump_list;
pub(crate) mod page_transition;
pub(crate) mod parallax_view;
pub(crate) mod theme_transition;
