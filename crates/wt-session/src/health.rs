//! Torrents too slow for the film. While our player is stuck, Stremio's streaming server says how fast the
//! torrent comes in; if that is not enough, everyone is told once, so they can pick a source with more seeds.

use std::sync::Arc;
use std::time::Duration;

use tokio::time::{Instant, sleep, timeout};
use tracing::warn;
use wt_protocol::{Msg, json, page, room};

use crate::core::{Core, Unreadable};

const CHECK_EVERY: Duration = Duration::from_secs(5);
const STATS_TIMEOUT: Duration = Duration::from_secs(3);
const SLOW_CHECKS: u32 = 3;
const NOTICE_EVERY: Duration = Duration::from_secs(60);
/// Seconds, until the page knows.
const USUAL_LENGTH: f64 = 7200.0;

#[derive(Default)]
pub(crate) struct Torrent {
    /// `None` for a direct link, Real-Debrid…
    hash: Option<String>,
    file: i32,
    slow_count: u32,
    reported: bool,
}

impl Core {
    /// The page says so for every new video.
    pub fn on_torrent(self: &Arc<Self>, msg: &Msg) -> Result<(), Unreadable> {
        let hash = msg
            .str("hash")
            .filter(|h| h.len() == 40 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
            .map(str::to_owned);
        let previous = std::mem::replace(&mut self.state().torrent.hash, hash.clone());
        // Stremio would go on downloading the old file for some twenty seconds, taking half the speed from the
        // new one. The next episode of the same torrent keeps it: its peers are already connected.
        if let Some(previous) = previous.filter(|p| Some(p) != hash.as_ref()) {
            let request = self
                .http
                .get(&format!("{}/{previous}/remove", self.streaming_server));
            self.begin(async move { drop(request.send().await) });
        }
        let file = msg.get("idx").map_or(Ok(0), |v| v.to_i32())?;
        self.state().torrent = Torrent {
            hash,
            file,
            ..Default::default()
        };
        Ok(())
    }

    pub async fn watch_download(self: Arc<Self>) {
        loop {
            sleep(CHECK_EVERY).await;
            if let Err(e) = self.check_download().await {
                warn!("torrent speed: {e}");
            }
        }
    }

    async fn check_download(&self) -> Result<(), String> {
        let (hash, url) = {
            let mut st = self.state();
            let stuck = st.waiting.buffering.contains(&self.name);
            let down = st.stremio_down;
            let torrent = &mut st.torrent;
            let Some(hash) = torrent.hash.clone() else {
                return Ok(());
            };
            if torrent.reported || down {
                return Ok(());
            }
            // Stremio slows down on purpose once it is far enough ahead, and a file already on the disk plays
            // without peers: the speed only means something while the player waits for data.
            if !stuck {
                torrent.slow_count = 0;
                return Ok(());
            }
            let url = format!(
                "{}/{hash}/{}/stats.json",
                self.streaming_server, torrent.file
            );
            (hash, url)
        };
        let answer = timeout(STATS_TIMEOUT, async {
            let answer = self.http.get(&url).send().await?;
            let ok = answer.status().is_success();
            Ok::<_, reqwest::Error>((ok, answer.text().await?))
        });
        let body = match answer.await {
            Err(_) => return Err("no answer in time".to_owned()),
            // The address lets whoever has it use Stremio's server.
            Ok(Err(e)) => return Err(e.without_url().to_string()),
            Ok(Ok((false, _))) => return Ok(()),
            Ok(Ok((true, body))) => body,
        };
        let Some(stats) = json::parse_msg(&body).map_err(|e| e.to_string())? else {
            return Ok(());
        };
        if self.state().torrent.hash.as_ref() != Some(&hash) {
            return Ok(());
        }
        let number = |key: &str| {
            let v = stats.get(key).map_or(Ok(0.0), |v| v.to_f64());
            v.map_err(|e| format!("{key}: {e}"))
        };
        let (speed, size) = (number("downloadSpeed")?, number("streamLen")?);
        let (progress, peers) = (number("streamProgress")?, number("peers")?);
        // A dead source: nobody has it and nothing came, not even the size. Stremio would wait forever.
        if peers == 0.0 && number("downloaded")? == 0.0 {
            self.count_slow(0.0, 0.0, 0);
            return Ok(());
        }
        if size <= 0.0 || progress >= 0.97 {
            self.state().torrent.slow_count = 0;
            return Ok(());
        }
        let length = self
            .eval("window.__wt && window.__wt.duration ? window.__wt.duration() : 0".to_owned());
        let length_ms = match length.await {
            Ok(Ok(v)) => v.to_f64().unwrap_or(0.0),
            _ => 0.0,
        };
        let need = size
            / if length_ms > 60_000.0 {
                length_ms / 1000.0
            } else {
                USUAL_LENGTH
            };
        if speed >= need * 0.8 {
            self.state().torrent.slow_count = 0;
            return Ok(());
        }
        self.count_slow(speed, need, peers as i32);
        Ok(())
    }

    fn count_slow(&self, speed: f64, need: f64, peers: i32) {
        {
            let torrent = &mut self.state().torrent;
            torrent.slow_count += 1;
            if torrent.slow_count < SLOW_CHECKS {
                return;
            }
            torrent.reported = true;
        }
        self.show_slow(&self.name, speed, need, peers);
        self.post(&room::slow(
            speed.round_ties_even(),
            need.round_ties_even(),
            peers,
        ));
    }

    pub fn on_slow(&self, msg: &Msg) -> Result<(), Unreadable> {
        let who = msg.from_name();
        {
            let now = Instant::now();
            let shown = &mut self.state().slow_shown;
            if shown
                .get(who)
                .is_some_and(|last| now - *last < NOTICE_EVERY)
            {
                return Ok(());
            }
            // Before the numbers are read, so unreadable ones also count for the minute.
            shown.insert(who.to_owned(), now);
        }
        let number = |key: &str, max: f64| -> Result<f64, Unreadable> {
            let v = msg.get(key).map_or(Ok(0.0), |v| v.to_f64())?;
            Ok(if v.is_nan() { 0.0 } else { v.clamp(0.0, max) })
        };
        let (speed, need) = (number("speed", 1e9)?, number("need", 1e9)?);
        self.show_slow(who, speed, need, number("peers", 10000.0)? as i32);
        Ok(())
    }

    /// `need` 0 is a dead source.
    fn show_slow(&self, who: &str, speed: f64, need: f64, peers: i32) {
        let texts = &self.texts;
        let mine = who == self.name;
        let mut text = if need <= 0.0 {
            if mine {
                texts.t("Ta source ne trouve aucun peer : la vidéo ne peut pas démarrer.")
            } else {
                texts.f(
                    "La source de {0} ne trouve aucun peer : sa vidéo ne peut pas démarrer.",
                    &[who],
                )
            }
        } else {
            let (speed, need) = (self.rate(speed), self.rate(need));
            let mut text = if mine {
                texts.f(
                    "Ton téléchargement est trop lent pour ce film ({0}, il faut environ {1})",
                    &[&speed, &need],
                )
            } else {
                texts.f(
                    "{0} télécharge trop lentement ({1}, il faut environ {2})",
                    &[who, &speed, &need],
                )
            };
            if peers == 0 {
                text += &texts.t(" · aucune source jointe");
            }
            text + "."
        };
        text.push(' ');
        text += &texts.t("Choisissez une source avec plus de seeds 👤 (ou Real-Debrid).");
        self.notice(text.clone());
        self.to_page(&page::toast(&text));
    }

    fn rate(&self, bytes_per_second: f64) -> String {
        let kb = bytes_per_second / 1024.0;
        if kb < 1024.0 {
            let kb = kb.round_ties_even().to_string();
            return self.texts.f("{0} Ko/s", &[&kb]);
        }
        let mut mb = format!("{:.1}", (kb / 1024.0 * 10.0).round() / 10.0);
        // The original follows the system's format; the language of the app is the closest thing we have.
        if !matches!(self.texts.lang(), "en" | "zh" | "hi" | "ar" | "bn") {
            mb = mb.replace('.', ",");
        }
        self.texts.f("{0} Mo/s", &[&mb])
    }
}
