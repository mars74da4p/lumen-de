//! Small, dependency-free motion helpers shared by the shell components.
//!
//! Every animation here is driven by explicit frames from the caller, so an
//! idle UI does not schedule work. Components can also turn transitions off
//! through `[ui] animations = false`.

use std::collections::HashMap;
use std::hash::Hash;
use std::time::Duration;

/// Default frame interval for active UI animations (roughly 60 fps).
pub const FRAME_INTERVAL: Duration = Duration::from_millis(16);
/// Exponential response used for hover fades.
const FADE_STIFFNESS: f32 = 22.0;
/// Progress difference below which a fade snaps to its target.
const FADE_EPSILON: f32 = 0.01;

/// Cubic ease-out curve: starts quickly and settles gently.
#[must_use]
pub fn ease_out_cubic(progress: f32) -> f32 {
    let progress = progress.clamp(0.0, 1.0);
    let remaining = 1.0 - progress;
    1.0 - remaining * remaining * remaining
}

/// Tracks a single highlighted target and fades every entry towards it.
///
/// `level` is `1.0` for the highlighted key, `0.0` for others, with smooth
/// transitions in between while the caller keeps feeding frames. When
/// animations are disabled the levels switch immediately and `advance` never
/// reports running work.
#[derive(Debug)]
pub struct Fade<K> {
    enabled: bool,
    target: Option<K>,
    levels: HashMap<K, f32>,
}

impl<K> Default for Fade<K> {
    fn default() -> Self {
        Self {
            enabled: true,
            target: None,
            levels: HashMap::new(),
        }
    }
}

impl<K> Fade<K>
where
    K: Eq + Hash + Clone,
{
    /// Creates a fade tracker with animations either enabled or disabled.
    #[must_use]
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            target: None,
            levels: HashMap::new(),
        }
    }

    /// Switches animations on or off; disabling snaps to the current target.
    pub fn set_enabled(&mut self, enabled: bool) {
        if self.enabled == enabled {
            return;
        }
        self.enabled = enabled;
        if !enabled {
            self.levels.clear();
            if let Some(target) = self.target.clone() {
                self.levels.insert(target, 1.0);
            }
        } else if let Some(target) = self.target.clone() {
            self.levels.entry(target).or_insert(0.0);
        }
    }

    /// Changes the highlighted key, if it differs from the current target.
    pub fn set_target(&mut self, target: Option<K>) {
        if self.target == target {
            return;
        }
        self.target = target;
        if !self.enabled {
            self.levels.clear();
            if let Some(target) = self.target.clone() {
                self.levels.insert(target, 1.0);
            }
        } else if let Some(target) = self.target.clone() {
            self.levels.entry(target).or_insert(0.0);
        }
    }

    /// Forgets all presentation levels and clears the target.
    pub fn clear(&mut self) {
        self.target = None;
        self.levels.clear();
    }

    /// Current presentation level of `key` (`0.0`..=`1.0`).
    #[must_use]
    pub fn level(&self, key: &K) -> f32 {
        self.levels.get(key).copied().unwrap_or(0.0)
    }

    /// Returns `true` while any entry still has to move towards its target.
    #[must_use]
    pub fn animating(&self) -> bool {
        if !self.enabled {
            return false;
        }
        self.levels.iter().any(|(key, level)| {
            if self.target.as_ref() == Some(key) {
                *level < 1.0 - FADE_EPSILON
            } else {
                *level > FADE_EPSILON
            }
        })
    }

    /// Advances all faded entries by `dt`. Returns `true` when any level
    /// changed and another frame should be drawn; check [`Self::animating`]
    /// to know whether the fade still needs more frames.
    pub fn advance(&mut self, dt: Duration) -> bool {
        if !self.enabled {
            self.levels.clear();
            if let Some(target) = self.target.clone() {
                self.levels.insert(target, 1.0);
            }
            return false;
        }
        let dt = dt.as_secs_f32().clamp(0.001, 0.064);
        let response = 1.0 - (-dt * FADE_STIFFNESS).exp();
        let target = self.target.clone();
        let mut changed = false;
        for (key, level) in &mut self.levels {
            let goal = if target.as_ref() == Some(key) {
                1.0
            } else {
                0.0
            };
            let next = *level + (goal - *level) * response;
            let snapped = if (goal - next).abs() <= FADE_EPSILON {
                goal
            } else {
                next
            };
            if (snapped - *level).abs() > f32::EPSILON {
                changed = true;
            }
            *level = snapped;
        }
        self.levels
            .retain(|key, level| target.as_ref() == Some(key) || *level > FADE_EPSILON);
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ease_out_cubic_clamps_and_hits_endpoints() {
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert_eq!(ease_out_cubic(1.0), 1.0);
        assert_eq!(ease_out_cubic(-1.0), 0.0);
        assert_eq!(ease_out_cubic(2.0), 1.0);
        let mid = ease_out_cubic(0.5);
        assert!(mid > 0.5 && mid < 1.0);
    }

    #[test]
    fn fade_animates_between_targets_and_stops() {
        let mut fade = Fade::new(true);
        fade.set_target(Some(1u32));
        assert!(fade.animating());
        assert_eq!(fade.level(&1), 0.0);
        let mut frames = 0;
        while fade.animating() && frames < 120 {
            fade.advance(FRAME_INTERVAL);
            frames += 1;
        }
        assert!(frames < 120);
        assert_eq!(fade.level(&1), 1.0);
        assert!(!fade.animating());

        fade.set_target(Some(2u32));
        assert!(fade.animating());
        fade.advance(FRAME_INTERVAL);
        assert!(fade.level(&1) > 0.0 && fade.level(&1) < 1.0);
        assert!(fade.level(&2) > 0.0 && fade.level(&2) < 1.0);
        for _ in 0..120 {
            fade.advance(FRAME_INTERVAL);
        }
        assert_eq!(fade.level(&1), 0.0);
        assert_eq!(fade.level(&2), 1.0);
        assert!(!fade.animating());
    }

    #[test]
    fn clear_drops_all_levels_and_target() {
        let mut fade = Fade::new(true);
        fade.set_target(Some(1u32));
        assert!(fade.animating());
        fade.clear();
        assert_eq!(fade.level(&1), 0.0);
        assert!(!fade.animating());
        assert!(!fade.advance(FRAME_INTERVAL));
    }

    #[test]
    fn disabled_fade_switches_immediately() {
        let mut fade = Fade::new(false);
        fade.set_target(Some("start"));
        assert_eq!(fade.level(&"start"), 1.0);
        assert!(!fade.animating());
        assert!(!fade.advance(FRAME_INTERVAL));
        fade.set_target(Some("other"));
        assert_eq!(fade.level(&"start"), 0.0);
        assert_eq!(fade.level(&"other"), 1.0);
        fade.set_enabled(true);
        fade.set_target(Some("start"));
        assert!(fade.animating());
        fade.set_enabled(false);
        assert_eq!(fade.level(&"start"), 1.0);
        assert_eq!(fade.level(&"other"), 0.0);
    }
}
