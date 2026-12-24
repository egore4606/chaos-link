//! Where the cockroach runs. Kept apart from Windows code so the path can be tested.

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::f32::consts::{PI, TAU};

/// Position in screen pixels, heading in radians (0 looks right, a quarter turn looks down).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoachPose {
    pub x: f32,
    pub y: f32,
    pub heading: f32,
    /// False while it sits still and only thinks about the next place to be in the way.
    pub running: bool,
}

/// Dashes from place to place and stops now and then, mostly near the crosshair.
#[derive(Debug)]
pub struct RoachWalk {
    width: f32,
    height: f32,
    pose: RoachPose,
    target: (f32, f32),
    pause: f32,
    speed: f32,
    rng: StdRng,
}

impl RoachWalk {
    /// Starts just outside the left or right edge of a `width` by `height` screen.
    pub fn new(width: f32, height: f32, seed: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        let from_left = rng.gen_bool(0.5);
        let x = if from_left {
            -0.05 * width
        } else {
            1.05 * width
        };
        let y = height * rng.gen_range(0.25..0.75);
        let mut walk = Self {
            width,
            height,
            pose: RoachPose {
                x,
                y,
                heading: if from_left { 0.0 } else { PI },
                running: true,
            },
            target: (0.0, 0.0),
            pause: 0.0,
            speed: 0.0,
            rng,
        };
        walk.choose_target(true);
        walk
    }

    fn choose_target(&mut self, near_crosshair: bool) {
        let spread = if near_crosshair { 0.09 } else { 0.42 };
        self.target = (
            self.width * (0.5 + self.rng.gen_range(-spread..spread)),
            self.height * (0.5 + self.rng.gen_range(-spread..spread)),
        );
        self.speed = self.height * self.rng.gen_range(0.55..1.05);
    }

    /// Moves on by `dt` seconds.
    pub fn step(&mut self, dt: f32) -> RoachPose {
        let dt = dt.clamp(0.0, 0.1);
        if self.pause > 0.0 {
            self.pause -= dt;
            self.pose.running = false;
            return self.pose;
        }
        self.pose.running = true;
        let (dx, dy) = (self.target.0 - self.pose.x, self.target.1 - self.pose.y);
        let distance = dx.hypot(dy);
        if distance < self.height * 0.03 {
            self.pause = self.rng.gen_range(0.15..0.9);
            let near = self.rng.gen_bool(0.6);
            self.choose_target(near);
            return self.pose;
        }
        // Turn towards the target instead of snapping to it. It turns faster when close,
        // otherwise it could circle around the target forever.
        let mut turn = (dy.atan2(dx) - self.pose.heading).rem_euclid(TAU);
        if turn > PI {
            turn -= TAU;
        }
        let limit = (7.0 + 3.0 * self.speed / distance) * dt;
        self.pose.heading += turn.clamp(-limit, limit);
        let step = (self.speed * dt).min(distance);
        self.pose.x += self.pose.heading.cos() * step;
        self.pose.y += self.pose.heading.sin() * step;
        self.pose
    }
}
