//! The room's own list: anyone adds and removes films, the host keeps it and sends it whole after each change.
//! People only send an identifier; the host looks the film up.
//!
//! When the host is someone else for a while, the list stays with the one who opened the room: it is their file, and
//! the new host has one of their own that nobody asked to change.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::oneshot;
use tokio::time::timeout;
use wt_protocol::room::ListFilm;
use wt_protocol::text::cut_utf16;
use wt_protocol::{Msg, Value, page, room};

use crate::catalog::{is_film_id, strings};
use crate::files::LIST_MAX;
use crate::game::Game;
use crate::taste::Film;
use crate::turn::Failure;

const LIST_WAIT: Duration = Duration::from_secs(5);

impl Game {
    pub fn on_list_page(self: &Arc<Self>, kind: &str, msg: &Msg) {
        let id = msg.str("id").filter(|id| is_film_id(id));
        if self.room.is_home() {
            match (kind, id) {
                ("roulette-list-get", _) => self.show_list(&self.list.load(), None),
                ("roulette-list-add", Some(id)) => self.add_to_list(self.room.my_name(), id),
                ("roulette-list-remove", Some(id)) => self.remove_from_list(id),
                ("roulette-list-clear", _) if self.room.is_host() => self.clear_list(),
                _ => {}
            }
            return;
        }
        match (kind, id) {
            ("roulette-list-get", _) => self.room.post(room::roulette_list_get()),
            ("roulette-list-clear", _) if self.room.is_host() => self.room.post(Msg::typed(kind)),
            // Only the host clears it.
            ("roulette-list-clear", _) => {}
            // The original forwards anything else, known or not.
            (_, Some(id)) => self.room.post(Msg::typed(kind).with("id", id)),
            _ => {}
        }
    }

    pub fn on_list_room(self: &Arc<Self>, kind: &str, msg: &Msg) {
        let id = msg.str("id").filter(|id| is_film_id(id));
        match (kind, id) {
            ("roulette-list", _) if !self.room.is_home() => {
                if let Some(wanted) = self.state().list_wanted.take() {
                    let _ = wanted.send(read_films(msg, "films"));
                }
                self.room
                    .to_page(page::roulette_list(msg, self.room.is_host()));
            }
            _ if !self.room.is_home() => {}
            ("roulette-list-get", _) => self.send_list(&self.list.load(), None),
            ("roulette-list-add", Some(id)) => self.add_to_list(msg.from_name().to_owned(), id),
            ("roulette-list-remove", Some(id)) => self.remove_from_list(id),
            // Only the host clears it, and the relay sees to that. While that is us, nobody else is.
            ("roulette-list-clear", _) if !self.room.is_host() => self.clear_list(),
            _ => {}
        }
    }

    /// For a host who does not keep the list.
    pub async fn list_from_home(&self) -> Result<Vec<ListFilm>, Failure> {
        let (wanted, list) = oneshot::channel();
        self.state().list_wanted = Some(wanted);
        self.room.post(room::roulette_list_get());
        match timeout(LIST_WAIT, list).await {
            Ok(Ok(list)) => Ok(list),
            _ => Err("the list did not come".into()),
        }
    }

    fn show_list(&self, films: &[ListFilm], note: Option<&str>) {
        let list = room::roulette_list(films, self.most_films(), note);
        self.room
            .to_page(page::roulette_list(&list, self.room.is_host()));
    }

    /// The series take places of the list too. The original only hears that there are fewer.
    fn most_films(&self) -> i32 {
        LIST_MAX.saturating_sub(self.series_file.load().len()) as i32
    }

    pub fn send_list(&self, films: &[ListFilm], note: Option<&str>) {
        self.send_series();
        self.room
            .post(room::roulette_list(films, self.most_films(), note));
        self.show_list(films, note);
    }

    fn add_to_list(self: &Arc<Self>, by: String, id: &str) {
        let current = self.list.load();
        if current.iter().any(|f| f.id == id) {
            return self.send_list(&current, None);
        }
        let series = self.series_file.load().len();
        if current.len() + series >= LIST_MAX {
            return self.send_list(&current, Some("full"));
        }
        let game = self.clone();
        let id = id.to_owned();
        tokio::spawn(async move {
            let film = match game.catalog.film(&id).await {
                Ok(Some(film)) => film,
                Ok(None) => {
                    tracing::info!("roulette: {id} is not in the catalogue");
                    // The list as it was before looking, as in the original.
                    return game.send_list(&current, Some("notfound"));
                }
                Err(e) => return tracing::warn!("roulette: {id}: {e}"),
            };
            let list = game.list.change(|list| {
                let series = game.series_file.load().len();
                if list.len() + series >= LIST_MAX || list.iter().any(|f| f.id == id) {
                    return false;
                }
                list.push(to_list(film, &by));
                true
            });
            game.send_list(&list, None);
        });
    }

    pub fn remove_from_list(&self, id: &str) {
        let list = self.list.change(|list| {
            let before = list.len();
            list.retain(|f| f.id != id);
            list.len() < before
        });
        self.send_list(&list, None);
    }

    fn clear_list(&self) {
        self.clear_series();
        let list = self.list.change(|list| {
            let some = !list.is_empty();
            list.clear();
            some
        });
        self.send_list(&list, None);
    }
}

/// A film or a series of the catalogue, as the list keeps it.
pub fn to_list(film: Film, by: &str) -> ListFilm {
    ListFilm {
        id: film.id,
        name: film.name.map(|name| cut_utf16(&name, 80)),
        year: film.year,
        poster: film.poster,
        genres: film.genres,
        rating: film.rating,
        minutes: film.minutes,
        trailer: film.trailer,
        by: Some(cut_utf16(by, 32)),
    }
}

pub fn read_films(msg: &Msg, key: &str) -> Vec<ListFilm> {
    let films = msg.arr(key).unwrap_or(&[]).iter();
    films
        .filter_map(Value::as_obj)
        .filter_map(read_film)
        .take(LIST_MAX)
        .collect()
}

fn read_film(film: &Msg) -> Option<ListFilm> {
    let text = |key: &str| film.str(key).map(str::to_owned);
    Some(ListFilm {
        id: text("id").filter(|id| is_film_id(id))?,
        name: text("name"),
        year: text("year"),
        poster: text("poster"),
        genres: strings(film.arr("genres").unwrap_or(&[])),
        rating: film.get("rating").and_then(|n| n.to_f64().ok())?,
        minutes: film.get("minutes").and_then(|n| n.to_i32().ok())?,
        trailer: text("trailer"),
        by: text("by"),
    })
}
