//! What is measured, for the page: our end of the call, which `stats.js` shows there (docs/adr/live-numbers.md), and the
//! ping of each person in the room, which `ping.js` shows (docs/adr/ping-in-the-room.md).

use wt_protocol::{Msg, Value, json};

use crate::view::Way;

/// Somebody in the call, as we know them without measuring anything.
pub struct Known<'a> {
    /// Their name in the call. The page has no use for it.
    pub id: &'a str,
    pub name: &'a str,
    pub way: Way,
    pub camera: bool,
}

/// What the page has to run. `camera` is whether ours is on.
pub fn for_page<'a>(
    said: &Msg,
    camera: bool,
    people: impl Iterator<Item = Known<'a>>,
) -> Option<String> {
    let copy = |from: Option<&Msg>, keys: &[&str], to: &mut Msg| {
        for key in keys {
            to.set(key, from.and_then(|from| from.get(key)).cloned());
        }
    };
    let measured: Vec<&Msg> = said
        .arr("people")
        .into_iter()
        .flatten()
        .filter_map(Value::as_obj)
        .collect();
    let people = people.map(|known| {
        let theirs = measured.iter().find(|it| it.str("id") == Some(known.id));
        let mut person = Msg::new()
            .with("name", known.name)
            .with("way", known.way.word())
            .with("camera", known.camera);
        copy(theirs.copied(), &["down", "rtt", "picture"], &mut person);
        Value::Obj(person)
    });
    let people = Value::Arr(people.collect());
    let mut report = Msg::new().with("on", camera).with("people", people);
    copy(Some(said), &["up", "down", "camera"], &mut report);
    let report = json::write_msg(&report).ok()?;
    // Nothing on a page that is still loading.
    Some(format!(
        "window.__wt && window.__wt.stats ? window.__wt.stats.show({report}) : 0"
    ))
}

/// What the page has to run when `who` answered after so many ms.
pub fn ping_for_page(who: &str, ms: u32) -> Option<String> {
    let ping = json::write_msg(&Msg::new().with("who", who).with("ms", i64::from(ms))).ok()?;
    Some(format!(
        "window.__wt && window.__wt.ping ? window.__wt.ping.show({ping}) : 0"
    ))
}
