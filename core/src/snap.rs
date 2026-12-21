//! Moving plugin parameters in tidy steps of the value the plugin shows: -15.0, -15.5, -16.0 dB
//! rather than -15.0, -15.6, -16.2 dB, or 1000, 1010, 1020 Hz.
//!
//! The plugin's text for the current value is read ("-15.60 dB"), the next tidy value is worked
//! out from a step for its unit, and the 0..1 value that shows it is found by asking the plugin to
//! format candidate values. Steps grow when the encoder turns fast.

use crate::config::{General, PageSteps, UnitStep, tidy_floor};

/// Step sizes for one encoder. dB and % steps are in those units; Hz, ms and other steps are in %
/// of the value, rounded down to 1, 2.5 or 5 (x10^n).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SnapSteps {
    pub db: UnitStep,
    pub percent: UnitStep,
    pub hz: UnitStep,
    pub ms: UnitStep,
    pub other: UnitStep,
    /// A step for this encoder in the plugin's own units, whatever the unit: (slow, fast).
    pub fixed: Option<(f64, Option<f64>)>,
}

impl SnapSteps {
    pub fn new(g: &General, page: &PageSteps) -> Self {
        Self {
            db: page.db.unwrap_or(g.snap_db),
            percent: page.percent.unwrap_or(g.snap_percent),
            hz: page.hz.unwrap_or(g.snap_hz),
            ms: page.ms.unwrap_or(g.snap_ms),
            other: page.other.unwrap_or(g.snap_other),
            fixed: None,
        }
    }

    /// Steps while Shift is held: a fifth of the size.
    pub fn fine(self) -> Self {
        let f = |u: UnitStep| UnitStep { slow: u.slow / 5.0, fast: u.fast / 5.0 };
        Self {
            db: f(self.db),
            percent: f(self.percent),
            hz: f(self.hz),
            ms: f(self.ms),
            other: f(self.other),
            fixed: self.fixed.map(|(slow, fast)| (slow / 5.0, fast.map(|f| f / 5.0))),
        }
    }

    /// The step near `x` for values in `unit`, at `speed` (0 = slow, 1 = fast).
    pub fn grid(&self, unit: Unit, x: f64, speed: f64) -> Option<f64> {
        let unit_step = match unit {
            Unit::Db => self.db,
            Unit::Percent => self.percent,
            Unit::Hz => self.hz,
            Unit::Ms => self.ms,
            Unit::Other => self.other,
        };
        let g = match self.fixed {
            Some((slow, fast)) => {
                let fast = fast.unwrap_or(slow * unit_step.ratio());
                UnitStep { slow, fast }.at(speed, true)
            }
            None if unit.relative() => tidy_floor(x.abs() * unit_step.at(speed, false) / 100.0),
            None => unit_step.at(speed, true),
        };
        (g > 0.0 && g.is_finite()).then_some(g)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Unit {
    Db,
    Percent,
    Hz,
    Ms,
    Other,
}

impl Unit {
    /// Steps in % of the value (for values that span several powers of ten).
    fn relative(self) -> bool {
        matches!(self, Unit::Hz | Unit::Ms | Unit::Other)
    }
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
    let unit = text[end..].trim().to_ascii_lowercase();
    // Note values ("1/4", "1/8 T") aren't numbers to step through.
    if unit.starts_with('/') {
        return None;
    }
    Some(match unit.as_str() {
        u if u.starts_with("db") => (number, Unit::Db),
        "%" => (number, Unit::Percent),
        "hz" => (number, Unit::Hz),
        "khz" => (number * 1000.0, Unit::Hz),
        "ms" => (number, Unit::Ms),
        "s" | "sec" => (number * 1000.0, Unit::Ms),
        _ => (number, Unit::Other),
    })
}

/// Next grid point past `x` after `ticks` steps of `g` (lands on the grid even when `x` is between points).
pub fn step_on_grid(x: f64, ticks: f64, g: f64) -> f64 {
    let pos = x / g;
    let base = if ticks > 0.0 { (pos + 1e-6).floor() } else { (pos - 1e-6).ceil() };
    (base + ticks) * g
}

/// Binary search along `from -> to` for where `pred` starts to hold (it holds at the far end).
fn first(pred: impl Fn(f64) -> bool, from: f64, to: f64) -> f64 {
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..28 {
        let mid = (lo + hi) / 2.0;
        if pred(from + (to - from) * mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    from + (to - from) * hi
}

/// Works out the 0..1 value after `ticks` encoder ticks (the sign says which way the 0..1 value goes).
///
/// `format(v)` returns the plugin's text for the 0..1 value `v`, `current` is the value now,
/// `speed` how fast the encoder turns (0 = slow, 1 = fast). Returns `None` when the plugin's text
/// can't be read as a number, so the caller uses a plain 0..1 step instead.
pub fn snap(
    format: impl Fn(f64) -> Option<String>,
    current: f64,
    ticks: f64,
    speed: f64,
    steps: SnapSteps,
) -> Option<f64> {
    snap_with(&format, current, ticks, speed, steps)
}

fn snap_with(
    format: &dyn Fn(f64) -> Option<String>,
    current: f64,
    ticks: f64,
    speed: f64,
    steps: SnapSteps,
) -> Option<f64> {
    let read = |v: f64| format(v).as_deref().and_then(parse);
    let bound = if ticks > 0.0 { 1.0 } else { 0.0 };
    if ticks == 0.0 || (current - bound).abs() < 1e-12 {
        return None;
    }
    let Some((x, unit)) = read(current) else {
        // Starting on text ("-INF dB", "Off"): go to where the numbers begin, then the steps left.
        let near = first(|v| read(v).is_some(), current, bound);
        read(near)?;
        let rest = ticks - ticks.signum();
        return Some(if rest == 0.0 { near } else { snap_with(format, near, rest, speed, steps).unwrap_or(near) });
    };
    // Some knobs show text at the very end ("-INF dB", "Off"); search only up to the last number.
    let far = if read(bound).is_some() {
        bound
    } else {
        let edge = first(|v| read(v).is_none(), current, bound);
        // Step back from the first text value onto the last number.
        let back = current + (edge - current) * (1.0 - 1e-7);
        if read(edge).is_some() { edge } else { back }
    };
    let (x_end, unit_end) = read(far)?;
    if unit_end != unit || (x_end - x).abs() < 1e-12 {
        return None;
    }
    // +1 when the shown number grows as the 0..1 value moves toward `bound`.
    let sign = if x_end > x { 1.0 } else { -1.0 };

    // The step comes from the value now; at 0 (where a % of the value is nothing) from the far end.
    let g = steps.grid(unit, x, speed).or_else(|| steps.grid(unit, x_end, speed))?;
    let target = step_on_grid(x, sign * ticks.abs(), g);
    let eps = g * 1e-6;
    if sign * (x_end - target) < -eps {
        // Past the last number: all the way to the end of the range ("-INF dB", "Off").
        return Some(bound);
    }

    let start = first(|v| read(v).is_some_and(|(y, _)| sign * (y - target) >= -eps), current, far);
    // Land in the middle of the stretch that shows the value reached, not on its edge.
    let (shown, _) = read(start)?;
    let end = first(|v| read(v).is_none_or(|(y, _)| sign * (y - shown) > eps), start, far);
    Some((start + end) / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps() -> SnapSteps {
        SnapSteps::new(&General::default(), &PageSteps::default())
    }

    fn threshold(v: f64) -> Option<String> {
        Some(format!("{:.2} dB", -60.0 + 60.0 * v))
    }

    fn shown(v: f64) -> f64 {
        parse(&threshold(v).unwrap()).unwrap().0
    }

    /// 20 Hz .. 20 kHz, logarithmic, shown as Hz below 1 kHz and kHz above.
    fn freq(v: f64) -> Option<String> {
        let hz = 20.0 * 1000f64.powf(v);
        Some(if hz < 1000.0 { format!("{hz:.1} Hz") } else { format!("{:.2} kHz", hz / 1000.0) })
    }

    fn hz(v: f64) -> f64 {
        parse(&freq(v).unwrap()).unwrap().0
    }

    fn v_for_hz(hz: f64) -> f64 {
        (hz / 20.0).log10() / 3.0
    }

    #[test]
    fn parses_plugin_text() {
        assert_eq!(parse("-15.60 dB"), Some((-15.6, Unit::Db)));
        assert_eq!(parse("\u{2212}3.0dB"), Some((-3.0, Unit::Db)));
        assert_eq!(parse("+2.5 dBFS"), Some((2.5, Unit::Db)));
        assert_eq!(parse("35 %"), Some((35.0, Unit::Percent)));
        assert_eq!(parse("1.20 kHz"), Some((1200.0, Unit::Hz)));
        assert_eq!(parse("250 Hz"), Some((250.0, Unit::Hz)));
        assert_eq!(parse("1.5 s"), Some((1500.0, Unit::Ms)));
        assert_eq!(parse("2.0:1"), Some((2.0, Unit::Other)));
        assert_eq!(parse("-INF dB"), None);
        assert_eq!(parse("Bell"), None);
        assert_eq!(parse("1/4"), None);
        assert_eq!(parse("1/8 T"), None);
    }

    #[test]
    fn tidy_steps() {
        assert_eq!(tidy_floor(20.0), 10.0);
        assert_eq!(tidy_floor(250.0), 250.0);
        assert_eq!(tidy_floor(70.0), 50.0);
        assert_eq!(tidy_floor(0.4), 0.25);
        let s = steps();
        assert_eq!(s.grid(Unit::Hz, 1000.0, 0.0), Some(10.0));
        assert_eq!(s.grid(Unit::Hz, 1000.0, 1.0), Some(250.0));
        assert_eq!(s.grid(Unit::Hz, 1000.0, 0.5), Some(50.0));
        assert_eq!(s.grid(Unit::Hz, 5000.0, 0.0), Some(100.0));
        assert_eq!(s.grid(Unit::Hz, 60.0, 0.0), Some(1.0));
        assert_eq!(s.grid(Unit::Db, -15.0, 0.0), Some(0.5));
        assert_eq!(s.grid(Unit::Db, -15.0, 0.5), Some(1.0));
        assert_eq!(s.grid(Unit::Db, -15.0, 1.0), Some(3.0));
    }

    #[test]
    fn steps_land_on_half_db() {
        let new = snap(threshold, 0.75, -1.0, 0.0, steps()).unwrap();
        assert_eq!(shown(new), -15.5);
        let newer = snap(threshold, new, -1.0, 0.0, steps()).unwrap();
        assert_eq!(shown(newer), -16.0);
        // From an untidy value it goes to the next tidy one.
        let v = (60.0 - 15.6) / 60.0;
        assert_eq!(shown(snap(threshold, v, 1.0, 0.0, steps()).unwrap()), -15.5);
        assert_eq!(shown(snap(threshold, v, -1.0, 0.0, steps()).unwrap()), -16.0);
        // Several ticks at once, and Shift.
        assert_eq!(shown(snap(threshold, 0.75, 3.0, 0.0, steps()).unwrap()), -13.5);
        assert_eq!(shown(snap(threshold, 0.75, -1.0, 0.0, steps().fine()).unwrap()), -15.1);
    }

    #[test]
    fn turning_fast_takes_bigger_steps() {
        assert_eq!(shown(snap(threshold, 0.75, -1.0, 1.0, steps()).unwrap()), -18.0);
        let v = v_for_hz(1000.0);
        assert_eq!(hz(snap(freq, v, 1.0, 0.0, steps()).unwrap()), 1010.0);
        assert_eq!(hz(snap(freq, v, 1.0, 0.5, steps()).unwrap()), 1050.0);
        assert_eq!(hz(snap(freq, v, 1.0, 1.0, steps()).unwrap()), 1250.0);
        assert_eq!(hz(snap(freq, v, -1.0, 1.0, steps()).unwrap()), 750.0);
    }

    #[test]
    fn frequencies_land_on_round_numbers() {
        // Shown as 4.57 kHz: 2 % is 91 Hz, so steps of 50 Hz.
        let v = v_for_hz(4567.0);
        assert_eq!(hz(snap(freq, v, 1.0, 0.0, steps()).unwrap()), 4600.0);
        assert_eq!(hz(snap(freq, v, -1.0, 0.0, steps()).unwrap()), 4550.0);
        let v = v_for_hz(632.5);
        assert_eq!(hz(snap(freq, v, 1.0, 0.0, steps()).unwrap()), 640.0);
    }

    #[test]
    fn page_and_encoder_steps_override_general() {
        let page = PageSteps { db: Some(UnitStep { slow: 0.1, fast: 1.0 }), ..Default::default() };
        let s = SnapSteps::new(&General::default(), &page);
        assert_eq!(shown(snap(threshold, 0.75, 1.0, 0.0, s).unwrap()), -14.9);
        let s = SnapSteps { fixed: Some((2.0, None)), ..steps() };
        assert_eq!(shown(snap(threshold, 0.75, 1.0, 0.0, s).unwrap()), -14.0);
        // Fast defaults to the unit's speed-up (x6 for dB): steps of 12 dB, on multiples of 12.
        assert_eq!(shown(snap(threshold, 0.75, 1.0, 1.0, s).unwrap()), -12.0);
        assert_eq!(shown(snap(threshold, 0.5, 1.0, 1.0, s).unwrap()), -24.0);
        let s = SnapSteps { fixed: Some((2.0, Some(4.0))), ..steps() };
        assert_eq!(shown(snap(threshold, 0.5, 1.0, 1.0, s).unwrap()), -28.0);
    }

    #[test]
    fn stops_at_the_end_of_the_range() {
        let v = (60.0 - 0.2) / 60.0;
        assert_eq!(shown(snap(threshold, v, 1.0, 0.0, steps()).unwrap()), 0.0);
        assert_eq!(snap(threshold, 1.0, 1.0, 0.0, steps()), None);
    }

    #[test]
    fn reversed_parameters_work() {
        let reversed = |v: f64| threshold(1.0 - v);
        let new = snap(reversed, 0.25, 1.0, 0.0, steps()).unwrap();
        assert_eq!(shown(1.0 - new), -15.5);
    }

    #[test]
    fn text_at_the_end_of_the_range_is_skipped() {
        // Like Pro-C 2's Dry knob: "-INF dB" at the bottom, numbers above.
        let dry = |v: f64| Some(if v < 0.01 { "-INF dB".into() } else { format!("{:.2} dB", -80.0 + 116.0 * v) });
        let db = |v: f64| parse(&dry(v).unwrap()).map(|p| p.0);
        let s = steps();
        assert_eq!(db(snap(dry, 0.5, -1.0, 0.0, s).unwrap()), Some(-22.5));
        assert_eq!(db(snap(dry, 0.02, -1.0, 0.0, s).unwrap()), Some(-78.0));
        // Numbers stop at -78.84 dB, so the next step down goes to -INF.
        assert_eq!(snap(dry, 0.012, -1.0, 0.0, s), Some(0.0));
        // And back up from -INF comes to the first number, then tidy values.
        let up = snap(dry, 0.0, 1.0, 0.0, s).unwrap();
        assert!(db(up).unwrap() < -78.8);
        assert_eq!(db(snap(dry, up, 1.0, 0.0, s).unwrap()), Some(-78.5));
    }

    #[test]
    fn values_starting_at_zero_still_move() {
        let ms = |v: f64| Some(format!("{:.1} ms", 100.0 * v));
        let n = |v: f64| parse(&ms(v).unwrap()).unwrap().0;
        // 2 % of the far end (100 ms) is 2 ms, tidied to 1 ms.
        assert_eq!(n(snap(ms, 0.0, 1.0, 0.0, steps()).unwrap()), 1.0);
    }

    #[test]
    fn text_that_is_not_a_number_is_left_alone() {
        assert_eq!(snap(|_| Some("Bell".into()), 0.5, 1.0, 0.0, steps()), None);
        assert_eq!(snap(|_| None, 0.5, 1.0, 0.0, steps()), None);
    }
}
