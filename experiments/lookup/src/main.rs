//! Can iroh's public address lookup keep a room's invite under a short code? Issue #35.
//!
//! What goes out is always encrypted, under keys of random codes, and every invite is made up.
//!
//! - `sizes`: does an invite fit in a record? Sends nothing.
//! - `slow`: how long the slow function takes. Sends nothing.
//! - `live`: publish, find, change, close. Two records.
//! - `wrong`: how the service answers codes that nobody has. Sends nothing to keep.
//! - `often`: what happens when we publish too often. One record.
//! - `leave`: publishes one record and prints its code, to look for it later with `find CODE`.

use std::time::{Duration, Instant};

use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as BASE64;
use iroh::SecretKey;
use iroh::address_lookup::{N0_DNS_PKARR_RELAY_PROD, PkarrRelayClient};
use iroh::dns::DnsResolver;
use iroh::tls::{CaTlsConfig, default_provider};
use iroh_dns::pkarr::SignedPacket;
use rand::Rng;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use tokio::time::sleep;

/// As in the short codes of today: without I, L, O and U.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const CODE_LENGTH: usize = 10;
/// The name of the record. Anyone who has the key can read it.
const NAME: &str = "r";
/// For DNS caches. Those who ask over HTTPS don't look at it.
const TTL: u32 = 30;
/// Memory in KiB, and rounds.
const SLOW: (u32, u32) = (64 * 1024, 3);

type Error = Box<dyn std::error::Error + Send + Sync>;

struct Keys {
    sign: SecretKey,
    seal: LessSafeKey,
}

impl Keys {
    fn of(code: &str, (memory, rounds): (u32, u32)) -> Keys {
        let mut both = [0; 64];
        Argon2::new(
            Algorithm::Argon2id,
            Version::V0x13,
            Params::new(memory, rounds, 1, Some(both.len())).unwrap(),
        )
        .hash_password_into(code.as_bytes(), b"a room by its short code", &mut both)
        .unwrap();
        let (sign, seal) = both.split_at(32);
        Keys {
            sign: SecretKey::from_bytes(sign.try_into().unwrap()),
            seal: LessSafeKey::new(UnboundKey::new(&AES_256_GCM, seal).unwrap()),
        }
    }

    fn write(&self, invite: &str) -> Result<SignedPacket, Error> {
        let nonce: [u8; NONCE_LEN] = rand::rng().random();
        let mut sealed = invite.as_bytes().to_vec();
        self.seal
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::empty(),
                &mut sealed,
            )
            .unwrap();
        let text = BASE64.encode([nonce.as_slice(), &sealed].concat());
        let parts = text
            .as_bytes()
            .chunks(255)
            .map(|part| str::from_utf8(part).unwrap());
        Ok(SignedPacket::from_txt_strings(
            &self.sign, NAME, parts, TTL,
        )?)
    }

    fn read(&self, packet: &SignedPacket) -> Option<String> {
        let mut sealed = BASE64.decode(packet.txt_records(NAME).concat()).ok()?;
        let nonce = Nonce::try_assume_unique_for_key(sealed.get(..NONCE_LEN)?).ok()?;
        let invite = self
            .seal
            .open_within(nonce, Aad::empty(), &mut sealed, NONCE_LEN..)
            .ok()?;
        String::from_utf8(invite.to_vec()).ok()
    }
}

fn new_code() -> String {
    let mut rng = rand::rng();
    (0..CODE_LENGTH)
        .map(|_| char::from(ALPHABET[rng.random_range(0..32)]))
        .collect()
}

fn random_text(length: usize) -> String {
    let mut rng = rand::rng();
    (0..length)
        .map(|_| char::from(b'a' + rng.random_range(0..26)))
        .collect()
}

/// As `wt_invite` and `wt_direct` write it.
fn invite(tunnel: usize, meeting: Option<&str>, addresses: usize) -> String {
    let mut parts = Vec::new();
    if tunnel > 0 {
        parts.push(format!(
            r#""s":"https://{}.trycloudflare.com""#,
            random_text(tunnel)
        ));
    }
    parts.push(r#""r":"7F3A9C""#.to_owned());
    let mut direct = format!(r#""i":"{}""#, BASE64.encode(rand::random::<[u8; 32]>()));
    if let Some(meeting) = meeting {
        direct += &format!(r#","m":"{meeting}""#);
    }
    if addresses > 0 {
        let addresses: Vec<_> = (0..addresses)
            .map(|n| format!(r#""[2001:db8:1111:2222:3333:4444:5555:{n:04x}]:50000""#))
            .collect();
        direct += &format!(r#","a":[{}]"#, addresses.join(","));
    }
    parts.push(format!(r#""d":{{{direct}}}"#));
    format!("{{{}}}", parts.join(","))
}

fn usual() -> String {
    invite(38, Some("https://euc1-1.relay.n0.iroh.link/"), 0)
}

fn sizes() {
    let keys = Keys::of(&new_code(), (1024, 1));
    println!("invite as JSON | as WT- code | encrypted | DNS packet (at most 1000)");
    for (what, invite) in [
        ("usual: tunnel and meeting server", usual()),
        (
            "longest tunnel name allowed (80)",
            invite(80, Some("https://euc1-1.relay.n0.iroh.link/"), 0),
        ),
        ("no meeting server, 3 addresses", invite(38, None, 3)),
        ("no meeting server, 8 addresses", invite(80, None, 8)),
    ] {
        let packet = keys.write(&invite).map(|p| p.encoded_packet().len());
        println!(
            "{:>4} | {:>4} | {:>4} | {:?}  {what}",
            invite.len(),
            3 + BASE64.encode(&invite).len(),
            NONCE_LEN + invite.len() + 16,
            packet.map_err(|e| e.to_string()),
        );
    }
    let most = (1..1000)
        .take_while(|&n| keys.write(&"x".repeat(n)).is_ok())
        .last();
    println!("the longest JSON that fits: {most:?}");
}

fn slow() {
    let code = new_code();
    for setting in [(19 * 1024, 2), (64 * 1024, 3), (128 * 1024, 3), (256 * 1024, 3)] {
        let mut times: Vec<_> = (0..7)
            .map(|_| {
                let start = Instant::now();
                std::hint::black_box(Keys::of(&code, setting));
                start.elapsed()
            })
            .collect();
        times.sort();
        println!(
            "{:>3} MiB, {} rounds: {:.0?} in the middle, {:.0?} to {:.0?}",
            setting.0 / 1024,
            setting.1,
            times[3],
            times[0],
            times[6]
        );
    }
}

fn client() -> PkarrRelayClient {
    let tls = CaTlsConfig::default()
        .client_config(default_provider())
        .unwrap();
    PkarrRelayClient::new(
        N0_DNS_PKARR_RELAY_PROD.parse().unwrap(),
        tls,
        DnsResolver::default(),
    )
}

/// Asks until this very invite is there. Always with a new connection, like a guest who has just opened the program.
async fn wait_for(keys: &Keys, invite: &str) -> (usize, Duration) {
    let start = Instant::now();
    for tries in 1.. {
        let found = client().resolve(keys.sign.public()).await;
        if found.is_ok_and(|packet| keys.read(&packet).as_deref() == Some(invite)) {
            return (tries, start.elapsed());
        }
        assert!(tries < 100, "not found");
        sleep(Duration::from_millis(100)).await;
    }
    unreachable!()
}

async fn live() -> Result<(), Error> {
    for _ in 0..2 {
        let keys = Keys::of(&new_code(), SLOW);
        let early = client().resolve(keys.sign.public()).await;
        println!("before publishing: {}", early.unwrap_err());
        let host = client();
        for step in ["published", "changed", "changed again", "closed"] {
            let invite = if step == "closed" {
                String::new()
            } else {
                usual()
            };
            let start = Instant::now();
            host.publish(&keys.write(&invite)?).await?;
            let published = start.elapsed();
            let (tries, found) = wait_for(&keys, &invite).await;
            println!(
                "{step}: the service had it after {published:.0?}; a guest found it at try {tries}, {found:.0?} after asking"
            );
            sleep(Duration::from_secs(9)).await;
        }
    }
    Ok(())
}

async fn wrong() {
    let guest = client();
    let mut times = Vec::new();
    for _ in 0..20 {
        let nobody = SecretKey::generate().public();
        let start = Instant::now();
        let answer = guest.resolve(nobody).await.unwrap_err();
        times.push(start.elapsed());
        if times.len() == 1 || times.len() == 20 {
            println!("{answer}: {answer:?}");
        }
    }
    println!("{times:.0?}");
}

async fn often() -> Result<(), Error> {
    let keys = Keys::of(&new_code(), SLOW);
    let host = client();
    for n in 1..=4 {
        let start = Instant::now();
        let answer = host.publish(&keys.write(&usual())?).await;
        println!("{n}: {:?} after {:.0?}", answer, start.elapsed());
    }
    sleep(Duration::from_secs(9)).await;
    host.publish(&keys.write("")?).await?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("sizes") => sizes(),
        Some("slow") => slow(),
        Some("live") => live().await?,
        Some("wrong") => wrong().await,
        Some("often") => often().await?,
        Some("leave") => {
            let code = new_code();
            let keys = Keys::of(&code, SLOW);
            client().publish(&keys.write(&usual())?).await?;
            println!("{code}");
        }
        Some("find") => {
            let keys = Keys::of(args.get(1).ok_or("which code?")?, SLOW);
            let packet = client().resolve(keys.sign.public()).await?;
            println!("{:?}", keys.read(&packet));
        }
        _ => return Err("sizes, slow, live, wrong, often, leave or find CODE".into()),
    }
    Ok(())
}
