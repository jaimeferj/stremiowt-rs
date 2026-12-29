//! The icon near the clock with its menu and its notifications, and the hidden window that Windows wants for them. The
//! window also hears that the person logs out: Windows does not tell that to a program of the terminal.

use std::cell::{Cell, OnceCell};
use std::io;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread::{self, sleep};
use std::time::{Duration, Instant};

use tokio::sync::oneshot;
use winsafe::prelude::*;
use winsafe::{
    AnyResult, BmpPtrStr, GetSystemMetrics, HICON, HINSTANCE, HMENU, HWND, IdIdiStr, IdMenu,
    IdOicStr, NOTIFYICONDATA, POINT, SIZE, Shell_NotifyIcon, SysResult, co, gui, msg,
};
use wt_i18n::Texts;
use wt_protocol::text::cut_utf16;

use crate::app::Remote;
use crate::command::Command;
use crate::desktop::Answer;
use crate::menu::{self, Item};
use crate::view::one_line;

/// Windows ends us 5 seconds after it has said so.
const TO_LEAVE: Duration = Duration::from_secs(4);
/// Ours in the file of the program: `winresource` gives it this number.
const ICON: u16 = 1;

/// What the icon tells the window, in the way that `NIM_SETVERSION` 4 has asked for.
const CHOSEN: u32 = 0x400;
const CHOSEN_WITH_THE_KEYBOARD: u32 = 0x401;
const NOTIFICATION_CLICKED: u32 = 0x405;
const MENU_WANTED: u32 = 0x7b;

/// Its functions can take seconds when the taskbar is busy, so not for the window's thread, nor for one of the runtime.
pub struct Tray {
    icon: Mutex<Icon>,
    /// Who waits for a click on the notification that can be seen. Apart from the icon, so that the window never has to
    /// wait for the taskbar while that waits for the window. Whoever wants both takes the icon first.
    question: Mutex<Option<oneshot::Sender<Answer>>>,
}

struct Icon {
    data: NOTIFYICONDATA,
    /// Whether this icon knows in which way we want to hear of clicks.
    is_set_up: bool,
    is_over: bool,
}

impl Tray {
    fn new(window: HWND) -> Tray {
        let data = NOTIFYICONDATA {
            hWnd: window,
            uID: 1,
            uCallbackMessage: co::WM::APP,
            hIcon: our_icon(),
            dwInfoFlags: co::NIIF::USER,
            ..NOTIFYICONDATA::default()
        };
        let icon = Icon {
            data,
            is_set_up: false,
            is_over: false,
        };
        Tray {
            icon: Mutex::new(icon),
            question: Mutex::default(),
        }
    }

    /// What it says when the mouse is over it. Also brings the icon back after the taskbar has started again.
    pub fn say(&self, text: &str) -> bool {
        let mut icon = self.icon.lock().unwrap();
        icon.data.set_szTip(&fitting(text, 128));
        icon.show(co::NIF::default())
    }

    pub fn notify(&self, text: &str) {
        self.show(text, None);
    }

    /// The answer is a click, or [`Answer::Dismissed`] once there is a newer notification. If it cannot be shown,
    /// `answer` is dropped.
    pub fn ask(&self, text: &str, answer: oneshot::Sender<Answer>) {
        if !answer.is_closed() {
            self.show(text, Some(answer));
        }
    }

    fn show(&self, text: &str, question: Option<oneshot::Sender<Answer>>) {
        let mut icon = self.icon.lock().unwrap();
        let before = std::mem::replace(&mut *self.question.lock().unwrap(), question);
        if let Some(before) = before {
            let _ = before.send(Answer::Dismissed);
        }
        icon.data.set_szInfoTitle("Watch Together");
        icon.data.set_szInfo(&fitting(text, 256));
        if !icon.show(co::NIF::INFO) {
            self.question.lock().unwrap().take();
        }
    }

    /// Takes away the question if nobody waits for its answer any more.
    pub fn forget(&self) {
        let mut icon = self.icon.lock().unwrap();
        let old = (self.question.lock().unwrap()).take_if(|question| question.is_closed());
        if old.is_some() {
            icon.data.set_szInfo("");
            icon.show(co::NIF::INFO);
        }
    }

    pub fn take_away(&self) {
        let mut icon = self.icon.lock().unwrap();
        icon.is_over = true;
        let _ = Shell_NotifyIcon(co::NIM::DELETE, &icon.data);
        self.question.lock().unwrap().take();
    }

    fn is_clicked(&self) {
        if let Some(question) = self.question.lock().unwrap().take() {
            let _ = question.send(Answer::Button(0));
        }
    }
}

impl Icon {
    fn show(&mut self, what: co::NIF) -> bool {
        if self.is_over {
            return false;
        }
        let always = co::NIF::MESSAGE | co::NIF::ICON | co::NIF::TIP | co::NIF::SHOWTIP;
        self.data.uFlags = always | what;
        if Shell_NotifyIcon(co::NIM::MODIFY, &self.data).is_err() {
            // The first time, and after the taskbar has started again.
            self.is_set_up = false;
            if Shell_NotifyIcon(co::NIM::ADD, &self.data).is_err() {
                return false;
            }
        }
        if !self.is_set_up {
            self.data.uVersion = 4;
            self.is_set_up = Shell_NotifyIcon(co::NIM::SETVERSION, &self.data).is_ok();
        }
        true
    }
}

/// `size` includes the zero at its end.
fn fitting(text: &str, size: usize) -> String {
    cut_utf16(text, size - 1)
}

/// Kept until the end of the program.
fn our_icon() -> HICON {
    let [width, height] = [co::SM::CXSMICON, co::SM::CYSMICON].map(GetSystemMetrics);
    let ours = HINSTANCE::GetModuleHandle(None).and_then(|us| {
        us.LoadImageIcon(
            IdOicStr::Id(ICON),
            SIZE::with(width, height),
            co::LR::DEFAULTCOLOR,
        )
    });
    let icon = ours.or_else(|_| HINSTANCE::NULL.LoadIcon(IdIdiStr::Idi(co::IDI::APPLICATION)));
    icon.map_or(HICON::NULL, |mut icon| icon.leak())
}

/// On a thread of its own that lasts as long as the program. Nothing comes where there can be no windows.
pub fn open(texts: Texts, remote: Remote) -> oneshot::Receiver<Arc<Tray>> {
    let (ready, is_ready) = oneshot::channel();
    thread::spawn(move || {
        if let Err(e) = run(texts, remote, ready) {
            tracing::warn!("the hidden window ended: {e}");
        }
    });
    is_ready
}

fn run(texts: Texts, remote: Remote, ready: oneshot::Sender<Arc<Tray>>) -> AnyResult<i32> {
    let window = gui::WindowMain::new(gui::WindowMainOpts {
        class_name: "stremiowt-rs",
        // Windows names it if the person logs out and we are slow.
        title: "Watch Together (stremiowt-rs)",
        style: co::WS::POPUP,
        ex_style: co::WS_EX::TOOLWINDOW,
        ..gui::WindowMainOpts::default()
    });
    let tray = Rc::new(OnceCell::new());
    let ready = Cell::new(Some(ready));

    window.on().wm_create({
        let (window, tray) = (window.clone(), tray.clone());
        move |_| {
            if let (Some(ours), Some(ready)) = (itself(window.hwnd()), ready.take()) {
                let tray = tray.get_or_init(|| Arc::new(Tray::new(ours)));
                let _ = ready.send(tray.clone());
            }
            Ok(0)
        }
    });
    window.on().wm(co::WM::APP, {
        let (window, remote) = (window.clone(), remote.clone());
        let is_open = Cell::new(false);
        move |p: msg::Wm| {
            match p.lparam as u32 & 0xffff {
                CHOSEN | CHOSEN_WITH_THE_KEYBOARD | MENU_WANTED if !is_open.replace(true) => {
                    let items = menu::items(&remote.view.borrow(), &texts);
                    let chosen = ask_with_menu(window.hwnd(), items, place(p.wparam));
                    is_open.set(false);
                    match chosen {
                        Ok(Some(command)) => remote.tell(command),
                        Ok(None) => {}
                        Err(e) => tracing::warn!("the menu did not open: {e}"),
                    }
                }
                NOTIFICATION_CLICKED => {
                    if let Some(tray) = tray.get() {
                        tray.is_clicked();
                    }
                }
                _ => {}
            }
            Ok(0)
        }
    });
    // Nobody can see it, so this comes from a program that ends others, `taskkill` for example.
    window.on().wm_close({
        let remote = remote.clone();
        move || {
            remote.tell(Command::Quit);
            Ok(())
        }
    });
    window.on().wm_end_session(move |p: msg::WmEndSession| {
        if p.is_session_being_ended {
            remote.tell(Command::Quit);
            // We may be ended as soon as this returns, and the friends should know that we left.
            let begin = Instant::now();
            while remote.view.has_changed().is_ok() && begin.elapsed() < TO_LEAVE {
                sleep(Duration::from_millis(20));
            }
        }
        Ok(())
    });
    window.run_main(Some(co::SW::HIDE))
}

/// The same window, as something that can go to another thread.
fn itself(window: &HWND) -> Option<HWND> {
    window.GetAncestor(co::GA::ROOT)
}

/// Where the icon was clicked. Screens to the left of the main one have negative numbers.
fn place(wparam: usize) -> POINT {
    let part = |at: u32| i32::from((wparam >> at) as u16 as i16);
    POINT::with(part(0), part(16))
}

/// Returns once the menu is closed.
fn ask_with_menu(window: &HWND, items: Vec<Item>, at: POINT) -> SysResult<Option<Command>> {
    let mut commands = Vec::new();
    let mut menu = drawn(items, &mut commands)?;
    // Otherwise a click somewhere else does not close it.
    window.SetForegroundWindow();
    let flags = co::TPM::RETURNCMD | co::TPM::NONOTIFY | co::TPM::RIGHTBUTTON;
    let chosen = menu.TrackPopupMenu(flags, at, window);
    let _ = menu.DestroyMenu();
    // Closing it without a choice can also look like an error.
    let number = chosen.ok().flatten().and_then(|n| usize::try_from(n).ok());
    Ok(number.and_then(|n| commands.into_iter().nth(n.checked_sub(1)?)))
}

/// The number of an entry is the place of its command, from 1 on: 0 is "nothing was chosen".
fn drawn(items: Vec<Item>, commands: &mut Vec<Command>) -> SysResult<HMENU> {
    let menu = HMENU::CreatePopupMenu()?;
    for item in items {
        let mut number = |command| {
            commands.push(command);
            IdMenu::Id(commands.len() as u16)
        };
        let text = |text: &str| BmpPtrStr::from_str(&label(text));
        match item {
            Item::Line(line) => menu.AppendMenu(co::MF::GRAYED, IdMenu::None, text(&line))?,
            Item::Action(line, command) => {
                menu.AppendMenu(co::MF::STRING, number(command), text(&line))?;
            }
            Item::Tick(line, checked, command) => {
                let tick = match checked {
                    true => co::MF::CHECKED,
                    false => co::MF::UNCHECKED,
                };
                menu.AppendMenu(tick, number(command), text(&line))?;
            }
            Item::Submenu(line, items) => {
                let inner = drawn(items, commands)?;
                menu.AppendMenu(co::MF::POPUP, IdMenu::Menu(&inner), text(&line))?;
            }
            Item::Separator => {
                menu.AppendMenu(co::MF::SEPARATOR, IdMenu::None, BmpPtrStr::None)?;
            }
        }
    }
    Ok(menu)
}

/// A single `&` would mark a letter for the keyboard and disappear, and after a tab comes the name of a key.
fn label(text: &str) -> String {
    one_line(text).replace('&', "&&")
}

/// For somebody who has just started us and may see nothing else of us. Returns once they have read it.
pub fn tell(text: &str) {
    show_box(
        text,
        co::MB::OK | co::MB::ICONINFORMATION | co::MB::SETFOREGROUND,
    );
}

/// Yes has to be chosen: Enter alone is no.
pub fn ask(text: &str) -> io::Result<bool> {
    let flags = co::MB::YESNO | co::MB::ICONQUESTION | co::MB::DEFBUTTON2 | co::MB::SETFOREGROUND;
    match show_box(text, flags) {
        Some(answer) => Ok(answer == co::DLGID::YES),
        None => Err(io::Error::other("no window can be opened here")),
    }
}

fn show_box(text: &str, flags: co::MB) -> Option<co::DLGID> {
    let answer = HWND::NULL.MessageBox(text, "Watch Together (stremiowt-rs)", flags);
    answer
        .inspect_err(|e| tracing::warn!("a window was not shown: {e}"))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_shown_as_it_is() {
        assert_eq!(label("Bea & Zoé"), "Bea && Zoé");
        assert_eq!(label("Bea\tCtrl+Q\n"), "Bea\u{FFFD}Ctrl+Q\u{FFFD}");
    }

    #[test]
    fn a_text_that_is_too_long_has_no_half_letter() {
        let long = "🎬".repeat(200);
        assert_eq!(fitting(&long, 128), "🎬".repeat(63) + "\u{FFFD}");
        assert_eq!(fitting("Zoé", 128), "Zoé");
    }

    #[test]
    fn screens_can_be_on_the_left() {
        let at = place(0x0010_ff00);
        assert_eq!((at.x, at.y), (-256, 16));
    }

    #[test]
    fn each_entry_has_its_own_command() {
        let people = vec![
            Item::Line("Ana".into()),
            Item::Tick(
                "Bea".into(),
                true,
                Command::Host {
                    name: None,
                    lan: true,
                },
            ),
        ];
        let items = vec![
            Item::Action("Copy".into(), Command::CopyInvite),
            Item::Separator,
            Item::Submenu("People".into(), people),
            Item::Action("Quit".into(), Command::Quit),
        ];
        let mut commands = Vec::new();
        let mut menu = drawn(items, &mut commands).unwrap();
        assert_eq!(menu.GetMenuItemCount().unwrap(), 4);
        menu.DestroyMenu().unwrap();
        let bea = Command::Host {
            name: None,
            lan: true,
        };
        assert_eq!(commands, [Command::CopyInvite, bea, Command::Quit]);
    }
}
