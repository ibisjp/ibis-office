// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use crate::value::Fault;

#[derive(Clone, Copy)]
pub(crate) enum Annuity {
    FutureValue,
    PresentValue,
    Payment,
    Periods,
}

impl Annuity {
    pub(crate) fn parameters(self) -> [&'static str; 5] {
        match self {
            Self::FutureValue => ["rate", "nper", "pmt", "pv", "due"],
            Self::PresentValue => ["rate", "nper", "pmt", "fv", "due"],
            Self::Payment => ["rate", "nper", "pv", "fv", "due"],
            Self::Periods => ["rate", "pmt", "pv", "fv", "due"],
        }
    }

    pub(crate) fn evaluate(
        self,
        rate: f64,
        second: f64,
        third: f64,
        fourth: f64,
        due: i16,
    ) -> Result<f64, Fault> {
        if rate <= -1.0 || !matches!(due, 0 | 1) {
            return Err((5, "Invalid annuity rate or payment timing"));
        }
        let factor = 1.0 + rate * f64::from(due);
        let result = match self {
            Self::FutureValue => {
                let (periods, payment, present) = (second, third, fourth);
                let exponent = periods * rate.ln_1p();
                -(present * exponent.exp()
                    + payment * factor * annuity_factor(rate, periods, exponent))
            }
            Self::PresentValue => {
                let (periods, payment, future) = (second, third, fourth);
                let exponent = -periods * rate.ln_1p();
                -(future * exponent.exp()
                    + payment * factor * annuity_factor(-rate, periods, exponent))
            }
            Self::Payment => {
                let (periods, present, future) = (second, third, fourth);
                if periods == 0.0 {
                    return Err((5, "The number of payment periods must be nonzero"));
                }
                let exponent = periods * rate.ln_1p();
                // Discount when growth is large to avoid an infinite intermediate.
                if exponent > 0.0 {
                    -(present + future * (-exponent).exp())
                        / (factor * annuity_factor(-rate, periods, -exponent))
                } else {
                    -(present * exponent.exp() + future)
                        / (factor * annuity_factor(rate, periods, exponent))
                }
            }
            Self::Periods => {
                let (payment, present, future) = (second, third, fourth);
                let denominator = payment * factor + rate * present;
                let change = -(present + future) / denominator;
                if denominator == 0.0 || rate * change <= -1.0 {
                    return Err((5, "Annuity has no finite number of payments"));
                }
                if rate == 0.0 {
                    change
                } else {
                    (rate * change).ln_1p() / rate.ln_1p()
                }
            }
        };
        if result.is_finite() {
            Ok(result)
        } else {
            Err((6, "Annuity result overflow"))
        }
    }
}

fn annuity_factor(rate: f64, periods: f64, exponent: f64) -> f64 {
    if rate == 0.0 {
        periods
    } else {
        exponent.exp_m1() / rate
    }
}

pub(crate) fn payment_portion(
    principal: bool,
    rate: f64,
    period: f64,
    periods: f64,
    present: f64,
    future: f64,
    due: i16,
) -> Result<f64, Fault> {
    if period < 1.0 || period > periods {
        return Err((5, "Payment period is outside the annuity"));
    }
    let payment = Annuity::Payment.evaluate(rate, periods, present, future, due)?;
    let interest = if rate == 0.0 || (due == 1 && period == 1.0) {
        0.0
    } else {
        let balance = Annuity::FutureValue.evaluate(rate, period - 1.0, payment, present, due)?;
        balance * (rate / (1.0 + rate * f64::from(due)))
    };
    finite(if principal {
        payment - interest
    } else {
        interest
    })
}

pub(crate) fn depreciation(
    cost: f64,
    salvage: f64,
    life: f64,
    period: Option<f64>,
) -> Result<f64, Fault> {
    if cost < 0.0 || salvage < 0.0 || life <= 0.0 {
        return Err((5, "Invalid asset cost, salvage value, or useful life"));
    }
    let depreciation = (cost - salvage) / life;
    let result = if let Some(period) = period {
        if period <= 0.0 || period > life {
            return Err((5, "Depreciation period is outside the useful life"));
        }
        depreciation * (2.0 * ((life - period + 1.0) / (life + 1.0)))
    } else {
        depreciation
    };
    finite(result)
}

pub(crate) fn declining_balance(
    cost: f64,
    salvage: f64,
    life: f64,
    period: f64,
    factor: f64,
) -> Result<f64, Fault> {
    if cost < 0.0 || salvage < 0.0 || life <= 0.0 || period <= 0.0 || period > life || factor <= 0.0
    {
        return Err((5, "Invalid declining balance depreciation arguments"));
    }
    let rate = (factor / life).min(1.0);
    let prior_periods = (period - 1.0).max(0.0);
    let opening = if prior_periods == 0.0 {
        cost
    } else {
        cost * (prior_periods * (-rate).ln_1p()).exp()
    };
    finite((opening * rate).min((opening - salvage).max(0.0)))
}

pub(crate) fn net_present_value(
    rate: f64,
    values: impl DoubleEndedIterator<Item = f64>,
) -> Result<f64, Fault> {
    if rate == -1.0 {
        return Err((5, "Cash flows cannot be discounted at a rate of -1"));
    }
    // Horner form discounts the first cash flow by one period and avoids
    // computing (1 + rate)^n for each element.
    let total = values
        .rev()
        .fold(0.0, |future, value| (value + future) / (1.0 + rate));
    finite(total)
}

fn finite(value: f64) -> Result<f64, Fault> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err((6, "Financial result overflow"))
    }
}

pub(crate) fn modified_internal_rate(
    finance_rate: f64,
    reinvest_rate: f64,
    values: impl ExactSizeIterator<Item = f64>,
) -> Result<f64, Fault> {
    if finance_rate <= -1.0 || reinvest_rate <= -1.0 || values.len() < 2 {
        return Err((5, "Invalid rates or number of cash flows for MIRR"));
    }
    let periods = (values.len() - 1) as f64;
    let finance = finance_rate.ln_1p();
    let reinvestment = reinvest_rate.ln_1p();
    let (mut outflows, mut inflows) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for (index, value) in values.enumerate() {
        let index = index as f64;
        if value < 0.0 {
            outflows = log_sum(outflows, (-value).ln() - index * finance);
        } else if value > 0.0 {
            inflows = log_sum(inflows, value.ln() + (periods - index) * reinvestment);
        }
    }
    if outflows == f64::NEG_INFINITY || inflows == f64::NEG_INFINITY {
        return Err((5, "MIRR requires both incoming and outgoing cash flows"));
    }
    finite(((inflows - outflows) / periods).exp_m1())
}

// Keep discounting and compounding in log space before taking the period root.
// This preserves a finite rate when the intermediate cash values exceed Double.
fn log_sum(left: f64, right: f64) -> f64 {
    let larger = left.max(right);
    larger + (left.min(right) - larger).exp().ln_1p()
}

pub(crate) fn internal_rate(
    values: &mut [f64],
    guess: f64,
    remaining: &mut usize,
) -> Result<f64, Fault> {
    let maximum = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let minimum = values.iter().copied().fold(f64::INFINITY, f64::min);
    if maximum <= 0.0 || minimum >= 0.0 {
        return Err((5, "IRR requires both incoming and outgoing cash flows"));
    }
    // Zeros at either end do not affect the root. Remove them before
    // evaluating the scaled objective at extreme positive or negative rates.
    let first = values.iter().position(|&value| value != 0.0).unwrap();
    let last = values.iter().rposition(|&value| value != 0.0).unwrap();
    let values = &mut values[first..=last];
    let scale = maximum.max(-minimum);
    for value in &mut *values {
        *value /= scale;
    }
    solve_rate(guess, |log_growth| {
        *remaining = remaining
            .checked_sub(values.len())
            .ok_or((28, "Execution limit exceeded"))?;
        let multiplier = (-log_growth.abs()).exp();
        // Use a multiplier at most one. For negative rates, scale the cash
        // flows to the final period instead of the first; the zero is the same.
        let (mut balance, mut slope) = (0.0, 0.0);
        if log_growth >= 0.0 {
            for &value in values.iter().rev() {
                slope = (slope - balance) * multiplier;
                balance = balance * multiplier + value;
            }
        } else {
            for &value in values.iter() {
                slope = (slope + balance) * multiplier;
                balance = balance * multiplier + value;
            }
        }
        Ok((balance, slope))
    })
}

pub(crate) fn annuity_rate(
    periods: f64,
    payment: f64,
    present: f64,
    future: f64,
    due: i16,
    guess: f64,
) -> Result<f64, Fault> {
    if periods <= 0.0 || !matches!(due, 0 | 1) {
        return Err((5, "Invalid annuity periods or payment timing"));
    }
    if payment.max(present).max(future) <= 0.0 || payment.min(present).min(future) >= 0.0 {
        return Err((5, "Annuity requires both incoming and outgoing cash flows"));
    }
    let scale = payment.abs().max(present.abs()).max(future.abs());
    let (payment, present, future) = (payment / scale, present / scale, future / scale);
    let balance = |log_growth: f64| {
        if log_growth == 0.0 {
            return present + payment * periods + future;
        }
        let rate = log_growth.exp_m1();
        let exponent = periods * log_growth;
        let timing = 1.0 / rate + f64::from(due);
        if exponent > 0.0 {
            present - payment * timing * (-exponent).exp_m1() + future * (-exponent).exp()
        } else {
            present * exponent.exp() + payment * timing * exponent.exp_m1() + future
        }
    };
    solve_rate(guess, |log_growth| {
        let step = 1e-5 * log_growth.abs().max(1.0);
        let slope = (balance(log_growth + step) - balance(log_growth - step)) / (2.0 * step);
        Ok((balance(log_growth), slope))
    })
}

fn solve_rate(
    guess: f64,
    mut evaluate: impl FnMut(f64) -> Result<(f64, f64), Fault>,
) -> Result<f64, Fault> {
    const NO_SOLUTION: Fault = (5, "The interest rate did not converge");

    if !guess.is_finite() || guess <= -1.0 {
        return Err((5, "The interest rate guess must be greater than -1"));
    }
    let mut point = guess.ln_1p();
    for _ in 0..20 {
        let (balance, slope) = evaluate(point)?;
        if balance == 0.0 {
            let rate = point.exp_m1();
            return if rate.is_finite() && rate > -1.0 {
                Ok(rate)
            } else {
                Err(NO_SOLUTION)
            };
        }
        if slope == 0.0 || !slope.is_finite() || !balance.is_finite() {
            return Err(NO_SOLUTION);
        }
        let step = balance / slope;
        point -= step;
        if !point.is_finite() {
            return Err(NO_SOLUTION);
        }
        if step.abs() <= 1e-10 {
            let rate = point.exp_m1();
            return if rate.is_finite() && rate > -1.0 {
                Ok(rate)
            } else {
                Err(NO_SOLUTION)
            };
        }
    }
    Err(NO_SOLUTION)
}
