use seedline_core::ThemeMode;

/// Normalized linear/sRGB float color matching Direct2D's `D2D1_COLOR_F`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn from_hex(hex: u32) -> Self {
        let r = ((hex >> 16) & 0xFF) as f32 / 255.0;
        let g = ((hex >> 8) & 0xFF) as f32 / 255.0;
        let b = (hex & 0xFF) as f32 / 255.0;
        Self { r, g, b, a: 1.0 }
    }

    pub const fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }

    pub const fn transparent() -> Self {
        Self {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }
    }

    pub fn relative_luminance(self) -> f32 {
        0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b
    }

    #[cfg(windows)]
    pub const fn to_d2d(self) -> windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
        windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
            r: self.r,
            g: self.g,
            b: self.b,
            a: self.a,
        }
    }
}

/// Complete Nahida-inspired flat ACG palette calibrated directly from `DESIGN.md`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThemePalette {
    pub mode: ThemeMode,
    pub display_name: &'static str,
    pub bg: Rgba,
    pub surface: Rgba,
    pub surface_2: Rgba,
    pub surface_hover: Rgba,
    pub border: Rgba,
    pub border_strong: Rgba,
    pub text: Rgba,
    pub text_muted: Rgba,
    pub text_subtle: Rgba,
    pub primary: Rgba,
    pub primary_soft: Rgba,
    pub moss: Rgba,
    pub jade: Rgba,
    pub gold: Rgba,
    pub gold_deep: Rgba,
    pub gold_soft: Rgba,
    pub fix: Rgba,
    pub fix_soft: Rgba,
    pub push: Rgba,
    pub push_soft: Rgba,
}

impl ThemePalette {
    /// Light Theme — 白草净善 (Default Day)
    pub const LIGHT: Self = Self {
        mode: ThemeMode::Light,
        display_name: "白草净善",
        bg: Rgba::from_hex(0xF3F6EC),
        surface: Rgba::from_hex(0xFCFDF8),
        surface_2: Rgba::from_hex(0xEFF4E6),
        surface_hover: Rgba::from_hex(0xE3ECD4),
        border: Rgba::from_hex(0xCBD8B8),
        border_strong: Rgba::from_hex(0x9CB482),
        text: Rgba::from_hex(0x1F3B24),
        text_muted: Rgba::from_hex(0x526B4D),
        text_subtle: Rgba::from_hex(0x78906D),
        primary: Rgba::from_hex(0x5FA838),
        primary_soft: Rgba::from_hex(0xE5F2D9),
        moss: Rgba::from_hex(0x799E5F),
        jade: Rgba::from_hex(0x68A889),
        gold: Rgba::from_hex(0xC4AE6A),
        gold_deep: Rgba::from_hex(0x9F8542),
        gold_soft: Rgba::from_hex(0xF7F1DF),
        fix: Rgba::from_hex(0xC96A50),
        fix_soft: Rgba::from_hex(0xFBE9E3),
        push: Rgba::from_hex(0x5E7BA8),
        push_soft: Rgba::from_hex(0xE6EDF7),
    };

    /// Dark Theme — 幽林夜梦 (Default Night)
    pub const DARK: Self = Self {
        mode: ThemeMode::Dark,
        display_name: "幽林夜梦",
        bg: Rgba::from_hex(0x0D1510),
        surface: Rgba::from_hex(0x142018),
        surface_2: Rgba::from_hex(0x1A291F),
        surface_hover: Rgba::from_hex(0x213427),
        border: Rgba::from_hex(0x2C4332),
        border_strong: Rgba::from_hex(0x46694E),
        text: Rgba::from_hex(0xECF2E3),
        text_muted: Rgba::from_hex(0xA9BF9F),
        text_subtle: Rgba::from_hex(0x748F6D),
        primary: Rgba::from_hex(0x7EC857),
        primary_soft: Rgba::from_hex(0x213B22),
        moss: Rgba::from_hex(0x6E9158),
        jade: Rgba::from_hex(0x78BFA0),
        gold: Rgba::from_hex(0xD6C285),
        gold_deep: Rgba::from_hex(0xB8A05E),
        gold_soft: Rgba::from_hex(0x2C2719),
        fix: Rgba::from_hex(0xE0876D),
        fix_soft: Rgba::from_hex(0x35201B),
        push: Rgba::from_hex(0x8AA9DB),
        push_soft: Rgba::from_hex(0x1E2839),
    };

    pub const fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self::LIGHT,
            ThemeMode::Dark => Self::DARK,
        }
    }

    pub const fn toggled_mode(mode: ThemeMode) -> ThemeMode {
        match mode {
            ThemeMode::Light => ThemeMode::Dark,
            ThemeMode::Dark => ThemeMode::Light,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_conversion_matches_design_tokens() {
        let light = ThemePalette::for_mode(ThemeMode::Light);
        assert_eq!(light.display_name, "白草净善");
        assert!((light.surface.r - 252.0 / 255.0).abs() < 1e-4);
        assert!((light.surface.g - 253.0 / 255.0).abs() < 1e-4);
        assert!((light.surface.b - 248.0 / 255.0).abs() < 1e-4);
        assert!((light.gold.r - 196.0 / 255.0).abs() < 1e-4);
        assert!((light.gold.g - 174.0 / 255.0).abs() < 1e-4);
        assert!((light.gold.b - 106.0 / 255.0).abs() < 1e-4);

        let dark = ThemePalette::for_mode(ThemeMode::Dark);
        assert_eq!(dark.display_name, "幽林夜梦");
        assert!((dark.bg.r - 13.0 / 255.0).abs() < 1e-4);
        assert!((dark.bg.g - 21.0 / 255.0).abs() < 1e-4);
        assert!((dark.bg.b - 16.0 / 255.0).abs() < 1e-4);
    }

    #[test]
    fn light_and_dark_themes_maintain_clear_text_surface_contrast() {
        let light = ThemePalette::LIGHT;
        assert!(light.surface.relative_luminance() > 0.9);
        assert!(light.text.relative_luminance() < 0.25);

        let dark = ThemePalette::DARK;
        assert!(dark.surface.relative_luminance() < 0.15);
        assert!(dark.text.relative_luminance() > 0.85);
    }

    #[test]
    fn theme_toggle_flips_between_light_and_dark() {
        assert_eq!(ThemePalette::toggled_mode(ThemeMode::Light), ThemeMode::Dark);
        assert_eq!(ThemePalette::toggled_mode(ThemeMode::Dark), ThemeMode::Light);
    }
}
