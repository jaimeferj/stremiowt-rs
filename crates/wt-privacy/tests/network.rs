//! Runs a host and a guest without a network and checks whom they tried to reach.
#![cfg(target_os = "linux")]

use std::collections::BTreeSet;
use std::future::Future;
use std::net::Ipv4Addr;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use tokio::io::{AsyncReadExt, AsyncWriteExt, copy};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::time::{sleep, timeout};
use wt_app::{Answer, App, Command, Desktop, Line, Options, Settings, Talk};
use wt_direct::{DirectError, Door, MeetingServer};
use wt_fast::websocket;
use wt_i18n::Texts;
use wt_invite::lookup::LOOKUP;
use wt_invite::{HostOptions, Invite, InviteError, ShortCodes};
use wt_ports::{Page, PageError, PageEvent, RelayControl};
use wt_privacy::{By, SERVICES, record};
use wt_protocol::{Msg, Value};
use wt_relay::{Relay, RelayConfig};
use wt_roulette::{CATALOG, Roulette, RouletteConfig};
use wt_session::{Session, SessionConfig};
use wt_stremio::Link;

const TUNNEL: &str = "https://quiet-fake-name.trycloudflare.com";
const FAKE_CLOUDFLARED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake-cloudflared.sh");
const ROOM: &str = "A1B2C3";
const FILM: &str = "tt0133093";
/// Nobody listens there. The real one is the one of our own Stremio, see [`the_program`].
const STREAMING_SERVER: &str = "http://127.0.0.1:1";

fn run(scenario: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(scenario);
}

#[test]
fn a_host_and_a_guest_reach_only_known_services() {
    let test = "a_host_and_a_guest_reach_only_known_services";
    let Some(mut reached) = record(test, || run(an_evening())) else {
        return;
    };
    reached.retain(|name| !NOT_SENT.contains(&name.as_str()));
    let expected = || SERVICES.iter().filter(|service| service.by == By::App);
    let strangers: Vec<_> = reached
        .iter()
        .filter(|name| !expected().any(|service| service.covers_host(name)))
        .collect();
    assert!(
        strangers.is_empty(),
        "not in SERVICES (crates/wt-privacy/src/lib.rs): {strangers:?}"
    );
    // Otherwise the scenario does too little to prove anything.
    let no_codec = wt_app::Codec::in_folder(Path::new("")).is_none();
    for service in expected() {
        if no_codec && service.host == "ciscobinary.openh264.org" {
            continue;
        }
        assert!(
            reached.iter().any(|name| service.covers_host(name)),
            "the scenario never contacted {}",
            service.host
        );
    }
}

#[test]
fn without_short_codes_the_lookup_is_never_asked() {
    let test = "without_short_codes_the_lookup_is_never_asked";
    let evening = async {
        let data = tempfile::tempdir().unwrap();
        let settings = data.path().join("settings.json");
        std::fs::write(settings, r#"{"shortCodes":false}"#).unwrap();
        symlink(FAKE_CLOUDFLARED, data.path().join("cloudflared")).unwrap();
        the_program(data.path()).await;
    };
    let Some(reached) = record(test, || run(evening)) else {
        return;
    };
    // There was a room, and with the usual settings its code is seen to be kept, in the test above.
    assert!(reached.contains("quiet-fake-name.trycloudflare.com"));
    assert!(!reached.contains("dns.iroh.link"));
}

/// The recorder sees each way out, so an empty list means that nobody tried.
#[test]
fn the_recorder_sees_every_way_out() {
    let Some(reached) = record("the_recorder_sees_every_way_out", || run(leaks())) else {
        return;
    };
    let expected = [
        "192.0.2.1:80",
        "192.0.2.2:9",
        "2001:db8::1:443",
        "a-child.example.com",
        "a-name.example.com",
    ];
    assert_eq!(reached, BTreeSet::from(expected.map(str::to_owned)));
}

async fn leaks() {
    let get = |url: &'static str| async move {
        assert!(reqwest::get(url).await.is_err(), "{url} answered");
    };
    get("https://a-name.example.com/").await;
    get("http://192.0.2.1/").await;
    get("https://[2001:db8::1]/").await;
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
    let _ = socket.send_to(b"x", "192.0.2.2:9");
    let child = std::process::Command::new("getent")
        .args(["ahosts", "a-child.example.com"])
        .status();
    assert!(!child.unwrap().success());
    // This machine does not count.
    let _ = reqwest::get("http://127.0.0.1:1/").await;
    let _ = reqwest::get("http://localhost:1/").await;
}

/// Nothing is sent to these. Connecting a UDP socket only makes the system say which of its own addresses it would send
/// from. The first two are ours and reserved for examples; the others are private ones that iroh's `netdev` uses.
const NOT_SENT: [&str; 4] = [
    "192.0.2.1:9",
    "2001:db8::1:9",
    "10.254.254.254:1",
    "fdff:ffff:ffff:ffff:ffff:ffff:ffff:ffff:1",
];

#[test]
fn direct_connections_ask_nobody() {
    let test = "direct_connections_ask_nobody";
    let Some(reached) = record(test, || run(directly(None))) else {
        return;
    };
    assert_eq!(reached, BTreeSet::from(NOT_SENT.map(str::to_owned)));
}

/// Not iroh's free servers, which are only there until someone sets others.
#[test]
fn direct_connections_ask_only_the_meeting_server_that_was_set() {
    let test = "direct_connections_ask_only_the_meeting_server_that_was_set";
    let meeting = "https://192.0.2.7";
    let Some(mut reached) = record(test, || run(directly(Some(meeting)))) else {
        return;
    };
    reached.retain(|name| !NOT_SENT.contains(&name.as_str()));
    // With a network it would also be asked for our public address, on UDP port 7842.
    assert_eq!(reached, BTreeSet::from(["192.0.2.7:443".to_owned()]));
}

/// iroh would read the list of name servers itself, and ask public ones when none answers, which is the case here.
#[test]
fn direct_connections_ask_no_other_name_servers() {
    let test = "direct_connections_ask_no_other_name_servers";
    let name = "meeting.example.com";
    let meeting = "https://meeting.example.com";
    let Some(mut reached) = record(test, || run(directly(Some(meeting)))) else {
        return;
    };
    reached.retain(|to| !NOT_SENT.contains(&to.as_str()));
    assert_eq!(reached, BTreeSet::from([name.to_owned()]));
}

async fn directly(meeting: Option<&str>) {
    let settings = wt_direct::Settings {
        meeting_servers: meeting
            .map(|url| MeetingServer::new(url).unwrap())
            .into_iter()
            .collect(),
        ..Default::default()
    };
    // There is no address to listen on.
    let door = Door::open(&settings, |_| (), |_| ()).await;
    assert!(matches!(door, Err(DirectError::NoNetwork)));

    let here = wt_direct::Settings {
        listen_on: Some(Ipv4Addr::LOCALHOST.into()),
        ..settings
    };
    let (came, mut guests) = unbounded_channel();
    let door = Door::open(&here, move |stream| came.send(stream).unwrap(), |_| ());
    let door = door.await.unwrap();
    let mut streams = wt_direct::reach(&door.ticket(), &here, false)
        .unwrap()
        .streams;
    if here.meeting_servers.is_empty() {
        let mut guest = streams.recv().await.unwrap();
        guest.write_all(b"hello").await.unwrap();
        let mut said = [0; 5];
        let mut host = guests.recv().await.unwrap();
        host.read_exact(&mut said).await.unwrap();
        assert_eq!(&said, b"hello");
    }
    // Time for a second try, and for anything unexpected.
    sleep(Duration::from_secs(15)).await;
}

/// As the app would set them up: direct connections and short codes on, GIF search off.
async fn an_evening() {
    let data = tempfile::tempdir().unwrap();
    // It looks for a meeting server the whole evening. Without a network there is no other address to listen on.
    let direct = wt_direct::Settings {
        listen_on: Some(Ipv4Addr::LOCALHOST.into()),
        ..Default::default()
    };
    let direct_door = Door::open(&direct, |_| (), |_| ()).await.unwrap();
    let _direct = wt_direct::reach(&direct_door.ticket(), &direct, false).unwrap();

    let options = |dir: &str, lan| HostOptions {
        lan,
        port: 0,
        data_dir: data.path().join(dir),
    };

    // The first room downloads cloudflared.
    let first = wt_invite::host(options("first", false)).await;
    assert!(matches!(first, Err(InviteError::Tunnel(_))));
    // There is no local network either.
    let lan = wt_invite::host(options("first", true)).await;
    assert!(matches!(lan, Err(InviteError::NoNetwork)));
    // The next room finds it there. The address never answers, and waiting for it adds nothing.
    let next = data.path().join("next");
    std::fs::create_dir(&next).unwrap();
    symlink(FAKE_CLOUDFLARED, next.join("cloudflared")).unwrap();
    let hosting = timeout(
        Duration::from_secs(3),
        wt_invite::host(options("next", false)),
    )
    .await;
    assert!(hosting.is_err(), "the tunnel cannot work here");

    // Somebody presses the button for the codec.
    if let Some(codec) = wt_app::Codec::in_folder(data.path()) {
        assert!(codec.get().await.is_err());
    }

    // The original's short codes need a server, and none is set.
    let invite = Invite {
        server: Some(TUNNEL.to_owned()),
        room: ROOM.to_owned(),
        direct: None,
    };
    let none = ShortCodes {
        server: String::new(),
    };
    assert!(none.register(&invite).await.is_err());
    assert!(none.resolve("WT-K7MQ-2X9F").await.is_err());

    // Someone with an invite to a room behind the tunnel.
    assert_eq!(Invite::parse(&invite.code()), Some(invite));
    let far = Person::join("Zoe", TUNNEL, None, data.path().join("zoe"));

    // And a room where everything works.
    let relay = Relay::start(RelayConfig {
        port: 0,
        ..RelayConfig::default()
    });
    let relay = Arc::new(relay.await.unwrap());
    let relay_port = relay.port();
    let server = format!("http://127.0.0.1:{relay_port}");
    let host = Person::join("Ana", &server, Some(relay), data.path().join("ana"));
    let (door, passed) = door(relay_port).await;
    let guest = Person::join("Bob", &door, None, data.path().join("bob"));
    let both = || {
        let together = |p: &Person| p.session.state().members.len() == 2;
        together(&host) && together(&guest)
    };
    until("both are in the room", both).await;
    // How much the relay said over an open stream.
    let streamed = || {
        let (fast, passed) = (format!("GET {} ", websocket::PATH), passed.lock().unwrap());
        let streams = passed.iter().filter(|(asked, answer)| {
            asked.starts_with(&fast) && answer.starts_with(b"HTTP/1.1 101 ")
        });
        streams.map(|(_, answer)| answer.len()).sum::<usize>()
    };
    let is_open = || streamed() > 0;
    until("the guest is on the fast protocol", is_open).await;
    let opened = streamed();

    for person in [&host, &guest] {
        person.evening().await;
    }
    until("the guest got the chat", || {
        guest.was_told("hello from Ana")
    })
    .await;
    until("the host got the chat", || host.was_told("hello from Bob")).await;
    assert!(streamed() > opened + 200, "it went another way");
    for person in [&host, &guest] {
        until("the search says it is off", || {
            person.was_told(r#""type":"gifs""#) && person.was_told(r#""off":true"#)
        })
        .await;
        assert_eq!(person.opened.lock().unwrap().len(), 1, "one trailer");
    }
    // Time for the wheel, for the check of a slow torrent (every 5 s), and for anything unexpected.
    sleep(Duration::from_secs(7)).await;
    drop((far, host, guest));

    the_program(&next).await;

    // The link to Stremio, for somebody who is alone in the room. It starts no Stremio here: that one could be the person's own.
    let (link, events) = Link::open(&Texts::new("en")).await.unwrap();
    assert_eq!(link.eval("1").await, Err(PageError::Detached));
    let asked = reqwest::get(format!(
        "{}/{}/remove",
        link.streaming_server(),
        "a".repeat(40)
    ));
    assert!(asked.await.is_err(), "there is no Stremio to ask");
    link.release().await;
    drop((link, events));

    // Nothing that could tell one install from another is kept.
    let mut kept = Vec::new();
    list(data.path(), &mut kept);
    let known = [
        "cloudflared",
        "genres.json",
        "roulette.json",
        "roulette-list.json",
        "rs-roulette-list.json",
        "settings.json",
    ];
    kept.retain(|file| !known.contains(&file.file_name().unwrap().to_str().unwrap()));
    assert!(kept.is_empty(), "unknown files: {kept:?}");
    let mut elsewhere = Vec::new();
    list(Path::new(&std::env::var("HOME").unwrap()), &mut elsewhere);
    assert!(
        elsewhere.is_empty(),
        "files outside the data directory: {elsewhere:?}"
    );
}

/// The start of a request, and all that came back.
type Passed = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

/// A way to the relay that notes what passes.
async fn door(relay: u16) -> (String, Passed) {
    let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", door.local_addr().unwrap());
    let passed = Passed::default();
    let notes = passed.clone();
    tokio::spawn(async move {
        while let Ok((mut guest, _)) = door.accept().await {
            let notes = notes.clone();
            tokio::spawn(async move {
                let mut relay = TcpStream::connect(("127.0.0.1", relay)).await.unwrap();
                let mut start = [0; 256];
                let length = guest.read(&mut start).await.unwrap_or(0);
                let text = String::from_utf8_lossy(&start[..length]).into_owned();
                let at = {
                    let mut notes = notes.lock().unwrap();
                    notes.push((text, Vec::new()));
                    notes.len() - 1
                };
                let _ = relay.write_all(&start[..length]).await;
                let (mut from_guest, mut to_guest) = guest.split();
                let (mut from_relay, mut to_relay) = relay.split();
                let back = async {
                    let mut some = [0; 4096];
                    while let Ok(length @ 1..) = from_relay.read(&mut some).await {
                        notes.lock().unwrap()[at].1.extend(&some[..length]);
                        if to_guest.write_all(&some[..length]).await.is_err() {
                            break;
                        }
                    }
                };
                // Either end closes both.
                tokio::select! {
                    _ = copy(&mut from_guest, &mut to_relay) => {}
                    () = back => {}
                }
            });
        }
    });
    (address, passed)
}

/// Its loop with nothing set: `wt_stremio::Link` and the commands too. `program.rs` has the whole process.
async fn the_program(data: &Path) {
    let texts = Texts::new("en");
    let connected = wt_app::connect(texts.clone()).await.unwrap();
    let options = Options {
        settings: Settings::load(&data.join("settings.json")),
        texts,
        user_name: Some("Ana".to_owned()),
        data_dir: data.to_owned(),
        port: 0,
        streaming_server: connected.streaming_server,
        catalog: CATALOG.to_owned(),
        open_url: Arc::new(|url| panic!("nobody asked for {url}")),
        open_room: Arc::new(|options, on_step| Box::pin(wt_invite::host_early(options, on_step))),
        // What is asked by default, but without a network there is no other address to listen on.
        direct: Arc::new(|settings| {
            settings.direct().map(|direct| wt_direct::Settings {
                listen_on: Some(Ipv4Addr::LOCALHOST.into()),
                ..direct
            })
        }),
        lookup: LOOKUP.to_owned(),
        reach: str::to_owned,
        call_program: Ok(Arc::new(|_| panic!("nobody calls"))),
        patience: Duration::from_secs(1),
    };
    let (app, remote) = App::new(
        options,
        connected.stremio,
        connected.page_events,
        Arc::new(Nobody),
        Talk::nobody(),
    );
    let program = tokio::spawn(app.run(Command::Open));
    let types = async |command| {
        let (talk, mut lines) = Talk::client();
        remote.ask(command, talk);
        let end = async {
            loop {
                match lines.recv().await {
                    Some(Line::Say(_)) => {}
                    Some(Line::Done(result)) => break result,
                    None => panic!("no answer"),
                }
            }
        };
        timeout(Duration::from_secs(20), end).await.unwrap()
    };
    let join = |text: &str| Command::Join {
        text: text.to_owned(),
        name: Some("Ana B".to_owned()),
    };
    let host = |lan| Command::Host { name: None, lan };

    types(host(false)).await.unwrap();
    remote.tell(Command::CopyInvite);
    types(Command::Controls(true)).await.unwrap();
    types(Command::Status { json: false }).await.unwrap();
    // Time to see whether friends can get in.
    sleep(Duration::from_secs(3)).await;
    types(Command::Leave).await.unwrap();
    types(host(true)).await.unwrap_err();
    types(join("WT-K7MQ-2X9F")).await.unwrap_err();
    types(join("K7MQ2-X9F01")).await.unwrap_err();
    let invite = Invite {
        server: Some(TUNNEL.to_owned()),
        room: ROOM.to_owned(),
        direct: None,
    };
    types(join(&invite.code())).await.unwrap();
    types(Command::Quit).await.unwrap();
    program.await.unwrap().unwrap();
}

/// A desktop where nobody sees or answers anything.
struct Nobody;

#[async_trait]
impl Desktop for Nobody {
    async fn notify(&self, _: &str) {}

    async fn ask(&self, _: &str, _: &[&str]) -> Answer {
        Answer::Nobody
    }

    async fn copy(&self, _: &str) -> bool {
        false
    }
}

fn list(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            list(&path, files);
        } else {
            files.push(path);
        }
    }
}

async fn until(what: &str, done: impl Fn() -> bool) {
    let wait = async {
        while !done() {
            sleep(Duration::from_millis(50)).await;
        }
    };
    let done = timeout(Duration::from_secs(20), wait).await;
    assert!(done.is_ok(), "not yet: {what}");
}

/// Stremio's page, which keeps what it is told.
#[derive(Default)]
struct Told(Mutex<Vec<String>>);

#[async_trait]
impl Page for Told {
    async fn eval(&self, js: &str) -> Result<Value, PageError> {
        self.0.lock().unwrap().push(js.to_owned());
        Ok(Value::Null)
    }
}

struct Person {
    name: &'static str,
    session: Session,
    page: Arc<Told>,
    link: UnboundedSender<PageEvent>,
    opened: Arc<Mutex<Vec<String>>>,
}

impl Person {
    fn join(
        name: &'static str,
        server: &str,
        relay: Option<Arc<Relay>>,
        data_dir: PathBuf,
    ) -> Self {
        std::fs::create_dir(&data_dir).unwrap();
        let (page, opened) = (
            Arc::new(Told::default()),
            Arc::<Mutex<Vec<String>>>::default(),
        );
        let (link, events) = unbounded_channel();
        let texts = Texts::new("en");
        let open = opened.clone();
        let roulette = Roulette::factory(RouletteConfig {
            data_dir,
            catalog: CATALOG.to_owned(),
            texts: texts.clone(),
            open_url: Arc::new(move |url| open.lock().unwrap().push(url.to_owned())),
        });
        let config = SessionConfig {
            server: Some(server.to_owned()),
            streams: None,
            room: ROOM.to_owned(),
            name: name.to_owned(),
            relay: relay.map(|relay| relay as Arc<dyn RelayControl>),
            client_id: None,
            texts,
            gif_server: None,
            streaming_server: STREAMING_SERVER.to_owned(),
        };
        let (session, _) = Session::start(config, page.clone(), events, roulette);
        link.send(PageEvent::Attached).unwrap();
        Self {
            name,
            session,
            page,
            link,
            opened,
        }
    }

    fn was_told(&self, what: &str) -> bool {
        self.page
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|js| js.contains(what))
    }

    /// Everything the page can ask for.
    async fn evening(&self) {
        let torrent = |hash: &str| {
            Msg::typed("torrent")
                .with("hash", hash.repeat(40))
                .with("idx", 0)
        };
        let film = |kind: &str| Msg::typed(kind).with("id", FILM);
        for msg in [
            torrent("a"),
            torrent("b"),
            Msg::typed("open").with("path", "/").with("time", 0),
            Msg::typed("play").with("time", 1),
            Msg::typed("pause").with("time", 2),
            Msg::typed("seek").with("time", 3),
            Msg::typed("need-sync"),
            Msg::typed("chat").with("text", format!("hello from {}", self.name)),
            Msg::typed("gif-search").with("id", 1).with("q", "cat"),
            Msg::typed("watched")
                .with("kind", "movie")
                .with("imdb", FILM),
            Msg::typed("roulette"),
            film("roulette-list-add"),
            film("rs-roulette-list-add"),
            film("roulette-list-get"),
            film("roulette-go"),
            Msg::typed("roulette-trailer").with("yt", "abcdefghijk"),
            Msg::typed("roulette-feedback").with("good", true),
            // Last: while it is on, the speed of the torrent is checked.
            Msg::typed("buffer").with("on", true),
        ] {
            self.link.send(PageEvent::Message(msg)).unwrap();
        }
        self.session.share_rating(FILM, "A film", 4.5);
        self.session.set_admin(true);
        self.session.set_admin(false);
    }
}
