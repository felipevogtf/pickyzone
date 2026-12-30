//! Which part of a monitor is shared. Pure geometry: nothing here knows about Windows.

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
}
