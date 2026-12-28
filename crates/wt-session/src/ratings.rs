//! Ratings shared in the room.

use wt_i18n::Texts;
use wt_ports::SessionEvent;
use wt_protocol::{Msg, page, room};

use crate::core::{Core, Unreadable};

fn stars(texts: &Texts, rating: f64) -> String {
    if rating <= 0.0 {
        return texts.t("pas noté");
    }
    let half = if rating.fract() >= 0.5 { "½" } else { "" };
    "★".repeat(rating as usize) + half
}

impl Core {
    pub fn share_rating(&self, imdb: &str, title: &str, rating: f64) {
        if rating.is_nan() || rating <= 0.0 {
            return;
        }
        self.add_rating(imdb, title, &self.name, rating);
        self.post(&room::rating(imdb, title, rating));
    }

    pub fn on_rating(&self, msg: &Msg) -> Result<(), Unreadable> {
        let (Some(imdb), Some(rating)) = (msg.str("imdb"), msg.get("rating")) else {
            return Ok(());
        };
        let rating = rating.to_f64()?;
        if rating.is_nan() {
            return Err(Unreadable);
        }
        let title = msg.str("title").unwrap_or(imdb);
        self.add_rating(imdb, title, msg.from_name(), rating.clamp(0.5, 5.0));
        Ok(())
    }

    fn add_rating(&self, imdb: &str, title: &str, who: &str, rating: f64) {
        let average = {
            let mut st = self.state();
            let film = st.ratings.entry(imdb.to_owned()).or_default();
            film.insert(who.to_owned(), rating);
            let average = film.values().sum::<f64>() / film.len() as f64;
            (film.len() > 1).then(|| (average * 2.0).round_ties_even() / 2.0)
        };
        self.emit(SessionEvent::Rating {
            who: who.to_owned(),
            title: title.to_owned(),
            rating,
            average,
        });
        if who != self.name {
            let stars = stars(&self.texts, rating);
            let text = self.texts.f("{0} a noté {1} : {2}", &[who, title, &stars]);
            self.to_page(&page::toast(&text));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_count_halves() {
        let texts = Texts::new("fr");
        for (rating, shown) in [
            (0.0, "pas noté"),
            (0.5, "½"),
            (3.0, "★★★"),
            (3.4, "★★★"),
            (4.5, "★★★★½"),
            (5.0, "★★★★★"),
        ] {
            assert_eq!(stars(&texts, rating), shown);
        }
    }
}
