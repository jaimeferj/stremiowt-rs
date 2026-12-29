//! One copy at a time, and how the others talk to it.
//!
//! A file lock decides who is the program: the system lets go of it however a program ends, so there is nothing to clean
//! up after a crash. Everybody else connects to it, sends one line, `{"args":["join","WT-…"]}`, and gets lines back: any
//! number of `{"say":"…"}`, then `{"done":true}` or `{"failed":"…"}`.

use std::fs::{File, TryLockError};
use std::io;
use std::time::Duration;

use tokio::io::{
    AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader, split,
};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{Instant, sleep, timeout};
use wt_protocol::{Msg, json};

use crate::app::Remote;
use crate::command::{Command, Line, Talk, Typed};
use crate::system::{self, Listener, Places};

/// How long a program may take between its lock and its door, or to end.
pub const WITHIN: Duration = Duration::from_secs(10);
pub const AGAIN: Duration = Duration::from_millis(50);
/// More than any invite in any message.
const LONGEST_LINE: u64 = 1 << 20;

/// The way to another copy.
pub trait Stream: AsyncRead + AsyncWrite + Unpin + Send + 'static {}

impl<T: AsyncRead + AsyncWrite + Unpin + Send + 'static> Stream for T {}

pub enum Role<S> {
    /// Nobody else is running, and nobody else can start until this is dropped.
    Program(Door),
    Client(S),
    /// Nobody is running, and this command does not start the program. Nobody else can either until this is dropped.
    Nothing(File),
}

/// Not answered yet: those who connect wait. Dropping it closes it.
pub struct Door {
    listener: Listener,
    /// Let go of last.
    lock: File,
}

pub async fn role(places: &Places, starts_the_program: bool) -> io::Result<Role<impl Stream>> {
    let begin = Instant::now();
    while begin.elapsed() < WITHIN {
        places.make_lock_dir()?;
        // Each time: on Windows it goes with the program when that is uninstalled.
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&places.lock)?;
        match lock.try_lock() {
            Ok(()) if starts_the_program => {
                let listener = Listener::open(places)?;
                return Ok(Role::Program(Door { listener, lock }));
            }
            Ok(()) => {
                // On Windows, the pipe of one that was killed can be somebody else's now. Nobody may look for it while we
                // have the lock.
                Listener::clear(places)?;
                return Ok(Role::Nothing(lock));
            }
            Err(TryLockError::WouldBlock) => {
                if let Ok(stream) = system::connect(places).await {
                    return Ok(Role::Client(stream));
                }
            }
            Err(TryLockError::Error(e)) => return Err(e),
        }
        // It is starting or ending, or it is another command that only looks.
        sleep(AGAIN).await;
    }
    Err(io::Error::other(
        "stremiowt-rs is running but does not answer",
    ))
}

impl Door {
    /// Answers from now on.
    pub fn serve(self, remote: Remote) -> Server {
        let Door { mut listener, lock } = self;
        let (close, mut closed) = tokio::sync::oneshot::channel::<()>();
        let task = tokio::spawn(async move {
            let mut clients = JoinSet::new();
            loop {
                tokio::select! {
                    _ = &mut closed => break,
                    Some(_) = clients.join_next() => {}
                    client = listener.accept() => match client {
                        Ok(stream) => {
                            clients.spawn(answer(stream, remote.clone()));
                        }
                        Err(e) => {
                            tracing::warn!("a command was not accepted: {e}");
                            sleep(Duration::from_millis(100)).await;
                        }
                    }
                }
            }
            // A command that comes now starts a new program as soon as this one is gone.
            drop(listener);
            drop(remote);
            let rest = async { while clients.join_next().await.is_some() {} };
            let _ = timeout(Duration::from_secs(1), rest).await;
            lock
        });
        Server { close, task }
    }
}

#[cfg(test)]
impl Door {
    /// What happens to a command that comes when the program is over and the door is not closed yet.
    pub async fn hangs_up(&mut self) {
        let mut stream = BufReader::new(self.listener.accept().await.unwrap());
        stream.read_line(&mut String::new()).await.unwrap();
    }
}

pub struct Server {
    close: tokio::sync::oneshot::Sender<()>,
    task: JoinHandle<File>,
}

impl Server {
    /// Once everybody has their answer. The lock is still held for as long as what this returns.
    pub async fn close(self) -> Option<File> {
        let _ = self.close.send(());
        self.task.await.ok()
    }
}

/// One command of another copy.
async fn answer(stream: impl Stream, remote: Remote) {
    let (from, mut to) = split(stream);
    let mut line = String::new();
    let read = BufReader::new(from.take(LONGEST_LINE))
        .read_line(&mut line)
        .await;
    if read.is_err() {
        return;
    }
    let (talk, mut lines) = Talk::client();
    match command_in(&line) {
        Ok(command) => remote.ask(command, talk),
        Err(why) => talk.done(Err(why)),
    }
    while let Some(line) = lines.recv().await {
        let is_last = matches!(line, Line::Done(_));
        let msg = match line {
            Line::Say(text) => Msg::new().with("say", text),
            Line::Done(Ok(())) => Msg::new().with("done", true),
            Line::Done(Err(text)) => Msg::new().with("failed", text),
        };
        let Ok(mut line) = json::write_msg(&msg) else {
            return;
        };
        line.push('\n');
        // They pressed Ctrl+C. What they asked for goes on, as it does for the panel.
        if to.write_all(line.as_bytes()).await.is_err() {
            return;
        }
        if is_last {
            // On Windows, what they have not read yet is lost if we end now.
            let _ = to.flush().await;
            return;
        }
    }
}

fn command_in(line: &str) -> Result<Command, String> {
    let msg = json::parse_msg(line).ok().flatten();
    let args = msg.as_ref().and_then(|msg| msg.arr("args"));
    let args = args.ok_or("not a command")?;
    let args: Vec<String> = (args.iter())
        .filter_map(|arg| Some(arg.as_str()?.to_owned()))
        .collect();
    match Command::parse(&args)? {
        Typed::Command(command) => Ok(command),
        _ => Err("not a command".to_owned()),
    }
}

/// Hands over a command and passes on what comes back. `None` if the program ended before it had answered.
pub async fn hand_over(
    stream: impl Stream,
    args: &[String],
    mut say: impl FnMut(&str),
) -> Option<Result<(), String>> {
    let (from, mut to) = split(stream);
    let mut line = json::write_msg(&Msg::new().with("args", args)).ok()?;
    line.push('\n');
    to.write_all(line.as_bytes()).await.ok()?;
    let mut lines = BufReader::new(from).lines();
    while let Some(line) = lines.next_line().await.ok()? {
        let msg = json::parse_msg(&line).ok()??;
        if let Some(text) = msg.str("say") {
            say(text);
        } else if let Some(why) = msg.str("failed") {
            return Some(Err(why.to_owned()));
        } else if msg.flag("done") {
            return Some(Ok(()));
        }
    }
    None
}
