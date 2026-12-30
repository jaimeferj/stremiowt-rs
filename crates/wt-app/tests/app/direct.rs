//! Direct connections. They are real ones, on this computer only: without a meeting server, the invite says where.

use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::watch;
use tokio::time::sleep;
use wt_app::{Command, OpenRoom, Settings};
use wt_direct::Door;
use wt_invite::{Invite, InviteError};
use wt_protocol::Msg;
use wt_relay::Relay;

use crate::fake::until;
use crate::host::is_the_host;
use crate::{ADDRESS, Person, Setup};

pub fn here() -> wt_direct::Settings {
    wt_direct::Settings {
        meeting_servers: Vec::new(),
        listen_on: Some(Ipv4Addr::LOCALHOST.into()),
        ..Default::default()
    }
}

/// Direct connections, unless the settings of this person say no.
pub fn directly(setup: &mut Setup) {
    setup.options.direct = Arc::new(|settings| settings.direct().map(|_| here()));
}

/// Never reaches the address in an invite, as while a tunnel is not there yet.
pub fn only_directly(setup: &mut Setup) {
    directly(setup);
    setup.options.reach = |_| "http://127.0.0.1:1".to_owned();
}

pub fn always_by_tunnel(setup: &mut Setup) {
    directly(setup);
    setup.options.settings.set_always_tunnel(true);
}

pub fn no_tunnel() -> OpenRoom {
    Arc::new(|_, _| Box::pin(async { Err(InviteError::Tunnel("no way out".to_owned())) }))
}

impl Person {
    async fn notice(&self, what: &str) -> Msg {
        let is_so = |panel: &Msg| panel.str("notice").is_some_and(|n| n.contains(what));
        self.stremio.panel(what, is_so).await
    }

    pub async fn says_to(&self, text: &str, others: &[&Person]) {
        let say = Msg::typed("chat").with("text", text);
        self.stremio
            .says(&wt_protocol::json::write_msg(&say).unwrap());
        for other in others {
            other
                .stremio
                .until(text, |now| now.was_told("chat", "text", text))
                .await;
        }
    }
}

#[tokio::test]
async fn friends_get_in_before_the_tunnel_is_ready() {
    let (friends, seen) = watch::channel(false);
    let ana = Person::start_with("Ana", "host", |setup| {
        directly(setup);
        setup.options.open_room = Arc::new(move |_, _| {
            let seen = seen.clone();
            Box::pin(async move {
                let mut room = wt_invite::host_at(ADDRESS, 0).await?;
                room.reachable = seen;
                Ok(room)
            })
        });
    })
    .await;
    ana.is_with(1).await;
    ana.notice("who have stremiowt-rs can already try").await;
    let code = ana.invite().await;
    let invite = Invite::parse(&code).unwrap();
    assert!(invite.server.is_some() && invite.direct.is_some());

    let bea = Person::start_with("Bea", "", only_directly).await;
    let printed = bea.types(&format!("join {code}")).await.unwrap();
    assert!(
        printed.iter().any(|line| line.contains("IP address")),
        "{printed:?}"
    );
    bea.is_with(2).await;
    bea.notice("IP address").await;
    // The same room, for whoever does not want that or has the original.
    let carla = Person::start_with("Carla", "", always_by_tunnel).await;
    let printed = carla.types(&format!("join {code}")).await.unwrap();
    assert!(
        !printed.iter().any(|line| line.contains("IP address")),
        "{printed:?}"
    );
    assert!(!carla.is_with(3).await.contains("notice"));
    ana.says_to("from the host", &[&bea, &carla]).await;
    bea.says_to("from a direct friend", &[&ana, &carla]).await;
    carla.says_to("from the tunnel", &[&ana, &bea]).await;
    for (person, direct) in [(&ana, true), (&bea, true), (&carla, false)] {
        let status = person.types("status --json").await.unwrap();
        assert!(status[0].ends_with(&format!(r#""direct":{direct}}}"#)));
    }

    // Now it is, and later it is gone.
    friends.send_replace(true);
    ana.notice("IP address").await;
    friends.send_replace(false);
    ana.notice("only friends who have stremiowt-rs can still try")
        .await;
}

#[tokio::test]
async fn a_room_without_a_tunnel() {
    let ana = Person::start_with("Ana", "", |setup| {
        directly(setup);
        setup.options.open_room = no_tunnel();
    })
    .await;
    let printed = ana.types("host").await.unwrap();
    assert!(
        printed.iter().any(|line| line.contains("only works for")),
        "{printed:?}"
    );
    ana.is_with(1).await;
    ana.notice("this invite only works for friends who have stremiowt-rs")
        .await;
    let code = ana.invite().await;
    let invite = Invite::parse(&code).unwrap();
    assert!(invite.server.is_none() && invite.direct.is_some());

    let bea = Person::start_with("Bea", &format!("join {code}"), directly).await;
    bea.is_with(2).await;
    bea.says_to("hello", &[&ana]).await;
    ana.says_to("hello to you", &[&bea]).await;

    let carla = Person::start_with("Carla", "", always_by_tunnel).await;
    let refused = carla.types(&format!("join {code}")).await.unwrap_err();
    assert!(refused.contains("“Always use the tunnel” is ticked"));
    let dora = Person::start("Dora", "").await;
    let refused = dora.types(&format!("join {code}")).await.unwrap_err();
    assert!(refused.contains("that is not possible here"));
}

/// There is no other way between them, so what the new host says goes directly as well.
#[tokio::test]
async fn the_host_can_be_someone_who_came_directly() {
    let ana = Person::start_with("Ana", "host", |setup| {
        directly(setup);
        setup.options.open_room = no_tunnel();
    })
    .await;
    ana.is_with(1).await;
    let join = format!("join {}", ana.invite().await);
    let bea = Person::start_with("Bea", &join, directly).await;
    ana.is_with(2).await;
    bea.is_with(2).await;

    ana.types("pass Bea").await.unwrap();
    bea.stremio
        .panel("the question", |p| p.flag("asksMe"))
        .await;
    bea.types("accept").await.unwrap();
    is_the_host(&bea, &ana, "Bea").await;
    // The room is still Ana's, and one notice says all there is to know about it.
    let panel = ana.notice("even if someone else is the host").await;
    let notice = panel.str("notice").unwrap();
    assert!(
        notice.contains("only works for") && notice.contains("IP address"),
        "{notice}"
    );
    let panel = bea.notice("IP address").await;
    assert!(!panel.contains("code") && !panel.str("notice").unwrap().contains("the host"));
    bea.types("controls on").await.unwrap();
    ana.stremio.panel("the switch", |p| p.flag("admin")).await;

    bea.types("leave").await.unwrap();
    ana.stremio
        .panel("the host again", |p| p.flag("host") && p.flag("connected"))
        .await;
}

#[tokio::test]
async fn neither_a_tunnel_nor_direct_connections() {
    let ana = Person::start_with("Ana", "", |setup| {
        always_by_tunnel(setup);
        setup.options.open_room = no_tunnel();
    })
    .await;
    let refused = ana.types("host").await.unwrap_err();
    assert!(refused.contains("(no way out)"), "{refused}");
}

/// A room whose relay the test can give connections to as well.
pub fn with_relay(relay: Arc<Mutex<Option<Arc<Relay>>>>) -> OpenRoom {
    Arc::new(move |_, _| {
        let relay = relay.clone();
        Box::pin(async move {
            let room = wt_invite::host_at(ADDRESS, 0).await?;
            *relay.lock().unwrap() = Some(room.relay.clone());
            Ok(room)
        })
    })
}

#[tokio::test]
async fn a_direct_connection_that_ends_or_never_works() {
    let relay = Arc::new(Mutex::new(None));
    let open = with_relay(relay.clone());
    let ana = Person::start_with("Ana", "host", |setup| setup.options.open_room = open).await;
    ana.is_with(1).await;
    let mut invite = Invite::parse(&ana.invite().await).unwrap();

    // The test has the door, so that it can close it without closing the room.
    let relay = relay.lock().unwrap().take().unwrap();
    let (came, mut seen) = watch::channel(0);
    let serve = move |stream| {
        came.send_modify(|n| *n += 1);
        relay.serve(stream);
    };
    let door = Door::open(&here(), serve, |_| ()).await.unwrap();
    invite.direct = Some(door.ticket());
    let join = format!("join {}", invite.code());

    let bea = Person::start_with("Bea", &join, directly).await;
    ana.is_with(2).await;
    // It may have come in by the other way first.
    until("a direct connection", &mut seen, |n| *n == 1).await;
    ana.says_to("before", &[&bea]).await;
    let toasts = |person: &Person| {
        let told = person.stremio.now().told;
        told.iter()
            .filter(|msg| msg.kind() == Some("toast"))
            .count()
    };
    let (told_ana, told_bea) = (toasts(&ana), toasts(&bea));
    drop(door);
    bea.says_to("at that moment", &[&ana]).await;
    // Whoever writes faster than that is not heard.
    sleep(Duration::from_millis(700)).await;
    ana.says_to("later", &[&bea]).await;
    // Nobody left and nobody came.
    assert_eq!((toasts(&ana), toasts(&bea)), (told_ana, told_bea));
    let chats = |person: &Person| {
        let told = person.stremio.now().told;
        let chats = told.iter().filter(|msg| msg.kind() == Some("chat"));
        chats
            .filter_map(|msg| msg.str("text").map(str::to_owned))
            .collect::<Vec<_>>()
    };
    for person in [&ana, &bea] {
        assert_eq!(chats(person), ["before", "at that moment", "later"]);
    }

    // Nobody opens that door any more.
    let carla = Person::start_with("Carla", &join, directly).await;
    carla.is_with(3).await;
    carla.says_to("I took the tunnel", &[&ana, &bea]).await;
}

#[tokio::test]
async fn the_tick_is_for_the_next_room() {
    let ana = Person::start_with("Ana", "host", directly).await;
    ana.is_with(1).await;
    ana.remote.tell(Command::AlwaysTunnel(true));
    ana.view("the tick", |view| view.always_tunnel).await;
    assert!(Settings::load(&ana.data.path().join("settings.json")).always_tunnel());
    ana.notice("IP address").await;
    ana.types("leave").await.unwrap();
    ana.types("host").await.unwrap();
    assert!(!ana.is_with(1).await.contains("notice"));
    let has_door = async || {
        let invite = Invite::parse(&ana.invite().await).unwrap();
        invite.direct.is_some()
    };
    assert!(!has_door().await);

    ana.types("leave").await.unwrap();
    ana.remote.tell(Command::AlwaysTunnel(false));
    ana.view("no tick", |view| !view.always_tunnel).await;
    ana.types("host").await.unwrap();
    assert!(has_door().await);
    // Everybody can reach everybody there.
    ana.types("leave").await.unwrap();
    ana.types("host --lan").await.unwrap();
    assert!(!has_door().await);
}
