//! RGBA theme colors.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    /// 0 is fully transparent and 255 is opaque.
    pub a: u8,
}

impl Color {
    pub const OPAQUE: u8 = 255;

    pub fn parse(raw: &str) -> Result<Self, String> {
        let raw = raw.trim();
        let hex = raw
            .strip_prefix('#')
            .ok_or_else(|| format!("color {raw:?} must start with #"))?;
        let (r, g, b, a) = match hex.len() {
            3 => {
                let mut chars = hex.chars();
                let parse = |c: Option<char>| {
                    let c = c?;
                    u8::from_str_radix(&format!("{c}{c}"), 16).ok()
                };
                (
                    parse(chars.next()).ok_or_else(|| format!("invalid color {raw:?}"))?,
                    parse(chars.next()).ok_or_else(|| format!("invalid color {raw:?}"))?,
                    parse(chars.next()).ok_or_else(|| format!("invalid color {raw:?}"))?,
                    Self::OPAQUE,
                )
            }
            6 => (
                u8::from_str_radix(&hex[0..2], 16).map_err(|_| format!("invalid color {raw:?}"))?,
                u8::from_str_radix(&hex[2..4], 16).map_err(|_| format!("invalid color {raw:?}"))?,
                u8::from_str_radix(&hex[4..6], 16).map_err(|_| format!("invalid color {raw:?}"))?,
                Self::OPAQUE,
            ),
            8 => (
                u8::from_str_radix(&hex[0..2], 16).map_err(|_| format!("invalid color {raw:?}"))?,
                u8::from_str_radix(&hex[2..4], 16).map_err(|_| format!("invalid color {raw:?}"))?,
                u8::from_str_radix(&hex[4..6], 16).map_err(|_| format!("invalid color {raw:?}"))?,
                u8::from_str_radix(&hex[6..8], 16).map_err(|_| format!("invalid color {raw:?}"))?,
            ),
            _ => return Err(format!("color {raw:?} must be #rgb, #rrggbb, or #rrggbbaa")),
        };
        Ok(Self { r, g, b, a })
    }

    pub fn rgb_color(r: u8, g: u8, b: u8) -> Self {
        Self {
            r,
            g,
            b,
            a: Self::OPAQUE,
        }
    }

    pub fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// Six digits when opaque, eight when translucent.
    pub fn hex(self) -> String {
        if self.a == Self::OPAQUE {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
        }
    }

    pub fn rgb(self) -> (f64, f64, f64) {
        (
            f64::from(self.r) / 255.0,
            f64::from(self.g) / 255.0,
            f64::from(self.b) / 255.0,
        )
    }

    pub fn rgba(self) -> (f64, f64, f64, f64) {
        let (r, g, b) = self.rgb();
        (r, g, b, f64::from(self.a) / 255.0)
    }

    pub fn css(self) -> String {
        let (r, g, b, a) = self.rgba();
        format!(
            "rgba({}, {}, {}, {:.3})",
            (r * 255.0).round() as u8,
            (g * 255.0).round() as u8,
            (b * 255.0).round() as u8,
            a
        )
    }

    /// Blends towards black, keeping the alpha channel.
    pub fn shade(self, amount: f64) -> Self {
        let keep = 1.0 - amount.clamp(0.0, 1.0);
        let channel = |value: u8| (f64::from(value) * keep).round() as u8;
        Self {
            r: channel(self.r),
            g: channel(self.g),
            b: channel(self.b),
            a: self.a,
        }
    }

    /// Blends the RGB channels towards another color, keeping this color's
    /// alpha channel. An amount of zero returns this color and one returns the
    /// other color's RGB channels.
    pub fn mix(self, other: Self, amount: f64) -> Self {
        let amount = amount.clamp(0.0, 1.0);
        let channel = |from: u8, to: u8| {
            (f64::from(from) * (1.0 - amount) + f64::from(to) * amount).round() as u8
        };
        Self {
            r: channel(self.r, other.r),
            g: channel(self.g, other.g),
            b: channel(self.b, other.b),
            a: self.a,
        }
    }

    pub fn luminance(self) -> f64 {
        let channel = |value: u8| {
            let value = f64::from(value) / 255.0;
            if value <= 0.039_28 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b)
    }

    pub fn contrast(self, other: Self) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mix_blends_rgb_and_preserves_alpha() {
        let from = Color {
            r: 10,
            g: 20,
            b: 30,
            a: 40,
        };
        let to = Color::rgb_color(110, 120, 130);
        assert_eq!(from.mix(to, 0.0), from);
        assert_eq!(
            from.mix(to, 1.0),
            Color {
                r: 110,
                g: 120,
                b: 130,
                a: 40,
            }
        );
        assert_eq!(
            from.mix(to, 0.5),
            Color {
                r: 60,
                g: 70,
                b: 80,
                a: 40,
            }
        );
        assert_eq!(from.mix(to, -1.0), from);
        assert_eq!(from.mix(to, 2.0).r, 110);
    }
}
