// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The numbers of the scroll feel (the coasting after a flick and the bounce at an end) that the settings window offers so that the user can tune them on a phone (tasks/doc/requests/2026-12-01-mobile-touch-batch2.md
//! item 3). K0153 item 4: the section of the settings window and the use of what it saved are in a build with the cargo feature `momentum-tuning` only; the default build scrolls by the defaults (0.996 and the rest)
//! and does not read what a tuning build saved. When the tuning is done this module, its section of the settings window (`settings_dialog::settings_momentum`), its keys in
//! the i18n tables (`settings.momentum*`) and `gpui_kit::scroll_motion::{motion_params, set_motion_params}` are deleted, and the defaults the user chose become the constants (B2-03-09).
//!
//! The parameters are listed in one place, [`momentum_params`] (name, default, least and most, step): the settings window and the tests read that list and nothing else.

use gpui_kit::scroll_motion::{MotionParams, motion_params, set_motion_params};

/// A parameter the settings window offers.
#[derive(Clone, Copy, Debug)]
pub struct MomentumParam {
    /// The key of the setting (`app.momentum.<name>`) and the id of its row.
    pub name: &'static str,
    /// The key of the label in the i18n tables.
    pub label: &'static str,
    pub default: f32,
    pub min: f32,
    pub max: f32,
    /// The step of the spinner and the number of decimals shown.
    pub step: f32,
    pub decimals: usize,
}

/// The parameters, in the order of `MotionParams`' fields (`MotionParams::RANGES`).
pub fn momentum_params() -> [MomentumParam; 8] {
    let d = MotionParams::DEFAULT;
    let r = MotionParams::RANGES;
    [
        MomentumParam { name: "rubber-band", label: "settings.momentum.rubber-band", default: d.rubber_band, min: r[0].0, max: r[0].1, step: 0.05, decimals: 2 },
        MomentumParam { name: "deceleration", label: "settings.momentum.deceleration", default: d.deceleration_per_ms, min: r[1].0, max: r[1].1, step: 0.0002, decimals: 4 },
        MomentumParam { name: "fling-speed", label: "settings.momentum.fling-speed", default: d.fling_v_high, min: r[2].0, max: r[2].1, step: 250., decimals: 0 },
        MomentumParam { name: "cap-time", label: "settings.momentum.cap-time", default: d.fling_cap_time, min: r[3].0, max: r[3].1, step: 0.05, decimals: 2 },
        MomentumParam { name: "boost-ratio", label: "settings.momentum.boost-ratio", default: d.boost_ratio, min: r[4].0, max: r[4].1, step: 0.05, decimals: 2 },
        MomentumParam { name: "boost-factor", label: "settings.momentum.boost-factor", default: d.boost_factor, min: r[5].0, max: r[5].1, step: 0.25, decimals: 2 },
        MomentumParam { name: "spring-period", label: "settings.momentum.spring-period", default: d.spring_period, min: r[6].0, max: r[6].1, step: 0.05, decimals: 2 },
        MomentumParam { name: "release-limit", label: "settings.momentum.release-limit", default: d.release_limit, min: r[7].0, max: r[7].1, step: 0.1, decimals: 2 },
    ]
}

fn key(param: &MomentumParam) -> String {
    format!("app.momentum.{}", param.name)
}

/// The values the settings hold (a missing or unreadable one is the default; each is put inside its range). Without the feature `momentum-tuning` the saved values are not read: the defaults.
pub fn from_settings() -> MotionParams {
    #[cfg(not(feature = "momentum-tuning"))]
    return MotionParams::DEFAULT;
    #[cfg(feature = "momentum-tuning")]
    from_saved()
}

#[cfg(feature = "momentum-tuning")]
fn from_saved() -> MotionParams {
    let mut f = [0.; 8];
    for (i, p) in momentum_params().iter().enumerate() {
        f[i] = crate::settings::get(&key(p)).and_then(|v| v.trim().parse::<f32>().ok()).unwrap_or(p.default);
    }
    MotionParams { rubber_band: f[0], deceleration_per_ms: f[1], fling_v_high: f[2], fling_cap_time: f[3], boost_ratio: f[4], boost_factor: f[5], spring_period: f[6], release_limit: f[7] }.clamped()
}

/// Put the saved values into the scroll feel (at start, and when one is changed).
pub fn apply() {
    set_motion_params(from_settings());
}

/// The value of parameter `index` now.
pub fn value(index: usize) -> f32 {
    let p = motion_params();
    [p.rubber_band, p.deceleration_per_ms, p.fling_v_high, p.fling_cap_time, p.boost_ratio, p.boost_factor, p.spring_period, p.release_limit][index]
}

/// Set parameter `index` to `value` (outside its range: put inside it; not a number: not saved), save it and apply it.
pub fn set(index: usize, value: f32) {
    let p = momentum_params()[index];
    if !value.is_finite() {
        return;
    }
    let value = value.clamp(p.min, p.max);
    crate::settings::set(&key(&p), &format!("{value}"));
    apply();
}

/// Every parameter back to its default (the saved values are removed).
pub fn reset() {
    for p in momentum_params() {
        crate::settings::remove(&key(&p));
    }
    apply();
}
