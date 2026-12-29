//! What the commands go through: a named pipe that only this person can open, so whoever can connect may give orders.
//!
//! Anybody on the computer can make a pipe of any name. So ours has a new one each time that nobody can guess, written
//! in a file in our folder.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::time::Duration;

use interprocess::ConnectWaitMode;
use interprocess::os::windows::named_pipe::PipeListenerOptions;
use interprocess::os::windows::named_pipe::pipe_mode::Bytes;
use interprocess::os::windows::named_pipe::tokio::{DuplexPipeStream, PipeListener};
use interprocess::os::windows::security_descriptor::SecurityDescriptor;
use widestring::U16CString;
use winsafe::{ConvertSidToStringSid, HPROCESS, SysResult, TokenInfo, co};

use super::Places;

type Stream = DuplexPipeStream<Bytes>;

/// 128 bits, in hexadecimal.
const KEY_LEN: usize = 32;

pub struct Listener {
    /// It goes before the pipe does: then somebody else can have that name.
    _note: File,
    pipe: PipeListener<Bytes, Bytes>,
}

impl Listener {
    /// What a power cut left. Only for whoever has the lock: then it is nobody's.
    pub fn clear(places: &Places) -> io::Result<()> {
        match fs::remove_file(&places.pipe) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Only for whoever has the lock.
    pub fn open(places: &Places) -> io::Result<Listener> {
        Listener::clear(places)?;
        let key = format!("{:0KEY_LEN$x}", rand::random::<u128>());
        let pipe = PipeListenerOptions::new()
            .path(name(&key))
            .security_descriptor(Some(only_for_us()?))
            .create_tokio_duplex()?;
        let mut note = File::options()
            .write(true)
            .create_new(true)
            // Windows removes it when we end, also if we are killed.
            .custom_flags(co::FILE_FLAG::DELETE_ON_CLOSE.raw())
            .open(&places.pipe)?;
        note.write_all(key.as_bytes())?;
        Ok(Listener { _note: note, pipe })
    }

    pub async fn accept(&mut self) -> io::Result<Stream> {
        self.pipe.accept().await
    }
}

pub async fn connect(places: &Places) -> io::Result<Stream> {
    let mut key = String::new();
    // One more than it can have.
    let mut note = File::open(&places.pipe)?.take(KEY_LEN as u64 + 1);
    note.read_to_string(&mut key)?;
    // Half written perhaps, by a program that is starting.
    if key.len() != KEY_LEN || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    // Whoever called us tries again, but not for ever.
    let now = ConnectWaitMode::Timeout(Duration::ZERO);
    Stream::connect_by_path_with_wait_mode(name(&key), now).await
}

fn name(key: &str) -> String {
    format!(r"\\.\pipe\stremiowt-rs-{key}")
}

/// Everything for this person, and nothing for anybody else. Without it, everybody on the computer may read.
fn only_for_us() -> io::Result<SecurityDescriptor> {
    let us = our_id().map_err(|e| io::Error::from_raw_os_error(e.raw() as i32))?;
    let rule = U16CString::from_str(format!("D:P(A;;GA;;;{us})")).map_err(io::Error::other)?;
    SecurityDescriptor::deserialize(&rule)
}

/// The `S-1-5-…` of the person who runs this.
fn our_id() -> SysResult<String> {
    let token = HPROCESS::GetCurrentProcess().OpenProcessToken(co::TOKEN::QUERY)?;
    let info = token.GetTokenInformation(co::TOKEN_INFORMATION_CLASS::User)?;
    match info {
        TokenInfo::User(user) => match user.User.Sid() {
            Some(id) => ConvertSidToStringSid(id),
            None => Err(co::ERROR::INVALID_SID),
        },
        _ => Err(co::ERROR::INVALID_SID),
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;
    use crate::only_one::{Role, role};

    #[tokio::test]
    async fn a_command_gets_through_and_its_answer_back() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::in_folder(dir.path());
        places.make_lock_dir().unwrap();
        assert!(connect(&places).await.is_err(), "nobody is there yet");

        let mut listener = Listener::open(&places).unwrap();
        let answer = tokio::spawn(async move {
            for _ in 0..2 {
                let mut stream = listener.accept().await.unwrap();
                let mut asked = [0; 4];
                stream.read_exact(&mut asked).await.unwrap();
                stream.write_all(&asked).await.unwrap();
                stream.flush().await.unwrap();
            }
        });
        for text in [b"one!", b"two!"] {
            let mut stream = loop {
                match connect(&places).await {
                    Ok(stream) => break stream,
                    // Between two commands there is no room for a third.
                    Err(e) => assert_eq!(e.kind(), io::ErrorKind::TimedOut),
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            };
            stream.write_all(text).await.unwrap();
            let mut answered = Vec::new();
            stream.read_to_end(&mut answered).await.unwrap();
            assert_eq!(answered, text);
        }
        answer.await.unwrap();
        assert!(!places.pipe.exists(), "it goes with the program");
        assert!(connect(&places).await.is_err());
    }

    #[tokio::test]
    async fn what_a_power_cut_left_is_no_way_in() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::in_folder(dir.path());
        places.make_lock_dir().unwrap();
        let nobody = "0123456789abcdef".repeat(2);
        fs::write(&places.pipe, &nobody).unwrap();
        let nothing = role(&places, false).await.unwrap();
        assert!(matches!(nothing, Role::Nothing(_)));
        // `uninstall` keeps the lock while it asks, and others look for the way to the program meanwhile.
        assert!(
            !places.pipe.exists(),
            "somebody else can have that pipe now"
        );
        drop(nothing);
        for left in ["", "0123", &nobody, &format!("{nobody}0"), r"..\..\other"] {
            fs::write(&places.pipe, left).unwrap();
            assert!(connect(&places).await.is_err(), "{left}");
        }
        let _listener = Listener::open(&places).unwrap();
        assert_ne!(fs::read_to_string(&places.pipe).unwrap(), nobody);
        connect(&places).await.unwrap();
    }

    #[tokio::test]
    async fn nobody_waits_for_a_program_that_hangs() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::in_folder(dir.path());
        places.make_lock_dir().unwrap();
        let _listener = Listener::open(&places).unwrap();
        let _first = connect(&places).await.unwrap();
        let second = tokio::time::timeout(Duration::from_secs(5), connect(&places)).await;
        assert_eq!(
            second.unwrap().err().unwrap().kind(),
            io::ErrorKind::TimedOut
        );
    }

    #[test]
    fn it_is_only_for_us() {
        let us = our_id().unwrap();
        assert!(us.starts_with("S-1-5-"), "{us}");
        only_for_us().unwrap();
    }
}
