//! The icon near the clock, over D-Bus.

use ksni::menu::{CheckmarkItem, MenuItem, StandardItem, Submenu};
use ksni::{Icon, ToolTip, TrayMethods};
use wt_i18n::Texts;

use crate::app::Remote;
use crate::command::Command;
use crate::menu::{self, Item};
use crate::view::View;

/// Follows the program until that ends. Without a tray on this desktop it waits for one, which costs nothing.
pub async fn show(texts: Texts, remote: Remote) {
    let mut views = remote.view.clone();
    let view = views.borrow_and_update().clone();
    let mut shown = menu::items(&view, &texts);
    let tray = Tray {
        view,
        texts: texts.clone(),
        tell: Box::new(move |command| remote.tell(command)),
    };
    let tray = match tray.assume_sni_available(true).spawn().await {
        Ok(tray) => tray,
        Err(e) => return tracing::info!("no tray: {e}"),
    };
    while views.changed().await.is_ok() {
        let view = views.borrow_and_update().clone();
        // Who talks in the call changes all the time, and an open menu would be drawn again each time.
        let items = menu::items(&view, &texts);
        if items == shown {
            continue;
        }
        shown = items;
        tray.update(|tray| tray.view = view).await;
    }
    tray.shutdown().await;
}

struct Tray {
    view: View,
    texts: Texts,
    tell: Box<dyn Fn(Command) + Send>,
}

impl ksni::Tray for Tray {
    const MENU_ON_ACTIVATE: bool = true;

    fn id(&self) -> String {
        "stremiowt-rs".to_owned()
    }

    fn title(&self) -> String {
        "Watch Together".to_owned()
    }

    /// As pixels, because there may be no icon of that name: the program works without being installed.
    fn icon_pixmap(&self) -> Vec<Icon> {
        let icon = |size, pixels: &[u8]| Icon {
            width: size,
            height: size,
            data: pixels.to_vec(),
        };
        // `linux/tray-icon.py` makes them.
        vec![
            icon(24, include_bytes!("../../linux/tray-24.argb")),
            icon(48, include_bytes!("../../linux/tray-48.argb")),
        ]
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: self.title(),
            description: menu::status(&self.view, &self.texts),
            ..ToolTip::default()
        }
    }

    fn menu(&self) -> Vec<MenuItem<Tray>> {
        drawn(menu::items(&self.view, &self.texts))
    }
}

fn drawn(items: Vec<Item>) -> Vec<MenuItem<Tray>> {
    let activate = |command: Command| -> Box<dyn Fn(&mut Tray, _) + Send> {
        Box::new(move |tray, _| (tray.tell)(command.clone()))
    };
    let draw = |item| match item {
        Item::Line(text) => StandardItem {
            label: label(&text),
            enabled: false,
            ..StandardItem::default()
        }
        .into(),
        Item::Action(text, command) => StandardItem {
            label: label(&text),
            activate: activate(command),
            ..StandardItem::default()
        }
        .into(),
        Item::Tick(text, checked, command) => CheckmarkItem {
            label: label(&text),
            checked,
            activate: activate(command),
            ..CheckmarkItem::default()
        }
        .into(),
        Item::Submenu(text, items) => Submenu {
            label: label(&text),
            submenu: drawn(items),
            ..Submenu::default()
        }
        .into(),
        Item::Separator => MenuItem::Separator,
    };
    items.into_iter().map(draw).collect()
}

/// A single underline would mark a letter for the keyboard and disappear.
fn label(text: &str) -> String {
    text.replace('_', "__")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_shown_as_it_is() {
        let people = vec![Item::Tick("b_a".into(), true, Command::Leave)];
        match &drawn(vec![Item::Submenu("People".into(), people)])[0] {
            MenuItem::Submenu(menu) => match &menu.submenu[0] {
                MenuItem::Checkmark(item) => assert_eq!(item.label, "b__a"),
                _ => unreachable!(),
            },
            _ => unreachable!(),
        }
    }
}
