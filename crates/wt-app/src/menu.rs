//! What the icon near the clock offers, for when the panel cannot be reached. Made from the [`View`] like everything
//! else, and it only offers what makes sense at that moment.

use wt_i18n::Texts;

use crate::command::Command;
use crate::view::{self, Joined, Place, Room, StremioIs, View};

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// Only to be read.
    Line(String),
    Action(String, Command),
    /// Its command asks for the opposite of what is shown. The tick moves when the program has done it.
    Tick(String, bool, Command),
    Submenu(String, Vec<Item>),
    Separator,
}

/// The first line of the menu, and what the icon itself says.
pub fn status(view: &View, texts: &Texts) -> String {
    match (&view.place, view.stremio) {
        (Place::Room(room), _) => view::room_line(room, texts),
        (Place::Opening(message), _) => message.clone(),
        (Place::Start(_), StremioIs::Waiting) => texts.t(view::WAITING),
        (Place::Start(_), StremioIs::Starting) => texts.t(view::STARTING),
        (Place::Start(_), _) => texts.t("Aucun salon en cours."),
    }
}

pub fn items(view: &View, texts: &Texts) -> Vec<Item> {
    let mut items = vec![Item::Line(status(view, texts)), Item::Separator];
    if view.stremio == StremioIs::Closed {
        items.push(Item::Action(texts.t("Relancer Stremio"), Command::Open));
    }
    match &view.place {
        Place::Start(_) => {
            items.push(Item::Action(
                texts.t("Héberger un salon"),
                Command::Host {
                    name: None,
                    lan: false,
                },
            ));
            // Not in a room, where it would change nothing until the next one.
            items.push(Item::Tick(
                texts.t(view::ALWAYS_TUNNEL),
                view.always_tunnel,
                Command::AlwaysTunnel(!view.always_tunnel),
            ));
        }
        Place::Opening(_) => items.push(Item::Action(texts.t("Annuler"), Command::Leave)),
        Place::Room(room) => {
            items.extend(in_room(room, texts));
            items.push(Item::Action(texts.t("Quitter le salon"), Command::Leave));
        }
    }
    items.push(Item::Separator);
    items.push(Item::Action(texts.t("Quitter"), Command::Quit));
    items
}

fn in_room(room: &Room, texts: &Texts) -> Vec<Item> {
    let mut items = Vec::new();
    if room.hosted.is_some() {
        let text = texts.t("Copier le lien d'invitation");
        items.push(Item::Action(text, Command::CopyInvite));
    }
    if room.state.is_host {
        items.push(Item::Tick(
            texts.t("Hébergeur admin"),
            room.state.admin,
            Command::Controls(!room.state.admin),
        ));
    }
    if let Some(call) = &room.call {
        if call.joined == Joined::No {
            items.push(Item::Action(
                texts.t("Rejoindre l'appel"),
                Command::Call(true),
            ));
        } else {
            items.push(Item::Tick(
                texts.t("Micro"),
                call.mic,
                Command::Mic(!call.mic),
            ));
            if let Some(mics) = &call.microphones {
                let names = mics.names(texts);
                let options = names.into_iter().enumerate().map(|(i, name)| {
                    Item::Tick(
                        name.clone(),
                        mics.selected() == Some(i),
                        Command::UseMic((i != 0).then_some(name)),
                    )
                });
                items.push(Item::Submenu(
                    texts.t("Choisir le micro"),
                    options.collect(),
                ));
            }
            items.push(Item::Tick(
                texts.t("Caméra"),
                call.camera,
                Command::Camera(!call.camera),
            ));
            items.extend(call.camera_hint.map(|hint| Item::Line(texts.t(hint))));
            items.push(Item::Tick(
                texts.t("Voir ma propre image"),
                call.preview,
                Command::Preview(!call.preview),
            ));
            if call.has_hidden_cameras() {
                items.push(Item::Action(texts.t("Voir les caméras"), Command::Cameras));
            }
            items.push(Item::Action(
                texts.t("Quitter l'appel"),
                Command::Call(false),
            ));
        }
    }
    items.push(Item::Submenu(texts.t("Participants"), people(room)));
    items
}

/// The host can untick somebody to stop waiting for them.
fn people(room: &Room) -> Vec<Item> {
    let state = &room.state;
    (state.members.iter())
        .map(|who| {
            if state.is_host && *who != state.name {
                let waits = !state.not_waited.contains(who);
                let command = Command::WaitFor {
                    who: who.clone(),
                    on: !waits,
                };
                return Item::Tick(who.clone(), waits, command);
            }
            Item::Line(who.clone())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use wt_ports::RoomState;

    use super::*;
    use crate::view::{Friends, Hosted, Short, Start};

    fn menu(view: View) -> Vec<String> {
        let mut lines = Vec::new();
        write(&items(&view, &Texts::new("en")), "", &mut lines);
        lines
    }

    fn write(items: &[Item], blank: &str, lines: &mut Vec<String>) {
        for item in items {
            match item {
                Item::Line(text) => lines.push(format!("{blank}({text})")),
                Item::Action(label, _) => lines.push(format!("{blank}{label}")),
                Item::Tick(label, checked, _) => {
                    let tick = if *checked { 'x' } else { ' ' };
                    lines.push(format!("{blank}[{tick}] {label}"));
                }
                Item::Submenu(label, items) => {
                    lines.push(format!("{blank}{label}:"));
                    write(items, "  ", lines);
                }
                Item::Separator => {}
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
                members: vec!["Ana".into(), "Bea".into(), "Carla".into()],
                not_waited: vec!["Carla".into()],
                ..RoomState::default()
            },
            hosted: Some(Hosted {
                invite: "WT-longlonglong".into(),
                short: Short::None,
                page: None,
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
                "Copy invite link",
                "[ ] Host controls",
                "Participants:",
                "  (Ana)",
                "  [x] Bea",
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
        let in_call = |joined, mic, talks| {
            let caller = view::Caller {
                n: 1,
                volume: None,
                name: "Bea".into(),
                way: view::Way::Direct,
                talks,
                camera: true,
            };
            let call = Some(view::Call {
                id: None,
                joined,
                mic,
                microphones: None,
                camera: false,
                camera_hint: None,
                quality: None,
                has_window: false,
                preview: true,
                shows_address: true,
                has_numbers: true,
                codec: view::Codec::Quiet,
                people: vec![caller],
            });
            let room = Room { call, ..room() };
            menu(view(StremioIs::Open, Place::Room(Box::new(room))))
        };
        let lines = in_call(Joined::No, false, false);
        assert!(lines.contains(&"Join the call".to_owned()), "{lines:?}");
        assert!(!lines.iter().any(|line| line.contains("Microphone")));
        let lines = in_call(Joined::Yes, true, false);
        assert!(lines.contains(&"[x] Microphone".to_owned()), "{lines:?}");
        assert!(lines.contains(&"[ ] Camera".to_owned()), "{lines:?}");
        assert!(lines.contains(&"Show the cameras".to_owned()));
        assert!(lines.contains(&"[x] Show my own picture".to_owned()));
        assert!(lines.contains(&"Leave the call".to_owned()));
        // The menu does not change because somebody talks: `linux/tray.rs` counts on it.
        assert_eq!(lines, in_call(Joined::Yes, true, true));
    }

    /// Issue #7: the role can move to someone else while the relay stays.
    #[test]
    fn the_host_and_the_place_of_the_relay_are_two_things() {
        let mut gave_it_away = room();
        gave_it_away.state.is_host = false;
        let lines = menu(view(StremioIs::Open, Place::Room(Box::new(gave_it_away))));
        assert!(lines.contains(&"Copy invite link".to_owned()));
        assert!(!lines.iter().any(|line| line.contains('[')), "{lines:?}");

        let mut was_given_it = room();
        was_given_it.hosted = None;
        let lines = menu(view(StremioIs::Open, Place::Room(Box::new(was_given_it))));
        assert!(!lines.contains(&"Copy invite link".to_owned()));
        assert!(lines.contains(&"[ ] Host controls".to_owned()));
        assert!(lines.contains(&"  [x] Bea".to_owned()));
    }
}
