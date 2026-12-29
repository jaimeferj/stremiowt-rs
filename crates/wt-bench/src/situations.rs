//! What happens in rooms, and how often in an evening.

use wt_protocol::room;

use crate::room::{FILM, NEXT_FILM, Person, Protocol, Room};

type Outcome<T = ()> = Result<T, String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Situation {
    Join,
    Quiet,
    Controls,
    NextFilm,
    Buffering,
    Talk,
    Drop,
    Slip,
}

impl Situation {
    pub const ALL: [Self; 8] = [
        Self::Join,
        Self::Quiet,
        Self::Controls,
        Self::NextFilm,
        Self::Buffering,
        Self::Talk,
        Self::Drop,
        Self::Slip,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Join => "join",
            Self::Quiet => "quiet",
            Self::Controls => "controls",
            Self::NextFilm => "next-film",
            Self::Buffering => "buffering",
            Self::Talk => "talk",
            Self::Drop => "drop",
            Self::Slip => "slip",
        }
    }

    pub fn what(self) -> &'static str {
        match self {
            Self::Join => "Everyone joins while the host watches",
            Self::Quiet => "10 minutes in which nobody does anything",
            Self::Controls => "Pause, play and jumps, one right after the other",
            Self::NextFilm => "The host opens another film",
            Self::Buffering => "One guest's video stops for 5 s, the others wait",
            Self::Talk => "5 chat messages and 5 reactions",
            Self::Drop => "One guest loses the connection for 10 s and misses a pause",
            Self::Slip => "One guest's player falls 1.5 s behind",
        }
    }

    pub fn seconds(self) -> f64 {
        match self {
            Self::Quiet => 600.0,
            _ => 60.0,
        }
    }

    /// How often it happens during a film of two hours. All of them together take two hours.
    pub fn times(self) -> f64 {
        match self {
            Self::Join | Self::NextFilm | Self::Drop => 1.0,
            Self::Quiet => 9.9,
            Self::Controls | Self::Talk => 6.0,
            Self::Buffering | Self::Slip => 3.0,
        }
    }

    /// The sizes a room is measured in, host included.
    pub fn sizes(self) -> &'static [usize] {
        match self {
            Self::Quiet | Self::Controls => &[2, 4, 8, 20],
            _ => &[4],
        }
    }
}

/// What a situation cost the guests, all of them together.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cost {
    pub sent: u64,
    pub received: u64,
    pub bursts: u64,
    pub connections: u64,
    /// From someone's action until everyone sees it, in ms: the mean and the worst. `None` if nobody did anything. For
    /// what someone missed without a connection, from the moment they have one again.
    pub reaction: Option<(f64, f64)>,
    /// How far the guests' players were from the host's once everyone had reacted, in ms: the mean and the worst.
    /// Before that, one may still be in another film or at another minute, and `reaction` counts that time.
    pub apart: (f64, f64),
    /// The same between the two of the room who are the furthest from each other, whoever they are.
    pub widest: (f64, f64),
}

/// One measurement: what happens, in a room of how many, speaking what.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Case {
    pub protocol: Protocol,
    pub situation: Situation,
    pub people: usize,
}

impl Case {
    pub fn all() -> impl Iterator<Item = Self> {
        Protocol::ALL.into_iter().flat_map(|protocol| {
            Situation::ALL.into_iter().flat_map(move |situation| {
                situation.sizes().iter().map(move |people| Self {
                    protocol,
                    situation,
                    people: *people,
                })
            })
        })
    }

    pub fn id(self) -> String {
        format!(
            "{}-{}-{}",
            self.protocol.id(),
            self.situation.id(),
            self.people
        )
    }
}

pub async fn measure(case: Case) -> Outcome<Cost> {
    let Case {
        protocol,
        situation,
        people,
    } = case;
    let mut room = Room::new(protocol).await.map_err(|e| e.to_string())?;
    room.pass(1.0).await;
    room.host().act(|s, now| s.go(now, FILM));
    room.until_all("the host watches", |p| p.watching(FILM))
        .await?;
    // Real players do not stop at whole milliseconds, and those digits travel too.
    room.host().act(|s, now| s.seek(now, 1_234_567.089));
    room.pass(6.0).await;
    let mut reactions = Vec::new();
    if situation == Situation::Join {
        room.reset();
    }
    for _ in 1..people {
        room.join().await.map_err(|e| e.to_string())?;
    }
    let joined = room
        .until_all("everyone watches", |p| p.watching(FILM))
        .await?;
    if situation == Situation::Join {
        reactions.push(joined);
    } else {
        // Whatever joining set off is over.
        room.pass(20.0).await;
        room.reset();
    }
    let start = tokio::time::Instant::now();
    act(situation, &room, &mut reactions).await?;
    while start.elapsed().as_secs_f64() < situation.seconds() {
        room.pass(1.0).await;
        room.look();
    }
    Ok(cost(&room, &reactions))
}

fn cost(room: &Room, reactions: &[f64]) -> Cost {
    let mut cost = Cost::default();
    let mut apart = Vec::new();
    for guest in room.guests() {
        let meter = guest.link.meter();
        cost.sent += meter.sent.bytes;
        cost.received += meter.received.bytes;
        cost.bursts += meter.sent.bursts + meter.received.bursts;
        cost.connections += meter.connections;
        apart.extend(guest.distances.lock().unwrap().iter().map(|d| d.abs()));
    }
    cost.reaction = (!reactions.is_empty()).then(|| mean_and_worst(reactions));
    cost.apart = mean_and_worst(&apart);
    cost.widest = mean_and_worst(&room.widest.lock().unwrap());
    cost
}

fn mean_and_worst(all: &[f64]) -> (f64, f64) {
    let mean = all.iter().sum::<f64>() / all.len().max(1) as f64;
    (mean, all.iter().copied().fold(0.0, f64::max))
}

async fn act(situation: Situation, room: &Room, reactions: &mut Vec<f64>) -> Outcome {
    let host = room.host();
    let last = &room.guests()[room.guests().len() - 1];
    match situation {
        Situation::Join | Situation::Quiet => {}
        Situation::Controls => {
            for person in [host, last] {
                person.act(|s, now| s.pause(now, true));
                reactions.push(room.until_all("paused", Person::paused).await?);
                person.act(|s, now| s.pause(now, false));
                reactions.push(room.until_all("playing", |p| !p.paused()).await?);
                for minutes in [40.0, 41.0, 42.0] {
                    let to = minutes * 60_000.0 + 0.123;
                    person.act(|s, now| s.seek(now, to));
                    let there = |p: &Person| (p.time() - to).abs() < 3000.0;
                    reactions.push(room.until_all("jumped", there).await?);
                }
                room.pass(5.0).await;
            }
        }
        Situation::NextFilm => {
            host.act(|s, now| s.go(now, NEXT_FILM));
            let watching = |p: &Person| p.watching(NEXT_FILM);
            reactions.push(room.until_all("the next film", watching).await?);
        }
        Situation::Buffering => {
            last.act(|s, now| s.stall(now, true));
            let waiting = |p: &Person| p.paused() || p.name == last.name;
            let noticed = room.until_all("the others wait", waiting).await?;
            room.pass((5.0 - noticed / 1000.0).max(0.0)).await;
            last.act(|s, now| s.stall(now, false));
            let on = |p: &Person| p.watching(FILM);
            reactions.extend([noticed, room.until_all("everyone goes on", on).await?]);
        }
        Situation::Talk => {
            for (index, text) in TALK.iter().enumerate() {
                let who = &room.people[index % room.people.len()];
                who.post(room::chat(text, None));
                room.pass(2.0).await;
                let who = &room.people[(index + 1) % room.people.len()];
                who.post(room::roulette_react("😂"));
                room.pass(2.0).await;
            }
        }
        Situation::Drop => {
            last.link.cut();
            room.pass(5.0).await;
            host.act(|s, now| s.pause(now, true));
            room.pass(5.0).await;
            last.link.mend();
            reactions.push(room.until_all("paused after all", Person::paused).await?);
            host.act(|s, now| s.pause(now, false));
            reactions.push(room.until_all("playing", |p| !p.paused()).await?);
        }
        Situation::Slip => {
            last.act(|s, now| s.drift(now, -1500.0));
        }
    }
    Ok(())
}

const TALK: [&str; 5] = [
    "¿Se oye bien?",
    "Sí, perfecto",
    "No me lo puedo creer, si lo acababa de decir",
    "jajaja",
    "Esperad, que voy a por palomitas y vuelvo",
];
