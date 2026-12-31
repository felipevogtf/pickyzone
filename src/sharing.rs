//! One zone being shared: the window, and the thread that keeps it up to date.

use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::core::Result;
use windows::Win32::Foundation::HWND;

use crate::capture::Duplication;
use crate::gpu::Gpu;
use crate::mirror::{self, Mirror, Screen};
use crate::monitor::Monitor;
use crate::region::Region;

/// Calls rarely send more than 30 frames per second.
const FRAME_INTERVAL: Duration = Duration::from_millis(33);

/// How long it may take to notice a command when nothing moves on the screen.
const PATIENCE: Duration = Duration::from_millis(100);

/// Stops when dropped, and frees the graphics card.
pub struct Sharing {
    mirror: Mirror,
    monitor: Monitor,
    region: Region,
    paused: bool,
    /// While its zone is being moved.
    held: bool,
    /// `None` only while stopping: closing it is what tells the thread to finish.
    commands: Option<Sender<Command>>,
    worker: Option<JoinHandle<()>>,
}

enum Command {
    Show(Monitor, Region),
    /// To a region of the same size and monitor, while nothing is captured.
    Move(Region),
    Pause,
    Resume,
}

impl Sharing {
    /// `owner` gets `mirror::ENDED` if the window is closed or something fails.
    pub fn start(owner: HWND, monitor: Monitor, region: Region) -> Result<Self> {
        let mirror = Mirror::open(owner, region)?;
        let (commands, received) = mpsc::channel();
        // Handles are pointers, which Rust does not send to other threads.
        let (owner, window) = (owner.0 as isize, mirror.window().0 as isize);
        let worker = thread::spawn(move || {
            let window = HWND(window as _);
            if let Err(error) = work(window, &received) {
                eprintln!("the sharing stopped: {error}");
                mirror::notify_end(HWND(owner as _), true);
            }
        });
        let sharing = Self {
            mirror,
            monitor,
            region,
            paused: false,
            held: false,
            commands: Some(commands),
            worker: Some(worker),
        };
        sharing.send(Command::Show(monitor, region));
        Ok(sharing)
    }

    /// Changes the zone in the same window, so the call goes on. It also ends the pause.
    pub fn show(&mut self, monitor: Monitor, region: Region) -> Result<()> {
        self.mirror.fit(region)?;
        self.monitor = monitor;
        self.region = region;
        self.paused = false;
        self.send(Command::Show(monitor, region));
        Ok(())
    }

    /// While paused, the others keep seeing the last picture.
    pub fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        if !self.held {
            self.send(if self.paused {
                Command::Pause
            } else {
                Command::Resume
            });
        }
    }

    /// The others keep seeing the last picture until `release`, so what the zone crosses on its way is not shown.
    pub fn hold(&mut self) {
        self.held = true;
        self.send(Command::Pause);
    }

    /// Goes on in `region`, which has the size and the monitor of the current one. A pause stays.
    pub fn release(&mut self, region: Region) {
        self.held = false;
        self.region = region;
        self.send(Command::Move(region));
        if !self.paused {
            self.send(Command::Resume);
        }
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    pub fn window(&self) -> HWND {
        self.mirror.window()
    }

    pub fn monitor(&self) -> Monitor {
        self.monitor
    }

    pub fn region(&self) -> Region {
        self.region
    }

    /// Keeps the window away from every monitor after they change. False if the shared one did, and it is over.
    pub fn stay_outside(&self) -> Result<bool> {
        if !self.monitor.is_current() {
            return Ok(false);
        }
        self.mirror.fit(self.region)?;
        Ok(true)
    }

    fn send(&self, command: Command) {
        if let Some(commands) = &self.commands {
            // It fails when the thread has already ended, and `ENDED` is on its way.
            let _ = commands.send(command);
        }
    }
}

impl Drop for Sharing {
    fn drop(&mut self) {
        self.commands = None;
        if self
            .worker
            .take()
            .is_some_and(|worker| worker.join().is_err())
        {
            eprintln!("the sharing thread panicked");
        }
    }
}

struct Picture {
    gpu: Gpu,
    screen: Screen,
    monitor: Monitor,
    region: Region,
    /// `None` while paused, so nothing is captured.
    capture: Option<Duplication>,
}

impl Picture {
    fn open(window: HWND, monitor: Monitor, region: Region) -> Result<Self> {
        let gpu = Gpu::for_monitor(monitor.handle)?;
        Ok(Self {
            screen: Screen::new(&gpu, window, region)?,
            capture: Some(Duplication::new(gpu.clone(), monitor.bounds, region)?),
            gpu,
            monitor,
            region,
        })
    }

    fn resume(&mut self) -> Result<()> {
        self.capture = Some(Duplication::new(
            self.gpu.clone(),
            self.monitor.bounds,
            self.region,
        )?);
        Ok(())
    }

    /// A window accepts a new screen only when the card has let go of the previous one.
    fn close(self) {
        let gpu = self.gpu;
        drop((self.capture, self.screen));
        gpu.flush();
    }
}

fn work(window: HWND, commands: &Receiver<Command>) -> Result<()> {
    let mut picture: Option<Picture> = None;
    loop {
        let sharing = picture
            .as_mut()
            .and_then(|picture| Some((picture.capture.as_mut()?, &picture.screen)));
        let command = match sharing {
            // Nothing to copy: sleep until there is.
            None => match commands.recv() {
                Ok(command) => command,
                Err(_) => return Ok(()),
            },
            Some((capture, screen)) => {
                let start = Instant::now();
                let changed = capture.copy_next(screen.buffer(), PATIENCE)?;
                // Asked before showing it: what was copied after pausing must not be seen.
                match commands.try_recv() {
                    Ok(command) => command,
                    Err(TryRecvError::Disconnected) => return Ok(()),
                    Err(TryRecvError::Empty) => {
                        if changed {
                            screen.show()?;
                        }
                        // Whatever changes meanwhile comes together in the next frame.
                        thread::sleep(FRAME_INTERVAL.saturating_sub(start.elapsed()));
                        continue;
                    }
                }
            }
        };
        match command {
            Command::Show(monitor, region) => {
                if let Some(previous) = picture.take() {
                    previous.close();
                }
                picture = Some(Picture::open(window, monitor, region)?);
            }
            Command::Move(region) => {
                if let Some(picture) = &mut picture {
                    picture.region = region;
                }
            }
            Command::Pause => {
                if let Some(picture) = &mut picture {
                    picture.capture = None;
                }
            }
            Command::Resume => {
                if let Some(picture) = &mut picture {
                    picture.resume()?;
                }
            }
        }
    }
}
