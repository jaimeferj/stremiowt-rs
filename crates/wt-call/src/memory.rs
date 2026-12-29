//! Pictures in ordinary memory, for the window.

use std::sync::Arc;

use iroh_live::media::VideoFrames;
use iroh_live::media::video::{Error, Frame, Surface};
use moq_ext_sources::frames::FrameSlot;
use n0_future::task::{AbortOnDropHandle, spawn};
use tokio::task::spawn_blocking;

/// So many pictures in a row, about a second of them. Fewer can be a graphics card that starts again.
const TRIES: u32 = 15;

/// The copying goes on until this is dropped.
pub struct Copying(AbortOnDropHandle<String>);

/// The same pictures where the window can always draw them. What a graphics card decodes stays in its own memory, and so does
/// what a camera gives on Windows. The window can't draw that on Windows, with NVIDIA, or with another card than the one that
/// has it: it would stay black. The pictures are small, so a copy costs little. What we send is not copied.
pub fn in_memory(mut frames: VideoFrames) -> (VideoFrames, Copying) {
    let slot = FrameSlot::new();
    let copies = slot.frames();
    let copying = spawn(async move {
        let mut failures = 0;
        // Always the newest: what comes during a copy is left out.
        while let Some(frame) = frames.next().await {
            match copy(frame).await {
                Ok(frame) => {
                    failures = 0;
                    slot.send(frame);
                }
                Err(_) if failures + 1 < TRIES => failures += 1,
                Err(why) => {
                    tracing::error!(why, "can't copy the pictures from the graphics card");
                    return why;
                }
            }
        }
        // The window keeps the last one.
        drop(slot);
        std::future::pending().await
    });
    (copies, Copying(AbortOnDropHandle::new(copying)))
}

impl Copying {
    /// Waits until the pictures can't be copied any more, and says why. Ask only once.
    pub async fn failed(&mut self) -> String {
        (&mut self.0)
            .await
            .unwrap_or_else(|error| error.to_string())
    }
}

/// Not on a thread that also carries the voice: a graphics card can take its time.
async fn copy(frame: Arc<Frame>) -> Result<Arc<Frame>, String> {
    if matches!(frame.surface, Surface::I420(_)) {
        return Ok(frame);
    }
    let copied = spawn_blocking(move || {
        let pixels = frame.surface.to_i420()?.into_owned();
        Ok::<_, Error>(Arc::new(Frame::new(frame.timestamp, Surface::I420(pixels))))
    });
    match copied.await {
        Ok(copied) => copied.map_err(|error| error.to_string()),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use iroh_live::media::video::Size;
    use iroh_live::moq_net::Timestamp;

    use super::*;

    fn ordinary() -> Arc<Frame> {
        let surface = Surface::rgba(&[128; 16], Size::new(2, 2)).unwrap();
        Arc::new(Frame::new(Timestamp::ZERO, surface))
    }

    /// On a graphics card, as far as it says. Nobody can read it.
    #[cfg(target_os = "linux")]
    fn unreadable() -> Arc<Frame> {
        use iroh_live::media::video::frame::vulkan::{
            Device, Format, Handles, Image, Memory, Slot, Timeline,
        };
        let nothing = || std::fs::File::open("/dev/null").unwrap().into();
        let handles = Handles {
            memory: nothing(),
            timeline: nothing(),
        };
        let image = Image {
            device: Device {
                device_uuid: [0; 16],
                driver_uuid: [0; 16],
                render_node: None,
            },
            memory: Memory::OpaqueFd { memory_type: 0 },
            size: Size::new(2, 2),
            allocation_size: 16,
            format: Format::Rgba8,
        };
        let slot = Slot::new(handles, image, ()).unwrap();
        let (frame, _) = slot.publish(Timeline::new(1, 2).unwrap()).unwrap();
        Arc::new(Frame::new(Timestamp::ZERO, Surface::Vulkan(frame)))
    }

    #[tokio::test]
    async fn ordinary_pictures_are_not_copied() {
        let slot = FrameSlot::new();
        let (mut copies, _copying) = in_memory(slot.frames());
        let sent = ordinary();
        slot.send(sent.clone());
        assert!(Arc::ptr_eq(&copies.next().await.unwrap(), &sent));
        drop((slot, sent));
        // The camera has ended, and so do the copies.
        while copies.next().await.is_some() {}
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn says_that_pictures_cannot_be_copied() {
        use std::time::Duration;

        let slot = FrameSlot::new();
        let (mut copies, mut copying) = in_memory(slot.frames());
        let failed = copying.failed();
        tokio::pin!(failed);
        // One that works, and it starts again from the beginning.
        for _ in 0..2 {
            for _ in 1..TRIES {
                slot.send(unreadable());
                let wait = tokio::time::timeout(Duration::from_millis(20), &mut failed);
                assert!(wait.await.is_err(), "gave up too early");
            }
            slot.send(ordinary());
            assert!(copies.next().await.is_some());
        }
        let why = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                slot.send(unreadable());
                tokio::select! {
                    why = &mut failed => return why,
                    () = tokio::time::sleep(Duration::from_millis(5)) => {}
                }
            }
        });
        assert!(why.await.unwrap().contains("Vulkan"));
    }
}
