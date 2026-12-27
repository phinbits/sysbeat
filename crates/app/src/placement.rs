/// `[x, y, width, height]` in physical desktop pixels.
pub type ScreenRect = [i32; 4];

/// Top-left corner of a popup of `size` beside `anchor`: centred on it, below it when it sits in
/// the top half of `display` and above it otherwise, and always inside `display`.
pub fn popup_origin(
    anchor: ScreenRect,
    display: ScreenRect,
    size: [i32; 2],
    gap: i32,
) -> (i32, i32) {
    let [ax, ay, aw, ah] = anchor;
    let [dx, dy, dw, dh] = display;
    let [w, h] = size;
    let below = ay + ah / 2 < dy + dh / 2;
    let x = ax + aw / 2 - w / 2;
    let y = if below { ay + ah + gap } else { ay - gap - h };
    (
        clamp(x, dx + gap, dx + dw - gap - w),
        clamp(y, dy + gap, dy + dh - gap - h),
    )
}

pub fn contains(display: ScreenRect, anchor: ScreenRect) -> bool {
    let (x, y) = (anchor[0] + anchor[2] / 2, anchor[1] + anchor[3] / 2);
    let [dx, dy, dw, dh] = display;
    (dx..dx + dw).contains(&x) && (dy..dy + dh).contains(&y)
}

/// Like `Ord::clamp`, but a popup larger than the display pins to `min` instead of panicking.
fn clamp(value: i32, min: i32, max: i32) -> i32 {
    value.min(max).max(min)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISPLAY: ScreenRect = [0, 0, 1920, 1080];

    #[test]
    fn opens_below_a_menu_bar_item() {
        assert_eq!(
            popup_origin([1000, 0, 80, 24], DISPLAY, [300, 200], 6),
            (890, 30)
        );
    }

    #[test]
    fn opens_above_a_bottom_taskbar_and_stays_on_screen() {
        assert_eq!(
            popup_origin([1850, 1040, 60, 40], DISPLAY, [300, 200], 6),
            (1614, 834)
        );
    }

    #[test]
    fn follows_a_display_left_of_the_primary_one() {
        let left = [-1280, 0, 1280, 720];
        let anchor = [-100, 0, 80, 24];
        assert!(contains(left, anchor) && !contains(DISPLAY, anchor));
        assert_eq!(popup_origin(anchor, left, [300, 200], 6), (-306, 30));
    }
}
