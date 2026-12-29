//! Cisco's H.264 codec, for cameras on Linux when the graphics card can't do them.
//!
//! Cisco pays the patent fees for its own file only, and only if it goes from Cisco to the person's computer. So it is
//! never in our archive, and nothing is downloaded until the person presses the button.

use std::error::Error;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use bzip2::read::BzDecoder;
use reqwest::Client;
use sha2::{Digest, Sha256};

const NAME: &str = "libopenh264-2.7.0-linux64.8.so";
const FROM: &str = "https://ciscobinary.openh264.org/libopenh264-2.7.0-linux64.8.so.bz2";
/// Of the unpacked file. `stremiowt-rs-call` checks it again before it loads it.
const SHA256: &str = "1522f873a482923c5ec018a4415e1866898197528828c50f90fd300c94620df3";
/// Neither the download nor the file in it is larger.
const AT_MOST: usize = 4 << 20;

/// Being there means that it is on.
#[derive(Clone, Debug)]
pub struct Codec {
    pub(crate) file: PathBuf,
    pub(crate) from: String,
    pub(crate) sha256: String,
}

impl Codec {
    /// `None` where Cisco's file is no use.
    pub fn in_folder(folder: &Path) -> Option<Codec> {
        cfg!(all(target_os = "linux", target_arch = "x86_64")).then(|| Codec {
            file: folder.join(NAME),
            from: FROM.to_owned(),
            sha256: SHA256.to_owned(),
        })
    }

    pub fn is_there(&self) -> bool {
        fs::read(&self.file).is_ok_and(|content| self.is_right(&content))
    }

    /// [`ErrorKind::InvalidData`] if what came is not the file we know.
    pub async fn get(&self) -> io::Result<()> {
        tracing::info!("downloading Cisco's codec");
        let packed = self.download().await.map_err(|e| {
            // On its own, "error sending request" helps nobody.
            let mut cause: &dyn Error = &e;
            while let Some(next) = cause.source() {
                cause = next;
            }
            io::Error::other(cause.to_string())
        })?;
        let mut content = Vec::new();
        let unpacked = BzDecoder::new(&*packed)
            .take(AT_MOST as u64)
            .read_to_end(&mut content);
        if unpacked.is_err() || !self.is_right(&content) {
            return Err(ErrorKind::InvalidData.into());
        }
        // Only a complete file gets the real name.
        let part = self.file.with_extension("part");
        let _ = fs::remove_file(&part);
        let mut file = File::create_new(&part)?;
        file.write_all(&content)?;
        file.sync_all()?;
        fs::rename(part, &self.file)
    }

    /// As much as may be right. More fails the check.
    async fn download(&self) -> reqwest::Result<Vec<u8>> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(30))
            .read_timeout(Duration::from_secs(30))
            .build()?;
        let mut answer = client.get(&self.from).send().await?.error_for_status()?;
        let mut packed = Vec::new();
        while packed.len() < AT_MOST
            && let Some(chunk) = answer.chunk().await?
        {
            packed.extend_from_slice(&chunk);
        }
        Ok(packed)
    }

    /// Whoever has it open keeps it until they close it.
    pub fn remove(&self) -> io::Result<()> {
        match fs::remove_file(&self.file) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    fn is_right(&self, content: &[u8]) -> bool {
        let hash = Sha256::digest(content);
        hash.iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
            == self.sha256
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use bzip2::Compression;
    use bzip2::read::BzEncoder;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    /// Its server sends `sent`, once. The right content is "a codec".
    pub(crate) async fn codec(folder: &Path, sent: &'static str) -> Codec {
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let from = format!("http://{}/codec.bz2", server.local_addr().unwrap());
        tokio::spawn(async move {
            let (mut stream, _) = server.accept().await.unwrap();
            let mut packed = Vec::new();
            BzEncoder::new(sent.as_bytes(), Compression::default())
                .read_to_end(&mut packed)
                .unwrap();
            let _ = stream.read(&mut [0; 4096]).await;
            let head = format!(
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                packed.len()
            );
            stream.write_all(head.as_bytes()).await.unwrap();
            stream.write_all(&packed).await.unwrap();
        });
        let hash = Sha256::digest("a codec");
        Codec {
            file: folder.join("codec.so"),
            from,
            sha256: hash.iter().map(|byte| format!("{byte:02x}")).collect(),
        }
    }

    #[tokio::test]
    async fn only_the_right_file_is_kept() {
        let folder = tempfile::tempdir().unwrap();
        let right = codec(folder.path(), "a codec").await;
        assert!(!right.is_there());
        right.get().await.unwrap();
        assert!(right.is_there());
        fs::write(&right.file, "something else").unwrap();
        assert!(!right.is_there());
        right.remove().unwrap();
        right.remove().unwrap();

        let wrong = codec(folder.path(), "another codec").await;
        let why = wrong.get().await.unwrap_err();
        assert_eq!(why.kind(), ErrorKind::InvalidData);
        // Nobody answers there any more.
        assert_ne!(
            wrong.get().await.unwrap_err().kind(),
            ErrorKind::InvalidData
        );
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }
}
