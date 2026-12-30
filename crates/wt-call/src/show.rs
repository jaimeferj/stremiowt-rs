//! The pictures of the call, for Stremio's page. Each is small and finished, and only comes when the page has drawn the
//! one before: if Stremio has too much to do, pictures are left out, and the film goes on.

use std::collections::BTreeMap;
use std::error::Error;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use iroh::EndpointId;
use iroh_live::media::video::{Frame, Output, Size, convert, resize};
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
use n0_future::task::AbortOnDropHandle;
use tokio::time::{Instant, sleep, timeout};

use crate::pictures::{Film, Pictures, UNSEEN};
use crate::wire::{Is, say};

/// Until the page has said how wide it shows them.
const WIDTH: u32 = 426;
const QUALITY: u8 = 75;

/// So often the page hears of a picture that does not change. It takes away those it does not hear of for some seconds.
const STILL: Duration = Duration::from_secs(1);

/// When the page shows nothing, for example because its window is minimized.
const RETRY: Duration = Duration::from_millis(500);

struct Tile {
    id: EndpointId,
    turn: u64,
    /// Only the sign that our camera is on.
    is_sign: bool,
    task: AbortOnDropHandle<()>,
}

impl Tile {
    fn start(pictures: &Pictures, id: EndpointId, film: Film, is_sign: bool) -> Self {
        let turn = film.turn;
        let task = match is_sign {
            true => tokio::spawn(sign(pictures.clone(), film)),
            false => tokio::spawn(show(pictures.clone(), id, film)),
        };
        Self {
            id,
            turn,
            is_sign,
            task: AbortOnDropHandle::new(task),
        }
    }
}

/// Until it is dropped.
pub async fn follow(pictures: Pictures) {
    let mut seen = pictures.follow();
    let mut tiles = BTreeMap::<u64, Tile>::new();
    let mut were_shown = false;
    loop {
        let now = seen.borrow_and_update().clone();
        let mut films = now.visible();
        for (slot, tile) in std::mem::take(&mut tiles) {
            // They can have another number by now, if their camera was off for a moment.
            let has_it = |(film, _): &(Film, bool)| film.slot == slot;
            let film = films.get(&tile.id).filter(|film| has_it(film)).cloned();
            if let Some((film, is_sign)) = &film {
                films.remove(&tile.id);
                if (film.turn, *is_sign) == (tile.turn, tile.is_sign) {
                    tiles.insert(slot, tile);
                    continue;
                }
            }
            tile.task.abort();
            // After this it says nothing more.
            let _ = tile.task.await;
            match film {
                Some((film, is_sign)) => {
                    let tile = Tile::start(&pictures, tile.id, film, is_sign);
                    tiles.insert(slot, tile);
                }
                None => say(&Is::NoPicture { of: slot }),
            }
        }
        for (id, (film, is_sign)) in films {
            tiles.insert(film.slot, Tile::start(&pictures, id, film, is_sign));
        }
        if were_shown != now.all_shown() {
            were_shown = !were_shown;
            say(&Is::Pictures {
                shown: were_shown,
                error: None,
            });
        }
        if seen.changed().await.is_err() {
            return;
        }
    }
}

async fn sign(pictures: Pictures, film: Film) {
    loop {
        let is_seen = pictures.draw(film.slot, String::new(), None).await > 0;
        if is_seen {
            pictures.is_drawn(&film);
        }
        sleep(if is_seen { STILL } else { RETRY }).await;
    }
}

async fn show(pictures: Pictures, id: EndpointId, film: Film) {
    let Some(mut frames) = film.frames.clone() else {
        return;
    };
    let mut width = WIDTH;
    let mut last = None;
    let mut is_told = false;
    let mut unseen = None;
    loop {
        let next = async {
            match frames.next().await {
                Some(frame) => frame,
                // Whoever gave us these takes them away or brings others. Until then the last one stays.
                None => std::future::pending().await,
            }
        };
        if let Ok(frame) = timeout(STILL, next).await {
            // Not on one of the two threads that the voices need.
            let made = tokio::task::spawn_blocking(move || jpeg(&frame, width)).await;
            match made.map_err(Into::into).flatten() {
                Ok(jpeg) => last = Some(jpeg),
                Err(error) if !is_told => {
                    is_told = true;
                    tracing::error!(%error, "a picture that cannot be shown");
                }
                Err(_) => {}
            }
        }
        let Some(jpeg) = last.clone() else { continue };
        let name = pictures.name_of(id);
        let mut drawn = pin!(pictures.draw(film.slot, name, Some(jpeg)));
        let shown = match timeout(UNSEEN, &mut drawn).await {
            Ok(shown) => shown,
            // `stremiowt-rs` 0.2.0 can ask for the pictures, but never answers one.
            Err(_) => {
                pictures.on_page(id, false);
                drawn.await
            }
        };
        match shown {
            0 => {
                if unseen.get_or_insert_with(Instant::now).elapsed() >= UNSEEN {
                    pictures.on_page(id, false);
                }
                sleep(RETRY).await;
            }
            shown => {
                unseen = None;
                pictures.on_page(id, true);
                width = shown;
                pictures.is_drawn(&film);
            }
        }
    }
}

/// Not larger than it is shown, nor than it came.
fn jpeg(frame: &Arc<Frame>, width: u32) -> Result<String, Box<dyn Error + Send + Sync>> {
    let whole = frame.size();
    // In steps, or it would be another size for each pixel that the person pulls. Both sides have to be even.
    let width = width.clamp(16, 8192).next_multiple_of(16).min(whole.width) & !1;
    let height = (width * whole.height / whole.width.max(1)).max(2) & !1;
    // The graphics card may have it. This brings it back first.
    let mut config = resize::Config::default();
    config.output = Output::Cpu;
    let small = frame.resize(Size::new(width, height), &config)?;
    let rgba = small.surface.to_rgba(&convert::Config::new())?;
    let mut bytes = Vec::new();
    let mut encoder = Encoder::new(&mut bytes, QUALITY);
    encoder.set_sampling_factor(SamplingFactor::F_2_2);
    let (width, height) = (width.try_into()?, height.try_into()?);
    encoder.encode(rgba.data(), width, height, ColorType::Rgba)?;
    Ok(BASE64_STANDARD.encode(bytes))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

    use iroh_live::media::video::{FrameRate, Surface};
    use iroh_live::media::{VideoFormat, VideoSource};
    use iroh_live::moq_net::Timestamp;

    use super::*;

    fn grey() -> Frame {
        let grey = vec![128; 640 * 360 * 4];
        let surface = Surface::rgba(&grey, Size::new(640, 360)).unwrap();
        Frame::new(Timestamp::ZERO, surface)
    }

    #[test]
    fn a_picture_is_as_wide_as_it_is_shown() {
        let frame = Arc::new(grey());
        for (shown, width, height) in [(426, 432, 242), (145, 160, 90), (2000, 640, 360)] {
            let jpeg = BASE64_STANDARD
                .decode(jpeg(&frame, shown).unwrap())
                .unwrap();
            // The part that says the size: its mark, its length, 8 bits, the height and the width.
            let at = jpeg.windows(2).position(|two| two == [0xFF, 0xC0]).unwrap();
            let size = [5, 7].map(|n| u16::from_be_bytes([jpeg[at + n], jpeg[at + n + 1]]));
            assert_eq!(size, [height, width]);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_picture_that_the_page_does_not_show_is_not_received() {
        let pictures = Pictures::default();
        let id = iroh::SecretKey::generate().public();
        let format = VideoFormat {
            size: Size::new(640, 360),
            rate: FrameRate::new(15, 1).unwrap(),
        };
        let (camera, source) = VideoSource::push(format);
        pictures.set(id, Some(source.frames()));
        pictures.want();
        camera.push(grey()).unwrap();
        // The page answers with this for each, if it does.
        let width = AtomicU32::new(426);
        let answers = AtomicBool::new(true);
        let page = async {
            for asked in 1..=u64::MAX {
                while !answers.load(Ordering::Relaxed) || !pictures.is_asked(asked) {
                    sleep(Duration::from_millis(1)).await;
                }
                pictures.answer(asked, width.load(Ordering::Relaxed));
            }
        };
        let mut seen = pictures.follow();
        let test = async {
            sleep(UNSEEN * 2).await;
            assert!(seen.borrow().receives(id));
            width.store(0, Ordering::Relaxed);
            let start = Instant::now();
            seen.wait_for(|seen| !seen.receives(id)).await.unwrap();
            let after = start.elapsed();
            assert!(after >= UNSEEN && after < UNSEEN * 2, "after {after:?}");
            // It stays on the page, or nothing would tell when the page is back.
            assert!(seen.borrow().shown(id));
            width.store(426, Ordering::Relaxed);
            seen.wait_for(|seen| seen.receives(id)).await.unwrap();
            answers.store(false, Ordering::Relaxed);
            seen.wait_for(|seen| !seen.receives(id)).await.unwrap();
            answers.store(true, Ordering::Relaxed);
            seen.wait_for(|seen| seen.receives(id)).await.unwrap();
        };
        let limit = timeout(UNSEEN * 10, test);
        tokio::select! {
            () = follow(pictures.clone()) => {}
            () = page => {}
            done = limit => done.unwrap(),
        }
    }
}
