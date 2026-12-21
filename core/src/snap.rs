//! Rounding plugin parameters to tidy values as shown by the plugin ("-15.50 dB" rather than "-15.60 dB").
//!
//! The encoder still moves the parameter's 0..1 value by its usual step. The value the plugin then
//! shows is rounded to a step for its unit, and the 0..1 value that shows exactly that is looked up
//! by asking the plugin to format candidate values.

/// How finely values are rounded, per unit.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SnapSteps {
    /// Values in dB.
    pub db: f64,
    /// Values in %.
    pub percent: f64,
    /// Any other number (Hz, ms, ratio, ...) keeps this many significant digits.
    pub digits: u32,
    /// One step for this encoder whatever the unit (set per encoder).
    pub fixed: Option<f64>,
}

impl SnapSteps {
    /// Steps while Shift is held: a fifth of the size, one digit more.
    pub fn fine(self) -> Self {
        Self {
            db: self.db / 5.0,
            percent: self.percent / 5.0,
            digits: self.digits + 1,
            fixed: self.fixed.map(|f| f / 5.0),
        }
    }

    /// The step size near `x` for values in `unit`.
    fn grid(&self, unit: Unit, x: f64) -> Option<f64> {
        if let Some(f) = self.fixed {
            return (f > 0.0).then_some(f);
        }
        let g = match unit {
            Unit::Db => self.db,
            Unit::Percent => self.percent,
            Unit::Other => {
                if self.digits == 0 {
                    return None;
                }
                let x = x.abs();
                if x < 1e-9 {
                    return None;
                }
                10f64.powi(x.log10().floor() as i32 + 1 - self.digits as i32)
            }
        };
        (g > 0.0).then_some(g)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Unit {
    Db,
    Percent,
    Other,
}

/// Reads the number from a plugin's value text, e.g. "-15.60 dB", "1.20 kHz", "2.0:1", "35 %".
/// kHz is turned into Hz and seconds into milliseconds, so values keep growing across the change of unit.
pub fn parse(text: &str) -> Option<(f64, Unit)> {
    let text = text.trim().replace('\u{2212}', "-");
    let end = text
        .char_indices()
        .find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || ((c == '-' || c == '+') && i == 0)))
        .map_or(text.len(), |(i, _)| i);
    let number: f64 = text[..end].parse().ok()?;
    if !number.is_finite() {
        return None;
    }
    let unit = text[end..].trim();
    let lower = unit.to_ascii_lowercase();
    Some(match lower.as_str() {
        u if u.starts_with("db") => (number, Unit::Db),
        "%" => (number, Unit::Percent),
        "khz" => (number * 1000.0, Unit::Other),
        "s" | "sec" => (number * 1000.0, Unit::Other),
        _ => (number, Unit::Other),
    })
}

/// Next grid point past `x` after `ticks` steps of `g` (lands on the grid even when `x` is between points).
pub fn step_on_grid(x: f64, ticks: f64, g: f64) -> f64 {
    let pos = x / g;
    let base = if ticks > 0.0 { (pos + 1e-6).floor() } else { (pos - 1e-6).ceil() };
    (base + ticks) * g
}

/// Works out the 0..1 value for one encoder move.
///
/// `format(v)` returns the plugin's text for the 0..1 value `v`. `current` is the value now and
/// `proposed` the value after the usual step. Returns `None` when the plugin's text can't be read
/// as a number, so the caller falls back to `proposed`.
pub fn snap(format: impl Fn(f64) -> Option<String>, current: f64, proposed: f64, steps: SnapSteps) -> Option<f64> {
    let read = |v: f64| format(v).as_deref().and_then(parse);
    let up = proposed > current;
    let bound = if up { 1.0 } else { 0.0 };
    if (current - bound).abs() < 1e-12 || (proposed - current).abs() < 1e-12 {
        return None;
    }
    let Some((x, unit)) = read(current) else {
        // Starting on text ("-INF dB", "Off"): start from where the numbers begin.
        let at = |t: f64| current + (bound - current) * t;
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..28 {
            let mid = (lo + hi) / 2.0;
            if read(at(mid)).is_some() {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        let near = at(hi);
        read(near)?;
        let past = if up { proposed.max(near + 1e-9) } else { proposed.min(near - 1e-9) };
        return snap(format, near, past.clamp(0.0, 1.0), steps).or(Some(near));
    };
    // Some knobs show text at the very end ("-INF dB", "Off"); search only up to the last number.
    let far = if read(bound).is_some() {
        bound
    } else {
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..28 {
            let mid = (lo + hi) / 2.0;
            if read(current + (bound - current) * mid).is_some() {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        current + (bound - current) * lo
    };
    let (x_end, unit_end) = read(far)?;
    if unit_end != unit || (x_end - x).abs() < 1e-12 {
        return None;
    }
    // +1 when the shown number grows as the 0..1 value moves toward `bound`.
    let sign = if x_end > x { 1.0 } else { -1.0 };

    // A step into the text part counts as reaching the last number.
    let x_new = read(proposed).map_or(x_end, |p| p.0);
    let g = steps.grid(unit, x_new).or_else(|| steps.grid(unit, x))?;
    let mut target = (x_new / g).round() * g;
    if sign * (target - x) <= g * 1e-6 {
        let g = steps.grid(unit, x).unwrap_or(g);
        target = step_on_grid(x, sign, g);
    }
    if sign * (x_end - target) < 0.0 {
        // Past the last number: all the way to the end ("-INF dB", "Off").
        return Some(bound);
    }

    // Where along current -> far the shown number first reaches `pred`.
    let at = |t: f64| current + (far - current) * t;
    let first = |pred: &dyn Fn(f64) -> bool| {
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..28 {
            let mid = (lo + hi) / 2.0;
            if read(at(mid)).is_some_and(|(y, _)| pred(y)) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        hi
    };
    let eps = g * 1e-6;
    let start = first(&|y| sign * (y - target) >= -eps);
    // Land in the middle of the stretch that shows the value reached, not on its edge.
    let (shown, _) = read(at(start))?;
    let end = first(&|y| sign * (y - shown) > eps);
    Some(at((start + end) / 2.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEPS: SnapSteps = SnapSteps { db: 0.5, percent: 1.0, digits: 3, fixed: None };

    fn threshold(v: f64) -> Option<String> {
        Some(format!("{:.2} dB", -60.0 + 60.0 * v))
    }

    fn shown(v: f64) -> f64 {
        parse(&threshold(v).unwrap()).unwrap().0
    }

    #[test]
    fn parses_plugin_text() {
        assert_eq!(parse("-15.60 dB"), Some((-15.6, Unit::Db)));
        assert_eq!(parse("\u{2212}3.0dB"), Some((-3.0, Unit::Db)));
        assert_eq!(parse("+2.5 dBFS"), Some((2.5, Unit::Db)));
        assert_eq!(parse("35 %"), Some((35.0, Unit::Percent)));
        assert_eq!(parse("1.20 kHz"), Some((1200.0, Unit::Other)));
        assert_eq!(parse("2.0:1"), Some((2.0, Unit::Other)));
        assert_eq!(parse("-INF dB"), None);
        assert_eq!(parse("Bell"), None);
    }

    #[test]
    fn steps_land_on_half_db() {
        // -15 dB, one tick down with the usual 0.01 step (0.6 dB here).
        let v = 0.75;
        let new = snap(threshold, v, v - 0.01, STEPS).unwrap();
        assert_eq!(shown(new), -15.5);
        let newer = snap(threshold, new, new - 0.01, STEPS).unwrap();
        assert_eq!(shown(newer), -16.0);
        // From an untidy value it goes to the next tidy one.
        let v = (60.0 - 15.6) / 60.0;
        assert_eq!(shown(snap(threshold, v, v + 0.01, STEPS).unwrap()), -15.0);
        assert_eq!(shown(snap(threshold, v, v - 0.01, STEPS).unwrap()), -16.0);
    }

    #[test]
    fn small_steps_still_move_one_grid_point() {
        let v = 0.75;
        assert_eq!(shown(snap(threshold, v, v + 0.001, STEPS).unwrap()), -14.5);
        // Shift: 0.1 dB.
        assert_eq!(shown(snap(threshold, v, v - 0.001, STEPS.fine()).unwrap()), -15.1);
    }

    #[test]
    fn fixed_step_overrides_the_unit() {
        let steps = SnapSteps { fixed: Some(2.0), ..STEPS };
        assert_eq!(shown(snap(threshold, 0.75, 0.76, steps).unwrap()), -14.0);
    }

    #[test]
    fn stops_at_the_end_of_the_range() {
        let v = (60.0 - 0.2) / 60.0;
        assert_eq!(snap(threshold, v, v + 0.01, STEPS), Some(1.0));
        assert_eq!(snap(threshold, 1.0, 1.01, STEPS), None);
    }

    #[test]
    fn frequencies_keep_three_digits() {
        // 20 Hz .. 20 kHz, logarithmic, shown as Hz below 1 kHz and kHz above.
        let freq = |v: f64| {
            let hz = 20.0 * 1000f64.powf(v);
            Some(if hz < 1000.0 { format!("{hz:.1} Hz") } else { format!("{:.2} kHz", hz / 1000.0) })
        };
        let hz = |v: f64| parse(&freq(v).unwrap()).unwrap().0;
        let v = 0.5; // 632.5 Hz
        let up = snap(freq, v, v + 0.01, STEPS).unwrap();
        assert_eq!(hz(up), 678.0);
        let v = (1150.0f64 / 20.0).log10() / 3.0;
        let up = snap(freq, v, v + 0.01, STEPS).unwrap();
        assert_eq!(hz(up), 1230.0);
    }

    #[test]
    fn reversed_parameters_work() {
        let reversed = |v: f64| threshold(1.0 - v);
        let v = 0.25; // -15 dB
        let new = snap(reversed, v, v + 0.01, STEPS).unwrap();
        assert_eq!(shown(1.0 - new), -15.5);
    }

    #[test]
    fn text_at_the_end_of_the_range_is_skipped() {
        // Like Pro-C 2's Dry knob: "-INF dB" at the bottom, numbers above.
        let dry = |v: f64| Some(if v < 0.01 { "-INF dB".into() } else { format!("{:.2} dB", -80.0 + 116.0 * v) });
        let db = |v: f64| parse(&dry(v).unwrap()).map(|p| p.0);
        let v = 0.5; // -22 dB
        assert_eq!(db(snap(dry, v, v - 0.01, STEPS).unwrap()), Some(-23.0));
        let v = 0.02; // -77.68 dB
        assert_eq!(db(snap(dry, v, v - 0.001, STEPS).unwrap()), Some(-78.0));
        // Numbers stop at -78.84 dB, so the next step down goes to -INF.
        let v = 0.012;
        assert_eq!(snap(dry, v, v - 0.001, STEPS), Some(0.0));
        // And back up from -INF lands on a tidy value.
        assert_eq!(db(snap(dry, 0.0, 0.01, STEPS).unwrap()), Some(-78.5));
    }

    #[test]
    fn text_that_is_not_a_number_is_left_alone() {
        assert_eq!(snap(|_| Some("Bell".into()), 0.5, 0.51, STEPS), None);
        assert_eq!(snap(|_| None, 0.5, 0.51, STEPS), None);
    }
}
