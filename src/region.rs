//! Which part of a monitor is shared, and where things go around it. Pure geometry: nothing here knows about Windows.

/// In physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    Left,
    Center,
    Right,
}

/// A dragged region smaller than this is most likely a slip of the hand.
const SMALLEST: (i32, i32) = (160, 90);

/// Zones that differ by less than this look the same, as on a 1366 x 768 monitor.
const SAME_ZONE: i32 = 16;

impl Region {
    /// The largest 16:9 region that fits in `bounds`, on the side `zone` says.
    pub fn widescreen(bounds: Region, zone: Zone) -> Region {
        // Video encoders want even sizes.
        let even = |length: i32| length & !1;
        let width = even(bounds.width.min(bounds.height * 16 / 9));
        let height = even(bounds.height.min(bounds.width * 9 / 16));
        let spare = bounds.width - width;
        let offset = match zone {
            Zone::Left => 0,
            Zone::Center => spare / 2,
            Zone::Right => spare,
        };
        Region {
            x: bounds.x + offset,
            y: bounds.y + (bounds.height - height) / 2,
            width,
            height,
        }
    }

    /// The zones worth offering, from left to right: only one when all of them are the same.
    pub fn zones(bounds: Region) -> Vec<Region> {
        let [left, center, right] =
            [Zone::Left, Zone::Center, Zone::Right].map(|zone| Region::widescreen(bounds, zone));
        if right.x - left.x < SAME_ZONE {
            vec![center]
        } else {
            vec![left, center, right]
        }
    }

    /// What a drag between two points covers, kept inside `bounds`, in even sizes. `widescreen` keeps it 16:9.
    pub fn dragged(bounds: Region, from: (i32, i32), to: (i32, i32), widescreen: bool) -> Region {
        let inside = |(x, y): (i32, i32)| {
            (
                x.clamp(bounds.x, bounds.right() - 1),
                y.clamp(bounds.y, bounds.bottom() - 1),
            )
        };
        let (from, to) = (inside(from), inside(to));
        let (leftward, upward) = (to.0 < from.0, to.1 < from.1);
        // The pixels at both ends are part of it, so a drag can cover the whole monitor.
        let mut width = (to.0 - from.0).abs() + 1;
        let mut height = (to.1 - from.1).abs() + 1;
        if widescreen {
            let room_x = if leftward {
                from.0 + 1 - bounds.x
            } else {
                bounds.right() - from.0
            };
            let room_y = if upward {
                from.1 + 1 - bounds.y
            } else {
                bounds.bottom() - from.1
            };
            width = width.max(height * 16 / 9).min(room_x).min(room_y * 16 / 9);
        }
        width &= !1;
        if widescreen {
            height = width * 9 / 16;
        }
        height &= !1;
        Region {
            x: if leftward { from.0 + 1 - width } else { from.0 },
            y: if upward { from.1 + 1 - height } else { from.1 },
            width,
            height,
        }
    }

    /// Moved by an offset, without leaving `bounds`.
    pub fn moved(self, bounds: Region, (x, y): (i32, i32)) -> Region {
        Region {
            x: (self.x + x).min(bounds.right() - self.width).max(bounds.x),
            y: (self.y + y)
                .min(bounds.bottom() - self.height)
                .max(bounds.y),
            ..self
        }
    }

    pub fn is_shareable(self) -> bool {
        self.width >= SMALLEST.0 && self.height >= SMALLEST.1
    }

    /// Where something of that size goes next to this region: at its right if it fits in `monitor`, else at its
    /// left, else inside by the right edge. Vertically centered.
    pub fn beside(self, monitor: Region, width: i32, height: i32, gap: i32) -> Region {
        let right = self.right() + gap;
        let left = self.x - gap - width;
        let x = if right + width <= monitor.right() {
            right
        } else if left >= monitor.x {
            left
        } else {
            self.right() - gap - width
        };
        let y = (self.y + (self.height - height) / 2)
            .min(monitor.bottom() - height)
            .max(monitor.y);
        Region {
            x,
            y,
            width,
            height,
        }
    }

    /// Four strips just inside the sides: top, bottom, left and right.
    pub fn edges(self, thickness: i32) -> [Region; 4] {
        let strip = |x, y, width, height| Region {
            x,
            y,
            width,
            height,
        };
        let between = self.height - 2 * thickness;
        [
            strip(self.x, self.y, self.width, thickness),
            strip(self.x, self.bottom() - thickness, self.width, thickness),
            strip(self.x, self.y + thickness, thickness, between),
            strip(
                self.right() - thickness,
                self.y + thickness,
                thickness,
                between,
            ),
        ]
    }

    pub fn contains(self, (x, y): (i32, i32)) -> bool {
        (self.x..self.right()).contains(&x) && (self.y..self.bottom()).contains(&y)
    }

    pub fn right(self) -> i32 {
        self.x + self.width
    }

    pub fn bottom(self) -> i32 {
        self.y + self.height
    }

    /// The same region, measured from the corner of `origin`.
    pub fn relative_to(self, origin: Region) -> Region {
        Region {
            x: self.x - origin.x,
            y: self.y - origin.y,
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(x: i32, y: i32, width: i32, height: i32) -> Region {
        Region {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn splits_a_32_9_monitor_in_exact_16_9_zones() {
        let bounds = region(0, 0, 5120, 1440);
        for (zone, x) in [(Zone::Left, 0), (Zone::Center, 1280), (Zone::Right, 2560)] {
            assert_eq!(
                Region::widescreen(bounds, zone),
                region(x, 0, 2560, 1440),
                "{zone:?}"
            );
        }
    }

    #[test]
    fn fills_a_16_9_monitor_in_every_zone() {
        let bounds = region(-1920, 200, 1920, 1080);
        for zone in [Zone::Left, Zone::Center, Zone::Right] {
            assert_eq!(Region::widescreen(bounds, zone), bounds, "{zone:?}");
        }
    }

    #[test]
    fn centers_vertically_on_a_taller_monitor_and_keeps_even_sizes() {
        assert_eq!(
            Region::widescreen(region(0, 0, 1080, 1920), Zone::Left),
            region(0, 657, 1080, 606)
        );
    }

    #[test]
    fn measures_from_the_corner_of_a_monitor_left_of_the_main_one() {
        assert_eq!(
            region(-1000, 300, 640, 360).relative_to(region(-1920, 200, 1920, 1080)),
            region(920, 100, 640, 360)
        );
    }

    #[test]
    fn offers_three_zones_on_an_ultrawide_and_one_on_a_16_9() {
        assert_eq!(Region::zones(region(0, 0, 5120, 1440)).len(), 3);
        let full = region(0, 0, 1920, 1080);
        assert_eq!(Region::zones(full), [full]);
        assert_eq!(Region::zones(region(0, 0, 1366, 768)).len(), 1);
    }

    #[test]
    fn drags_in_every_direction_to_the_same_region() {
        let bounds = region(0, 0, 5120, 1440);
        let expected = region(100, 200, 1920, 1080);
        for (from, to) in [
            ((100, 200), (2019, 1279)),
            ((2019, 1279), (100, 200)),
            ((2019, 200), (100, 1279)),
            ((100, 1279), (2019, 200)),
        ] {
            assert_eq!(
                Region::dragged(bounds, from, to, false),
                expected,
                "{from:?} {to:?}"
            );
        }
    }

    #[test]
    fn clamps_a_drag_to_the_monitor_and_keeps_even_sizes() {
        let bounds = region(-1920, 200, 1920, 1080);
        assert_eq!(
            Region::dragged(bounds, (-1920, 200), (4000, 4000), false),
            bounds
        );
        assert_eq!(
            Region::dragged(bounds, (-1, 1279), (-4000, -4000), false),
            bounds
        );
        assert_eq!(
            Region::dragged(bounds, (-1000, 300), (-800, 400), false),
            region(-1000, 300, 200, 100)
        );
        assert_eq!(
            Region::dragged(bounds, (-1000, 300), (-1200, 200), false),
            region(-1199, 201, 200, 100)
        );
    }

    #[test]
    fn keeps_16_9_when_asked_without_leaving_the_monitor() {
        let bounds = region(0, 0, 5120, 1440);
        assert_eq!(
            Region::dragged(bounds, (0, 0), (1919, 10), true),
            region(0, 0, 1920, 1080)
        );
        assert_eq!(
            Region::dragged(bounds, (0, 0), (5000, 10), true),
            region(0, 0, 2560, 1440)
        );
        assert_eq!(
            Region::dragged(bounds, (5119, 1439), (5000, 360), true),
            region(3200, 360, 1920, 1080)
        );
    }

    #[test]
    fn ignores_tiny_drags() {
        let bounds = region(0, 0, 1920, 1080);
        assert!(!Region::dragged(bounds, (5, 5), (5, 5), false).is_shareable());
        assert!(!Region::dragged(bounds, (0, 0), (500, 80), false).is_shareable());
        assert!(Region::dragged(bounds, (0, 0), (159, 89), false).is_shareable());
        assert!(!region(0, 0, 158, 90).is_shareable());
        assert!(!region(0, 0, 160, 88).is_shareable());
    }

    #[test]
    fn moves_without_leaving_the_monitor() {
        let bounds = region(-1920, 200, 1920, 1080);
        let zone = region(-1000, 400, 640, 360);
        for (by, expected) in [
            ((0, 0), (-1000, 400)),
            ((-30, 50), (-1030, 450)),
            ((5000, 5000), (-640, 920)),
            ((-5000, -5000), (-1920, 200)),
        ] {
            assert_eq!(
                zone.moved(bounds, by),
                region(expected.0, expected.1, 640, 360),
                "{by:?}"
            );
        }
        assert_eq!(bounds.moved(bounds, (10, -10)), bounds);
    }

    #[test]
    fn places_things_right_then_left_then_inside() {
        let monitor = region(0, 0, 5120, 1440);
        let place = |shared: Region| shared.beside(monitor, 48, 132, 8);
        assert_eq!(
            place(region(1280, 0, 2560, 1440)),
            region(3848, 654, 48, 132)
        );
        assert_eq!(
            place(region(2560, 0, 2560, 1440)),
            region(2504, 654, 48, 132)
        );
        assert_eq!(place(monitor), region(5064, 654, 48, 132));
        let left_of_main = region(-1920, 200, 1920, 1080);
        assert_eq!(
            region(-1920, 200, 640, 360).beside(left_of_main, 48, 132, 8),
            region(-1272, 314, 48, 132)
        );
        // Never above or below the monitor.
        assert_eq!(place(region(0, 0, 200, 90)).y, 0);
    }

    #[test]
    fn draws_the_border_inside_the_region() {
        assert_eq!(
            region(10, 20, 100, 50).edges(3),
            [
                region(10, 20, 100, 3),
                region(10, 67, 100, 3),
                region(10, 23, 3, 44),
                region(107, 23, 3, 44),
            ]
        );
    }
}
