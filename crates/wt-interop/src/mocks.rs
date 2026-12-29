//! The servers the original talks to, on this machine: the film catalogue, GIFs, short codes and Stremio's streaming server.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use wt_protocol::{Msg, Value, json};

use crate::http::{Request, respond};
use crate::log::{Book, Log, Outcome};
use crate::text::js;

#[derive(Clone, Debug)]
pub struct Film {
    pub id: String,
    pub name: String,
    pub year: i32,
    pub rating: &'static str,
    pub minutes: i32,
    pub genres: Vec<&'static str>,
    pub trailer: Option<&'static str>,
}

impl Film {
    pub fn new(id: &str, name: &str, year: i32, genres: &[&'static str]) -> Self {
        Self {
            id: id.to_owned(),
            name: name.to_owned(),
            year,
            rating: "7.5",
            minutes: 120,
            genres: genres.to_vec(),
            trailer: None,
        }
    }

    pub fn poster(&self) -> String {
        format!("https://images.example/{}.jpg", self.id)
    }

    fn meta(&self) -> Msg {
        let trailers: Vec<Msg> = (self.trailer.iter())
            .map(|yt| {
                Msg::new()
                    .with("title", self.name.as_str())
                    .with("ytId", *yt)
            })
            .collect();
        Msg::new()
            .with("id", self.id.as_str())
            .with("type", "movie")
            .with("name", self.name.as_str())
            .with("releaseInfo", self.year.to_string())
            .with("runtime", format!("{} min", self.minutes))
            .with("imdbRating", self.rating)
            .with("poster", self.poster())
            .with("genres", self.genres.clone())
            .with("trailerStreams", trailers)
    }
}

/// How a torrent is coming in, in bytes.
#[derive(Clone, Copy, Debug)]
pub struct Torrent {
    pub speed: i64,
    pub size: i64,
    pub peers: i64,
    pub received: i64,
}

#[derive(Default)]
struct Shelves {
    films: Vec<Film>,
    gifs: Option<Vec<(&'static str, &'static str)>>,
    codes: BTreeMap<String, Msg>,
    torrents: BTreeMap<String, Torrent>,
}

pub struct Mocks {
    pub port: u16,
    shelves: Arc<Mutex<Shelves>>,
    asked: Arc<Log>,
    server: JoinHandle<()>,
}

impl Drop for Mocks {
    fn drop(&mut self) {
        self.server.abort();
    }
}

impl Mocks {
    pub async fn start(book: &Arc<Book>) -> Outcome<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await;
        let listener = listener.map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let shelves = Arc::new(Mutex::new(Shelves::default()));
        let asked = Arc::new(Log::new(book, "servers       <-".to_owned()));
        let server = tokio::spawn({
            let (shelves, asked) = (shelves.clone(), asked.clone());
            async move {
                while let Ok((stream, _)) = listener.accept().await {
                    let _ = stream.set_nodelay(true);
                    tokio::spawn(serve(stream, shelves.clone(), asked.clone()));
                }
            }
        });
        Ok(Self {
            port,
            shelves,
            asked,
            server,
        })
    }

    pub fn films(&self, films: impl IntoIterator<Item = Film>) {
        self.shelves.lock().unwrap().films.extend(films);
    }

    /// Without this, the GIF server says it has none to offer (503).
    pub fn gifs(&self, gifs: &[(&'static str, &'static str)]) {
        self.shelves.lock().unwrap().gifs = Some(gifs.to_vec());
    }

    pub fn torrent(&self, hash: &str, torrent: Torrent) {
        let mut shelves = self.shelves.lock().unwrap();
        shelves.torrents.insert(hash.to_owned(), torrent);
    }

    /// Requests, as `{"method":…,"path":…}` with `body` for a POST.
    pub fn asked(&self) -> &Log {
        &self.asked
    }
}

async fn serve(mut stream: TcpStream, shelves: Arc<Mutex<Shelves>>, asked: Arc<Log>) {
    let Some(request) = Request::read(&mut stream).await else {
        return;
    };
    let mut note = Msg::new()
        .with("method", request.method())
        .with("path", request.path());
    if request.method() == "POST" {
        note.set("body", request.body());
    }
    asked.add(&js(&note.into()));
    let answer = shelves.lock().unwrap().answer(&request);
    let (status, body) = answer.unwrap_or(("404 Not Found", "{}".to_owned()));
    respond(&mut stream, status, &body).await;
}

impl Shelves {
    fn answer(&mut self, request: &Request) -> Option<(&'static str, String)> {
        let ok = |msg: Msg| Some(("200 OK", js(&msg.into())));
        let path = request.path();
        let (server, rest) = path.strip_prefix('/')?.split_once('/')?;
        match server {
            "catalog" => {
                let rest = rest.strip_suffix(".json")?;
                if let Some(id) = rest.strip_prefix("meta/movie/") {
                    let film = self.films.iter().find(|f| f.id == id)?;
                    return ok(Msg::new().with("meta", film.meta()));
                }
                let page = rest.strip_prefix("catalog/movie/")?;
                ok(Msg::new().with("metas", self.shelf(page)))
            }
            "worker" => match rest.split_once(['?', '/']).unwrap_or((rest, "")) {
                ("gif", _) => {
                    let Some(gifs) = &self.gifs else {
                        return Some(("503 Service Unavailable", "{}".to_owned()));
                    };
                    let gif = |(gif, preview): &(&str, &str)| {
                        Msg::new().with("gif", *gif).with("preview", *preview)
                    };
                    let gifs: Vec<Msg> = gifs.iter().map(gif).collect();
                    ok(Msg::new().with("results", gifs))
                }
                ("room", "") => {
                    let body = json::parse_msg(&request.body()).ok()??;
                    let code = body.str("code")?.to_owned();
                    if self.codes.contains_key(&code) {
                        return Some(("409 Conflict", "{}".to_owned()));
                    }
                    self.codes.insert(code, body);
                    ok(Msg::new().with("ok", true))
                }
                ("room", code) => {
                    let room = self.codes.get(code)?;
                    let field = |key: &str| room.get(key).cloned().unwrap_or(Value::Null);
                    ok(Msg::new().with("s", field("s")).with("r", field("r")))
                }
                _ => None,
            },
            "streaming" => {
                let mut parts = rest.split('/');
                let (hash, what) = (parts.next()?, parts.next()?);
                if what == "remove" {
                    return ok(Msg::new());
                }
                let torrent = self.torrents.get(hash)?;
                ok(Msg::new()
                    .with("infoHash", hash)
                    .with("name", "a film")
                    .with("peers", torrent.peers)
                    .with("downloaded", torrent.received)
                    .with("downloadSpeed", Value::Double(torrent.speed as f64))
                    .with("streamLen", torrent.size)
                    .with("streamProgress", Value::Double(0.01)))
            }
            _ => None,
        }
    }

    /// `top/skip=0`, `imdbRating/genre=Drama&skip=50`, `year/genre=1994`. The original looks at pages picked at random, so
    /// they are all the same here.
    fn shelf(&self, page: &str) -> Vec<Msg> {
        let (kind, options) = page.split_once('/').unwrap_or((page, ""));
        let option = |key: &str| {
            let mut all = options.split('&').filter_map(|o| o.split_once('='));
            all.find(|(k, _)| *k == key).map(|(_, v)| v)
        };
        let on_it = |f: &&Film| match option("genre") {
            None => true,
            Some(year) if kind == "year" => f.year.to_string() == year,
            Some(genre) => f.genres.contains(&genre),
        };
        self.films
            .iter()
            .filter(on_it)
            .take(50)
            .map(Film::meta)
            .collect()
    }
}
