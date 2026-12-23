//! WinUI's easing functions.
// ported from dxaml/xcp/components/animation/EasingFunctions.cpp; defaults from
// dxaml/xcp/core/inc/EasingFunctions.h

use std::f32::consts::{E, FRAC_PI_2, PI};

// FLOAT_EPSILON in the source
const EPSILON: f32 = 0.0001;

/// Which end of the animation the curve shapes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EasingMode {
    /// The curve reversed: shapes the arrival.
    #[default]
    EaseOut,
    /// The curve itself: shapes the departure.
    EaseIn,
    /// The curve in the first half, reversed in the second.
    EaseInOut,
}

/// One of WinUI's `EasingFunctionBase` classes, with its properties.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EasingFunction {
    /// `BackEase`: pulls back before moving.
    Back { amplitude: f32 },
    /// `BounceEase`.
    Bounce { bounces: i32, bounciness: f32 },
    /// `CircleEase`.
    Circle,
    /// `CubicEase`.
    Cubic,
    /// `ElasticEase`: oscillates like a spring.
    Elastic { oscillations: i32, springiness: f32 },
    /// `ExponentialEase`.
    Exponential { exponent: f32 },
    /// `PowerEase`.
    Power { power: f32 },
    /// `QuadraticEase`.
    Quadratic,
    /// `QuarticEase`.
    Quartic,
    /// `QuinticEase`.
    Quintic,
    /// `SineEase`.
    Sine,
}

impl EasingFunction {
    /// Every function with WinUI's default properties, in alphabetical order.
    pub const ALL: [Self; 11] = [
        Self::Back { amplitude: 1. },
        Self::Bounce { bounces: 3, bounciness: 2. },
        Self::Circle,
        Self::Cubic,
        Self::Elastic { oscillations: 3, springiness: 3. },
        Self::Exponential { exponent: 2. },
        Self::Power { power: 2. },
        Self::Quadratic,
        Self::Quartic,
        Self::Quintic,
        Self::Sine,
    ];

    /// The name of the WinUI class.
    pub fn name(self) -> &'static str {
        match self {
            Self::Back { .. } => "BackEase",
            Self::Bounce { .. } => "BounceEase",
            Self::Circle => "CircleEase",
            Self::Cubic => "CubicEase",
            Self::Elastic { .. } => "ElasticEase",
            Self::Exponential { .. } => "ExponentialEase",
            Self::Power { .. } => "PowerEase",
            Self::Quadratic => "QuadraticEase",
            Self::Quartic => "QuarticEase",
            Self::Quintic => "QuinticEase",
            Self::Sine => "SineEase",
        }
    }

    fn ease_in(self, t: f32) -> f32 {
        match self {
            Self::Back { amplitude } => {
                let t = t.max(0.);
                t * t * t - t * amplitude * (t * PI).sin()
            }
            Self::Bounce { bounces, bounciness } => bounce(t, bounces, bounciness),
            Self::Circle => {
                let t = t.clamp(-1., 1.);
                1. - (1. - t * t).sqrt()
            }
            Self::Cubic => t * t * t,
            Self::Elastic { oscillations, springiness } => {
                let envelope = exponential(t, springiness);
                envelope * (t * (2. * PI * oscillations.max(0) as f32 + FRAC_PI_2)).sin()
            }
            Self::Exponential { exponent } => exponential(t, exponent),
            Self::Power { power } => t.powf(power.max(0.)),
            Self::Quadratic => t * t,
            Self::Quartic => t * t * t * t,
            Self::Quintic => t * t * t * t * t,
            Self::Sine => 1. - ((1. - t) * FRAC_PI_2).sin(),
        }
    }
}

fn exponential(t: f32, exponent: f32) -> f32 {
    if exponent.abs() <= EPSILON { t } else { (E.powf(exponent * t) - 1.) / (E.powf(exponent) - 1.) }
}

fn bounce(t: f32, bounces: i32, bounciness: f32) -> f32 {
    let bounces = bounces.max(0) as f32;
    // keeps the divisions below away from zero
    let bounciness = if bounciness <= 1. + EPSILON { 1.01 } else { bounciness };
    let pow = bounciness.powf(bounces);
    let one_minus = 1. - bounciness;
    // the bounces' lengths form a geometric series, with only half of the last
    let units = (1. - pow) / one_minus + pow / 2.;
    let unit = t * units;
    let start = ((f64::from(-unit * one_minus + 1.).ln() / f64::from(bounciness).ln()) as f32).floor();
    let start_time = (1. - bounciness.powf(start)) / (one_minus * units);
    let end_time = (1. - bounciness.powf(start + 1.)) / (one_minus * units);
    let mid = (start_time + end_time) / 2.;
    let from_peak = t - mid;
    let radius = mid - start_time;
    let amplitude = (1. / bounciness).powf(bounces - start);
    (-amplitude / (radius * radius)) * (from_peak - radius) * (from_peak + radius)
}

/// An easing function with its mode, as WinUI's animations take one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Easing {
    function: EasingFunction,
    mode: EasingMode,
}

impl Easing {
    /// `function` with WinUI's default mode, `EaseOut`.
    pub fn new(function: EasingFunction) -> Self {
        Self { function, mode: EasingMode::default() }
    }

    pub fn mode(mut self, mode: EasingMode) -> Self {
        self.mode = mode;
        self
    }

    /// The progress at `t`, the fraction of the duration that has passed. Back
    /// and elastic curves leave the range from 0 to 1.
    pub fn ease(&self, t: f32) -> f32 {
        let f = self.function;
        match self.mode {
            EasingMode::EaseIn => f.ease_in(t),
            EasingMode::EaseOut => 1. - f.ease_in(1. - t),
            EasingMode::EaseInOut if t < 0.5 => f.ease_in(t * 2.) / 2.,
            EasingMode::EaseInOut => (1. - f.ease_in(2. - t * 2.)) / 2. + 0.5,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-5, "{a} != {b}");
    }

    #[test]
    fn every_curve_starts_at_zero_and_ends_at_one() {
        for function in EasingFunction::ALL {
            for mode in [EasingMode::EaseIn, EasingMode::EaseOut, EasingMode::EaseInOut] {
                let easing = Easing::new(function).mode(mode);
                close(easing.ease(0.), 0.);
                close(easing.ease(1.), 1.);
            }
        }
    }

    #[test]
    fn midpoints_follow_the_source() {
        // EaseInCore(0.5) in the order of `ALL`
        let expected = [-0.375, 0.46875, 0.133_975, 0.125, -0.128_994, 0.268_941, 0.25, 0.25, 0.0625, 0.03125, 0.292_893];
        for (function, value) in EasingFunction::ALL.into_iter().zip(expected) {
            close(Easing::new(function).mode(EasingMode::EaseIn).ease(0.5), value);
            close(Easing::new(function).ease(0.5), 1. - value);
            let both = Easing::new(function).mode(EasingMode::EaseInOut);
            close(both.ease(0.25), value / 2.);
            close(both.ease(0.75), 1. - value / 2.);
        }
    }

    #[test]
    fn back_and_elastic_overshoot() {
        for function in [EasingFunction::ALL[0], EasingFunction::ALL[4]] {
            let peak = (0..=100).map(|i| Easing::new(function).ease(i as f32 / 100.)).fold(0., f32::max);
            assert!(peak > 1., "{}: {peak}", function.name());
        }
    }
}
