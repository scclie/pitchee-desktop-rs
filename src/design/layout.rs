//! callsite-scoped dp values with exact source locations in the token fixture

// ui/theme/PitcheeTheme.kt PitcheeShapes and PitcheeShapeTokens
pub const EXTRA_SMALL_RADIUS_DP: i16 = 4;
pub const SMALL_RADIUS_DP: i16 = 8;
pub const MEDIUM_RADIUS_DP: i16 = 12;
pub const CARD_RADIUS_DP: i16 = 16;
pub const LARGE_RADIUS_DP: i16 = CARD_RADIUS_DP;
pub const EXTRA_LARGE_RADIUS_DP: i16 = 28;
pub const PLAYER_COLLAPSED_RADIUS_DP: i16 = 26;
pub const PLAYER_EXPANDED_RADIUS_DP: i16 = CARD_RADIUS_DP;

pub const SHAPES_DP: [(&str, i16); 8] = [
    ("extraSmall", EXTRA_SMALL_RADIUS_DP),
    ("small", SMALL_RADIUS_DP),
    ("medium", MEDIUM_RADIUS_DP),
    ("large", LARGE_RADIUS_DP),
    ("extraLarge", EXTRA_LARGE_RADIUS_DP),
    ("CardRadius", CARD_RADIUS_DP),
    ("PlayerCollapsedRadius", PLAYER_COLLAPSED_RADIUS_DP),
    ("PlayerExpandedRadius", PLAYER_EXPANDED_RADIUS_DP),
];

// ui/PitcheeApp.kt shell and ScreenColumn
pub const MAX_CONTENT_WIDTH_DP: i16 = 1040;
pub const NAVIGATION_RAIL_MIN_WIDTH_DP: i16 = 600;
pub const NAVIGATION_BAR_TONAL_ELEVATION_DP: i16 = 0;
pub const SCREEN_COLUMN_HORIZONTAL_PADDING_DP: i16 = 20;
pub const SCREEN_COLUMN_VERTICAL_PADDING_DP: i16 = 24;

// ui/common/ScreenTitle.kt TitleIconButton and ScreenTitle
pub const TITLE_ICON_BUTTON_SIZE_DP: i16 = 48;
pub const TITLE_ICON_BUTTON_PADDING_DP: i16 = 7;
pub const TITLE_SUBTITLE_START_WITH_BACK_DP: i16 = 60;
pub const TITLE_SUBTITLE_START_WITHOUT_BACK_DP: i16 = 0;
pub const TITLE_HAN_OFFSET_Y_DP: i16 = -1;
pub const TITLE_DEFAULT_OFFSET_Y_DP: i16 = 0;
pub const TITLE_BACK_GAP_DP: i16 = 12;
pub const TITLE_TRAILING_GAP_DP: i16 = 12;
pub const TITLE_SUBTITLE_TOP_PADDING_DP: i16 = 2;

// feature/piano/PianoKeysScreen.kt grid and PianoNoteButton
pub const PIANO_GRID_MIN_CELL_WIDTH_DP: i16 = 132;
pub const PIANO_GRID_HORIZONTAL_PADDING_DP: i16 = 20;
pub const PIANO_GRID_VERTICAL_PADDING_DP: i16 = 24;
pub const PIANO_GRID_HORIZONTAL_GAP_DP: i16 = 12;
pub const PIANO_GRID_VERTICAL_GAP_DP: i16 = 12;
pub const PIANO_TITLE_SPACER_HEIGHT_DP: i16 = 8;
pub const PIANO_KEY_HEIGHT_DP: i16 = 88;
pub const PIANO_KEY_HORIZONTAL_PADDING_DP: i16 = 16;
pub const PIANO_KEY_VERTICAL_PADDING_DP: i16 = 14;
pub const PIANO_KEY_LABEL_GAP_DP: i16 = 5;

pub const LAYOUT_DP: [(&str, i16); 24] = [
    ("max_content_width", MAX_CONTENT_WIDTH_DP),
    ("navigation_rail_min_width", NAVIGATION_RAIL_MIN_WIDTH_DP),
    (
        "navigation_bar_tonal_elevation",
        NAVIGATION_BAR_TONAL_ELEVATION_DP,
    ),
    (
        "screen_column_horizontal_padding",
        SCREEN_COLUMN_HORIZONTAL_PADDING_DP,
    ),
    (
        "screen_column_vertical_padding",
        SCREEN_COLUMN_VERTICAL_PADDING_DP,
    ),
    ("title_icon_button_size", TITLE_ICON_BUTTON_SIZE_DP),
    ("title_icon_button_padding", TITLE_ICON_BUTTON_PADDING_DP),
    (
        "title_subtitle_start_with_back",
        TITLE_SUBTITLE_START_WITH_BACK_DP,
    ),
    (
        "title_subtitle_start_without_back",
        TITLE_SUBTITLE_START_WITHOUT_BACK_DP,
    ),
    ("title_han_offset_y", TITLE_HAN_OFFSET_Y_DP),
    ("title_default_offset_y", TITLE_DEFAULT_OFFSET_Y_DP),
    ("title_back_gap", TITLE_BACK_GAP_DP),
    ("title_trailing_gap", TITLE_TRAILING_GAP_DP),
    ("title_subtitle_top_padding", TITLE_SUBTITLE_TOP_PADDING_DP),
    ("piano_grid_min_cell_width", PIANO_GRID_MIN_CELL_WIDTH_DP),
    (
        "piano_grid_horizontal_padding",
        PIANO_GRID_HORIZONTAL_PADDING_DP,
    ),
    (
        "piano_grid_vertical_padding",
        PIANO_GRID_VERTICAL_PADDING_DP,
    ),
    ("piano_grid_horizontal_gap", PIANO_GRID_HORIZONTAL_GAP_DP),
    ("piano_grid_vertical_gap", PIANO_GRID_VERTICAL_GAP_DP),
    ("piano_title_spacer_height", PIANO_TITLE_SPACER_HEIGHT_DP),
    ("piano_key_height", PIANO_KEY_HEIGHT_DP),
    (
        "piano_key_horizontal_padding",
        PIANO_KEY_HORIZONTAL_PADDING_DP,
    ),
    ("piano_key_vertical_padding", PIANO_KEY_VERTICAL_PADDING_DP),
    ("piano_key_label_gap", PIANO_KEY_LABEL_GAP_DP),
];
