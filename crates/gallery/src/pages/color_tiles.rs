//! Generated from WinUI-Gallery's Controls/DesignGuidance/ColorSections (MIT): the tiles of the Color page.

/// A brush by its resource name, or a colour of its own.
#[derive(Clone, Copy)]
pub(super) enum Paint {
    Key(&'static str),
    Rgb(u32),
}
use Paint::{Key, Rgb};

pub(super) struct Tile {
    pub name: &'static str,
    pub what: &'static str,
    pub brush: &'static str,
    pub background: Paint,
    pub foreground: Paint,
    pub separator: bool,
}

/// A ColorPageExample and the grids of tiles under it.
pub(super) struct Example {
    pub title: &'static str,
    pub description: &'static str,
    pub background: Paint,
    pub foreground: Paint,
    pub grids: &'static [&'static [Tile]],
}

pub(super) const TEXT: &[Example] = &[
    Example { title: "Text", description: "For UI labels and static text.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Text / Primary", what: "Rest or Hover", brush: "TextFillColorPrimaryBrush", background: Key("TextFillColorPrimaryBrush"), foreground: Key("TextOnAccentFillColorPrimaryBrush"), separator: false },
            Tile { name: "Text / Secondary", what: "Rest or Hover", brush: "TextFillColorSecondaryBrush", background: Key("TextFillColorSecondaryBrush"), foreground: Key("TextOnAccentFillColorPrimaryBrush"), separator: false },
            Tile { name: "Text / Tertiary", what: "Pressed only (not accessible)", brush: "TextFillColorTertiaryBrush", background: Key("TextFillColorTertiaryBrush"), foreground: Key("TextOnAccentFillColorPrimaryBrush"), separator: false },
            Tile { name: "Text / Disabled", what: "Disabled only (not accessible)", brush: "TextFillColorDisabledBrush", background: Key("TextFillColorDisabledBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
    ] },
    Example { title: "Accent Text", description: "Recommended for links.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Accent Text / Primary", what: "Rest or Hover", brush: "AccentTextFillColorPrimaryBrush", background: Key("AccentTextFillColorPrimaryBrush"), foreground: Key("TextOnAccentFillColorPrimaryBrush"), separator: false },
            Tile { name: "Accent Text / Secondary", what: "Rest or Hover", brush: "AccentTextFillColorSecondaryBrush", background: Key("AccentTextFillColorSecondaryBrush"), foreground: Key("TextOnAccentFillColorPrimaryBrush"), separator: false },
            Tile { name: "Accent Text / Tertiary", what: "Pressed only (not accessible)", brush: "AccentTextFillColorTertiaryBrush", background: Key("AccentTextFillColorTertiaryBrush"), foreground: Key("TextOnAccentFillColorPrimaryBrush"), separator: false },
            Tile { name: "Accent Text / Disabled", what: "Disabled only (not accessible)", brush: "AccentTextFillColorDisabledBrush", background: Key("AccentTextFillColorDisabledBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
    ] },
    Example { title: "Text On Accent", description: "Used for text on accent colored controls or fills.", background: Key("AccentFillColorDefaultBrush"), foreground: Key("TextOnAccentFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Text on Accent / Primary", what: "Rest or Hover", brush: "TextOnAccentFillColorPrimaryBrush", background: Key("TextOnAccentFillColorPrimaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Text on Accent / Secondary", what: "Pressed only (not accessible)", brush: "TextOnAccentFillColorSecondaryBrush", background: Key("TextOnAccentFillColorSecondaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
        &[
            Tile { name: "Text on Accent / Disabled", what: "Disabled only (not accessible)", brush: "TextOnAccentFillColorDisabledBrush", background: Key("TextOnAccentFillColorDisabledBrush"), foreground: Rgb(0x000000), separator: true },
            Tile { name: "Text on Accent / Selected Text", what: "For highlighted text in text entry experiences", brush: "TextOnAccentFillColorSelectedTextBrush", background: Key("TextOnAccentFillColorSelectedTextBrush"), foreground: Rgb(0x000000), separator: false },
        ],
    ] },
];

pub(super) const FILL: &[Example] = &[
    Example { title: "Control Fill", description: "Fill used for standard controls.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Control / Default", what: "Rest", brush: "ControlFillColorDefaultBrush", background: Key("ControlFillColorDefaultBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Control / Secondary", what: "Hover", brush: "ControlFillColorSecondaryBrush", background: Key("ControlFillColorSecondaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Control / Tertiary", what: "Pressed", brush: "ControlFillColorTertiaryBrush", background: Key("ControlFillColorTertiaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Control / Quartenary", what: "Rest (Pill Button control)", brush: "ControlFillColorQuarternaryBrush", background: Key("ControlFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
        &[
            Tile { name: "Control / Disabled", what: "Disabled", brush: "ControlFillColorDisabledBrush", background: Key("ControlFillColorDisabledBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Control / Transparent", what: "Rest", brush: "ControlFillColorTransparentBrush", background: Key("ControlFillColorTransparentBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Control / Input Active", what: "Active/focused text input fields", brush: "ControlFillColorInputActiveBrush", background: Key("ControlFillColorInputActiveBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
    ] },
    Example { title: "Control Alt Fill", description: "Fill used for the 'off' states of toggle controls.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Control Alt / Transparent", what: "", brush: "ControlAltFillColorTransparentBrush", background: Key("ControlAltFillColorTransparentBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Control Alt / Secondary", what: "Rest", brush: "ControlAltFillColorSecondaryBrush", background: Key("ControlAltFillColorSecondaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Control Alt / Tertiary", what: "Hover", brush: "ControlAltFillColorTertiaryBrush", background: Key("ControlAltFillColorTertiaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
        &[
            Tile { name: "Control Alt / Quarternary", what: "Pressed", brush: "ControlAltFillColorQuarternaryBrush", background: Key("ControlAltFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Control Alt / Disabled", what: "Disabled", brush: "ControlAltFillColorDisabledBrush", background: Key("ControlAltFillColorDisabledBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
    ] },
    Example { title: "Neutral Solid", description: "Fills used for Sliders thumb control to cover the track beneath it.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Control Solid / Default", what: "Rest", brush: "ControlSolidFillColorDefaultBrush", background: Key("ControlSolidFillColorDefaultBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
    ] },
    Example { title: "Neutral Strong", description: "Used for controls that must meet contrast ratio requirements of 3:1.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Control Strong / Default", what: "Rest or hover", brush: "ControlStrongFillColorDefaultBrush", background: Key("ControlStrongFillColorDefaultBrush"), foreground: Key("TextFillColorInverseBrush"), separator: true },
            Tile { name: "Control Strong / Disabled", what: "Disabled only (not accessible)", brush: "ControlStrongFillColorDisabledBrush", background: Key("ControlStrongFillColorDisabledBrush"), foreground: Key("TextFillColorPrimary"), separator: false },
        ],
    ] },
    Example { title: "Subtle Fill", description: "Used for list items and fills that are transparent at rest and appear upon interaction.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Subtle / Transparent ", what: "Rest", brush: "SubtleFillColorTransparentBrush", background: Key("SubtleFillColorTransparentBrush"), foreground: Key("TextFillColorPrimary"), separator: true },
            Tile { name: "Subtle / Secondary", what: "Hover", brush: "SubtleFillColorSecondaryBrush", background: Key("SubtleFillColorSecondaryBrush"), foreground: Key("TextFillColorPrimary"), separator: true },
            Tile { name: "Subtle / Tertiary ", what: "Pressed", brush: "SubtleFillColorTertiaryBrush", background: Key("SubtleFillColorTertiaryBrush"), foreground: Key("TextFillColorPrimary"), separator: true },
            Tile { name: "Subtle / Disabled", what: "Disabled only (not accessible)", brush: "SubtleFillColorDisabledBrush", background: Key("SubtleFillColorDisabledBrush"), foreground: Key("TextFillColorPrimary"), separator: false },
        ],
    ] },
    Example { title: "Control On Image Fill", description: "Used for controls living on top of imagery.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Control On Image Fill Default", what: "Rest", brush: "ControlOnImageFillColorDefaultBrush", background: Key("ControlOnImageFillColorDefaultBrush"), foreground: Key("TextFillColorPrimary"), separator: true },
            Tile { name: "Control On Image Fill Secondary", what: "Hover", brush: "ControlOnImageFillColorSecondaryBrush", background: Key("ControlOnImageFillColorSecondaryBrush"), foreground: Key("TextFillColorPrimary"), separator: true },
            Tile { name: "Control On Image Fill Tertiary", what: "Pressed", brush: "ControlOnImageFillColorTertiaryBrush", background: Key("ControlOnImageFillColorTertiaryBrush"), foreground: Key("TextFillColorPrimary"), separator: true },
            Tile { name: "Control On Image Fill Disabled", what: "Disabled only (not accessible)", brush: "ControlOnImageFillColorDisabledBrush", background: Key("ControlOnImageFillColorDisabledBrush"), foreground: Key("TextFillColorPrimary"), separator: false },
        ],
    ] },
    Example { title: "Accent Fill", description: "Used for accent fills on controls.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Accent / Default", what: "Rest", brush: "AccentFillColorDefaultBrush", background: Key("AccentFillColorDefaultBrush"), foreground: Key("TextOnAccentFillColorPrimaryBrush"), separator: false },
            Tile { name: "Accent / Secondary", what: "Hover", brush: "AccentFillColorSecondaryBrush", background: Key("AccentFillColorSecondaryBrush"), foreground: Key("TextOnAccentFillColorPrimaryBrush"), separator: false },
            Tile { name: "Accent / Tertiary", what: "Pressed", brush: "AccentFillColorTertiaryBrush", background: Key("AccentFillColorTertiaryBrush"), foreground: Key("TextOnAccentFillColorPrimaryBrush"), separator: false },
        ],
        &[
            Tile { name: "Accent / Disabled", what: "Disabled", brush: "AccentFillColorDisabledBrush", background: Key("AccentFillColorDisabledBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
            Tile { name: "Accent / Selected Text Background", what: "Highighted/selected text background", brush: "AccentFillColorSelectedTextBackgroundBrush", background: Key("AccentFillColorSelectedTextBackgroundBrush"), foreground: Key("TextOnAccentFillColorPrimaryBrush"), separator: false },
        ],
    ] },
];

pub(super) const STROKE: &[Example] = &[
    Example { title: "Card Stroke", description: "Used for card and layer colors.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Card Stroke / Default", what: "Card layer and strokes", brush: "CardStrokeColorDefaultBrush", background: Key("CardStrokeColorDefaultBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Card Stroke / Default Solid", what: "Solid equivalent of Card Stroke / Default. Used in command bar for expanded states", brush: "CardStrokeColorDefaultSolidBrush", background: Key("CardStrokeColorDefaultSolidBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
    ] },
    Example { title: "Control Elevation (gradient strokes)", description: "Used for standard control strokes and stroke states.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Control / Border", what: "Rest", brush: "ControlElevationBorderBrush", background: Key("ControlElevationBorderBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Circle / Border", what: "Rest", brush: "CircleElevationBorderBrush", background: Key("CircleElevationBorderBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Text Control / Border", what: "Rest", brush: "TextControlElevationBorderBrush", background: Key("TextControlElevationBorderBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
        &[
            Tile { name: "Text Control / Border Focused", what: "Active text fields", brush: "TextControlElevationBorderFocusedBrush", background: Key("TextControlElevationBorderFocusedBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Accent Control / Border", what: "Rest", brush: "AccentControlElevationBorderBrush", background: Key("AccentControlElevationBorderBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
    ] },
    Example { title: "Control Stroke", description: "Used for gradient stops in elevation borders, and for control states.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Control Stroke / Default", what: "Used in Control Elevation Brushes. Pressed or Disabled", brush: "ControlStrokeColorDefaultBrush", background: Key("ControlStrokeColorDefaultBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Control Stroke / Secondary", what: "Used in Control Elevation Brushes", brush: "ControlStrokeColorSecondaryBrush", background: Key("ControlStrokeColorSecondaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Control Stroke / On Accent Default", what: "Used in Control Elevation Brushes. Pressed or Disabled", brush: "ControlStrokeColorOnAccentDefaultBrush", background: Key("ControlStrokeColorOnAccentDefaultBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Control Stroke / On Accent Secondary", what: "Used in Control Elevation Brushes", brush: "ControlStrokeColorOnAccentSecondaryBrush", background: Key("ControlStrokeColorOnAccentSecondaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
        &[
            Tile { name: "Control Stroke / On Accent Tertiary", what: "Linework on Accent controls, ie: dividers", brush: "ControlStrokeColorOnAccentTertiaryBrush", background: Key("ControlStrokeColorOnAccentTertiaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Control Stroke / On Accent Disabled", what: "Disabled", brush: "ControlStrokeColorOnAccentDisabledBrush", background: Key("ControlStrokeColorOnAccentDisabledBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Control Stroke / For Strong Fill When On Image", what: "When used with a 'strong' fill color, ensures a 3:1 contrast on any background", brush: "ControlStrokeColorForStrongFillWhenOnImageBrush", background: Key("ControlStrokeColorForStrongFillWhenOnImageBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
    ] },
    Example { title: "Control Strong Stroke", description: "Used for control strokes that must meet contrast ratio requirements of 3:1.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Control Strong Stroke / Default", what: "3:1 control border", brush: "ControlStrongStrokeColorDefaultBrush", background: Key("ControlStrongStrokeColorDefaultBrush"), foreground: Key("TextFillColorInverseBrush"), separator: true },
            Tile { name: "Control Strong Stroke / Disabled", what: "Disabled", brush: "ControlStrongStrokeColorDisabledBrush", background: Key("ControlStrongStrokeColorDisabledBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
    ] },
    Example { title: "Surface Stroke", description: "Used for strokes on background surfaces, ie: flyouts, windows, dialogs.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Surface Stroke / Default", what: "Window and dialog borders, theme inverse", brush: "SurfaceStrokeColorDefaultBrush", background: Key("SurfaceStrokeColorDefaultBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Surface Stroke / Flyout", what: "Control flyouts, always dark", brush: "SurfaceStrokeColorFlyoutBrush", background: Key("SurfaceStrokeColorFlyoutBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
    ] },
    Example { title: "Divider Stroke", description: "Used for divider and graphic lines.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Divider Stroke / Default", what: "Content dividers", brush: "DividerStrokeColorDefaultBrush", background: Key("DividerStrokeColorDefaultBrush"), foreground: Key("TextFillColorPrimary"), separator: false },
        ],
    ] },
    Example { title: "Focus Stroke", description: "Used for divider and graphic lines. Theme inverse; dark in light theme and light in dark theme.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Focus / Outer", what: "Outer stroke color", brush: "FocusStrokeColorOuterBrush", background: Key("FocusStrokeColorOuterBrush"), foreground: Key("TextFillColorInverseBrush"), separator: true },
            Tile { name: "Focus / Inner", what: "Inner stroke color", brush: "FocusStrokeColorInnerBrush", background: Key("FocusStrokeColorInnerBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
    ] },
];

pub(super) const BACKGROUND: &[Example] = &[
    Example { title: "Card Background", description: "Used to create 'cards' - content blocks that live on page and layer backgrounds.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Card Background / Default", what: "Default card color", brush: "CardBackgroundFillColorDefaultBrush", background: Key("CardBackgroundFillColorDefaultBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Card Background / Secondary", what: "Alternate card color: slightly darker", brush: "CardBackgroundFillColorSecondaryBrush", background: Key("CardBackgroundFillColorSecondaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Card Background / Tertiary", what: "Default card hover and pressed color", brush: "CardBackgroundFillColorTertiaryBrush", background: Key("CardBackgroundFillColorTertiaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
    ] },
    Example { title: "Smoke Background", description: "Used over windows and desktop to block them out as inaccessible.", background: Key("SmokeFillColorDefaultBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Smoke / Default", what: "Dims the background behind dialogs", brush: "SmokeFillColorDefaultBrush", background: Key("SmokeFillColorDefaultBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
    ] },
    Example { title: "Layer", description: "Used on background colors of any material to create layering.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Layer / Default", what: "Content layer color", brush: "LayerFillColorDefaultBrush", background: Key("LayerFillColorDefaultBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Layer / Alt", what: "Alternate content layer color", brush: "LayerFillColorAltBrush", background: Key("LayerFillColorAltBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
    ] },
    Example { title: "Layer on Acrylic", description: "Used on background colors of any material to create layering.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Layer On Acrylic / Default", what: "Content layer color on acrylic surfaces", brush: "LayerOnAcrylicFillColorDefaultBrush", background: Key("LayerOnAcrylicFillColorDefaultBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
    ] },
    Example { title: "Layer on Mica Base Alt", description: "Used for fills on Tab control.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Layer On Mica Base Alt / Default", what: "Active Tab Rest, Content layer", brush: "LayerOnMicaBaseAltFillColorDefaultBrush", background: Key("LayerOnMicaBaseAltFillColorDefaultBrush"), foreground: Key("TextFillColorPrimary"), separator: true },
            Tile { name: "Layer On Mica Base Alt / Tertiary", what: "Active Tab Drag", brush: "LayerOnMicaBaseAltFillColorTertiaryBrush", background: Key("LayerOnMicaBaseAltFillColorTertiaryBrush"), foreground: Key("TextFillColorPrimary"), separator: false },
        ],
        &[
            Tile { name: "Layer On Mica Base Alt / Transparent", what: "Inactive Tab Rest", brush: "LayerOnMicaBaseAltFillColorTransparentBrush", background: Key("LayerOnMicaBaseAltFillColorTransparentBrush"), foreground: Key("TextFillColorPrimary"), separator: true },
            Tile { name: "Layer On Mica Base Alt / Secondary", what: "Inactive Tab Hover", brush: "LayerOnMicaBaseAltFillColorSecondaryBrush", background: Key("LayerOnMicaBaseAltFillColorSecondaryBrush"), foreground: Key("TextFillColorPrimary"), separator: false },
        ],
    ] },
    Example { title: "Solid Background", description: "Solid background colors to place layers, cards or controls on.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Solid Background / Base", what: "Used for the bottom most layer of an experience", brush: "SolidBackgroundFillColorBaseBrush", background: Key("SolidBackgroundFillColorBaseBrush"), foreground: Key("TextFillColorPrimary"), separator: true },
            Tile { name: "Solid Background / Base Alt", what: "Used for the bottom most layer of an experience", brush: "SolidBackgroundFillColorBaseAltBrush", background: Key("SolidBackgroundFillColorBaseAltBrush"), foreground: Key("TextFillColorPrimary"), separator: true },
            Tile { name: "Solid Background / Secondary", what: "Alternate base color for those who need a darker background color", brush: "SolidBackgroundFillColorSecondaryBrush", background: Key("SolidBackgroundFillColorSecondaryBrush"), foreground: Key("TextFillColorPrimary"), separator: true },
            Tile { name: "Solid Background / Tertiary", what: "Content layer color", brush: "SolidBackgroundFillColorTertiaryBrush", background: Key("SolidBackgroundFillColorTertiaryBrush"), foreground: Key("TextFillColorPrimary"), separator: false },
        ],
        &[
            Tile { name: "Solid Background / Quarternary", what: "Alt content layer color", brush: "SolidBackgroundFillColorQuarternaryBrush", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimary"), separator: true },
            Tile { name: "Solid Background / Quinary", what: "Used for solid default card colors", brush: "SolidBackgroundFillColorQuinaryBrush", background: Key("SolidBackgroundFillColorQuinaryBrush"), foreground: Key("TextFillColorPrimary"), separator: true },
            Tile { name: "Solid Background / Senary", what: "Used for solid default card colors", brush: "SolidBackgroundFillColorSenaryBrush", background: Key("SolidBackgroundFillColorSenaryBrush"), foreground: Key("TextFillColorPrimary"), separator: false },
        ],
    ] },
    Example { title: "Mica Background", description: "Mica background colors to place layers, cards, or controls on.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Mica Background / Base", what: "Used for the bottom most layer of an experience", brush: "", background: Key("SolidBackgroundFillColorBaseBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Mica Background / Base Alt", what: "Default tab band background color", brush: "", background: Key("SolidBackgroundFillColorBaseBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
    ] },
    Example { title: "Acrylic Background", description: "Acrylic background colors to place layers, cards, or controls on.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Acrylic Background / Base", what: "Used for the bottom most layer of an acrylic surface only when the surface will use layers", brush: "AcrylicBackgroundFillColorBaseBrush", background: Key("AcrylicBackgroundFillColorBaseBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Acrylic Background / Default", what: "Default acrylic recipe used for control flyouts and surfaces that live with in the context of an app", brush: "AcrylicBackgroundFillColorDefaultBrush", background: Key("AcrylicBackgroundFillColorDefaultBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
    ] },
    Example { title: "Accent Acrylic Background", description: "Acrylic background colors to place layers, cards, or controls on.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "Accent Acrylic Background / Base", what: "Used for the bottom most layer of an acrylic surface only when the surface will use layers", brush: "AccentAcrylicBackgroundFillColorBaseBrush", background: Key("AccentAcrylicBackgroundFillColorBaseBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "Accent Acrylic Background / Default", what: "Default acrylic recipe used for control flyouts and surfaces that live with in the context of an app", brush: "AccentAcrylicBackgroundFillColorDefaultBrush", background: Key("AccentAcrylicBackgroundFillColorDefaultBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
    ] },
];

pub(super) const SIGNAL: &[Example] = &[
    Example { title: "System", description: "Used for accent fills on controls.", background: Key("SolidBackgroundFillColorQuarternaryBrush"), foreground: Key("TextFillColorPrimaryBrush"), grids: &[
        &[
            Tile { name: "System / Success", what: "Badge", brush: "SystemFillColorSuccessBrush", background: Key("SystemFillColorSuccessBrush"), foreground: Key("TextFillColorInverseBrush"), separator: false },
            Tile { name: "System / Caution", what: "Badge", brush: "SystemFillColorCautionBrush", background: Key("SystemFillColorCautionBrush"), foreground: Key("TextFillColorInverseBrush"), separator: false },
            Tile { name: "System / Critical", what: "Badge", brush: "SystemFillColorCriticalBrush", background: Key("SystemFillColorCriticalBrush"), foreground: Key("TextFillColorInverseBrush"), separator: false },
        ],
        &[
            Tile { name: "System / Success Background", what: "Infobar Background", brush: "SystemFillColorSuccessBackgroundBrush", background: Key("SystemFillColorSuccessBackgroundBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
            Tile { name: "System / Caution Background", what: "Infobar Background", brush: "SystemFillColorCautionBackgroundBrush", background: Key("SystemFillColorCautionBackgroundBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
            Tile { name: "System / Critical Background", what: "Infobar Background", brush: "SystemFillColorCriticalBackgroundBrush", background: Key("SystemFillColorCriticalBackgroundBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
        &[
            Tile { name: "System / Attention", what: "Badge", brush: "SystemFillColorAttentionBrush", background: Key("SystemFillColorAttentionBrush"), foreground: Key("TextFillColorInverseBrush"), separator: false },
            Tile { name: "System / Neutral", what: "Badge", brush: "SystemFillColorNeutralBrush", background: Key("SystemFillColorNeutralBrush"), foreground: Key("TextFillColorInverseBrush"), separator: true },
            Tile { name: "System / Solid Neutral", what: "Neutral badges over content", brush: "SystemFillColorSolidNeutralBrush", background: Key("SystemFillColorSolidNeutralBrush"), foreground: Key("TextFillColorInverseBrush"), separator: false },
        ],
        &[
            Tile { name: "System / Attention Background", what: "Infobar Background", brush: "SystemFillColorAttentionBackgroundBrush", background: Key("SystemFillColorAttentionBackgroundBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "System / Neutral Background", what: "Infobar Background", brush: "SystemFillColorNeutralBackgroundBrush", background: Key("SystemFillColorNeutralBackgroundBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: true },
            Tile { name: "System / Solid Neutral Background", what: "Neutral badges over content", brush: "SystemFillColorSolidNeutralBackgroundBrush", background: Key("SystemFillColorSolidNeutralBackgroundBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
        &[
            Tile { name: "System / Solid Attention Background", what: "", brush: "SystemFillColorSolidAttentionBackgroundBrush", background: Key("SystemFillColorSolidAttentionBackgroundBrush"), foreground: Key("TextFillColorPrimaryBrush"), separator: false },
        ],
    ] },
];

/// The contrast themes, two rows of tiles each.
pub(super) const HIGH_CONTRAST: &[(&str, &[&[Tile]])] = &[
    ("Aquatic", &[
        &[
            Tile { name: "Window Text Color", what: "Foreground / Text color for Headings, body copy, lists, placeholder text, app and window borders, any UI that can't be interacted with", brush: "SystemColorWindowTextColor", background: Rgb(0xffffff), foreground: Rgb(0x202020), separator: false },
            Tile { name: "Highlight Text Color", what: "Foreground color for text or UI that is selected, interacted with (hover, pressed), or in progress", brush: "SystemColorHighlightTextColor", background: Rgb(0x263b50), foreground: Rgb(0x8ee3f0), separator: false },
            Tile { name: "Button Text Color", what: "Foreground color for buttons and any UI that can be interacted with", brush: "SystemColorButtonTextColor", background: Rgb(0xffffff), foreground: Rgb(0x202020), separator: false },
            Tile { name: "Hotlight Color", what: "Foreground / Text color for hyperlink text", brush: "SystemColorHotlightColor", background: Rgb(0x75e9fc), foreground: Rgb(0x202020), separator: false },
        ],
        &[
            Tile { name: "Window Color", what: "Background of pages, panes, popups, and windows", brush: "SystemColorWindowColor", background: Rgb(0x202020), foreground: Rgb(0xffffff), separator: false },
            Tile { name: "Highlight Color", what: "Background or accent color for UI that is selected, interacted with (hover, pressed), or in progress", brush: "SystemColorHighlightColor", background: Rgb(0x8ee3f0), foreground: Rgb(0x263b50), separator: false },
            Tile { name: "Button Face Color", what: "Background color for buttons and any UI that can be interacted with", brush: "SystemColorButtonFaceColor", background: Rgb(0x202020), foreground: Rgb(0xffffff), separator: false },
            Tile { name: "Gray Text Color / Disabled", what: "Foreground / Text color for Inactive (disabled) UI", brush: "SystemColorGrayTextColor", background: Rgb(0xa6a6a6), foreground: Rgb(0xffffff), separator: false },
        ],
    ]),
    ("Desert", &[
        &[
            Tile { name: "Window Text Color", what: "Foreground / Text color for Headings, body copy, lists, placeholder text, app and window borders, any UI that can't be interacted with", brush: "SystemColorWindowTextColor", background: Rgb(0x3d3d3d), foreground: Rgb(0xfffaef), separator: false },
            Tile { name: "Highlight Text Color", what: "Foreground color for text or UI that is selected, interacted with (hover, pressed), or in progress", brush: "SystemColorHighlightTextColor", background: Rgb(0xfff5e3), foreground: Rgb(0x903909), separator: false },
            Tile { name: "Button Text Color", what: "Foreground color for buttons and any UI that can be interacted with", brush: "SystemColorButtonTextColor", background: Rgb(0x202020), foreground: Rgb(0xfffaef), separator: false },
            Tile { name: "Hotlight Color", what: "Foreground / Text color for hyperlink text", brush: "SystemColorHotlightColor", background: Rgb(0x1c5e75), foreground: Rgb(0xfffaef), separator: false },
        ],
        &[
            Tile { name: "Window Color", what: "Background of pages, panes, popups, and windows", brush: "SystemColorWindowColor", background: Rgb(0xfffaef), foreground: Rgb(0x3d3d3d), separator: false },
            Tile { name: "Highlight Color", what: "Background or accent color for UI that is selected, interacted with (hover, pressed), or in progress", brush: "SystemColorHighlightColor", background: Rgb(0x903909), foreground: Rgb(0xfff5e3), separator: false },
            Tile { name: "Button Face Color", what: "Background color for buttons and any UI that can be interacted with", brush: "SystemColorButtonFaceColor", background: Rgb(0xfffaef), foreground: Rgb(0x202020), separator: false },
            Tile { name: "Gray Text Color / Disabled", what: "Foreground / Text color for Inactive (disabled) UI", brush: "SystemColorGrayTextColor", background: Rgb(0x676767), foreground: Rgb(0xfffaef), separator: false },
        ],
    ]),
    ("Dusk", &[
        &[
            Tile { name: "Window Text Color", what: "Foreground / Text color for Headings, body copy, lists, placeholder text, app and window borders, any UI that can't be interacted with", brush: "SystemColorWindowTextColor", background: Rgb(0xffffff), foreground: Rgb(0x2d3236), separator: false },
            Tile { name: "Highlight Text Color", what: "Foreground color for text or UI that is selected, interacted with (hover, pressed), or in progress", brush: "SystemColorHighlightTextColor", background: Rgb(0x212d3b), foreground: Rgb(0xabcff2), separator: false },
            Tile { name: "Button Text Color", what: "Foreground color for buttons and any UI that can be interacted with", brush: "SystemColorButtonTextColor", background: Rgb(0xb6f6f0), foreground: Rgb(0x2d3236), separator: false },
            Tile { name: "Hotlight Color", what: "Foreground / Text color for hyperlink text", brush: "SystemColorHotlightColor", background: Rgb(0x70ebde), foreground: Rgb(0x202020), separator: false },
        ],
        &[
            Tile { name: "Window Color", what: "Background of pages, panes, popups, and windows", brush: "SystemColorWindowColor", background: Rgb(0x2d3236), foreground: Rgb(0xffffff), separator: false },
            Tile { name: "Highlight Color", what: "Background or accent color for UI that is selected, interacted with (hover, pressed), or in progress", brush: "SystemColorHighlightColor", background: Rgb(0xabcff2), foreground: Rgb(0x212d3b), separator: false },
            Tile { name: "Button Face Color", what: "Background color for buttons and any UI that can be interacted with", brush: "SystemColorButtonFaceColor", background: Rgb(0x2d3236), foreground: Rgb(0xb6f6f0), separator: false },
            Tile { name: "Gray Text Color / Disabled", what: "Foreground / Text color for Inactive (disabled) UI", brush: "SystemColorGrayTextColor", background: Rgb(0xa6a6a6), foreground: Rgb(0xffffff), separator: false },
        ],
    ]),
    ("Night Sky", &[
        &[
            Tile { name: "Window Text Color", what: "Foreground / Text color for Headings, body copy, lists, placeholder text, app and window borders, any UI that can't be interacted with", brush: "SystemColorWindowTextColor", background: Rgb(0xffffff), foreground: Rgb(0x000000), separator: false },
            Tile { name: "Highlight Text Color", what: "Foreground color for text or UI that is selected, interacted with (hover, pressed), or in progress", brush: "SystemColorHighlightTextColor", background: Rgb(0x2b2b2b), foreground: Rgb(0xd6b4fd), separator: false },
            Tile { name: "Button Text Color", what: "Foreground color for buttons and any UI that can be interacted with", brush: "SystemColorButtonTextColor", background: Rgb(0xffee32), foreground: Rgb(0x000000), separator: false },
            Tile { name: "Hotlight Color", what: "Foreground / Text color for hyperlink text", brush: "SystemColorHotlightColor", background: Rgb(0x8080ff), foreground: Rgb(0xffffff), separator: false },
        ],
        &[
            Tile { name: "Window Color", what: "Background of pages, panes, popups, and windows", brush: "SystemColorWindowColor", background: Rgb(0x000000), foreground: Rgb(0xffffff), separator: false },
            Tile { name: "Highlight Color", what: "Background or accent color for UI that is selected, interacted with (hover, pressed), or in progress", brush: "SystemColorHighlightColor", background: Rgb(0xd6b4fd), foreground: Rgb(0x2b2b2b), separator: false },
            Tile { name: "Button Face Color", what: "Background color for buttons and any UI that can be interacted with", brush: "SystemColorButtonFaceColor", background: Rgb(0x000000), foreground: Rgb(0xffee32), separator: false },
            Tile { name: "Gray Text Color / Disabled", what: "Foreground / Text color for Inactive (disabled) UI", brush: "SystemColorGrayTextColor", background: Rgb(0xa6a6a6), foreground: Rgb(0x000000), separator: false },
        ],
    ]),
];
