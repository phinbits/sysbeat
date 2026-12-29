use rune::ResizeAnchor;
use sysbeat_core::ScreenRect;

/// Where a popup goes.
pub struct Spot {
    /// Top left, in the pixels of its display.
    pub origin: (i32, i32),
    /// Pixels per point there.
    pub scale: f64,
    /// The edge nearest what was clicked, which stays put when the content grows.
    pub edge: ResizeAnchor,
}

impl Spot {
    /// Beside `anchor`, for a popup of `size` points.
    pub fn beside(anchor: ScreenRect, size: (f32, f32)) -> Option<Self> {
        let display = display_at(anchor)?;
        let area = if cfg!(target_os = "macos") {
            bounds(&display)
        } else {
            // A tall popup must not reach over the taskbar.
            let ((x, y), (width, height)) = display.work_area();
            [x, y, width as i32, height as i32]
        };
        Some(Self::within(area, anchor, (size, display.scale)))
    }

    fn within(area: ScreenRect, anchor: ScreenRect, (size, scale): ((f32, f32), f64)) -> Self {
        const GAP: f64 = 6.0;
        let px = |points: f64| (points * scale).round() as i32;
        let size = [px(size.0.into()), px(size.1.into())];
        Self {
            origin: popup_origin(anchor, area, size, px(GAP)),
            scale,
            edge: edge(opens_below(anchor, area)),
        }
    }

    /// In the corner where its icon would be, for a popup of `size` points.
    pub fn in_corner(size: (f32, f32)) -> Option<Self> {
        let (origin, scale) = corner(size)?;
        Some(Self {
            origin,
            scale,
            edge: edge(false),
        })
    }
}

/// On macOS always the top, as under the menu bar.
fn edge(below: bool) -> ResizeAnchor {
    if below || cfg!(target_os = "macos") {
        ResizeAnchor::Top
    } else {
        ResizeAnchor::Bottom
    }
}

/// Top-left corner of a popup of `size` beside `anchor`: centred on it, below it when it sits in
/// the top half of `display` and above it otherwise, and always inside `display`.
fn popup_origin(anchor: ScreenRect, display: ScreenRect, size: [i32; 2], gap: i32) -> (i32, i32) {
    let [ax, ay, aw, ah] = anchor;
    let [dx, dy, dw, dh] = display;
    let [w, h] = size;
    let below = opens_below(anchor, display);
    let x = ax + aw / 2 - w / 2;
    let y = if below { ay + ah + gap } else { ay - gap - h };
    (
        clamp(x, dx + gap, dx + dw - gap - w),
        clamp(y, dy + gap, dy + dh - gap - h),
    )
}

fn opens_below([_, ay, _, ah]: ScreenRect, [_, dy, _, dh]: ScreenRect) -> bool {
    ay + ah / 2 < dy + dh / 2
}

/// Where a popup of `size` points goes that nothing was clicked for: the corner of the primary
/// display where its icon would be.
fn corner(size: (f32, f32)) -> Option<((i32, i32), f64)> {
    const MARGIN: f64 = 12.0;
    let displays = rune::displays();
    let display = displays.iter().find(|d| d.primary).or(displays.first())?;
    let px = |points: f64| (points * display.scale).round() as i32;
    let ((x, y), (width, height)) = display.work_area();
    let right = x + width as i32 - px(MARGIN) - px(size.0.into());
    let bottom = y + height as i32 - px(MARGIN) - px(size.1.into());
    let top = if cfg!(target_os = "macos") {
        y + px(MARGIN)
    } else {
        bottom
    };
    Some(((right, top), display.scale))
}

/// The top left of the widget and its display's scale: where it was left if that is still on a
/// display, or else the corner.
pub fn widget_origin(saved: Option<(i32, i32)>, size: (f32, f32)) -> Option<((i32, i32), f64)> {
    let saved = saved.and_then(|(x, y)| {
        // Its middle must be, so that enough of it is.
        let [width, height] = [size.0, size.1].map(|points| points as i32);
        let display = display_at([x, y, width, height])?;
        let px = |points: f32| (f64::from(points) * display.scale).round() as i32;
        let origin = inside(bounds(&display), [x, y, px(size.0), px(size.1)]);
        Some((origin, display.scale))
    });
    saved.or_else(|| corner(size))
}

/// Where `rect` goes so that all of it is on `display`.
fn inside(display: ScreenRect, [x, y, width, height]: ScreenRect) -> (i32, i32) {
    let [dx, dy, dw, dh] = display;
    (
        clamp(x, dx, dx + dw - width),
        clamp(y, dy, dy + dh - height),
    )
}

fn contains(display: ScreenRect, anchor: ScreenRect) -> bool {
    let (x, y) = (anchor[0] + anchor[2] / 2, anchor[1] + anchor[3] / 2);
    let [dx, dy, dw, dh] = display;
    (dx..dx + dw).contains(&x) && (dy..dy + dh).contains(&y)
}

/// Like `Ord::clamp`, but a popup larger than the display pins to `min` instead of panicking.
fn clamp(value: i32, min: i32, max: i32) -> i32 {
    value.min(max).max(min)
}

/// The display `anchor` is on. macOS counts the pixels of each display in its own scale, so two
/// displays can both have it. Then it is on the one with the pointer, which has just clicked there.
pub fn display_at(anchor: ScreenRect) -> Option<rune::Display> {
    let mut displays = rune::displays();
    displays.retain(|display| contains(bounds(display), anchor));
    let pointed = (displays.len() > 1)
        .then(|| displays.iter().position(has_pointer))
        .flatten();
    (!displays.is_empty()).then(|| displays.swap_remove(pointed.unwrap_or(0)))
}

fn bounds(display: &rune::Display) -> ScreenRect {
    let ((x, y), (width, height)) = (display.position, display.size);
    [x, y, width as i32, height as i32]
}

fn has_pointer(display: &rune::Display) -> bool {
    let at = sysbeat_taskbar::pointer(display.scale);
    at.is_some_and(|(x, y)| contains(bounds(display), [x, y, 0, 0]))
}

/// Puts a popup of `size` points in its place.
pub fn place<S: 'static>(
    (window, tx): (&rune::AppHandle<S>, &mut rune::Tx),
    spot: &Spot,
    size: (f32, f32),
) {
    tx.set_resize_anchor(spot.edge);
    if !cfg!(target_os = "macos") {
        // The window still has the height of the page it last showed. Told only where to go, it
        // would then fit the new page from its bottom edge, and end up elsewhere.
        let points = |pixels: i32| (f64::from(pixels) / spot.scale) as f32;
        let (x, y) = spot.origin;
        tx.set_window_frame([points(x), points(y), size.0, size.1]);
    }
    move_to(window, spot.origin, spot.scale);
}

/// Moves a window to a place in the pixels of a display with `scale`.
pub fn move_to<S: 'static>(window: &rune::AppHandle<S>, (x, y): (i32, i32), scale: f64) {
    if cfg!(target_os = "macos") {
        // Points mean the same on all displays, and pixels don't.
        window.set_logical_position((f64::from(x) / scale, f64::from(y) / scale));
    } else {
        window.set_position((x, y));
    }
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
    #[cfg(not(target_os = "macos"))]
    fn grows_away_from_the_taskbar() {
        let popup = ((300.0, 200.0), 1.5);
        let spot = Spot::within([0, 60, 1920, 1020], [1000, 0, 80, 60], popup);
        assert_eq!((spot.origin, spot.edge), ((815, 69), ResizeAnchor::Top));
        let spot = Spot::within([0, 0, 1920, 1020], [1000, 1020, 80, 60], popup);
        assert_eq!((spot.origin, spot.edge), ((815, 711), ResizeAnchor::Bottom));
    }

    #[test]
    fn a_widget_that_grew_stays_on_its_display() {
        assert_eq!(inside(DISPLAY, [1800, 40, 200, 30]), (1720, 40));
        assert_eq!(inside(DISPLAY, [300, 40, 200, 30]), (300, 40));
    }

    #[test]
    fn follows_a_display_left_of_the_primary_one() {
        let left = [-1280, 0, 1280, 720];
        let anchor = [-100, 0, 80, 24];
        assert!(contains(left, anchor) && !contains(DISPLAY, anchor));
        assert_eq!(popup_origin(anchor, left, [300, 200], 6), (-306, 30));
    }
}
