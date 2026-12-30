//! Keeps the shared window up to date.

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use windows::core::Result;

use crate::capture::Source;
use crate::mirror::Screen;

/// Calls rarely send more than 30 frames per second.
pub const FRAME_INTERVAL: Duration = Duration::from_millis(33);

/// How long it may take to notice `stop` when nothing moves on the screen.
const PATIENCE: Duration = Duration::from_millis(250);

/// Copies until `stop`, and returns how many frames were shown.
pub fn run(source: &mut impl Source, screen: &Screen, stop: &AtomicBool) -> Result<u64> {
    let mut shown = 0;
    while !stop.load(Ordering::Relaxed) {
        let start = Instant::now();
        if source.copy_next(screen.buffer(), PATIENCE)? {
            screen.show()?;
            shown += 1;
        }
        // Whatever changes meanwhile comes together in the next frame.
        thread::sleep(FRAME_INTERVAL.saturating_sub(start.elapsed()));
    }
    Ok(shown)
}
