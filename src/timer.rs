//! Frame counter from the Cirno-Labs/th06 `timer.h` translation.
//!
//! `Timer` counts frames. While the game runs slower than full speed, frames
//! advance in fractions and `sub_frame` carries the part of a frame that has
//! not been counted yet. The previous Gensokyo-style `ZunTimer` name remains
//! as an alias while the rest of the rewrite is migrated module by module.

use std::sync::OnceLock;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Timer {
    pub previous: i32,
    pub sub_frame: f32,
    pub current: i32,
}

/// Compatibility alias used by modules not yet migrated to the Cirno-style
/// `Timer` name.
pub type ZunTimer = Timer;

const _: () = assert!(std::mem::size_of::<Timer>() == 0xc);

/// The C++ calls `g_Supervisor.TickTimer`; the supervisor installs its ticker
/// here during initialization. Before that, a simple one-tick-per-call
/// implementation keeps standalone use predictable.
static TICK_TIMER: OnceLock<fn(&mut i32, &mut f32)> = OnceLock::new();
static INCREMENT_TIMER: OnceLock<fn(&mut Timer, i32)> = OnceLock::new();
static DECREMENT_TIMER: OnceLock<fn(&mut Timer, i32)> = OnceLock::new();

pub fn set_tick_timer(f: fn(&mut i32, &mut f32)) {
    let _ = TICK_TIMER.set(f);
}

pub fn set_timer_increment_hook(f: fn(&mut Timer, i32)) {
    let _ = INCREMENT_TIMER.set(f);
}

pub fn set_timer_decrement_hook(f: fn(&mut Timer, i32)) {
    let _ = DECREMENT_TIMER.set(f);
}

fn default_tick_timer(current: &mut i32, sub_frame: &mut f32) {
    *current += 1;
    *sub_frame = 0.0;
}

impl Timer {
    /// A zeroed timer, matching `ZERO_MEMORY` on a C++ struct containing one.
    pub const ZERO: Self = Self {
        previous: 0,
        sub_frame: 0.0,
        current: 0,
    };

    #[must_use]
    pub fn new() -> Self {
        let mut this = Self {
            previous: 0,
            sub_frame: 0.0,
            current: 0,
        };
        this.initialize();
        this
    }

    /// `Timer::Initialize` — starts counting from 0.
    pub fn initialize(&mut self) {
        self.previous = -1;
        self.sub_frame = 0.0;
        self.current = 0;
    }

    /// `Timer::Add` — advances by `frames` frames, or by the matching
    /// fraction while the game runs slow.
    pub fn add(&mut self, frames: i32) {
        if let Some(hook) = INCREMENT_TIMER.get() {
            hook(self, frames);
        } else {
            self.previous = self.current;
            self.current = self.current.wrapping_add(frames);
        }
    }

    /// `Timer::Sub` — goes back by `frames` frames, like `add`.
    pub fn sub(&mut self, frames: i32) {
        if let Some(hook) = DECREMENT_TIMER.get() {
            hook(self, frames);
        } else {
            self.previous = self.current;
            self.current = self.current.wrapping_sub(frames);
        }
    }

    /// `Timer::Tick` — advances one frame through the supervisor's ticker.
    pub fn tick(&mut self) -> i32 {
        self.previous = self.current;
        let ticker = TICK_TIMER.get().copied().unwrap_or(default_tick_timer);
        ticker(&mut self.current, &mut self.sub_frame);
        self.current
    }

    /// `Timer::NextTick` — the out-of-line tick used by the Gui file.
    pub fn next_tick(&mut self) -> i32 {
        self.tick()
    }

    /// `Timer::Set` — sets the count, clears the fraction and leaves the
    /// previous count at -999.
    pub fn set(&mut self, frames: i32) {
        self.current = frames;
        self.sub_frame = 0.0;
        self.previous = -999;
    }

    /// `Timer::HasTicked` — whether the count changed since the last tick/set.
    #[must_use]
    pub fn has_ticked(&self) -> bool {
        self.current != self.previous
    }

    /// `Timer::AsFloat` — count including the fractional part.
    #[must_use]
    pub fn as_float(&self) -> f32 {
        self.current as f32 + self.sub_frame
    }

    /// `Timer::AsFrames` — count without the fractional part.
    #[must_use]
    pub const fn as_frames(&self) -> i32 {
        self.current
    }

    // Gensokyo-era method names kept as aliases while modules are migrated.
    pub fn increment(&mut self, value: i32) {
        self.add(value);
    }

    pub fn decrement(&mut self, value: i32) {
        self.sub(value);
    }

    pub fn set_current(&mut self, value: i32) {
        self.set(value);
    }

    #[must_use]
    pub fn value_f32(&self) -> f32 {
        self.as_float()
    }
}

impl Default for Timer {
    fn default() -> Self {
        Self::new()
    }
}

impl PartialEq<i32> for Timer {
    fn eq(&self, other: &i32) -> bool {
        self.current == *other
    }
}
impl PartialOrd<i32> for Timer {
    fn partial_cmp(&self, other: &i32) -> Option<std::cmp::Ordering> {
        self.current.partial_cmp(other)
    }
}
impl std::ops::Rem<i32> for Timer {
    type Output = i32;
    fn rem(self, divisor: i32) -> i32 {
        self.current % divisor
    }
}
impl std::ops::AddAssign<i32> for Timer {
    fn add_assign(&mut self, value: i32) {
        self.add(value);
    }
}
impl std::ops::SubAssign<i32> for Timer {
    fn sub_assign(&mut self, value: i32) {
        self.sub(value);
    }
}
impl From<Timer> for f32 {
    fn from(timer: Timer) -> Self {
        timer.as_float()
    }
}
impl From<Timer> for i32 {
    fn from(timer: Timer) -> Self {
        timer.current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_matches_cirno_translation_methods() {
        let mut timer = Timer::new();
        assert_eq!(timer.as_frames(), 0);
        // Initialize leaves previous at -1, so the zeroed timer has "ticked".
        assert!(timer.has_ticked());
        timer.set(30);
        assert_eq!(timer.as_frames(), 30);
        assert_eq!(timer.as_float(), 30.0);
        timer.tick();
        assert_eq!(timer.as_frames(), 31);
        assert!(timer.has_ticked());
        timer.sub(5);
        assert_eq!(timer.as_frames(), 26);
        timer.add(4);
        assert_eq!(timer.as_frames(), 30);
    }
}
