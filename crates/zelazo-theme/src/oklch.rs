//! Colors in `OKLab` and OKLCH (Björn Ottosson's perceptual space, as CSS `oklch()`): a lightness step looks the same
//! size for every hue, so shades derived from one seed keep its character.

use crate::Color;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Lab {
    l: f32,
    a: f32,
    b: f32,
}

fn to_linear(channel: u8) -> f32 {
    let value = f32::from(channel) / 255.0;
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn from_linear(value: f32) -> u8 {
    let encoded = if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    };
    (encoded.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn lab_of(color: Color) -> Lab {
    let (r, g, b) = (to_linear(color.r), to_linear(color.g), to_linear(color.b));
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    Lab {
        l: 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        a: 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        b: 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    }
}

/// Linear sRGB of a Lab color, which may lie outside 0 to 1.
fn linear_of(lab: Lab) -> [f32; 3] {
    let l = (lab.l + 0.396_337_78 * lab.a + 0.215_803_76 * lab.b).powi(3);
    let m = (lab.l - 0.105_561_346 * lab.a - 0.063_854_17 * lab.b).powi(3);
    let s = (lab.l - 0.089_484_18 * lab.a - 1.291_485_5 * lab.b).powi(3);
    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
}

fn in_gamut(linear: [f32; 3]) -> bool {
    linear.iter().all(|channel| (-0.000_1..=1.000_1).contains(channel))
}

/// The color of `lab` with `alpha`; a color outside sRGB loses chroma, never lightness or hue, until it fits.
fn color_of(lab: Lab, alpha: u8) -> Color {
    let mut fitted = lab;
    if !in_gamut(linear_of(lab)) {
        let (mut low, mut high) = (0.0_f32, 1.0_f32);
        for _ in 0..16 {
            let middle = f32::midpoint(low, high);
            let candidate = Lab {
                a: lab.a * middle,
                b: lab.b * middle,
                ..lab
            };
            if in_gamut(linear_of(candidate)) {
                low = middle;
                fitted = candidate;
            } else {
                high = middle;
            }
        }
        if low == 0.0 {
            fitted = Lab { a: 0.0, b: 0.0, ..lab };
        }
    }
    let [r, g, b] = linear_of(fitted);
    Color::rgba(from_linear(r), from_linear(g), from_linear(b), alpha)
}

/// The OKLCH lightness of a color, 0 for black to 1 for white.
pub(crate) fn lightness(color: Color) -> f32 {
    lab_of(color).l
}

/// `color` with its OKLCH lightness moved by `amount` (positive lighter, negative darker), hue and chroma kept.
pub(crate) fn lighter(color: Color, amount: f32) -> Color {
    let lab = lab_of(color);
    color_of(
        Lab {
            l: (lab.l + amount).clamp(0.0, 1.0),
            ..lab
        },
        color.a,
    )
}

/// `share` (0 to 1) of the way from `from` to `to` in `OKLab`, alpha too.
pub(crate) fn mix(from: Color, to: Color, share: f32) -> Color {
    let (a, b) = (lab_of(from), lab_of(to));
    let along = |x: f32, y: f32| x + (y - x) * share;
    let alpha = along(f32::from(from.a), f32::from(to.a)).round().clamp(0.0, 255.0) as u8;
    color_of(
        Lab {
            l: along(a.l, b.l),
            a: along(a.a, b.a),
            b: along(a.b, b.b),
        },
        alpha,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Color, b: Color) -> bool {
        [(a.r, b.r), (a.g, b.g), (a.b, b.b)]
            .iter()
            .all(|(x, y)| x.abs_diff(*y) <= 1)
    }

    #[test]
    fn colors_go_to_oklab_and_back() {
        for hex in [
            "#000000", "#ffffff", "#4f8cff", "#ef5350", "#00e5ff", "#252932", "#808080",
        ] {
            let color = Color::parse(hex).unwrap();
            assert!(close(color_of(lab_of(color), 255), color), "{hex}");
        }
        assert!((lightness(Color::parse("#ffffff").unwrap()) - 1.0).abs() < 1e-3);
        assert!(lightness(Color::parse("#000000").unwrap()).abs() < 1e-3);
        assert!((lightness(Color::parse("#4f8cff").unwrap()) - 0.657).abs() < 1e-3);
    }

    #[test]
    fn a_lighter_color_keeps_its_hue_and_stays_in_srgb() {
        let accent = Color::parse("#4f8cff").unwrap();
        let up = lighter(accent, 0.05);
        assert!((lightness(up) - lightness(accent) - 0.05).abs() < 0.01, "{up}");
        assert!(up.b > up.r && up.b > up.g, "still blue: {up}");
        let white = lighter(Color::parse("#00e5ff").unwrap(), 0.5);
        assert_eq!(white, Color::rgb(255, 255, 255));
        assert_eq!(lighter(Color::rgba(10, 20, 30, 77), 0.1).a, 77);
    }

    #[test]
    fn mixing_goes_part_of_the_way() {
        let (black, white) = (Color::rgb(0, 0, 0), Color::rgb(255, 255, 255));
        assert_eq!(mix(black, white, 0.0), black);
        assert_eq!(mix(black, white, 1.0), white);
        assert!((lightness(mix(black, white, 0.5)) - 0.5).abs() < 0.01);
        assert_eq!(mix(Color::rgba(0, 0, 0, 0), black, 0.5).a, 128);
    }
}
