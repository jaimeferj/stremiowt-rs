//! Milliseconds, and what the relay's say. They start again after 49 days, so only differences mean something.

use std::collections::VecDeque;

use tokio::time::Instant;

/// How many answers the guess is made from.
const ANSWERS: usize = 8;

/// Our own, which no change of the time of day moves.
#[derive(Clone, Copy, Debug)]
pub struct Clock(Instant);

impl Clock {
    pub fn start() -> Self {
        Self(Instant::now())
    }

    pub fn now(&self) -> u32 {
        self.at(Instant::now())
    }

    pub fn at(&self, moment: Instant) -> u32 {
        moment.duration_since(self.0).as_millis() as u32
    }
}

/// How long ago `then` was; 0 when it is still to come.
pub fn since(now: u32, then: u32) -> u32 {
    (now.wrapping_sub(then) as i32).max(0) as u32
}

/// The relay's clock, seen from a guest. The answer that took the shortest is the one least held up on the way, and
/// both ways are taken to be equally long.
#[derive(Debug, Default)]
pub struct RelayClock {
    /// Round trip, and how far the relay's clock is ahead of ours.
    answers: VecDeque<(u32, u32)>,
}

impl RelayClock {
    /// The relay said that it was `time` in answer to what we said at `asked`, and it is `now`. All but `time` are ours.
    pub fn answered(&mut self, asked: u32, time: u32, now: u32) {
        let trip = since(now, asked);
        if self.answers.len() == ANSWERS {
            self.answers.pop_front();
        }
        let ahead = time.wrapping_sub(asked.wrapping_add(trip / 2));
        self.answers.push_back((trip, ahead));
    }

    fn best(&self) -> Option<(u32, u32)> {
        // Among equals the last one, because the two clocks may not run equally fast.
        self.answers
            .iter()
            .rev()
            .min_by_key(|(trip, _)| *trip)
            .copied()
    }

    /// Round trip of the sample used by `there`, not an estimate of the next trip.
    pub fn best_rtt(&self) -> Option<u32> {
        self.best().map(|(trip, _)| trip)
    }

    /// What it says there when ours says `here`.
    pub fn there(&self, here: u32) -> u32 {
        here.wrapping_add(self.best().map_or(0, |(_, ahead)| ahead))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_quickest_answer_counts_and_old_ones_are_forgotten() {
        let mut relay = RelayClock::default();
        // 5000 ahead. 40 ms there and back, half each way.
        relay.answered(100, 5120, 140);
        assert_eq!(relay.there(1000), 6000);
        // Held up for 300 ms on the way back.
        relay.answered(200, 5220, 540);
        assert_eq!(relay.there(1000), 6000);
        assert_eq!(relay.best_rtt(), Some(40));
        for n in 0..ANSWERS as u32 {
            relay.answered(1000 + n, 7000 + n, 1000 + n + 50);
        }
        assert_eq!(relay.there(1000), 6975);
        assert_eq!(relay.best_rtt(), Some(50));
    }

    #[test]
    fn clocks_may_start_again() {
        let mut relay = RelayClock::default();
        assert_eq!(relay.best_rtt(), None);
        relay.answered(10, u32::MAX - 5, 10);
        assert_eq!(relay.best_rtt(), Some(0));
        assert_eq!(relay.there(30), 14);
        assert_eq!(since(14, u32::MAX - 5), 20);
        assert_eq!(since(5, 14), 0, "still to come");
    }
}
