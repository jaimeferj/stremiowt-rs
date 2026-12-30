//! Calls over a slow connection, on a made-up clock: a minute takes a moment. The packets, their loss and their
//! congestion control are those of the real transport. Made up are the line, the voices and the pictures.

use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddr};
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iroh_live::media::NetworkSample;
use noq_proto::congestion::Bbr3Config;
use noq_proto::{
    ClientConfig, Connection, ConnectionHandle, DatagramEvent, Dir, Endpoint, EndpointConfig,
    PathId, ServerConfig, StreamId, TransportConfig, VarInt,
};

use crate::quality::{Rung, Uplink, send};
use crate::wire::Quality;

/// What a packet has around it on the wire.
const HEADERS: usize = 14 + 20 + 8;

const DELAY: Duration = Duration::from_millis(25);

const fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

/// Like Linux's netem with a rate, a delay and a limit, which the real calls were measured with.
struct Line {
    kbps: u64,
    /// So many packets wait or are under way. Any more are lost.
    limit: usize,
    free: Instant,
    under_way: VecDeque<(Instant, usize, Vec<u8>)>,
}

impl Line {
    fn carry(&mut self, now: Instant, to: usize, packet: &[u8]) {
        if self.under_way.len() < self.limit {
            let bits = (packet.len() + HEADERS) as u64 * 8;
            self.free = self.free.max(now) + Duration::from_micros(bits * 1000 / self.kbps);
            let packet = (self.free + DELAY, to, packet.to_vec());
            self.under_way.push_back(packet);
        }
    }
}

/// One frame after the other, each `bytes` long.
#[derive(Clone, Copy)]
struct Voice {
    every: Duration,
    bytes: usize,
}

const NEW: Voice = Voice {
    every: ms(40),
    bytes: 108,
};

/// v0.2.0 sends 32 kbit/s in shorter frames.
const OLD: Voice = Voice {
    every: ms(20),
    bytes: 88,
};

struct Side {
    endpoint: Endpoint,
    connection: Option<(ConnectionHandle, Connection)>,
    voice: Voice,
    next_voice: Instant,
    reading: Vec<(StreamId, Vec<u8>)>,
    /// How long each voice frame took to come here.
    heard: Vec<Duration>,
}

/// The camera of the first one, as the other receives it.
struct Picture {
    active: u64,
    next: Instant,
    frame: usize,
    stream: Option<StreamId>,
    /// While the other goes from one picture to the next, nothing is sent for a moment.
    from: Instant,
}

/// A whole picture is this many times as large as the average.
const WHOLE: usize = 5;

struct Reading {
    at: Instant,
    rtt: Duration,
    bytes: u64,
    packets: u64,
    lost: u64,
}

struct Call {
    start: Instant,
    now: Instant,
    /// One for each direction, or one that both share.
    lines: Vec<Line>,
    sides: [Side; 2],
    picture: Picture,
    uplink: Uplink,
    quality: Quality,
    readings: VecDeque<Reading>,
    next_look: Instant,
    /// The picture that is sent from each moment on, 0 for none.
    sent: Vec<(Duration, u64)>,
}

const SECOND: Duration = Duration::from_secs(1);

fn endpoint(server: Option<ServerConfig>, seed: u8) -> Endpoint {
    let mut config = EndpointConfig::default();
    config.rng_seed(Some([seed; 32]));
    Endpoint::new(Arc::new(config), server.map(Arc::new), true)
}

/// The same as in `way.rs`.
fn transport() -> Arc<TransportConfig> {
    let mut transport = TransportConfig::default();
    transport
        .congestion_controller_factory(Arc::new(Bbr3Config::default()))
        .max_concurrent_uni_streams(VarInt::from_u32(10_000))
        .keep_alive_interval(Some(ms(500)))
        .max_idle_timeout(Some(VarInt::from_u32(10_000).into()));
    Arc::new(transport)
}

fn address(side: usize) -> SocketAddr {
    (Ipv4Addr::LOCALHOST, 1000 + side as u16).into()
}

impl Call {
    /// The first one is new and has a camera. Both talk all the time.
    fn new(lines: &[u64], other: Voice) -> Self {
        let start = Instant::now();
        let own = rcgen::generate_simple_self_signed(["localhost".to_owned()]).unwrap();
        let certificate = own.cert.der().clone();
        let key = own.signing_key.serialize_der().try_into().unwrap();
        let mut server = ServerConfig::with_single_cert(vec![certificate.clone()], key).unwrap();
        server.transport_config(transport());
        let mut roots = rustls::RootCertStore::empty();
        roots.add(certificate).unwrap();
        let mut client = ClientConfig::with_root_certificates(Arc::new(roots)).unwrap();
        client.transport_config(transport());

        let mut calls = endpoint(None, 1);
        let connection = calls.connect(start, client, address(1), "localhost");
        let side = |endpoint, connection, voice| Side {
            endpoint,
            connection,
            voice,
            next_voice: start + SECOND,
            reading: Vec::new(),
            heard: Vec::new(),
        };
        let mut call = Self {
            start,
            now: start,
            lines: Vec::new(),
            sides: [
                side(calls, Some(connection.unwrap()), NEW),
                side(endpoint(Some(server), 2), None, other),
            ],
            picture: Picture {
                active: 0,
                next: start,
                frame: 0,
                stream: None,
                from: start + SECOND * 2,
            },
            uplink: Uplink::default(),
            quality: Quality::default(),
            readings: VecDeque::new(),
            next_look: start + SECOND,
            sent: Vec::new(),
        };
        call.line(lines);
        call
    }

    /// Another line from now on. What waited in the old one is lost, as when netem is replaced.
    fn line(&mut self, kbps: &[u64]) {
        let new = |&kbps| Line {
            kbps,
            limit: 60,
            free: self.now,
            under_way: VecDeque::new(),
        };
        self.lines = kbps.iter().map(new).collect();
    }

    fn at(&self) -> Duration {
        self.now - self.start
    }

    fn run(&mut self, time: Duration) {
        let end = self.now + time;
        while self.now < end {
            self.deliver();
            self.talk();
            self.film();
            for side in 0..2 {
                self.transmit(side);
            }
            if self.now >= self.next_look {
                self.next_look += ms(200);
                self.look();
            }
            let timeouts = self.sides.iter().filter_map(|side| {
                let (_, connection) = side.connection.as_ref()?;
                connection.poll_timeout()
            });
            let packets = self.lines.iter().filter_map(|line| line.under_way.front());
            let next = timeouts
                .chain(packets.map(|(at, ..)| *at))
                .chain(self.sides.iter().map(|side| side.next_voice))
                .chain([self.picture.next, self.next_look, end])
                .min();
            // As exact as the timers of a real program.
            self.now = next.unwrap().max(self.now + ms(1));
        }
    }

    fn deliver(&mut self) {
        let mut buffer = Vec::new();
        for line in 0..self.lines.len() {
            let is_there = |line: &Line| {
                line.under_way
                    .front()
                    .is_some_and(|packet| packet.0 <= self.now)
            };
            while is_there(&self.lines[line])
                && let Some((_, to, packet)) = self.lines[line].under_way.pop_front()
            {
                let side = &mut self.sides[to];
                let from = address(1 - to).into();
                let event = side.endpoint.handle(
                    self.now,
                    from,
                    None,
                    packet.as_slice().into(),
                    &mut buffer,
                );
                match event {
                    Some(DatagramEvent::NewConnection(incoming)) => {
                        let accepted = side.endpoint.accept(incoming, self.now, &mut buffer, None);
                        side.connection = Some(accepted.unwrap());
                    }
                    Some(DatagramEvent::ConnectionEvent(_, event)) => {
                        let (_, connection) = side.connection.as_mut().unwrap();
                        connection.handle_event(event);
                    }
                    Some(DatagramEvent::Response(_)) | None => {}
                }
                buffer.clear();
            }
        }
    }

    fn talk(&mut self) {
        let sent_at = (self.at().as_micros() as u64).to_be_bytes();
        for side in &mut self.sides {
            let Some((_, connection)) = &mut side.connection else {
                continue;
            };
            while connection.poll().is_some() {}
            if self.now >= side.next_voice {
                side.next_voice += side.voice.every;
                if let Some(id) = connection.streams().open(Dir::Uni) {
                    let mut stream = connection.send_stream(id);
                    stream.set_priority(1).unwrap();
                    let mut frame = vec![0; side.voice.bytes];
                    frame[..8].copy_from_slice(&sent_at);
                    let _ = stream.write(&frame);
                    stream.finish().unwrap();
                }
            }
            while let Some(id) = connection.streams().accept(Dir::Uni) {
                side.reading.push((id, Vec::new()));
            }
            side.reading.retain_mut(|(id, frame)| {
                let mut stream = connection.recv_stream(*id);
                let Ok(mut chunks) = stream.read(true) else {
                    return false;
                };
                let goes_on = loop {
                    match chunks.next(usize::MAX) {
                        Ok(Some(chunk)) => frame.extend_from_slice(&chunk.bytes),
                        Ok(None) => {
                            let sent = u64::from_be_bytes(frame[..8].try_into().unwrap());
                            if sent > 0 {
                                let took = (self.now - self.start) - Duration::from_micros(sent);
                                side.heard.push(took);
                            }
                            break false;
                        }
                        Err(noq_proto::ReadError::Blocked) => break true,
                        Err(noq_proto::ReadError::Reset(_)) => break false,
                    }
                };
                let _ = chunks.finalize();
                goes_on
            });
        }
    }

    /// 15 frames a second, and every two seconds a whole picture in a stream of its own.
    fn film(&mut self) {
        let picture = &mut self.picture;
        if self.now < picture.next {
            return;
        }
        picture.next += SECOND / 15;
        let Some((_, connection)) = &mut self.sides[0].connection else {
            return;
        };
        if picture.active == 0 || self.now < picture.from {
            return;
        }
        let average = picture.active as usize * 1000 / 15 / 8;
        let is_whole = picture.frame.is_multiple_of(30);
        picture.frame += 1;
        if is_whole {
            if let Some(last) = picture.stream.take() {
                let _ = connection.send_stream(last).finish();
            }
            picture.stream = connection.streams().open(Dir::Uni);
        }
        let Some(id) = picture.stream else { return };
        let bytes = if is_whole {
            average * WHOLE
        } else {
            average * (30 - WHOLE) / 29
        };
        let _ = connection.send_stream(id).write(&vec![0; bytes]);
    }

    fn transmit(&mut self, from: usize) {
        let side = &mut self.sides[from];
        let Some((handle, connection)) = &mut side.connection else {
            return;
        };
        if connection.poll_timeout().is_some_and(|at| at <= self.now) {
            connection.handle_timeout(self.now);
        }
        let line = from.min(self.lines.len() - 1);
        let mut buffer = Vec::new();
        while let Some(event) = connection.poll_endpoint_events() {
            if let Some(event) = side.endpoint.handle_event(*handle, event) {
                connection.handle_event(event);
            }
        }
        while let Some(sent) = connection.poll_transmit(self.now, NonZeroUsize::MIN, &mut buffer) {
            self.lines[line].carry(self.now, 1 - from, &buffer[..sent.size]);
            buffer.clear();
        }
    }

    /// As the library measures it, every 200 ms.
    fn sample(&mut self) -> Option<(NetworkSample, u64)> {
        let (_, connection) = self.sides[0].connection.as_mut()?;
        let path = connection.path_stats(PathId::ZERO)?;
        self.readings.push_back(Reading {
            at: self.now,
            rtt: path.rtt,
            bytes: path.udp_tx.bytes,
            packets: path.udp_tx.datagrams,
            lost: path.lost_packets,
        });
        self.readings
            .retain(|reading| self.now - reading.at <= SECOND * 15);
        let is_before = |reading: &&Reading| self.now - reading.at >= SECOND * 2;
        let before = self.readings.iter().rev().find(is_before);
        let sample = NetworkSample {
            rtt: Some(path.rtt),
            min_rtt: self.readings.iter().map(|reading| reading.rtt).min(),
            loss: before.map(|before| match path.udp_tx.datagrams - before.packets {
                sent if sent < 20 => 0.0,
                sent => (path.lost_packets - before.lost) as f64 / sent as f64,
            }),
            send_rate: before.map(|before| {
                let bits = (path.udp_tx.bytes - before.bytes) as f64 * 8.0;
                (bits / (self.now - before.at).as_secs_f64()) as u64
            }),
            ..NetworkSample::default()
        };
        let estimate = path.cwnd as f64 * 8.0 / path.rtt.as_secs_f64();
        Some((sample, estimate as u64))
    }

    /// What `Camera::send` does.
    fn look(&mut self) {
        let Some((sample, estimate)) = self.sample() else {
            return;
        };
        let mut rungs: Vec<Rung> = send(self.quality, 1);
        let ceiling = rungs.last().unwrap().kbps;
        let active = if self.now < self.picture.from {
            0
        } else {
            self.picture.active
        };
        let (upload, now) = (self.quality.upload, self.now);
        self.uplink
            .record(now, sample, Some(estimate), upload, ceiling, active);
        self.uplink.apply(&mut rungs);
        let next = if self.uplink.waits() {
            0
        } else {
            rungs.last().unwrap().kbps
        };
        if next == self.picture.active {
            return;
        }
        println!(
            "{:.1} s: {next} kbit/s after {:.1?} of delay and {:.2} of loss",
            self.at().as_secs_f64(),
            sample.rtt.unwrap() - sample.min_rtt.unwrap(),
            sample.loss.unwrap_or_default(),
        );
        if self.picture.active != 0 && next != 0 {
            let (_, connection) = self.sides[0].connection.as_mut().unwrap();
            if let Some(last) = self.picture.stream.take() {
                let _ = connection.send_stream(last).reset(VarInt::from_u32(0));
            }
            self.picture.from = self.now + SECOND;
        }
        (self.picture.active, self.picture.frame) = (next, 0);
        self.sent.push((self.at(), next));
    }

    /// Each picture that was sent, in kbit/s, one after the other.
    fn pictures(&self) -> Vec<u64> {
        self.sent.iter().map(|(_, kbps)| *kbps).collect()
    }
}

/// Two real calls with v0.2.0 lost the camera for good like this, on a line of 190 that both directions shared. In one it
/// was full from the beginning, in the other only shortly before it was free again.
#[test]
fn a_full_line_does_not_end_the_camera() {
    for (busy_after, pictures) in [(0, vec![75, 48, 0, 48, 60, 75]), (8, vec![75, 48, 60, 75])] {
        let mut call = Call::new(&[2000], OLD);
        call.run(SECOND * 16);
        call.line(&[190]);
        call.run(SECOND * busy_after);
        // Now the smallest picture is a little more than the line carries.
        call.sides[1].voice.bytes = 108;
        call.run(SECOND * (13 - busy_after));
        call.line(&[2000]);
        call.run(SECOND * 35);
        assert_eq!(call.pictures(), pictures);
    }
}

/// Most people send over a much slower line than they receive over.
#[test]
fn each_direction_has_its_own_limit() {
    for (up, down, smallest, voice) in [
        (70, 2000, 0, 1000),
        (110, 2000, 48, 300),
        (120, 120, 60, 300),
        (140, 2000, 75, 300),
        (2000, 100, 75, 100),
    ] {
        let mut call = Call::new(&[2000, 2000], NEW);
        call.run(SECOND * 16);
        call.line(&[up, down]);
        call.run(SECOND * 10);
        call.sides[1].heard.clear();
        call.run(SECOND * 60);
        println!("{up} up and {down} down");
        assert_eq!(call.pictures().into_iter().min(), Some(smallest));
        // What the camera does to the voice.
        let heard = &mut call.sides[1].heard;
        heard.sort();
        let slow = heard[heard.len() * 9 / 10];
        assert!(
            heard.len() > 1450 && slow < ms(voice),
            "{} {slow:?}",
            heard.len()
        );
    }
}

/// Each time it delays the voice for a moment.
#[test]
fn a_picture_that_never_fits_is_tried_less_and_less() {
    let mut call = Call::new(&[2000, 2000], NEW);
    call.run(SECOND * 16);
    call.line(&[70, 2000]);
    call.run(SECOND * 150);
    let waits: Vec<_> = call
        .sent
        .windows(2)
        .filter(|change| change[0].1 == 0)
        .map(|change| (change[1].0 - change[0].0).as_secs_f64())
        .collect();
    assert!(waits.len() >= 3);
    assert!(
        waits.is_sorted_by(|before, after| before * 1.5 < *after),
        "{waits:?}"
    );
}
