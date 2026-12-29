//! The list belongs to this call only. Looking at it must not open a microphone.

use std::collections::BTreeMap;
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
    pub fn same_input(&self, other: &Self) -> bool {
        #[cfg(target_os = "linux")]
        if self.serial != other.serial {
            return false;
        }
        self.id == other.id
    }

    pub async fn input(&self) -> Result<String, String> {
        #[cfg(target_os = "linux")]
        {
            // A restarted PipeWire can have reused a serial since the last poll.
            let current = linux::Server::default().list().await;
            if !current.is_some_and(|all| all.iter().any(|d| d.same_input(self))) {
                return Err("missing".into());
            }
            linux::input(self.serial).map_err(|error| error.to_string())
        }
        #[cfg(not(target_os = "linux"))]
        Ok(self.id.clone())
    }
}

pub type List = watch::Receiver<Option<Vec<Device>>>;

pub async fn follow(send: watch::Sender<Option<Vec<Device>>>) {
    #[cfg(target_os = "linux")]
    let mut server = linux::Server::default();
    let mut labels = BTreeMap::new();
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
            label(&mut list, &mut labels);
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

// A click on a menu that was open during an unplug must never select the other device of the same name.
fn label(list: &mut [Device], labels: &mut BTreeMap<String, String>) {
    list.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    for device in list {
        let name = device.name.trim().replace(char::is_control, " ");
        device.name.clone_from(&name);
        let mut number = 1;
        while labels
            .get(&device.name.to_lowercase())
            .is_some_and(|id| id != &device.id)
        {
            number += 1;
            device.name = format!("{name} ({number})");
        }
        labels.insert(device.name.to_lowercase(), device.id.clone());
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
        let mut labels = BTreeMap::new();
        label(&mut list, &mut labels);
        assert_eq!(list[0].id, "a");
        assert_eq!(list[0].name, "USB Mic");
        list[1].name = "USB Mic".into();
        label(&mut list[1..], &mut labels);
        assert_eq!(list[1].name, "USB Mic (2)");
    }
}
