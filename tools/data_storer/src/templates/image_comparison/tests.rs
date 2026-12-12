use super::compare::difference;
use super::*;

const BACKGROUND: [u8; 4] = [249, 249, 255, 255];
const INK: [u8; 4] = [25, 28, 32, 255];

fn canvas() -> RgbaImage {
    RgbaImage::from_pixel(120, 60, BACKGROUND)
}

fn line(image: &mut RgbaImage, y: u32, from: u32, to: u32, color: [u8; 4]) {
    for x in from..to {
        image.put_pixel(x, y, color);
    }
}

fn kept(before: &RgbaImage, after: &RgbaImage) -> (u64, u64) {
    difference(before, after, DEFAULT_TOLERANCE)
        .map_or((0, 0), |difference| (difference.pixels, difference.compensated.pixels))
}

#[test]
fn a_line_one_pixel_thicker_is_compensated() {
    let mut before = canvas();
    line(&mut before, 20, 10, 110, INK);
    let mut after = before.clone();
    line(&mut after, 21, 10, 110, INK);
    let (raw, compensated) = kept(&before, &after);
    assert_eq!(raw, 100);
    assert_eq!(compensated, 0);
}

#[test]
fn a_line_30_pixels_shorter_is_kept() {
    let mut before = canvas();
    line(&mut before, 20, 10, 110, INK);
    let mut after = canvas();
    line(&mut after, 20, 10, 80, INK);
    let (raw, compensated) = kept(&before, &after);
    assert_eq!(raw, 30);
    assert!(compensated >= 29, "{compensated}");
}

#[test]
fn a_changed_background_color_is_kept() {
    let before = canvas();
    let after = RgbaImage::from_pixel(120, 60, [229, 229, 240, 255]);
    let (raw, compensated) = kept(&before, &after);
    assert_eq!(raw, 120 * 60);
    assert_eq!(compensated, raw);
}

#[test]
fn lone_pixels_are_noise() {
    let before = canvas();
    let mut after = canvas();
    after.put_pixel(30, 30, INK);
    after.put_pixel(31, 31, INK);
    after.put_pixel(90, 10, INK);
    let (raw, compensated) = kept(&before, &after);
    assert_eq!(raw, 3);
    assert_eq!(compensated, 0);
}
