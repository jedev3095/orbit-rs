//! Scrolling for the accounts table: rows are sized so a whole number of them
//! fills the table, and mouse-wheel steps glide to the next row boundary.
use crate::kit::*;
use gpui::{prelude::*, *};
use std::{cell::Cell, rc::Rc, time::Instant};

const TARGET_ROW: i32 = 43;
const ROW_RANGE: std::ops::RangeInclusive<i32> = 41..=47;
/// Time for the remaining distance to shrink to about a third.
const EASE_SECONDS: f32 = 0.055;
const SETTLED: f32 = 0.5;

#[derive(Default)]
struct State {
    handle: UniformListScrollHandle,
    height: Cell<f32>,
    target: Cell<Option<f32>>,
    last_frame: Cell<Option<Instant>>,
}

#[derive(Clone, Default)]
pub(super) struct TableScroll(Rc<State>);

/// Layout rounds to whole pixels, so pick the whole-pixel row height that
/// leaves the least space over, preferring one close to the usual height.
fn row_height_for(height: f32) -> f32 {
    let available = height as i32;
    if available < TARGET_ROW {
        return TARGET_ROW as f32;
    }
    let cost = |row: &i32| (available % row, (row - TARGET_ROW).abs());
    ROW_RANGE.min_by_key(cost).unwrap_or(TARGET_ROW) as f32
}

/// Where a wheel movement of `lines` should end up, in pixels from the top.
fn wheel_target(from: f32, lines: f32, row: f32, max: f32) -> f32 {
    let target = if lines.abs() >= 1. {
        ((from / row).round() - lines.round()) * row
    } else {
        from - lines * row
    };
    target.clamp(0., max.max(0.))
}

impl TableScroll {
    pub fn handle(&self) -> &UniformListScrollHandle {
        &self.0.handle
    }

    pub fn row_height(&self) -> f32 {
        row_height_for(self.0.height.get())
    }

    /// The height that holds only whole rows, once the table has been measured.
    fn list_height(&self) -> Option<f32> {
        let (available, row) = (self.0.height.get(), self.row_height());
        (available >= row).then(|| (available / row).floor() * row)
    }

    fn base(&self) -> ScrollHandle {
        self.0.handle.0.borrow().base_handle.clone()
    }

    fn position(&self) -> f32 {
        -f32::from(self.base().offset().y)
    }

    fn set_position(&self, value: f32) {
        let base = self.base();
        base.set_offset(point(base.offset().x, px(-value)));
    }

    fn measured(&self, height: f32) -> bool {
        let old = self.row_height();
        if (self.0.height.replace(height) - height).abs() < SETTLED {
            return false;
        }
        // Keep the same row at the top when the row height changes.
        self.0.target.set(None);
        self.set_position((self.position() / old).round() * self.row_height());
        true
    }

    fn wheel(&self, lines: f32) {
        let max = f32::from(self.base().max_offset().y);
        let from = self.0.target.get().unwrap_or_else(|| self.position());
        if self.0.target.get().is_none() {
            self.0.last_frame.set(Some(Instant::now()));
        }
        let target = wheel_target(from, lines, self.row_height(), max);
        self.0.target.set(Some(target));
    }

    /// Advances the glide by one frame. Returns whether another is needed.
    fn step(&self) -> bool {
        let Some(target) = self.0.target.get() else {
            return false;
        };
        let target = target.min(f32::from(self.base().max_offset().y).max(0.));
        let now = Instant::now();
        let elapsed = self
            .0
            .last_frame
            .replace(Some(now))
            .map_or(0., |last| now.duration_since(last).as_secs_f32().min(0.05));
        let position = self.position();
        let next = position + (target - position) * (1. - (-elapsed / EASE_SECONDS).exp());
        if (target - next).abs() < SETTLED {
            self.set_position(target);
            self.0.target.set(None);
            return false;
        }
        self.set_position(next);
        true
    }

    /// Wraps the list, measuring it and taking over its mouse-wheel input
    /// while `active` (no dialog or menu is covering it).
    pub fn wrap(&self, list: UniformList, active: bool, view: EntityId) -> Div {
        let list = match self.list_height() {
            Some(height) => list.h(px(height)),
            None => list.flex_1(),
        };
        let (measure, input) = (self.clone(), self.clone());
        let probe = canvas(
            move |bounds, window, _| {
                let resized = measure.measured(f32::from(bounds.size.height));
                if measure.step() || resized {
                    // Notifying during a draw can be dropped, so ask for the next frame.
                    window.on_next_frame(move |_, cx| cx.notify(view));
                }
            },
            move |bounds, _, window, _| {
                window.on_mouse_event(move |event: &ScrollEvent, phase, _, cx| {
                    let inside = bounds.contains(&event.position);
                    if phase != DispatchPhase::Capture || !active || !inside {
                        return;
                    }
                    let ScrollDelta::Lines(lines) = event.delta else {
                        return;
                    };
                    input.wheel(lines.y);
                    cx.stop_propagation();
                    cx.notify(view);
                });
            },
        );
        col()
            .relative()
            .flex_1()
            .min_h_0()
            .child(probe.absolute().size_full())
            .child(list)
    }
}

#[cfg(test)]
mod tests {
    use super::{row_height_for, wheel_target};

    #[test]
    fn rows_are_whole_pixels_and_fill_the_table() {
        assert_eq!(row_height_for(484.), 44.);
        assert_eq!(row_height_for(1152.) % 1., 0.);
        for height in [300., 484., 531., 777., 1152., 1234.] {
            let row = row_height_for(height);
            assert!((41. ..=47.).contains(&row), "{height}");
            assert!(height % row < 12., "{height}");
        }
    }

    #[test]
    fn wheel_steps_land_on_row_boundaries_and_stay_in_range() {
        assert_eq!(wheel_target(0., -3., 44., 1000.), 132.);
        assert_eq!(wheel_target(140., -3., 44., 1000.), 264.);
        assert_eq!(wheel_target(44., 3., 44., 1000.), 0.);
        assert_eq!(wheel_target(990., -3., 44., 1000.), 1000.);
    }
}
