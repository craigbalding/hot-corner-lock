#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    fn intersects(self, other: Self) -> bool {
        self.left < other.right
            && other.left < self.right
            && self.top < other.bottom
            && other.top < self.bottom
    }
}

#[derive(Clone, Copy)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

pub fn activation_area(
    monitor: Rect,
    neighbors: impl IntoIterator<Item = Rect>,
    corner: Corner,
    pixels: i32,
) -> Option<Rect> {
    let Rect {
        left,
        top,
        right,
        bottom,
    } = monitor;
    if pixels <= 0 || left >= right || top >= bottom {
        return None;
    }
    let at_left = matches!(corner, Corner::TopLeft | Corner::BottomLeft);
    let at_top = matches!(corner, Corner::TopLeft | Corner::TopRight);
    let (left, right) = if at_left {
        (left, left.saturating_add(pixels).min(right))
    } else {
        (right.saturating_sub(pixels).max(left), right)
    };
    let (top, bottom) = if at_top {
        (top, top.saturating_add(pixels).min(bottom))
    } else {
        (bottom.saturating_sub(pixels).max(top), bottom)
    };
    let area = Rect {
        left,
        top,
        right,
        bottom,
    };
    // Extend one pixel across both outward edges, including the diagonal.
    let crossing = Rect {
        left: left.saturating_sub(i32::from(at_left)),
        right: right.saturating_add(i32::from(!at_left)),
        top: top.saturating_sub(i32::from(at_top)),
        bottom: bottom.saturating_add(i32::from(!at_top)),
    };
    (!neighbors
        .into_iter()
        .any(|other| crossing.intersects(other)))
    .then_some(area)
}

use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Detector {
    armed: bool,
    entered: Option<Instant>,
    previous: Option<Instant>,
}

impl Detector {
    pub fn sample(&mut self, now: Instant, inside: Option<bool>, dwell: Duration) -> bool {
        if inside.is_none()
            || self.previous.is_some_and(|last| {
                now.saturating_duration_since(last) > Duration::from_millis(250)
            })
        {
            *self = Self::default();
        }
        self.previous = Some(now);
        match inside {
            None => false,
            Some(false) => {
                self.armed = true;
                self.entered = None;
                false
            }
            Some(true) if self.armed => {
                let entered = *self.entered.get_or_insert(now);
                if now.saturating_duration_since(entered) < dwell {
                    return false;
                }
                self.armed = false;
                self.entered = None;
                true
            }
            Some(true) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn corners_on_negative_monitor() {
        let monitor = rect(-1920, -1080, 0, 0);
        for (corner, expected) in [
            (Corner::TopLeft, rect(-1920, -1080, -1917, -1077)),
            (Corner::TopRight, rect(-3, -1080, 0, -1077)),
            (Corner::BottomLeft, rect(-1920, -3, -1917, 0)),
            (Corner::BottomRight, rect(-3, -3, 0, 0)),
        ] {
            let area = activation_area(monitor, [], corner, 3).unwrap();
            assert_eq!(area, expected);
            assert!(area.contains(area.right - 1, area.bottom - 1));
            assert!(!area.contains(area.right, area.top));
            assert!(!area.contains(area.left, area.bottom));
        }
    }

    #[test]
    fn shared_corner_is_disabled() {
        let monitor = rect(0, 0, 100, 100);
        for neighbor in [
            rect(100, 2, 200, 102),
            rect(20, -100, 120, 0),
            rect(100, -100, 200, 0),
            monitor,
        ] {
            assert_eq!(
                activation_area(monitor, [neighbor], Corner::TopRight, 3),
                None
            );
        }
        assert!(activation_area(monitor, [rect(100, 3, 200, 103)], Corner::TopRight, 3).is_some());
        assert_eq!(
            activation_area(monitor, [], Corner::BottomRight, 200),
            Some(monitor)
        );
    }

    #[test]
    fn dwell_resets_and_fires_once_until_exit() {
        let mut detector = Detector::default();
        let start = Instant::now();
        let mut sample = |ms, inside| {
            detector.sample(
                start + Duration::from_millis(ms),
                inside,
                Duration::from_millis(500),
            )
        };
        for (ms, inside) in [
            (0, true),
            (50, false),
            (100, true),
            (200, false),
            (250, true),
            (450, true),
            (650, true),
            (749, true),
        ] {
            assert!(!sample(ms, Some(inside)));
        }
        assert!(sample(750, Some(true)));
        assert!(!sample(900, Some(true)));
        assert!(!sample(950, None));
        assert!(!sample(1000, Some(true)));
        assert!(!sample(1050, Some(false)));
        assert!(!sample(1100, Some(true)));
        assert!(!sample(1351, Some(true)));
        assert!(!sample(1551, Some(true)));
    }
}
