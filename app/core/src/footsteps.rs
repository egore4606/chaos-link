//! Steps that come up from behind. Kept apart from Windows code so the sound can be tested.

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

/// Samples per second of the step recordings and of the result.
pub const FOOTSTEP_RATE: u32 = 44_100;
/// Running step pace in CS2.
const PACE_SECONDS: f32 = 0.33;
/// How much the pace varies either way.
const PACE_JITTER_SECONDS: f32 = 0.025;
/// The recordings ring on for up to a second. Each step fades out before the next one starts, or
/// it would sound like several people.
const STEP_SECONDS: f32 = PACE_SECONDS - PACE_JITTER_SECONDS - 0.005;
const FADE_SECONDS: f32 = 0.1;
/// Short offset so the first step is audible right away.
const FIRST_STEP_SECONDS: f32 = 0.015;
/// Maximum arrival delay between ears for a sound to the side (~0.6 ms).
const MAX_ITD_SECONDS: f32 = 0.0006;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
    Behind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Distance {
    Far,
    Middle,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Motion {
    Approach,
    Pass,
}

#[derive(Clone, Copy, Debug)]
struct Visit {
    side: Side,
    distance: Distance,
    motion: Motion,
    steps: usize,
    pause: f32,
    pass_dir: f32,
}

fn pick_side(rng: &mut StdRng, visit_idx: usize, prev: Option<Side>) -> Side {
    if visit_idx == 0 {
        return if rng.gen_bool(0.5) {
            Side::Left
        } else {
            Side::Right
        };
    }
    if visit_idx == 1 {
        return match prev {
            Some(Side::Left) => Side::Right,
            _ => Side::Left,
        };
    }
    match prev {
        Some(Side::Left) => {
            if rng.gen_bool(0.75) {
                Side::Right
            } else {
                Side::Behind
            }
        }
        Some(Side::Right) => {
            if rng.gen_bool(0.75) {
                Side::Left
            } else {
                Side::Behind
            }
        }
        _ => {
            if rng.gen_bool(0.5) {
                Side::Left
            } else {
                Side::Right
            }
        }
    }
}

fn pick_distance(rng: &mut StdRng, visit_idx: usize, prev: Option<Distance>) -> Distance {
    if visit_idx == 0 {
        return Distance::Close;
    }
    if visit_idx == 1 {
        return Distance::Far;
    }
    let choices = match prev {
        Some(Distance::Far) => [Distance::Middle, Distance::Close],
        Some(Distance::Middle) => [Distance::Far, Distance::Close],
        _ => [Distance::Far, Distance::Middle],
    };
    choices[rng.gen_range(0..2)]
}

fn next_visit(rng: &mut StdRng, visit_idx: usize, prev: Option<Visit>) -> Visit {
    let side = pick_side(rng, visit_idx, prev.map(|v| v.side));
    let distance = pick_distance(rng, visit_idx, prev.map(|v| v.distance));
    let motion = if rng.gen_bool(0.6) {
        Motion::Approach
    } else {
        Motion::Pass
    };
    let steps = if visit_idx == 0 {
        rng.gen_range(5..=7)
    } else {
        rng.gen_range(5..=9)
    };
    let pause = if visit_idx == 0 {
        rng.gen_range(0.35..0.65)
    } else {
        rng.gen_range(0.3..0.8)
    };
    let pass_dir = if rng.gen_bool(0.5) { 1.0 } else { -1.0 };
    Visit {
        side,
        distance,
        motion,
        steps,
        pause,
        pass_dir,
    }
}

fn step_position(visit: Visit, progress: f32) -> (f32, f32) {
    let (low, high) = match visit.distance {
        Distance::Far => (0.15_f32, 0.34_f32),
        Distance::Middle => (0.46_f32, 0.70_f32),
        Distance::Close => (0.74_f32, 1.00_f32),
    };
    let closeness = match visit.motion {
        Motion::Approach => low + (high - low) * progress,
        Motion::Pass => {
            let arch = 1.0 - (2.0 * progress - 1.0).powi(2);
            low + (high - low) * (0.35 + 0.65 * arch)
        }
    };
    let pan = match (visit.side, visit.motion) {
        (Side::Left, Motion::Approach) => -0.85 + 0.15 * progress,
        (Side::Right, Motion::Approach) => 0.85 - 0.15 * progress,
        (Side::Behind, Motion::Approach) => visit.pass_dir * (-0.12 + 0.24 * progress),
        (Side::Left, Motion::Pass) => -0.92 + 1.15 * progress,
        (Side::Right, Motion::Pass) => 0.92 - 1.15 * progress,
        (Side::Behind, Motion::Pass) => visit.pass_dir * (-0.75 + 1.50 * progress),
    };
    (closeness, pan.clamp(-1.0, 1.0))
}

fn add_step(out: &mut [f32], frames: usize, step: &[f32], start: usize, closeness: f32, pan: f32) {
    let gain = 0.14 + 0.82 * closeness * closeness;
    // Keep some bleed in the far ear so headphones still feel natural.
    let p = pan * 0.82;
    let left_gain = ((1.0 - p) * 0.5).sqrt();
    let right_gain = ((1.0 + p) * 0.5).sqrt();

    let itd = (pan.abs() * MAX_ITD_SECONDS * FOOTSTEP_RATE as f32).round() as usize;
    let (left_delay, right_delay) = if pan < 0.0 { (0, itd) } else { (itd, 0) };

    // Darker when far, slightly darker straight behind, and extra shadow on the far ear.
    let behind_shade = 1.0 - 0.15 * (1.0 - pan.abs());
    let near_alpha = ((0.18 + 0.44 * closeness) * behind_shade).clamp(0.08, 0.75);
    let far_alpha = (near_alpha * (1.0 - 0.45 * pan.abs())).clamp(0.06, near_alpha);
    let (left_alpha, right_alpha) = if pan <= 0.0 {
        (near_alpha, far_alpha)
    } else {
        (far_alpha, near_alpha)
    };

    let mut lp_left = 0.0_f32;
    let mut lp_right = 0.0_f32;
    let length = (STEP_SECONDS * FOOTSTEP_RATE as f32) as usize;
    let fade = FADE_SECONDS * FOOTSTEP_RATE as f32;
    for (i, &sample) in step.iter().take(length).enumerate() {
        let sample = sample * ((length - i) as f32 / fade).min(1.0);
        lp_left += (sample - lp_left) * left_alpha;
        lp_right += (sample - lp_right) * right_alpha;

        let li = start + left_delay + i;
        if li < frames {
            out[li * 2] += lp_left * gain * left_gain;
        }
        let ri = start + right_delay + i;
        if ri < frames {
            out[ri * 2 + 1] += lp_right * gain * right_gain;
        }
    }
}

#[cfg(test)]
struct VisitSpan {
    visit: Visit,
    start: f32,
    end: f32,
}

/// Mixes grouped mono step recordings into a stereo track of short visits from behind.
/// It is always one person: the surface stays the same and steps never overlap. Each visit picks a
/// side and a distance, then moves closer or passes across.
pub fn mix_footsteps(surfaces: &[Vec<Vec<f32>>], seconds: f32, seed: u64) -> Vec<f32> {
    mix_internal(surfaces, seconds, seed).0
}

#[cfg(test)]
fn mix_internal(surfaces: &[Vec<Vec<f32>>], seconds: f32, seed: u64) -> (Vec<f32>, Vec<VisitSpan>) {
    mix_track(surfaces, seconds, seed)
}

#[cfg(not(test))]
fn mix_internal(surfaces: &[Vec<Vec<f32>>], seconds: f32, seed: u64) -> (Vec<f32>, ()) {
    let (out, _) = mix_track(surfaces, seconds, seed);
    (out, ())
}

#[cfg(test)]
type Spans = Vec<VisitSpan>;
#[cfg(not(test))]
type Spans = ();

fn mix_track(surfaces: &[Vec<Vec<f32>>], seconds: f32, seed: u64) -> (Vec<f32>, Spans) {
    let frames = (seconds.max(0.0) * FOOTSTEP_RATE as f32) as usize;
    let mut out = vec![0.0_f32; frames * 2];
    #[cfg(test)]
    let mut spans = Vec::new();
    #[cfg(not(test))]
    let spans = ();

    let usable: Vec<Vec<&[f32]>> = surfaces
        .iter()
        .map(|steps| {
            steps
                .iter()
                .filter(|s| !s.is_empty())
                .map(Vec::as_slice)
                .collect::<Vec<_>>()
        })
        .filter(|steps| !steps.is_empty())
        .collect();
    if usable.is_empty() || frames == 0 {
        return (out, spans);
    }

    let mut rng = StdRng::seed_from_u64(seed);
    let bank = &usable[rng.gen_range(0..usable.len())];
    let mut at = FIRST_STEP_SECONDS;
    let mut prev_visit: Option<Visit> = None;
    let mut visit_idx = 0usize;

    while at < seconds {
        let visit = next_visit(&mut rng, visit_idx, prev_visit);
        let mut prev_step = usize::MAX;
        #[cfg(test)]
        let visit_start = at;

        for step_i in 0..visit.steps {
            if at >= seconds {
                break;
            }
            let mut pick = rng.gen_range(0..bank.len());
            if bank.len() > 1 && pick == prev_step {
                pick = (pick + 1) % bank.len();
            }
            prev_step = pick;

            let progress = if visit.steps > 1 {
                step_i as f32 / (visit.steps - 1) as f32
            } else {
                1.0
            };
            let (closeness, pan) = step_position(visit, progress);
            let start = (at * FOOTSTEP_RATE as f32) as usize;
            add_step(&mut out, frames, bank[pick], start, closeness, pan);

            at += PACE_SECONDS + rng.gen_range(-PACE_JITTER_SECONDS..PACE_JITTER_SECONDS);
        }

        #[cfg(test)]
        spans.push(VisitSpan {
            visit,
            start: visit_start,
            end: at.min(seconds),
        });

        at += visit.pause;
        prev_visit = Some(visit);
        visit_idx += 1;
    }

    for sample in &mut out {
        *sample = sample.clamp(-1.0, 1.0);
    }
    (out, spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_step(freq: f32) -> Vec<f32> {
        (0..8_000)
            .map(|i| {
                let env = 1.0 - (i as f32 / 8_000.0);
                (i as f32 * freq).sin() * env * 0.8
            })
            .collect()
    }

    fn channel_energy(track: &[f32], from_sec: f32, to_sec: f32) -> (f32, f32) {
        let start = (from_sec * FOOTSTEP_RATE as f32) as usize;
        let end = ((to_sec * FOOTSTEP_RATE as f32) as usize).min(track.len() / 2);
        let (mut left, mut right) = (0.0_f32, 0.0_f32);
        for frame in start..end {
            let l = track[frame * 2];
            let r = track[frame * 2 + 1];
            left += l * l;
            right += r * r;
        }
        let count = (end - start).max(1) as f32;
        (left / count, right / count)
    }

    #[test]
    fn empty_input_is_silence() {
        let len = FOOTSTEP_RATE as usize * 2;
        for input in [vec![], vec![vec![]], vec![vec![vec![]]]] {
            let track = mix_footsteps(&input, 1.0, 1);
            assert_eq!(track.len(), len);
            assert!(track.iter().all(|&s| s == 0.0));
        }
    }

    #[test]
    fn first_step_is_early_and_never_clips() {
        let step = synthetic_step(0.08);
        let max_delay_frames = (FOOTSTEP_RATE as f32 * 0.05) as usize;
        for seed in 0..16 {
            let track = mix_footsteps(&[vec![step.clone()]], 7.0, seed);
            assert_eq!(track.len(), 7 * FOOTSTEP_RATE as usize * 2);
            assert!(track.iter().all(|s| s.abs() <= 1.0));

            let first_audible = (0..track.len() / 2)
                .find(|&f| track[f * 2].abs().max(track[f * 2 + 1].abs()) > 0.05)
                .expect("track should be audible");
            assert!(
                first_audible < max_delay_frames,
                "seed {seed}: first audible frame {first_audible} >= {max_delay_frames}"
            );
        }
    }

    #[test]
    fn sides_alternate_and_near_is_louder_than_far() {
        let surfaces = vec![
            vec![synthetic_step(0.06), synthetic_step(0.07)],
            vec![synthetic_step(0.11), synthetic_step(0.12)],
            vec![synthetic_step(0.16), synthetic_step(0.17)],
        ];

        for seed in 0..24 {
            let (track, spans) = mix_internal(&surfaces, 7.0, seed);
            assert!(
                spans.len() >= 2,
                "seed {seed}: expected at least 2 visits in 7 s"
            );
            assert_eq!(spans[0].visit.distance, Distance::Close);
            assert_eq!(spans[1].visit.distance, Distance::Far);

            for pair in spans.windows(2) {
                assert_ne!(pair[0].visit.side, pair[1].visit.side);
            }

            let (l0, r0) = channel_energy(&track, spans[0].start, spans[0].end);
            let (l1, r1) = channel_energy(&track, spans[1].start, spans[1].end);
            assert!(
                l0 + r0 > (l1 + r1) * 4.0,
                "seed {seed}: close ({}) not much louder than far ({})",
                l0 + r0,
                l1 + r1
            );
            assert_ne!(
                l0 > r0,
                l1 > r1,
                "seed {seed}: visits 0 and 1 did not switch ears"
            );
        }
    }

    #[test]
    fn long_track_never_repeats_a_side_and_is_deterministic() {
        let surfaces = vec![
            vec![synthetic_step(0.05)],
            vec![synthetic_step(0.10)],
            vec![synthetic_step(0.15)],
        ];
        let (a, spans) = mix_internal(&surfaces, 21.0, 42);
        let b = mix_footsteps(&surfaces, 21.0, 42);
        assert_eq!(a, b);
        assert!(spans.len() >= 5);
        for pair in spans.windows(2) {
            assert_ne!(pair[0].visit.side, pair[1].visit.side);
        }
        assert!(a.iter().all(|s| s.abs() <= 1.0));
    }

    /// The recordings here ring on for a second, much longer than the pace.
    #[test]
    fn only_one_step_sounds_at_a_time_and_the_surface_stays() {
        let rate = FOOTSTEP_RATE as usize;
        let step = vec![1.0_f32; rate];
        for seed in 0..16 {
            let (track, spans) = mix_internal(&[vec![step.clone()]], 7.0, seed);
            for span in spans {
                // Before each following step it is quiet for a moment.
                let from = (span.start * FOOTSTEP_RATE as f32) as usize;
                let to = (span.end * FOOTSTEP_RATE as f32) as usize;
                let mut quiet = 0;
                let mut was_quiet = true;
                for frame in from..to.min(track.len() / 2) {
                    let now = track[frame * 2] == 0.0 && track[frame * 2 + 1] == 0.0;
                    if now && !was_quiet {
                        quiet += 1;
                    }
                    was_quiet = now;
                }
                if span.end < 7.0 {
                    assert_eq!(quiet, span.visit.steps, "seed {seed}");
                }
            }
        }
        let two = vec![vec![vec![0.0_f32; rate]], vec![step]];
        let silent = (0..16)
            .filter(|seed| mix_footsteps(&two, 7.0, *seed).iter().all(|s| *s == 0.0))
            .count();
        assert!((1..16).contains(&silent), "one press uses one surface");
    }
}
