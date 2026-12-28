//! The room's own list: anyone adds and removes films, the host keeps it and sends it whole after each change.
//! People only send an identifier; the host looks the film up.

use std::sync::Arc;

use wt_protocol::room::ListFilm;
use wt_protocol::text::cut_utf16;
use wt_protocol::{Msg, page, room};

use crate::catalog::is_film_id;
use crate::files::LIST_MAX;
use crate::game::Game;

impl Game {
    pub fn on_list_page(self: &Arc<Self>, kind: &str, msg: &Msg) {
        let id = msg.str("id").filter(|id| is_film_id(id));
        if self.room.is_host() {
            match (kind, id) {
                ("roulette-list-get", _) => self.show_list(&self.list.load(), None),
                ("roulette-list-add", Some(id)) => self.add_to_list(self.room.my_name(), id),
                ("roulette-list-remove", Some(id)) => self.remove_from_list(id),
                ("roulette-list-clear", _) => self.clear_list(),
                _ => {}
            }
            return;
        }
        match (kind, id) {
            ("roulette-list-get", _) => self.room.post(room::roulette_list_get()),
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
            ("roulette-list", _) if !self.room.is_host() => {
                self.room.to_page(page::roulette_list(msg, false));
            }
            _ if !self.room.is_host() => {}
            ("roulette-list-get", _) => self.send_list(&self.list.load(), None),
            ("roulette-list-add", Some(id)) => self.add_to_list(msg.from_name().to_owned(), id),
            ("roulette-list-remove", Some(id)) => self.remove_from_list(id),
            _ => {}
        }
    }

    fn show_list(&self, films: &[ListFilm], note: Option<&str>) {
        let list = room::roulette_list(films, LIST_MAX as i32, note);
        self.room.to_page(page::roulette_list(&list, true));
    }

    fn send_list(&self, films: &[ListFilm], note: Option<&str>) {
        self.room
            .post(room::roulette_list(films, LIST_MAX as i32, note));
        self.show_list(films, note);
    }

    fn add_to_list(self: &Arc<Self>, by: String, id: &str) {
        let current = self.list.load();
        if current.iter().any(|f| f.id == id) {
            return self.send_list(&current, None);
        }
        if current.len() >= LIST_MAX {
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
                if list.len() >= LIST_MAX || list.iter().any(|f| f.id == id) {
                    return false;
                }
                list.push(ListFilm {
                    id: film.id,
                    name: film.name.map(|name| cut_utf16(&name, 80)),
                    year: film.year,
                    poster: film.poster,
                    genres: film.genres,
                    rating: film.rating,
                    minutes: film.minutes,
                    trailer: film.trailer,
                    by: Some(cut_utf16(&by, 32)),
                });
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
        let list = self.list.change(|list| {
            let some = !list.is_empty();
            list.clear();
            some
        });
        self.send_list(&list, None);
    }
}
