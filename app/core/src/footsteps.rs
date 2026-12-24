//! Steps that come up from behind. Kept apart from Windows code so the sound can be tested.

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

/// Samples per second of the step recordings and of the result.
pub const FOOTSTEP_RATE: u32 = 44_100;
/// How long somebody needs to get from far away to right behind the player.
const APPROACH_SECONDS: f32 = 5.0;
/// The pace of somebody running in CS2.
const PACE_SECONDS: f32 = 0.33;

/// Puts single mono steps one after another into a stereo track. They start quiet and dull,
/// get closer, and wander from one ear to the other.
pub fn mix_footsteps(steps: &[Vec<f32>], seconds: f32, seed: u64) -> Vec<f32> {
    let frames = (seconds.max(0.0) * FOOTSTEP_RATE as f32) as usize;
    let mut out = vec![0.0_f32; frames * 2];
    if steps.iter().all(Vec::is_empty) {
        return out;
    }
    let mut rng = StdRng::seed_from_u64(seed);
    // -1 is the left ear, 1 the right one.
    let side: f32 = if rng.gen_bool(0.5) { 1.0 } else { -1.0 };
    let mut at = 0.1_f32;
    let mut previous = usize::MAX;
    while at < seconds {
        let near = (at / APPROACH_SECONDS).min(1.0);
        let mut pick = rng.gen_range(0..steps.len());
        if pick == previous {
            pick = (pick + 1) % steps.len();
        }
        previous = pick;
        let gain = 0.12 + 0.83 * near * near;
        let pan = side * (at * 0.9).cos() * 0.75;
        let (left, right) = (((1.0 - pan) / 2.0).sqrt(), ((1.0 + pan) / 2.0).sqrt());
        // Far steps lose their high tones.
        let bright = 0.12 + 0.6 * near;
        let start = (at * FOOTSTEP_RATE as f32) as usize;
        let mut soft = 0.0_f32;
        for (i, sample) in steps[pick].iter().enumerate() {
            soft += (sample - soft) * bright;
            let Some(frame) = out.get_mut((start + i) * 2..(start + i) * 2 + 2) else {
                break;
            };
            frame[0] += soft * gain * left;
            frame[1] += soft * gain * right;
        }
        at += PACE_SECONDS + rng.gen_range(-0.025..0.025);
    }
    for sample in &mut out {
        *sample = sample.clamp(-1.0, 1.0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_come_closer_and_never_clip() {
        let step: Vec<f32> = (0..8000).map(|i| (i as f32 * 0.05).sin()).collect();
        let track = mix_footsteps(&[step.clone(), step], 8.0, 7);
        assert_eq!(track.len(), 8 * FOOTSTEP_RATE as usize * 2);
        let loudness = |from: usize, to: usize| {
            let part = &track[from * 88_200..to * 88_200];
            part.iter().map(|s| s * s).sum::<f32>() / part.len() as f32
        };
        assert!(loudness(6, 8) > loudness(0, 2) * 5.0);
        assert!(track.iter().all(|s| s.abs() <= 1.0));
        assert!(mix_footsteps(&[], 1.0, 1).iter().all(|s| *s == 0.0));
    }
}
