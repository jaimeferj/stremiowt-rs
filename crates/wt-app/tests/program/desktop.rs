//! The tray and the notifications, on a bus that belongs to the test, with a panel and a notification server that are
//! not real.

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use tokio::sync::watch;
use zbus::object_server::SignalEmitter;
use zbus::{
    Connection, OwnedObjectPath, OwnedVariant, Proxy, Structure, Variant, connection, interface,
};

use crate::{PATIENCE, Person};

/// A session bus with nothing on it.
struct Bus {
    daemon: Child,
    address: String,
    _dir: tempfile::TempDir,
}

impl Bus {
    fn start() -> Bus {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("bus.conf");
        // The usual one also starts programs of the person when somebody asks for them.
        fs::write(
            &config,
            format!(
                r#"<busconfig>
                    <type>session</type>
                    <listen>unix:path={}/bus</listen>
                    <auth>EXTERNAL</auth>
                    <policy context="default">
                        <allow send_destination="*"/>
                        <allow receive_sender="*"/>
                        <allow own="*"/>
                    </policy>
                </busconfig>"#,
                dir.path().display()
            ),
        )
        .unwrap();
        let mut daemon = Command::new("dbus-daemon")
            .arg("--nofork")
            .arg("--print-address")
            .arg(format!("--config-file={}", config.display()))
            .stdout(Stdio::piped())
            .spawn()
            .expect("these tests need dbus-daemon");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        Bus {
            daemon,
            address: address.trim().to_owned(),
            _dir: dir,
        }
    }

    fn connect(&self) -> connection::Builder<'_> {
        connection::Builder::address(self.address.as_str())
    }

    fn person(&self) -> Person {
        Person::on_bus("Ana", &self.address)
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

async fn until<T: Clone>(
    what: &str,
    seen: &mut watch::Receiver<T>,
    is_so: impl FnMut(&T) -> bool,
) -> T {
    match tokio::time::timeout(PATIENCE, seen.wait_for(is_so)).await {
        Ok(now) => now.unwrap().clone(),
        Err(_) => panic!("never came: {what}"),
    }
}

// ---- The tray ----

/// Where the icons of a panel announce themselves.
struct Watcher(watch::Sender<Option<String>>);

#[interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    fn register_status_notifier_item(&self, service: String) {
        self.0.send_replace(Some(service));
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }
}

struct Panel {
    bus: Connection,
    icon: watch::Receiver<Option<String>>,
}

type Layout = (i32, HashMap<String, OwnedVariant>, Vec<OwnedVariant>);

impl Panel {
    async fn start(bus: &Bus) -> Panel {
        let (seen, icon) = watch::channel(None);
        let bus = bus
            .connect()
            .name("org.kde.StatusNotifierWatcher")
            .serve_at("/StatusNotifierWatcher", Watcher(seen))
            .build()
            .await
            .unwrap();
        Panel { bus, icon }
    }

    async fn icon(&mut self) -> Icon {
        let service = until("an icon", &mut self.icon, |icon| icon.is_some()).await;
        let service = service.unwrap();
        let proxy = |path: OwnedObjectPath, interface: &'static str| {
            Proxy::new_owned(self.bus.clone(), service.clone(), path, interface)
        };
        let path = OwnedObjectPath::try_from("/StatusNotifierItem").unwrap();
        let item = proxy(path, "org.kde.StatusNotifierItem").await.unwrap();
        let menu = item.get_property("Menu").await.unwrap();
        let menu = proxy(menu, "com.canonical.dbusmenu").await.unwrap();
        Icon { item, menu }
    }
}

struct Icon {
    item: Proxy<'static>,
    menu: Proxy<'static>,
}

impl Icon {
    /// What can be seen, as in the tests of `tray.rs`, and the number of each entry.
    async fn entries(&self) -> Vec<(String, i32)> {
        let (_, root): (u32, Layout) = (self.menu)
            .call("GetLayout", &(0, -1, Vec::<String>::new()))
            .await
            .unwrap();
        let mut entries = Vec::new();
        let mut rest = vec![root];
        while let Some((id, about, children)) = rest.pop() {
            let label = about.get("label").map(|l| String::try_from(l.clone()));
            if let Some(Ok(label)) = label {
                let is = |key: &str| about.get(key).and_then(|v| i32::try_from(v).ok());
                let label = match (about.contains_key("toggle-type"), is("toggle-state")) {
                    (true, Some(1)) => format!("[x] {label}"),
                    (true, _) => format!("[ ] {label}"),
                    _ => label,
                };
                entries.push((label, id));
            }
            for child in children.into_iter().rev() {
                rest.push(Structure::try_from(child).unwrap().try_into().unwrap());
            }
        }
        entries
    }

    async fn shows(&self, wanted: &[&str]) {
        let begin = std::time::Instant::now();
        loop {
            let entries = self.entries().await;
            let labels: Vec<&str> = entries.iter().map(|(label, _)| label.as_str()).collect();
            if labels.len() == wanted.len() && labels.iter().zip(wanted).all(|(l, w)| l.contains(w))
            {
                return;
            }
            assert!(
                begin.elapsed() < PATIENCE,
                "{labels:#?} and not {wanted:#?}"
            );
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }

    async fn click(&self, label: &str) {
        let entries = self.entries().await;
        let (_, id) = (entries.iter().find(|(l, _)| l == label))
            .unwrap_or_else(|| panic!("no {label} in {entries:?}"));
        let event = (id, "clicked", Variant::from(0), 0u32);
        // After "Quit" there may be nobody left to answer.
        let _: zbus::Result<()> = self.menu.call("Event", &event).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_tray() {
    let bus = Bus::start();
    let ana = bus.person();
    ana.has_cloudflared();
    let program = ana.starts("");
    ana.status_when("Stremio", |status| status.str("stremio") == Some("open"));
    // The panel comes later than we do, as when the desktop starts slowly.
    let mut panel = Panel::start(&bus).await;
    let icon = panel.icon().await;
    let pixels: Vec<(i32, i32, Vec<u8>)> = icon.item.get_property("IconPixmap").await.unwrap();
    assert_eq!(pixels.len(), 2);
    for (width, height, pixels) in pixels {
        assert_eq!(pixels.len() as i32, width * height * 4);
    }

    let start = |always_tunnel: &'static str| {
        [
            "No room at the moment.",
            "Host a room",
            always_tunnel,
            "Quit",
        ]
    };
    icon.shows(&start("[ ] Always use the tunnel")).await;
    icon.click("[ ] Always use the tunnel").await;
    icon.shows(&start("[x] Always use the tunnel")).await;
    icon.click("Host a room").await;
    let in_room = |controls: &'static str| {
        [
            "you are hosting",
            "Copy invite link",
            controls,
            "Participants",
            "Ana",
            "Leave the room",
            "Quit",
        ]
    };
    icon.shows(&in_room("[ ] Host controls")).await;
    icon.click("[ ] Host controls").await;
    icon.shows(&in_room("[x] Host controls")).await;
    assert!(ana.status().flag("controls"));
    ana.gets("controls off");
    icon.shows(&in_room("[ ] Host controls")).await;

    icon.click("Leave the room").await;
    icon.shows(&start("[x] Always use the tunnel")).await;
    icon.click("Quit").await;
    assert_eq!(program.ends().code(), Some(0));
}

// ---- Notifications ----

#[derive(Clone, Debug, PartialEq)]
struct Shown {
    id: u32,
    text: String,
    /// Key and label.
    buttons: Vec<String>,
    urgency: u8,
}

/// Shows notifications to nobody.
struct Server {
    shown: watch::Sender<Vec<Shown>>,
    last: u32,
    /// While this is false, what is shown can be seen already, but whoever sent it does not know its number yet.
    answers: watch::Receiver<bool>,
}

#[interface(name = "org.freedesktop.Notifications")]
impl Server {
    fn get_capabilities(&self) -> Vec<String> {
        ["actions", "body", "body-markup"]
            .map(str::to_owned)
            .to_vec()
    }

    #[expect(clippy::too_many_arguments, reason = "the interface is like that")]
    async fn notify(
        &mut self,
        _app: String,
        _replaces: u32,
        _icon: String,
        title: String,
        text: String,
        buttons: Vec<String>,
        hints: HashMap<String, OwnedVariant>,
        _expires: i32,
    ) -> u32 {
        assert_eq!(title, "Watch Together");
        self.last += 1;
        let shown = Shown {
            id: self.last,
            text,
            buttons,
            urgency: u8::try_from(&hints["urgency"]).unwrap(),
        };
        self.shown.send_modify(|all| all.push(shown));
        let _ = self.answers.wait_for(|answers| *answers).await;
        self.last
    }

    fn close_notification(&self, id: u32) {
        self.shown.send_modify(|all| all.retain(|one| one.id != id));
    }

    #[zbus(signal)]
    async fn action_invoked(to: &SignalEmitter<'_>, id: u32, key: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn notification_closed(to: &SignalEmitter<'_>, id: u32, why: u32) -> zbus::Result<()>;
}

struct Notifications {
    bus: Connection,
    shown: watch::Receiver<Vec<Shown>>,
    answers: watch::Sender<bool>,
}

impl Notifications {
    async fn start(bus: &Bus) -> Notifications {
        let (sender, shown) = watch::channel(Vec::new());
        let (answers, answers_now) = watch::channel(true);
        let server = Server {
            shown: sender,
            last: 0,
            answers: answers_now,
        };
        let bus = bus
            .connect()
            .name("org.freedesktop.Notifications")
            .serve_at("/org/freedesktop/Notifications", server)
            .build()
            .await
            .unwrap();
        Notifications {
            bus,
            shown,
            answers,
        }
    }

    async fn one(&mut self, text: &str) -> Shown {
        let all = until(text, &mut self.shown, |all| {
            all.iter().any(|one| one.text.contains(text))
        })
        .await;
        (all.into_iter().rfind(|one| one.text.contains(text))).unwrap()
    }

    /// The person presses a button, and the notification goes away, like GNOME does it.
    async fn press(&self, shown: &Shown, key: &str) {
        let server = (self.bus.object_server())
            .interface::<_, Server>("/org/freedesktop/Notifications")
            .await
            .unwrap();
        let to = server.signal_emitter();
        Server::action_invoked(to, shown.id, key).await.unwrap();
        Server::notification_closed(to, shown.id, 2).await.unwrap();
        server.get().await.close_notification(shown.id);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn stremio_is_closed_in_a_room() {
    let bus = Bus::start();
    let mut notifications = Notifications::start(&bus).await;
    let ana = bus.person();
    let (mut program, _) = ana.hosts();
    ana.status_when("Stremio", |status| status.str("stremio") == Some("open"));
    program.stremio("close");
    let offer = notifications
        .one("Stremio closed. The room stays open")
        .await;
    assert_eq!(offer.buttons, ["0", "Restart Stremio"]);
    assert_eq!(offer.urgency, 2, "it has to stay until it is answered");
    assert_eq!(ana.status().str("place"), Some("room"));
    notifications.press(&offer, "0").await;
    ana.status_when("Stremio again", |status| {
        status.str("stremio") == Some("open") && status.str("place") == Some("room")
    });

    // The offer goes away with the program.
    program.stremio("close");
    notifications
        .one("Stremio closed. The room stays open")
        .await;
    ana.gets("quit");
    assert_eq!(program.ends().code(), Some(0));
    assert_eq!(*notifications.shown.borrow(), []);
}

/// The offer must not stay behind if the program quits before the desktop has said which number it has.
#[tokio::test(flavor = "multi_thread")]
async fn quits_while_the_offer_is_being_shown() {
    let bus = Bus::start();
    let mut notifications = Notifications::start(&bus).await;
    let ana = bus.person();
    let (mut program, _) = ana.hosts();
    ana.status_when("Stremio", |status| status.str("stremio") == Some("open"));
    notifications.answers.send_replace(false);
    program.stremio("close");
    notifications
        .one("Stremio closed. The room stays open")
        .await;
    let mut quit = (ana.command("quit").stdout(Stdio::null())).spawn().unwrap();
    // The program waits a second for the desktop. On a busy computer the command alone can take longer to return.
    tokio::time::sleep(Duration::from_millis(200)).await;
    notifications.answers.send_replace(true);
    assert!(quit.wait().unwrap().success());
    assert_eq!(program.ends().code(), Some(0));
    assert_eq!(*notifications.shown.borrow(), []);
}

/// From the menu of the desktop there is no terminal to answer in.
#[tokio::test(flavor = "multi_thread")]
async fn started_with_a_click() {
    let bus = Bus::start();
    let mut notifications = Notifications::start(&bus).await;
    let ana = bus.person();
    let click = |args: &str| {
        let mut command = ana.command(args);
        command.stdout(Stdio::null()).stderr(Stdio::null());
        command
    };
    assert_eq!(click("leave").status().unwrap().code(), Some(1));
    notifications.one("stremiowt-rs is not running.").await;

    let mut first = click("host").spawn().unwrap();
    // There is no cloudflared, so the room does not open. The panel says so, not the desktop.
    ana.status_when("the failure", |status| status.str("message").is_some());
    let shown = notifications.shown.borrow().len();
    assert_eq!(shown, 1, "{:?}", notifications.shown.borrow());

    assert!(click("").status().unwrap().success());
    let plain = notifications.one("Stremio is already open").await;
    assert_eq!((plain.buttons.len(), plain.urgency), (0, 1));
    ana.gets("quit");
    assert!(first.wait().unwrap().success());
}
