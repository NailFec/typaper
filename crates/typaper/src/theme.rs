use gpui::{Hsla, Pixels, SharedString, WindowAppearance, px, rgb, rgba};

/// Fonts to use if installed, best first.
const TEXT_FONTS: &[&str] = &[
    "Noto Sans",
    "Inter",
    "Adwaita Sans",
    "Cantarell",
    "Ubuntu",
    "DejaVu Sans",
    "Liberation Sans",
    "Helvetica Neue",
    "Arial",
];

const MONO_FONTS: &[&str] = &[
    "JetBrains Mono",
    "Cascadia Mono",
    "Fira Code",
    "Noto Sans Mono",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Menlo",
    "Consolas",
    "monospace",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeOverride {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeOverride {
    pub fn cycle(self) -> Self {
        match self {
            Self::System => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::System,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System theme",
            Self::Light => "Light theme",
            Self::Dark => "Dark theme",
        }
    }
}

/// Font size and line height for one source line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineMetrics {
    pub font_size: Pixels,
    pub line_height: Pixels,
    pub bold: bool,
    pub monospace: bool,
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub dark: bool,
    pub override_mode: ThemeOverride,
    pub background: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub caret: Hsla,
    pub selection: Hsla,
    pub marked: Hsla,
    pub toast_bg: Hsla,
    pub toast_text: Hsla,
    pub error_bg: Hsla,
    pub error_text: Hsla,
    pub code_bg: Hsla,
    pub code_text: Hsla,
    pub inline_code_bg: Hsla,
    pub inline_code_border: Hsla,
    pub quote_bar: Hsla,
    pub quote_text: Hsla,
    pub rule: Hsla,
    pub link: Hsla,
    pub mark: Hsla,
    pub checkbox_border: Hsla,
    pub checkbox_fill: Hsla,
    pub checkbox_check: Hsla,
    pub surface: Hsla,
    pub surface_hover: Hsla,
    pub surface_active: Hsla,
    pub panel_bg: Hsla,
    pub input_bg: Hsla,
    pub border: Hsla,
    pub border_strong: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_text: Hsla,
    pub danger: Hsla,
    pub success: Hsla,
    pub warning: Hsla,
    pub overlay_scrim: Hsla,
    pub match_bg: Hsla,
    pub match_active_bg: Hsla,
    pub replace_preview_bg: Hsla,
    pub replace_preview_text: Hsla,
    pub table_header_bg: Hsla,
    pub table_stripe_bg: Hsla,
    #[allow(dead_code)]
    pub font_family: SharedString,
    pub mono_family: SharedString,
    pub font_size: Pixels,
    pub line_height: Pixels,
    #[allow(dead_code)]
    pub column_width: Pixels,
    #[allow(dead_code)]
    pub padding_x: Pixels,
    #[allow(dead_code)]
    pub padding_y: Pixels,
}

struct Palette {
    background: Hsla,
    text: Hsla,
    muted: Hsla,
    caret: Hsla,
    selection: Hsla,
    marked: Hsla,
    toast_bg: Hsla,
    toast_text: Hsla,
    error_bg: Hsla,
    error_text: Hsla,
    code_bg: Hsla,
    code_text: Hsla,
    inline_code_bg: Hsla,
    inline_code_border: Hsla,
    quote_bar: Hsla,
    quote_text: Hsla,
    rule: Hsla,
    link: Hsla,
    mark: Hsla,
    checkbox_border: Hsla,
    checkbox_fill: Hsla,
    checkbox_check: Hsla,
    surface: Hsla,
    surface_hover: Hsla,
    surface_active: Hsla,
    panel_bg: Hsla,
    input_bg: Hsla,
    border: Hsla,
    border_strong: Hsla,
    accent: Hsla,
    accent_hover: Hsla,
    accent_text: Hsla,
    danger: Hsla,
    success: Hsla,
    warning: Hsla,
    overlay_scrim: Hsla,
    match_bg: Hsla,
    match_active_bg: Hsla,
    replace_preview_bg: Hsla,
    replace_preview_text: Hsla,
    table_header_bg: Hsla,
    table_stripe_bg: Hsla,
}

fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            background: rgb(0x1e1f22).into(),
            text: rgb(0xdcdcdc).into(),
            muted: rgb(0x8b8f94).into(),
            caret: rgb(0x58a6ff).into(),
            selection: rgba(0x58a6ff4d).into(),
            marked: rgb(0x58a6ff).into(),
            toast_bg: rgb(0xe6e6e6).into(),
            toast_text: rgb(0x1e1f22).into(),
            error_bg: rgb(0xf85149).into(),
            error_text: rgb(0xffffff).into(),
            code_bg: rgb(0x282a2e).into(),
            code_text: rgb(0xd0d7de).into(),
            inline_code_bg: rgb(0x32363e).into(),
            inline_code_border: rgba(0xf0f6fc1a).into(),
            quote_bar: rgb(0x484f58).into(),
            quote_text: rgb(0xa6acb4).into(),
            rule: rgb(0x3d444d).into(),
            link: rgb(0x58a6ff).into(),
            mark: rgb(0x6e7681).into(),
            checkbox_border: rgb(0x6e7681).into(),
            checkbox_fill: rgb(0x58a6ff).into(),
            checkbox_check: rgb(0x1e1f22).into(),
            surface: rgb(0x25272b).into(),
            surface_hover: rgb(0x2f3238).into(),
            surface_active: rgb(0x383c44).into(),
            panel_bg: rgb(0x26282d).into(),
            input_bg: rgb(0x1a1b1e).into(),
            border: rgb(0x363a42).into(),
            border_strong: rgb(0x4c525e).into(),
            accent: rgb(0x58a6ff).into(),
            accent_hover: rgb(0x79b8ff).into(),
            accent_text: rgb(0x0d1117).into(),
            danger: rgb(0xf85149).into(),
            success: rgb(0x3fb950).into(),
            warning: rgb(0xd29922).into(),
            overlay_scrim: rgba(0x00000080).into(),
            match_bg: rgba(0xd2992248).into(),
            match_active_bg: rgba(0xf0883e88).into(),
            replace_preview_bg: rgba(0x3fb95033).into(),
            replace_preview_text: rgb(0x56d364).into(),
            table_header_bg: rgb(0x272a30).into(),
            table_stripe_bg: rgb(0x222428).into(),
        }
    } else {
        Palette {
            background: rgb(0xffffff).into(),
            text: rgb(0x1f2328).into(),
            muted: rgb(0x8c959f).into(),
            caret: rgb(0x0969da).into(),
            selection: rgba(0x0969da40).into(),
            marked: rgb(0x0969da).into(),
            toast_bg: rgb(0x1f2328).into(),
            toast_text: rgb(0xffffff).into(),
            error_bg: rgb(0xcf222e).into(),
            error_text: rgb(0xffffff).into(),
            code_bg: rgb(0xf3f4f6).into(),
            code_text: rgb(0x24292f).into(),
            inline_code_bg: rgb(0xeaeef2).into(),
            inline_code_border: rgba(0x1f232818).into(),
            quote_bar: rgb(0xd0d7de).into(),
            quote_text: rgb(0x57606a).into(),
            rule: rgb(0xd8dee4).into(),
            link: rgb(0x0969da).into(),
            mark: rgb(0x8c959f).into(),
            checkbox_border: rgb(0x8c959f).into(),
            checkbox_fill: rgb(0x0969da).into(),
            checkbox_check: rgb(0xffffff).into(),
            surface: rgb(0xf6f8fa).into(),
            surface_hover: rgb(0xebeef2).into(),
            surface_active: rgb(0xdfe4ea).into(),
            panel_bg: rgb(0xffffff).into(),
            input_bg: rgb(0xffffff).into(),
            border: rgb(0xd8dee4).into(),
            border_strong: rgb(0xb8c2cc).into(),
            accent: rgb(0x0969da).into(),
            accent_hover: rgb(0x0550ae).into(),
            accent_text: rgb(0xffffff).into(),
            danger: rgb(0xcf222e).into(),
            success: rgb(0x1a7f37).into(),
            warning: rgb(0x9a6700).into(),
            overlay_scrim: rgba(0x1f232852).into(),
            match_bg: rgba(0xf8e3a199).into(),
            match_active_bg: rgba(0xfb8f4488).into(),
            replace_preview_bg: rgba(0x2da44e2b).into(),
            replace_preview_text: rgb(0x116329).into(),
            table_header_bg: rgb(0xf6f8fa).into(),
            table_stripe_bg: rgb(0xfafbfc).into(),
        }
    }
}

/// `TYPAPER_THEME=light|dark` overrides the system appearance at startup.
fn env_override() -> ThemeOverride {
    match std::env::var("TYPAPER_THEME").ok().as_deref() {
        Some("light") => ThemeOverride::Light,
        Some("dark") => ThemeOverride::Dark,
        _ => ThemeOverride::System,
    }
}

fn is_dark(appearance: WindowAppearance) -> bool {
    matches!(appearance, WindowAppearance::Dark | WindowAppearance::VibrantDark)
}

impl Theme {
    pub fn for_window(appearance: WindowAppearance, fonts: &[String]) -> Self {
        let override_mode = env_override();
        let dark = match override_mode {
            ThemeOverride::Light => false,
            ThemeOverride::Dark => true,
            ThemeOverride::System => is_dark(appearance),
        };
        let colors = palette(dark);
        Self {
            dark,
            override_mode,
            background: colors.background,
            text: colors.text,
            muted: colors.muted,
            caret: colors.caret,
            selection: colors.selection,
            marked: colors.marked,
            toast_bg: colors.toast_bg,
            toast_text: colors.toast_text,
            error_bg: colors.error_bg,
            error_text: colors.error_text,
            code_bg: colors.code_bg,
            code_text: colors.code_text,
            inline_code_bg: colors.inline_code_bg,
            inline_code_border: colors.inline_code_border,
            quote_bar: colors.quote_bar,
            quote_text: colors.quote_text,
            rule: colors.rule,
            link: colors.link,
            mark: colors.mark,
            checkbox_border: colors.checkbox_border,
            checkbox_fill: colors.checkbox_fill,
            checkbox_check: colors.checkbox_check,
            surface: colors.surface,
            surface_hover: colors.surface_hover,
            surface_active: colors.surface_active,
            panel_bg: colors.panel_bg,
            input_bg: colors.input_bg,
            border: colors.border,
            border_strong: colors.border_strong,
            accent: colors.accent,
            accent_hover: colors.accent_hover,
            accent_text: colors.accent_text,
            danger: colors.danger,
            success: colors.success,
            warning: colors.warning,
            overlay_scrim: colors.overlay_scrim,
            match_bg: colors.match_bg,
            match_active_bg: colors.match_active_bg,
            replace_preview_bg: colors.replace_preview_bg,
            replace_preview_text: colors.replace_preview_text,
            table_header_bg: colors.table_header_bg,
            table_stripe_bg: colors.table_stripe_bg,
            font_family: pick(fonts, TEXT_FONTS, "Noto Sans"),
            mono_family: pick(fonts, MONO_FONTS, "DejaVu Sans Mono"),
            font_size: px(14.),
            line_height: px(22.),
            column_width: px(800.),
            padding_x: px(12.),
            padding_y: px(8.),
        }
    }

    pub fn set_appearance(&mut self, appearance: WindowAppearance) {
        let dark = match self.override_mode {
            ThemeOverride::Light => false,
            ThemeOverride::Dark => true,
            ThemeOverride::System => is_dark(appearance),
        };
        self.apply_dark(dark);
    }

    pub fn set_override(&mut self, mode: ThemeOverride, system: WindowAppearance) {
        self.override_mode = mode;
        self.set_appearance(system);
    }

    fn apply_dark(&mut self, dark: bool) {
        let colors = palette(dark);
        self.dark = dark;
        self.background = colors.background;
        self.text = colors.text;
        self.muted = colors.muted;
        self.caret = colors.caret;
        self.selection = colors.selection;
        self.marked = colors.marked;
        self.toast_bg = colors.toast_bg;
        self.toast_text = colors.toast_text;
        self.error_bg = colors.error_bg;
        self.error_text = colors.error_text;
        self.code_bg = colors.code_bg;
        self.code_text = colors.code_text;
        self.inline_code_bg = colors.inline_code_bg;
        self.inline_code_border = colors.inline_code_border;
        self.quote_bar = colors.quote_bar;
        self.quote_text = colors.quote_text;
        self.rule = colors.rule;
        self.link = colors.link;
        self.mark = colors.mark;
        self.checkbox_border = colors.checkbox_border;
        self.checkbox_fill = colors.checkbox_fill;
        self.checkbox_check = colors.checkbox_check;
        self.surface = colors.surface;
        self.surface_hover = colors.surface_hover;
        self.surface_active = colors.surface_active;
        self.panel_bg = colors.panel_bg;
        self.input_bg = colors.input_bg;
        self.border = colors.border;
        self.border_strong = colors.border_strong;
        self.accent = colors.accent;
        self.accent_hover = colors.accent_hover;
        self.accent_text = colors.accent_text;
        self.danger = colors.danger;
        self.success = colors.success;
        self.warning = colors.warning;
        self.overlay_scrim = colors.overlay_scrim;
        self.match_bg = colors.match_bg;
        self.match_active_bg = colors.match_active_bg;
        self.replace_preview_bg = colors.replace_preview_bg;
        self.replace_preview_text = colors.replace_preview_text;
        self.table_header_bg = colors.table_header_bg;
        self.table_stripe_bg = colors.table_stripe_bg;
    }

    pub fn line_metrics(&self) -> LineMetrics {
        LineMetrics { font_size: self.font_size, line_height: self.line_height, bold: false, monospace: true }
    }
}

fn pick(available: &[String], preferred: &[&str], fallback: &str) -> SharedString {
    for name in preferred {
        if available.iter().any(|candidate| candidate.eq_ignore_ascii_case(name)) {
            return SharedString::from(*name);
        }
    }
    SharedString::from(fallback)
}
