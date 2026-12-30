//! How much of the connection a picture may take: what we offer, when to offer less, and what we accept.

use std::time::{Duration, Instant};

use iroh_live::media::NetworkSample;

use crate::wire::Quality;

const VOICE_KBPS: u64 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rung {
    pub width: u32,
    pub height: u32,
    pub kbps: u64,
}

const LADDER: [Rung; 5] = [
    Rung {
        width: 256,
        height: 144,
        kbps: 48,
    },
    Rung {
        width: 320,
        height: 180,
        kbps: 60,
    },
    Rung {
        width: 426,
        height: 240,
        kbps: 75,
    },
    Rung {
        width: 640,
        height: 360,
        kbps: 225,
    },
    Rung {
        width: 854,
        height: 480,
        kbps: 300,
    },
];

/// The largest height up to `height` that is not more than what the camera gives.
pub fn within(height: u32, camera: u32) -> u32 {
    let fits = LADDER.iter().rev().find(|rung| rung.height <= camera);
    height.min(fits.unwrap_or(&LADDER[0]).height)
}

pub fn send(settings: Quality, people: usize) -> Vec<Rung> {
    let share = u64::from(settings.upload) / people.max(1) as u64;
    let available = if people == 0 {
        u64::MAX
    } else {
        share.saturating_sub(VOICE_KBPS) * 4 / 5
    };
    let mut rungs = Vec::<Rung>::new();
    for mut rung in LADDER
        .into_iter()
        .take_while(|rung| rung.height <= settings.height)
    {
        if rung.height == settings.height && settings.bitrate != 0 {
            rung.kbps = u64::from(settings.bitrate.clamp(48, 500)).min(available);
            // The smallest one always stays. A program from before this takes a change to pictures that have none in common
            // with those before for the end of the camera, and stops looking.
            if rung.height == LADDER[0].height && rung.kbps > LADDER[0].kbps {
                rungs.push(LADDER[0]);
            }
            rungs.retain(|lower| *lower == LADDER[0] || lower.kbps < rung.kbps);
        }
        if (LADDER[0].kbps..=available).contains(&rung.kbps) {
            rungs.push(rung);
        }
    }
    rungs
}

/// How long all has to go well before we send more.
const HOLD: Duration = Duration::from_secs(8);

/// So much delay on top of the shortest one means that a connection is full.
const LATE: Duration = Duration::from_millis(100);

/// How long a full connection gets with the smallest picture, until we look again if less waits in it.
const SETTLE: Duration = Duration::from_secs(3);

/// Its delay has to be at least so much shorter by then.
const SHORTER: Duration = Duration::from_millis(5);

/// Going well for this long while we send more, the connection carries it.
const PROVEN: Duration = Duration::from_secs(30);

/// A connection that is full.
struct Full {
    since: Instant,
    /// Since when it is much too full, without a break.
    severe: Option<Instant>,
    /// What always waits in it: the shortest delay since then, without the peaks that whole pictures make.
    waiting: Duration,
    /// The same for the time before that.
    before: Option<Duration>,
}

/// Sends less while the connection to the one other person is full, and slowly more again.
#[derive(Default)]
pub struct Uplink {
    /// In kbit/s for the picture. With 0 not even the smallest one fits, and the camera waits.
    limit: Option<u64>,
    full: Option<Full>,
    clear: Option<Instant>,
    /// Since when more is really sent after going up, and what was sent before.
    raised: Option<(Instant, u64)>,
    /// What we had to come back from, and how many times in a row. Each time we wait longer before we try it again.
    too_much: u64,
    failures: u32,
    /// Since when that much is really sent, and not only offered.
    carried: Option<Instant>,
}

impl Uplink {
    /// Nothing is sent until the connection is free.
    pub fn waits(&self) -> bool {
        self.limit == Some(0)
    }

    /// The smallest one always stays on offer, also while nothing is sent.
    pub fn apply(&self, rungs: &mut Vec<Rung>) {
        let Some(limit) = self.limit else { return };
        let limit = limit.max(LADDER[0].kbps);
        while let Some(top) = rungs.last_mut() {
            if top.kbps <= limit {
                break;
            }
            let minimum = match top.height {
                480 => 225,
                360 => 150,
                240 => 75,
                180 => 60,
                _ => 48,
            };
            if limit >= minimum {
                top.kbps = limit;
                let height = top.height;
                rungs.retain(|rung| rung.height == height || rung.kbps < limit);
                rungs.dedup();
                break;
            }
            rungs.pop();
        }
    }

    /// `active` is what the picture takes now, 0 while nobody watches. Then a full connection is not our doing. While the
    /// camera waits it is 0 too, and the voice alone shows when the connection is free.
    pub fn record(
        &mut self,
        now: Instant,
        link: NetworkSample,
        estimate: Option<u64>,
        upload: u32,
        ceiling: u64,
        active: u64,
    ) {
        if active < self.too_much {
            self.carried = None;
        }
        // What went well for long is no longer a try, whatever comes after it.
        self.raised = (self.raised).filter(|(since, _)| now.duration_since(*since) < PROVEN);
        if let Some((since, before)) = &mut self.raised
            && active <= *before
        {
            *since = now;
        }
        if active == 0 && !self.waits() {
            (self.full, self.clear) = (None, None);
            return;
        }
        let delay = link
            .rtt
            .zip(link.min_rtt)
            .map(|(rtt, base)| rtt.saturating_sub(base));
        let severe = link.loss.is_some_and(|loss| loss >= 0.15)
            || delay.is_some_and(|queue| queue >= Duration::from_millis(250));
        let congested = severe
            || link.loss.is_some_and(|loss| loss >= 0.05)
            || delay.is_some_and(|queue| queue >= LATE)
            || link.send_rate.is_some_and(|rate| {
                rate > u64::from(upload) * 1000
                    || estimate.is_some_and(|capacity| capacity > 0 && rate > capacity)
            });
        if congested {
            self.clear = None;
            let waiting = delay.unwrap_or_default();
            let full = self.full.get_or_insert(Full {
                since: now,
                severe: None,
                waiting,
                before: None,
            });
            full.waiting = full.waiting.min(waiting);
            full.severe = severe.then(|| full.severe.unwrap_or(now));
            let elapsed = now.duration_since(full.since);
            let a_try = self.raised.is_some_and(|(_, before)| before == 0);
            let too_much = full
                .severe
                .is_some_and(|since| now.duration_since(since) >= Duration::from_secs(1));
            let target = if a_try && too_much {
                // Nothing was in the connection before, so this is the picture's own doing.
                0
            } else if active <= LADDER[0].kbps {
                if elapsed < SETTLE {
                    return;
                }
                // Less and less waits, so it fits: that is still from the larger picture. If little waited before too and packets
                // get lost all the same, it says nothing that it is less. Not what waits now: when a connection gets free,
                // nothing does, and what it lost just before still counts for a moment.
                if full
                    .before
                    .is_none_or(|before| before >= LATE && full.waiting + SHORTER <= before)
                {
                    (full.since, full.before) = (now, Some(full.waiting));
                    full.waiting = waiting;
                    return;
                }
                0
            } else if elapsed < Duration::from_millis(if severe { 500 } else { 1000 }) {
                return;
            } else if severe {
                48
            } else if active == 75 {
                60
            } else {
                (active * 3 / 4).max(48)
            };
            self.limit = Some(target);
            (self.full, self.carried) = (None, None);
            let raised = self.raised.take();
            if raised.is_some_and(|(_, before)| active > before) {
                self.too_much = active;
                self.failures += 1;
            }
        } else {
            self.full = None;
            if active >= self.too_much
                && now.duration_since(*self.carried.get_or_insert(now)) >= PROVEN
            {
                (self.too_much, self.failures) = (0, 0);
            }
            if link.loss.is_none() && delay.is_none() {
                self.clear = None;
            } else if let Some(limit) = self.limit {
                let next = (limit * 4).div_ceil(3).max(LADDER[0].kbps);
                let hold = if next < self.too_much {
                    HOLD
                } else {
                    HOLD * (1 << self.failures.min(4))
                };
                if now.duration_since(*self.clear.get_or_insert(now)) >= hold {
                    self.limit = (next < ceiling).then_some(next);
                    self.clear = None;
                    self.raised = Some((now, active));
                }
            }
        }
    }
}

pub fn receive(download: u32, people: usize, cameras: usize) -> u64 {
    let voice = VOICE_KBPS.saturating_mul(people as u64);
    let remaining = u64::from(download).saturating_sub(voice) * 1000;
    remaining.checked_div(cameras as u64).unwrap_or(0)
}

pub fn with_overhead(bps: u64) -> u64 {
    bps.saturating_add(bps.div_ceil(4))
}

/// What the smallest picture takes, in bit/s.
pub fn smallest() -> u64 {
    with_overhead(LADDER[0].kbps * 1000)
}

#[derive(Default)]
pub struct Overload {
    since: Option<Instant>,
    pub paused: bool,
}

impl Overload {
    pub fn record(&mut self, over: bool, now: Instant) {
        if over {
            let since = self.since.get_or_insert(now);
            self.paused |= now.duration_since(*since) >= Duration::from_secs(2);
        } else {
            self.since = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(upload: u32, people: usize, height: u32) -> Vec<Rung> {
        super::send(
            Quality {
                upload,
                height,
                ..Quality::default()
            },
            people,
        )
    }

    #[test]
    fn manual_targets_replace_only_the_top_and_never_overspend() {
        for height in [144, 180, 240, 360, 480] {
            for bitrate in [48, 60, 75, 100, 150, 225, 300, 500] {
                let settings = Quality {
                    height,
                    bitrate,
                    upload: 768,
                    ..Quality::default()
                };
                let choices = super::send(settings, 1);
                let top = choices.last().unwrap();
                assert_eq!((top.height, top.kbps), (height, u64::from(bitrate)));
                for people in 1..=7 {
                    let choices = super::send(settings, people);
                    assert!(choices.first().is_none_or(|small| *small == LADDER[0]));
                    let order = |rung: &Rung| (rung.kbps, rung.height);
                    assert!(choices.is_sorted_by(|a, b| order(a) < order(b)));
                    assert!(
                        choices
                            .iter()
                            .all(
                                |rung| (with_overhead(rung.kbps) + VOICE_KBPS) * people as u64
                                    <= 768
                            )
                    );
                }
            }
        }
        assert!(
            super::send(
                Quality {
                    bitrate: 300,
                    upload: 64,
                    ..Quality::default()
                },
                1
            )
            .is_empty()
        );
        // Each one has a name of its own, also when less of the largest is as much as the smallest.
        let mut choices = super::send(
            Quality {
                height: 144,
                bitrate: 75,
                ..Quality::default()
            },
            1,
        );
        let uplink = Uplink {
            limit: Some(48),
            ..Uplink::default()
        };
        uplink.apply(&mut choices);
        assert_eq!(choices, [LADDER[0]]);
    }

    #[test]
    fn sustained_pressure_steps_down_and_a_quiet_picture_is_not_congestion() {
        let mut uplink = Uplink::default();
        let start = Instant::now();
        let sample = |millis, loss| NetworkSample {
            rtt: Some(Duration::from_millis(millis)),
            min_rtt: Some(Duration::from_millis(50)),
            send_rate: Some(12_000),
            loss: Some(loss),
            ..NetworkSample::default()
        };
        let mut apply = |seconds, sample, active| {
            uplink.record(
                start + Duration::from_secs(seconds),
                sample,
                Some(100_000),
                256,
                75,
                active,
            );
            let mut rungs = send(256, 1, 240);
            uplink.apply(&mut rungs);
            (rungs.last().unwrap().kbps, uplink.waits())
        };
        assert_eq!(apply(0, sample(160, 0.0), 75), (75, false));
        assert_eq!(apply(1, sample(160, 0.0), 75), (60, false));
        assert_eq!(apply(2, sample(50, 0.0), 60), (60, false));
        assert_eq!(apply(9, sample(50, 0.0), 60), (60, false));
        assert_eq!(apply(10, sample(50, 0.0), 60), (75, false));
        assert_eq!(apply(11, sample(50, 0.2), 75), (75, false));
        assert_eq!(apply(12, sample(50, 0.2), 75), (48, false));
        for seconds in 13..19 {
            assert_eq!(apply(seconds, sample(50, 0.2), 48), (48, false));
        }
        // Even the smallest one is too much. It waits, but stays on offer.
        assert_eq!(apply(19, sample(50, 0.2), 48), (48, true));
        // The voice alone shows when the connection is free again.
        for seconds in 20..40 {
            assert_eq!(apply(seconds, sample(50, 0.2), 0), (48, true));
        }
        assert_eq!(apply(40, sample(50, 0.0), 0), (48, true));
        assert_eq!(apply(47, sample(50, 0.0), 0), (48, true));
        assert_eq!(apply(48, sample(50, 0.0), 0), (48, false));
        // It was free, so what waits in it now is only from the picture.
        assert_eq!(apply(49, sample(160, 0.0), 48), (48, false));
        assert_eq!(apply(50, sample(400, 0.0), 48), (48, false));
        assert_eq!(apply(51, sample(400, 0.0), 48), (48, true));

        // After it went well for long, it gets as much time as any other, also when it stops for a moment.
        let mut uplink = Uplink {
            raised: Some((start, 0)),
            ..Uplink::default()
        };
        for (seconds, active) in [(30, 0), (31, 48), (32, 48), (33, 48), (34, 48), (35, 48)] {
            let now = start + Duration::from_secs(seconds);
            uplink.record(now, sample(400, 0.0), Some(100_000), 128, 48, active);
            assert!(!uplink.waits());
        }
    }

    #[test]
    fn the_smallest_picture_stays_while_less_and_less_waits() {
        // The last one loses packets and hardly waits. Then it says nothing that the delay gets shorter.
        for (first, shorter, loss, waits) in [
            (240, 4, 0.0, false),
            (240, 0, 0.0, true),
            (90, 3, 0.2, true),
        ] {
            let mut uplink = Uplink {
                limit: Some(48),
                ..Uplink::default()
            };
            let start = Instant::now();
            // With a peak for each whole picture.
            for seconds in 0..30 {
                let delay = first - shorter * seconds + if seconds % 2 == 0 { 80 } else { 0 };
                let link = NetworkSample {
                    rtt: Some(Duration::from_millis(50 + delay)),
                    min_rtt: Some(Duration::from_millis(50)),
                    loss: Some(loss),
                    ..NetworkSample::default()
                };
                let now = start + Duration::from_secs(seconds);
                uplink.record(now, link, None, 256, 75, 48);
                assert!(waits || !uplink.waits(), "after {seconds} s");
            }
            assert_eq!(uplink.waits(), waits);
        }
    }

    #[test]
    fn what_did_not_fit_is_tried_again_less_and_less_until_it_fits() {
        let start = Instant::now();
        let mut uplink = Uplink::default();
        let mut top = 75;
        let mut raised = Vec::new();
        for seconds in 0..800 {
            // For ten minutes it carries 60, but not 75. Later there is one short trouble.
            let is_full = top == 75 && (seconds < 600 || (780..782).contains(&seconds));
            let link = NetworkSample {
                loss: Some(if is_full { 0.1 } else { 0.0 }),
                ..NetworkSample::default()
            };
            let now = start + Duration::from_secs(seconds);
            uplink.record(now, link, None, 256, 75, top);
            let mut rungs = send(256, 1, 240);
            uplink.apply(&mut rungs);
            let next = rungs.last().unwrap().kbps;
            if next > top {
                raised.push(seconds);
            }
            top = next;
        }
        assert_eq!(raised, [10, 29, 64, 131, 262, 393, 524, 655, 790]);
    }

    #[test]
    fn only_what_is_really_sent_shows_that_it_fits() {
        let start = Instant::now();
        let mut uplink = Uplink::default();
        let mut record = |seconds, loss, active| {
            let link = NetworkSample {
                loss: Some(loss),
                ..NetworkSample::default()
            };
            let now = start + Duration::from_secs(seconds);
            uplink.record(now, link, None, 256, 75, active);
            uplink.failures
        };
        // It fails right after going up, and then the other person stays with the smaller picture for a minute.
        for (seconds, loss, active) in [(0, 0.1, 75), (1, 0.1, 75), (2, 0.0, 60), (10, 0.0, 60)] {
            record(seconds, loss, active);
        }
        assert_eq!((record(11, 0.1, 75), record(12, 0.1, 75)), (0, 1));
        assert!((13..80).all(|seconds| record(seconds, 0.0, 60) == 1));
        // Only now the larger one is taken, and it fails again.
        assert_eq!((record(80, 0.1, 75), record(81, 0.1, 75)), (1, 2));
        assert!((82..150).all(|seconds| record(seconds, 0.0, 60) == 2));
        assert!((150..180).all(|seconds| record(seconds, 0.0, 75) == 2));
        assert_eq!(record(180, 0.0, 75), 0);
    }

    #[test]
    fn while_nobody_watches_a_full_connection_is_not_our_doing() {
        let mut uplink = Uplink::default();
        let start = Instant::now();
        let link = NetworkSample {
            loss: Some(0.5),
            ..NetworkSample::default()
        };
        for seconds in 0..30 {
            uplink.record(start + Duration::from_secs(seconds), link, None, 256, 75, 0);
        }
        assert_eq!(uplink.limit, None);
    }

    #[test]
    fn never_round_up_or_multiply_the_upload_limit() {
        for people in 1..=7 {
            for (index, cost) in [124, 139, 158, 346, 439].into_iter().enumerate() {
                let total = cost * people as u32;
                assert_eq!(send(total - 1, people, 480).len(), index);
                assert_eq!(send(total, people, 480).len(), index + 1);
            }
        }
        assert!(send(2048, usize::MAX, 360).is_empty());
        assert!(send(2048, 1, 0).is_empty());
        assert_eq!(send(64, 0, 180).len(), 2);
        assert_eq!(send(256, 1, 180).len(), 2);
        assert_eq!(send(256, 2, 180).len(), 1);
        assert!(send(256, 3, 180).is_empty());
        assert_eq!(send(1024, 7, 360).len(), 2);
        assert_eq!(send(2048, 1, 144).len(), 1);
    }

    #[test]
    fn small_picture_defaults_and_an_explicit_240p_ceiling() {
        assert_eq!(send(256, 1, 180).last(), Some(&LADDER[1]));
        assert_eq!(send(192, 1, 240), &LADDER[..3]);
        assert_eq!(send(384, 2, 240), &LADDER[..3]);
        assert_eq!(send(1024, 7, 240), &LADDER[..2]);
        assert_eq!(send(128, 1, 240), &LADDER[..1]);
        assert_eq!(send(256, 1, 240), &LADDER[..3]);
        assert_eq!(send(512, 1, 360), &LADDER[..4]);
        assert_eq!(send(512, 1, 480), LADDER);
    }

    #[test]
    fn no_picture_is_larger_than_what_the_camera_gives() {
        for (height, camera, sent) in [
            (480, 480, 480),
            (480, 360, 360),
            (360, 288, 240),
            (240, 360, 240),
            (240, 120, 144),
            (0, 360, 0),
        ] {
            assert_eq!(within(height, camera), sent, "{height} from {camera}");
        }
    }

    #[test]
    fn split_download_only_among_pictures_but_reserve_every_voice() {
        assert_eq!(receive(256, 1, 0), 0);
        assert_eq!(receive(256, 2, 1), 128_000);
        assert_eq!(receive(256, 2, 2), 64_000);
        assert_eq!(receive(256, 4, 1), 0);
        assert_eq!(receive(256, usize::MAX, 1), 0);
        assert_eq!(receive(124, 1, 1), with_overhead(48_000));
        assert!(receive(123, 1, 1) < with_overhead(48_000));
    }

    #[test]
    fn a_spike_is_not_a_stop_and_a_stop_needs_a_retry() {
        let start = Instant::now();
        let mut overload = Overload::default();
        for (seconds, over) in [(0, true), (1, false), (2, true), (3, true)] {
            overload.record(over, start + Duration::from_secs(seconds));
            assert!(!overload.paused);
        }
        overload.record(true, start + Duration::from_secs(4));
        overload.record(false, start + Duration::from_secs(5));
        assert!(overload.paused);
    }
}
