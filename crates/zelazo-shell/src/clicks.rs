/// Presses closer together than this, in time and in place, count as a double or triple click.
const INTERVAL_MS: u64 = 400;

/// What a press is made with: a finger never lands twice on the same spot, a mouse stays where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PressedWith {
    Mouse,
    Finger,
}

impl PressedWith {
    /// How far the next press of a double click may be. For a finger half of a target of 48, so that two taps on
    /// neighbours stay two taps.
    fn reach(self) -> f32 {
        match self {
            Self::Mouse => 4.0,
            Self::Finger => 24.0,
        }
    }

    /// How far a press may go before its release and still be a click: beyond it a finger scrolls.
    fn wander(self) -> f32 {
        match self {
            Self::Mouse => 4.0,
            Self::Finger => 10.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Press {
    at_ms: u64,
    x: f32,
    y: f32,
    number: u8,
}

impl Press {
    fn is_within(&self, distance: f32, x: f32, y: f32) -> bool {
        (x - self.x).abs() <= distance && (y - self.y).abs() <= distance
    }
}

/// Tells which press in a row a button press is: 1, 2 (double click), 3 (triple click), then 1 again.
#[derive(Clone, Copy, Debug, Default)]
pub struct ClickCounter {
    last: Option<Press>,
}

impl ClickCounter {
    pub fn press(&mut self, with: PressedWith, at_ms: u64, x: f32, y: f32) -> u8 {
        let number = match self.last {
            Some(last)
                if last.number < 3
                    && at_ms.saturating_sub(last.at_ms) <= INTERVAL_MS
                    && last.is_within(with.reach(), x, y) =>
            {
                last.number + 1
            }
            _ => 1,
        };
        self.last = Some(Press { at_ms, x, y, number });
        number
    }

    /// The press ended here: a drag or a swipe is no click, so the next press is a first one.
    pub fn release(&mut self, with: PressedWith, x: f32, y: f32) {
        self.last = self.last.filter(|press| press.is_within(with.wander(), x, y));
    }

    /// The press was taken away.
    pub fn cancel(&mut self) {
        self.last = None;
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
            .map(|time| counter.press(PressedWith::Mouse, time, 10.0, 10.0))
            .collect();
        assert_eq!(counts, [1, 2, 3, 1, 2]);
    }

    #[test]
    fn a_pause_or_a_move_starts_a_new_click() {
        let mut counter = ClickCounter::default();
        assert_eq!(counter.press(PressedWith::Mouse, 0, 10.0, 10.0), 1);
        assert_eq!(counter.press(PressedWith::Mouse, 401, 10.0, 10.0), 1, "too late");
        assert_eq!(counter.press(PressedWith::Mouse, 500, 15.0, 10.0), 1, "too far");
        assert_eq!(counter.press(PressedWith::Mouse, 600, 16.0, 11.0), 2);
        counter.release(PressedWith::Mouse, 30.0, 11.0);
        assert_eq!(counter.press(PressedWith::Mouse, 700, 16.0, 11.0), 1, "that was a drag");
    }
}
