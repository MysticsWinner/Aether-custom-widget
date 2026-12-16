use std::f32::consts::PI;

/// Easing functions for dynamic UI transitions and micro-animations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EasingCurve {
    Linear,
    EaseInQuad,
    EaseOutQuad,
    EaseInOutQuad,
    EaseInCubic,
    EaseOutCubic,
    EaseInOutCubic,
    EaseOutElastic,
    EaseOutBounce,
}

impl EasingCurve {
    /// Evaluates easing curve progress `t` in range `[0.0, 1.0]`.
    pub fn evaluate(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            EasingCurve::Linear => t,
            EasingCurve::EaseInQuad => t * t,
            EasingCurve::EaseOutQuad => t * (2.0 - t),
            EasingCurve::EaseInOutQuad => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    -1.0 + (4.0 - 2.0 * t) * t
                }
            }
            EasingCurve::EaseInCubic => t * t * t,
            EasingCurve::EaseOutCubic => {
                let p = t - 1.0;
                p * p * p + 1.0
            }
            EasingCurve::EaseInOutCubic => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    let f = 2.0 * t - 2.0;
                    0.5 * f * f * f + 1.0
                }
            }
            EasingCurve::EaseOutElastic => {
                let p = 0.3;
                2.0f32.powf(-10.0 * t) * ((t - p / 4.0) * (2.0 * PI) / p).sin() + 1.0
            }
            EasingCurve::EaseOutBounce => {
                let n1 = 7.5625;
                let d1 = 2.75;

                if t < 1.0 / d1 {
                    n1 * t * t
                } else if t < 2.0 / d1 {
                    let t = t - 1.5 / d1;
                    n1 * t * t + 0.75
                } else if t < 2.5 / d1 {
                    let t = t - 2.25 / d1;
                    n1 * t * t + 0.9375
                } else {
                    let t = t - 2.625 / d1;
                    n1 * t * t + 0.984375
                }
            }
        }
    }
}

/// A keyframe specifying a target value at a normalized point in time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keyframe {
    pub time_fraction: f32,
    pub value: f32,
}

/// Keyframe-based animation track with easing curve interpolation.
#[derive(Debug, Clone)]
pub struct KeyframeAnimation {
    pub start_value: f32,
    pub end_value: f32,
    pub duration_secs: f32,
    pub easing: EasingCurve,
    pub elapsed_secs: f32,
    pub is_finished: bool,
}

impl KeyframeAnimation {
    pub fn new(start: f32, end: f32, duration_secs: f32, easing: EasingCurve) -> Self {
        Self {
            start_value: start,
            end_value: end,
            duration_secs: duration_secs.max(0.001),
            easing,
            elapsed_secs: 0.0,
            is_finished: false,
        }
    }

    /// Steps animation forward and returns current interpolated value.
    pub fn update(&mut self, dt_secs: f32) -> f32 {
        self.elapsed_secs += dt_secs;
        let progress = (self.elapsed_secs / self.duration_secs).clamp(0.0, 1.0);
        if progress >= 1.0 {
            self.is_finished = true;
        }

        let eased = self.easing.evaluate(progress);
        self.start_value + (self.end_value - self.start_value) * eased
    }

    pub fn reset(&mut self) {
        self.elapsed_secs = 0.0;
        self.is_finished = false;
    }
}

/// Physically-based Spring Physics Engine for dynamic widget animations.
#[derive(Debug, Clone)]
pub struct SpringPhysics {
    pub current_value: f32,
    pub target_value: f32,
    pub velocity: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub mass: f32,
}

impl SpringPhysics {
    pub fn new(initial: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            current_value: initial,
            target_value: initial,
            velocity: 0.0,
            stiffness,
            damping,
            mass: 1.0,
        }
    }

    pub fn set_target(&mut self, target: f32) {
        self.target_value = target;
    }

    /// Step simulation forward by delta time `dt_seconds`
    pub fn update(&mut self, dt_seconds: f32) -> f32 {
        let displacement = self.current_value - self.target_value;
        let spring_force = -self.stiffness * displacement;
        let damping_force = -self.damping * self.velocity;
        let acceleration = (spring_force + damping_force) / self.mass;

        self.velocity += acceleration * dt_seconds;
        self.current_value += self.velocity * dt_seconds;

        self.current_value
    }
}

/// Timeline animation scheduler coordinating multiple animations.
#[derive(Debug, Default)]
pub struct AnimationTimeline {
    animations: Vec<KeyframeAnimation>,
}

impl AnimationTimeline {
    pub fn new() -> Self {
        Self {
            animations: Vec::new(),
        }
    }

    pub fn add_animation(&mut self, anim: KeyframeAnimation) {
        self.animations.push(anim);
    }

    /// Steps all active timeline animations forward.
    pub fn update(&mut self, dt_secs: f32) {
        for anim in self.animations.iter_mut() {
            if !anim.is_finished {
                anim.update(dt_secs);
            }
        }
    }

    pub fn is_all_finished(&self) -> bool {
        self.animations.iter().all(|a| a.is_finished)
    }

    pub fn active_count(&self) -> usize {
        self.animations.iter().filter(|a| !a.is_finished).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_spring_physics_convergence() {
        let mut spring = SpringPhysics::new(0.0, 180.0, 12.0);
        spring.set_target(100.0);

        for _ in 0..100 {
            spring.update(0.016);
        }

        assert!((spring.current_value - 100.0).abs() < 5.0);
    }

    #[test]
    fn test_easing_curves_boundary_conditions() {
        let curves = [
            EasingCurve::Linear,
            EasingCurve::EaseInQuad,
            EasingCurve::EaseOutQuad,
            EasingCurve::EaseInOutQuad,
            EasingCurve::EaseInCubic,
            EasingCurve::EaseOutCubic,
            EasingCurve::EaseInOutCubic,
            EasingCurve::EaseOutElastic,
            EasingCurve::EaseOutBounce,
        ];

        for curve in &curves {
            let start = curve.evaluate(0.0);
            let end = curve.evaluate(1.0);
            assert!((start - 0.0).abs() < 0.01, "{:?} start boundary failed", curve);
            assert!((end - 1.0).abs() < 0.01, "{:?} end boundary failed", curve);
        }
    }

    #[test]
    fn test_keyframe_animation_progress() {
        let mut anim = KeyframeAnimation::new(0.0, 200.0, 1.0, EasingCurve::EaseOutQuad);
        assert_eq!(anim.elapsed_secs, 0.0);
        assert!(!anim.is_finished);

        let mid = anim.update(0.5);
        assert!(mid > 0.0 && mid < 200.0);
        assert!(!anim.is_finished);

        let end = anim.update(0.6); // Total 1.1s >= 1.0s
        assert_eq!(end, 200.0);
        assert!(anim.is_finished);
    }

    #[test]
    fn test_animation_timeline_scheduling() {
        let mut timeline = AnimationTimeline::new();
        timeline.add_animation(KeyframeAnimation::new(0.0, 100.0, 0.5, EasingCurve::Linear));
        timeline.add_animation(KeyframeAnimation::new(0.0, 50.0, 1.0, EasingCurve::Linear));

        assert_eq!(timeline.active_count(), 2);
        assert!(!timeline.is_all_finished());

        timeline.update(0.6); // 1st finishes, 2nd still active
        assert_eq!(timeline.active_count(), 1);
        assert!(!timeline.is_all_finished());

        timeline.update(0.5); // 2nd finishes
        assert_eq!(timeline.active_count(), 0);
        assert!(timeline.is_all_finished());
    }

    #[test]
    fn test_fr004_cubic_bezier_custom_easing_and_interpolation() {
        let ease = CubicBezier::new(0.42, 0.0, 0.58, 1.0);
        assert!((ease.evaluate(0.0) - 0.0).abs() < 1e-4);
        assert!((ease.evaluate(1.0) - 1.0).abs() < 1e-4);
        let mid = ease.evaluate(0.5);
        assert!((mid - 0.5).abs() < 0.02);

        let val = ease.interpolate_f32(100.0, 200.0, 0.5);
        assert!((val - 150.0).abs() < 2.0);
    }
}

/// Parametric CSS-style cubic-bezier easing curve `(x1, y1, x2, y2)` (`FR-004`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubicBezier {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl CubicBezier {
    pub fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        Self {
            x1: x1.clamp(0.0, 1.0),
            y1,
            x2: x2.clamp(0.0, 1.0),
            y2,
        }
    }

    fn sample_curve_x(&self, t: f32) -> f32 {
        let inv = 1.0 - t;
        3.0 * inv * inv * t * self.x1 + 3.0 * inv * t * t * self.x2 + t * t * t
    }

    fn sample_curve_y(&self, t: f32) -> f32 {
        let inv = 1.0 - t;
        3.0 * inv * inv * t * self.y1 + 3.0 * inv * t * t * self.y2 + t * t * t
    }

    fn sample_derivative_x(&self, t: f32) -> f32 {
        let inv = 1.0 - t;
        3.0 * inv * inv * self.x1
            + 6.0 * inv * t * (self.x2 - self.x1)
            + 3.0 * t * t * (1.0 - self.x2)
    }

    /// Evaluates eased progress for normalized time `x` in `0.0..=1.0` using Newton-Raphson solving.
    pub fn evaluate(&self, x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        if x == 0.0 || x == 1.0 {
            return x;
        }
        let mut t = x;
        for _ in 0..8 {
            let err = self.sample_curve_x(t) - x;
            if err.abs() < 1e-5 {
                break;
            }
            let d = self.sample_derivative_x(t);
            if d.abs() < 1e-6 {
                break;
            }
            t = (t - err / d).clamp(0.0, 1.0);
        }
        self.sample_curve_y(t)
    }

    /// Interpolates between `start` and `end` at normalized progress `t` using this Bezier curve.
    pub fn interpolate_f32(&self, start: f32, end: f32, t: f32) -> f32 {
        let eased = self.evaluate(t);
        start + (end - start) * eased
    }
}
