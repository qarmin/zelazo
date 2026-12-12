/// Presses closer together than this, in time and in place, count as a double or triple click.
const INTERVAL_MS: u64 = 400;
const DISTANCE: f32 = 4.0;

/// Tells which press in a row a button press is: 1, 2 (double click), 3 (triple click), then 1 again.
#[derive(Clone, Copy, Debug, Default)]
pub struct ClickCounter {
    last: Option<(u64, f32, f32, u8)>,
}

impl ClickCounter {
    pub fn press(&mut self, at_ms: u64, x: f32, y: f32) -> u8 {
        let count = match self.last {
            Some((time, last_x, last_y, count))
                if count < 3
                    && at_ms.saturating_sub(time) <= INTERVAL_MS
                    && (x - last_x).abs() <= DISTANCE
                    && (y - last_y).abs() <= DISTANCE =>
            {
                count + 1
            }
            _ => 1,
        };
        self.last = Some((at_ms, x, y, count));
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_presses_on_one_spot_count_up_to_three_and_start_over() {
        let mut counter = ClickCounter::default();
        let counts: Vec<u8> = [0, 100, 200, 300, 400]
            .into_iter()
            .map(|time| counter.press(time, 10.0, 10.0))
            .collect();
        assert_eq!(counts, [1, 2, 3, 1, 2]);
    }

    #[test]
    fn a_pause_or_a_move_starts_a_new_click() {
        let mut counter = ClickCounter::default();
        assert_eq!(counter.press(0, 10.0, 10.0), 1);
        assert_eq!(counter.press(401, 10.0, 10.0), 1, "too late");
        assert_eq!(counter.press(500, 15.0, 10.0), 1, "too far");
        assert_eq!(counter.press(600, 16.0, 11.0), 2);
    }
}
