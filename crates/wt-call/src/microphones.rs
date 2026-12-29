//! The list belongs to this call only. Looking at it must not open a microphone.

use std::collections::BTreeSet;
use std::time::Duration;

use serde::Serialize;
use tokio::sync::watch;

use crate::wire::{Is, Kind, say};

#[cfg(target_os = "linux")]
pub mod linux;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    // PipeWire assigns a new number even if the same headset comes back.
    #[cfg(target_os = "linux")]
    #[serde(skip)]
    serial: u64,
}

impl Device {
    pub fn input(&self) -> Result<String, String> {
        #[cfg(target_os = "linux")]
        return linux::input(self.serial).map_err(|error| error.to_string());
        #[cfg(not(target_os = "linux"))]
        Ok(self.id.clone())
    }
}

pub type List = watch::Receiver<Option<Vec<Device>>>;

pub async fn follow(send: watch::Sender<Option<Vec<Device>>>) {
    #[cfg(target_os = "linux")]
    let mut server = linux::Server::default();
    loop {
        #[cfg(target_os = "linux")]
        let devices = server.list().await;
        #[cfg(not(target_os = "linux"))]
        let devices = iroh_live::media::audio::capture::devices()
            .await
            .ok()
            .map(|list| {
                list.into_iter()
                    .map(|device| Device {
                        id: device.id,
                        name: device.name,
                    })
                    .collect()
            });
        // A failed query is not an unplug.
        if let Some(mut list) = devices.or_else(|| send.borrow().is_none().then(Vec::new)) {
            label(&mut list);
            if send.borrow().as_ref() != Some(&list) {
                say(&Is::Devices {
                    what: Kind::Mic,
                    list: list.clone(),
                });
                if send.send(Some(list)).is_err() {
                    return;
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

fn label(list: &mut [Device]) {
    list.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    let mut used = BTreeSet::new();
    for device in list {
        let name = device.name.trim().replace(char::is_control, " ");
        device.name.clone_from(&name);
        let mut number = 1;
        while !used.insert(device.name.to_lowercase()) {
            number += 1;
            device.name = format!("{name} ({number})");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_names_are_always_numbered_in_the_same_order() {
        let mut list = ["b", "a"].map(|id| Device {
            name: "USB\nMic".into(),
            id: id.into(),
            #[cfg(target_os = "linux")]
            serial: 1,
        });
        label(&mut list);
        assert_eq!(list[0].id, "a");
        assert_eq!(list[0].name, "USB Mic");
        assert_eq!(list[1].name, "USB Mic (2)");
    }
}
