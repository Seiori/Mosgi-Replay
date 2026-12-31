use super::zoom::View;
use crate::ui::{BAD, GOOD, MUTED, thousands};
use gpui::{Bounds, PathBuilder, Pixels, Window, fill, point, px, rgb, rgba, size};

pub const EDGE: f32 = 4.;
const SMALLEST_RANGE: f64 = 1000.;
const STEPS: [f64; 6] = [500., 1000., 2000., 5000., 10_000., 20_000.];
const MOST_STEPS: f64 = 4.;

pub fn at(gold: &[(f64, f64)], seconds: f64) -> Option<f64> {
    let after = gold.partition_point(|(time, _)| *time <= seconds);
    let (from, value) = *gold.get(after.checked_sub(1)?)?;
    let Some((to, next)) = gold.get(after) else {
        return (seconds - from < 1.).then_some(value);
    };
    Some(value + (next - value) * (seconds - from) / (to - from))
}

pub fn lead(gold: &[(f64, f64)], seconds: f64) -> Option<(String, u32)> {
    let lead = at(gold, seconds)?;
    let (sign, ink) = match lead {
        ..=-50. => ("-", BAD),
        50.0.. => ("+", GOOD),
        _ => return Some(("Even".into(), MUTED)),
    };
    Some((format!("{sign}{} gold", thousands(lead.abs())), ink))
}

pub fn down(value: f64, [lowest, highest]: [f64; 2], height: f32) -> f32 {
    EDGE + (height - EDGE * 2.) * ((highest - value) / (highest - lowest)) as f32
}

pub fn steps([lowest, highest]: [f64; 2]) -> Vec<f64> {
    let enough = |step: &f64| (highest - lowest) / step <= MOST_STEPS;
    let step = STEPS
        .into_iter()
        .find(enough)
        .unwrap_or(STEPS[STEPS.len() - 1]);
    let (first, last) = (
        (lowest / step).ceil() as i32,
        (highest / step).floor() as i32,
    );
    (first..=last)
        .filter(|times| *times != 0)
        .map(|times| f64::from(times) * step)
        .collect()
}

pub fn fitted(gold: &[(f64, f64)]) -> [f64; 2] {
    let values = || gold.iter().map(|(_, value)| *value);
    [
        values().fold(0., f64::min),
        values().fold(SMALLEST_RANGE, f64::max),
    ]
}

pub fn paint(
    gold: &[(f64, f64)],
    view: View,
    marked: f64,
    range: [f64; 2],
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    if view.length <= 0. {
        return;
    }
    let runs = runs(gold, view);
    let [lowest, highest] = range;
    let height = bounds.size.height - px(EDGE * 2.);
    let middle = bounds.top() + px(EDGE) + height * (highest / (highest - lowest)) as f32;
    let x = |seconds: f64| bounds.left() + bounds.size.width * view.share(seconds) as f32;
    let y = |value: f64| middle - height * (value / (highest - lowest)) as f32;
    let flat = |left: Pixels, top: Pixels, width: Pixels, height: Pixels| {
        Bounds::new(point(left, top), size(width, height))
    };
    for part in &runs {
        let (Some(first), Some(last)) = (part.first(), part.last()) else {
            continue;
        };
        let ahead = part.iter().map(|(_, value)| value).sum::<f64>() >= 0.;
        let (stroke, area) = if ahead {
            (GOOD, 0x03aceb2e)
        } else {
            (BAD, 0xff4d5a2e)
        };
        let mut under = PathBuilder::fill();
        let mut over = PathBuilder::stroke(px(2.));
        under.move_to(point(x(first.0), middle));
        over.move_to(point(x(first.0), y(first.1)));
        for (seconds, value) in part {
            under.line_to(point(x(*seconds), y(*value)));
            over.line_to(point(x(*seconds), y(*value)));
        }
        under.line_to(point(x(last.0), middle));
        under.close();
        if let Ok(path) = under.build() {
            window.paint_path(path, rgba(area));
        }
        if let Ok(path) = over.build() {
            window.paint_path(path, rgb(stroke));
        }
    }
    if !view.shows(marked) {
        return;
    }
    window.paint_quad(fill(
        flat(x(marked), bounds.top(), px(1.), bounds.size.height),
        rgba(0xffffff80),
    ));
    if let Some(value) = at(gold, marked) {
        let dot = flat(x(marked) - px(4.), y(value) - px(4.), px(8.), px(8.));
        window.paint_quad(fill(dot, gpui::white()).corner_radii(px(4.)));
    }
}

fn runs(gold: &[(f64, f64)], view: View) -> Vec<Vec<(f64, f64)>> {
    let edge = |seconds: f64| at(gold, seconds).map(|value| (seconds, value));
    let inside = gold
        .iter()
        .copied()
        .filter(|(seconds, _)| *seconds > view.from && *seconds < view.end());
    let mut runs: Vec<Vec<(f64, f64)>> = Vec::new();
    for (seconds, value) in edge(view.from)
        .into_iter()
        .chain(inside)
        .chain(edge(view.end()))
    {
        let Some(run) = runs.last_mut() else {
            runs.push(vec![(seconds, value)]);
            continue;
        };
        let side: f64 = run.iter().map(|(_, value)| value).sum();
        let (before, last) = run[run.len() - 1];
        if side * value < 0. {
            let crossing = (before + (seconds - before) * last / (last - value), 0.);
            run.push(crossing);
            runs.push(vec![crossing, (seconds, value)]);
        } else {
            run.push((seconds, value));
        }
    }
    runs
}
