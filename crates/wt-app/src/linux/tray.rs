//! The icon near the clock and its menu, for when the panel cannot be reached. Drawn from the [`View`] like
//! everything else, and it only offers what makes sense at that moment.

use ksni::menu::{CheckmarkItem, MenuItem, StandardItem, Submenu};
use ksni::{Icon, ToolTip, TrayMethods};
use wt_i18n::Texts;

use crate::app::Remote;
use crate::command::Command;
use crate::view::{self, Joined, Place, Room, StremioIs, View};

/// Follows the program until that ends. Without a tray on this desktop it waits for one, which costs nothing.
pub async fn show(texts: Texts, remote: Remote) {
    let mut views = remote.view.clone();
    let view = views.borrow_and_update().clone();
    let mut shown = view.clone();
    let tray = Tray {
        view,
        texts,
        tell: Box::new(move |command| remote.tell(command)),
    };
    let tray = match tray.assume_sni_available(true).spawn().await {
        Ok(tray) => tray,
        Err(e) => return tracing::info!("no tray: {e}"),
    };
    while views.changed().await.is_ok() {
        let view = views.borrow_and_update().clone();
        // Who talks in the call changes all the time, and an open menu would be drawn again each time.
        if quiet(view.clone()) == quiet(shown.clone()) {
            continue;
        }
        shown = view.clone();
        tray.update(|tray| tray.view = view).await;
    }
    tray.shutdown().await;
}

/// The view as if nobody in the call said anything.
fn quiet(mut view: View) -> View {
    if let Place::Room(room) = &mut view.place {
        let people = room.call.iter_mut().flat_map(|call| &mut call.people);
        people.for_each(|who| who.talks = false);
    }
    view
}

struct Tray {
    view: View,
    texts: Texts,
    tell: Box<dyn Fn(Command) + Send>,
}

type Item = MenuItem<Tray>;

impl Tray {
    fn t(&self, text: &str) -> String {
        self.texts.t(text)
    }

    fn item(&self, text: &str, command: Command) -> Item {
        StandardItem {
            label: label(&self.t(text)),
            activate: Box::new(move |tray: &mut Tray, _| (tray.tell)(command.clone())),
            ..StandardItem::default()
        }
        .into()
    }

    /// Asks for the opposite of what is shown. The tick moves when the program has done it.
    fn tick(&self, text: &str, checked: bool, command: Command) -> Item {
        CheckmarkItem {
            label: label(text),
            checked,
            activate: Box::new(move |tray: &mut Tray, _| (tray.tell)(command.clone())),
            ..CheckmarkItem::default()
        }
        .into()
    }

    fn status(&self) -> String {
        match (&self.view.place, self.view.stremio) {
            (Place::Room(room), _) => view::room_line(room, &self.texts),
            (Place::Opening(message), _) => message.clone(),
            (Place::Start(_), StremioIs::Waiting) => self.t(view::WAITING),
            (Place::Start(_), StremioIs::Starting) => self.t(view::STARTING),
            (Place::Start(_), _) => self.t("Aucun salon en cours."),
        }
    }

    fn room(&self, room: &Room) -> Vec<Item> {
        let mut items = Vec::new();
        if let Some(hosted) = &room.hosted {
            let text = match hosted.link {
                Some(_) => "Copier le lien d'invitation",
                None => "Copier le code",
            };
            items.push(self.item(text, Command::CopyInvite));
        }
        if room.state.is_host {
            items.push(self.tick(
                &self.t("Hébergeur admin"),
                room.state.admin,
                Command::Controls(!room.state.admin),
            ));
        }
        if let Some(call) = &room.call {
            if call.joined == Joined::No {
                items.push(self.item("Rejoindre l'appel", Command::Call(true)));
            } else {
                items.push(self.tick(&self.t("Micro"), call.mic, Command::Mic(!call.mic)));
                let camera = Command::Camera(!call.camera);
                items.push(self.tick(&self.t("Caméra"), call.camera, camera));
                if call.has_hidden_cameras() {
                    items.push(self.item("Voir les caméras", Command::Cameras));
                }
                items.push(self.item("Quitter l'appel", Command::Call(false)));
            }
        }
        items.push(
            Submenu {
                label: label(&self.t("Participants")),
                submenu: self.people(room),
                ..Submenu::default()
            }
            .into(),
        );
        items
    }

    /// The host can untick somebody to stop waiting for them.
    fn people(&self, room: &Room) -> Vec<Item> {
        let state = &room.state;
        (state.members.iter())
            .map(|who| {
                if state.is_host && *who != state.name {
                    let waits = !state.not_waited.contains(who);
                    let command = Command::WaitFor {
                        who: who.clone(),
                        on: !waits,
                    };
                    return self.tick(who, waits, command);
                }
                StandardItem {
                    label: label(who),
                    enabled: false,
                    ..StandardItem::default()
                }
                .into()
            })
            .collect()
    }
}

impl ksni::Tray for Tray {
    const MENU_ON_ACTIVATE: bool = true;

    fn id(&self) -> String {
        "stremiowt-rs".to_owned()
    }

    fn title(&self) -> String {
        "Watch Together".to_owned()
    }

    /// As pixels, because there may be no icon of that name: the program works without being installed.
    fn icon_pixmap(&self) -> Vec<Icon> {
        let icon = |size, pixels: &[u8]| Icon {
            width: size,
            height: size,
            data: pixels.to_vec(),
        };
        // `linux/tray-icon.py` makes them.
        vec![
            icon(24, include_bytes!("../../linux/tray-24.argb")),
            icon(48, include_bytes!("../../linux/tray-48.argb")),
        ]
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: self.title(),
            description: self.status(),
            ..ToolTip::default()
        }
    }

    fn menu(&self) -> Vec<Item> {
        let mut items = vec![
            StandardItem {
                label: label(&self.status()),
                enabled: false,
                ..StandardItem::default()
            }
            .into(),
            MenuItem::Separator,
        ];
        if self.view.stremio == StremioIs::Closed {
            items.push(self.item("Relancer Stremio", Command::Open));
        }
        match &self.view.place {
            Place::Start(_) => {
                items.push(self.item(
                    "Héberger un salon",
                    Command::Host {
                        name: None,
                        lan: false,
                    },
                ));
                // Not in a room, where it would change nothing until the next one.
                items.push(self.tick(
                    &self.t(view::ALWAYS_TUNNEL),
                    self.view.always_tunnel,
                    Command::AlwaysTunnel(!self.view.always_tunnel),
                ));
            }
            Place::Opening(_) => items.push(self.item("Annuler", Command::Leave)),
            Place::Room(room) => {
                items.extend(self.room(room));
                items.push(self.item("Quitter le salon", Command::Leave));
            }
        }
        items.push(MenuItem::Separator);
        items.push(self.item("Quitter", Command::Quit));
        items
    }
}

/// A single underline would mark a letter for the keyboard and disappear.
fn label(text: &str) -> String {
    text.replace('_', "__")
}

#[cfg(test)]
mod tests {
    use wt_ports::RoomState;

    use super::*;
    use crate::view::{Friends, Hosted, Start};

    fn menu(view: View) -> Vec<String> {
        let tray = Tray {
            view,
            texts: Texts::new("en"),
            tell: Box::new(|_| {}),
        };
        let mut lines = Vec::new();
        write(&ksni::Tray::menu(&tray), "", &mut lines);
        lines
    }

    fn write(items: &[Item], blank: &str, lines: &mut Vec<String>) {
        for item in items {
            match item {
                MenuItem::Standard(item) if item.enabled => {
                    lines.push(format!("{blank}{}", item.label));
                }
                MenuItem::Standard(item) => lines.push(format!("{blank}({})", item.label)),
                MenuItem::Checkmark(item) => {
                    let tick = if item.checked { 'x' } else { ' ' };
                    lines.push(format!("{blank}[{tick}] {}", item.label));
                }
                MenuItem::Submenu(item) => {
                    lines.push(format!("{blank}{}:", item.label));
                    write(&item.submenu, "  ", lines);
                }
                MenuItem::Separator => {}
                _ => unreachable!(),
            }
        }
    }

    fn view(stremio: StremioIs, place: Place) -> View {
        View {
            name: "Ana".into(),
            stremio,
            always_tunnel: false,
            place,
        }
    }

    fn room() -> Room {
        Room {
            state: RoomState {
                room: "4F21AB".into(),
                name: "Ana".into(),
                is_host: true,
                connected: true,
                members: vec!["Ana".into(), "b_a".into(), "Carla".into()],
                not_waited: vec!["Carla".into()],
                ..RoomState::default()
            },
            hosted: Some(Hosted {
                invite: "WT-longlonglong".into(),
                short_code: None,
                link: None,
                lan: false,
                friends: Friends::Welcome,
            }),
            direct: false,
            call: None,
        }
    }

    #[test]
    fn it_offers_what_makes_sense() {
        let start = || Place::Start(Start::default());
        assert_eq!(
            menu(view(StremioIs::Open, start())),
            [
                "(No room at the moment.)",
                "Host a room",
                "[ ] Always use the tunnel",
                "Quit"
            ]
        );
        let mut hidden = view(StremioIs::Open, start());
        hidden.always_tunnel = true;
        assert_eq!(menu(hidden)[2], "[x] Always use the tunnel");
        assert_eq!(
            menu(view(StremioIs::Starting, start()))[0],
            "(Starting Stremio in Watch Together mode…)"
        );
        assert_eq!(
            menu(view(StremioIs::Waiting, start())),
            [
                "(The Stremio from last time is still open. This goes on by itself once it is closed.)",
                "Host a room",
                "[ ] Always use the tunnel",
                "Quit"
            ]
        );
        assert_eq!(
            menu(view(StremioIs::Open, Place::Opening("Wait".into()))),
            ["(Wait)", "Cancel", "Quit"]
        );
        let mut hosting = room();
        let in_room = |stremio, room: &Room| view(stremio, Place::Room(Box::new(room.clone())));
        assert_eq!(
            menu(in_room(StremioIs::Open, &hosting)),
            [
                "(Room 4F21AB · you are hosting)",
                "Copy code",
                "[ ] Host controls",
                "Participants:",
                "  (Ana)",
                "  [x] b__a",
                "  [ ] Carla",
                "Leave the room",
                "Quit"
            ]
        );
        hosting.state.admin = true;
        hosting.state.stremio_down = true;
        let lines = menu(in_room(StremioIs::Closed, &hosting));
        assert_eq!(lines[0], "(Room 4F21AB · Stremio closed)");
        assert_eq!(lines[1], "Restart Stremio");
        assert!(lines.contains(&"[x] Host controls".to_owned()));
    }

    #[test]
    fn the_call() {
        let caller = |talks| view::Caller {
            name: "b_a".into(),
            way: view::Way::Direct,
            talks,
            camera: true,
        };
        let in_call = |joined, mic, talks| {
            let call = Some(view::Call {
                id: None,
                joined,
                mic,
                camera: false,
                has_window: false,
                shows_address: true,
                people: vec![caller(talks)],
            });
            view(
                StremioIs::Open,
                Place::Room(Box::new(Room { call, ..room() })),
            )
        };
        let lines = menu(in_call(Joined::No, false, false));
        assert!(lines.contains(&"Join the call".to_owned()), "{lines:?}");
        assert!(!lines.iter().any(|line| line.contains("Microphone")));
        let lines = menu(in_call(Joined::Yes, true, false));
        assert!(lines.contains(&"[x] Microphone".to_owned()), "{lines:?}");
        assert!(lines.contains(&"[ ] Camera".to_owned()), "{lines:?}");
        assert!(lines.contains(&"Show the cameras".to_owned()));
        assert!(lines.contains(&"Leave the call".to_owned()));

        let (silent, talks) = (
            in_call(Joined::Yes, true, false),
            in_call(Joined::Yes, true, true),
        );
        assert_ne!(silent, talks);
        assert_eq!(quiet(silent.clone()), quiet(talks));
        assert_ne!(quiet(silent), quiet(in_call(Joined::Yes, false, false)));
    }

    /// Issue #7: the role can move to someone else while the relay stays.
    #[test]
    fn the_host_and_the_place_of_the_relay_are_two_things() {
        let mut gave_it_away = room();
        gave_it_away.state.is_host = false;
        let lines = menu(view(StremioIs::Open, Place::Room(Box::new(gave_it_away))));
        assert!(lines.contains(&"Copy code".to_owned()));
        assert!(!lines.iter().any(|line| line.contains('[')), "{lines:?}");

        let mut was_given_it = room();
        was_given_it.hosted = None;
        let lines = menu(view(StremioIs::Open, Place::Room(Box::new(was_given_it))));
        assert!(!lines.contains(&"Copy code".to_owned()));
        assert!(lines.contains(&"[ ] Host controls".to_owned()));
        assert!(lines.contains(&"  [x] b__a".to_owned()));
    }
}
