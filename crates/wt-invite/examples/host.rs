//! Opens a real room with a real tunnel, to try it by hand: `cargo run -p wt-invite --example host -- <data dir>`.
//! Prints its local address and the one friends use, then says when that one works. Closes when its input does.

use std::time::Instant;

use tokio::io::AsyncReadExt;
use wt_invite::{HostOptions, host};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let data_dir = std::env::args_os().nth(1).ok_or("which data directory?")?;
    let start = Instant::now();
    let mut room = host(HostOptions {
        lan: false,
        port: 0,
        data_dir: data_dir.into(),
    })
    .await?;
    let invite = &room.invite;
    let server = invite.server.as_deref().unwrap_or("-");
    println!("{} {server} {}", room.local_server, invite.room);
    println!("open after {:.1?}", start.elapsed());
    let works = async {
        match room.reachable.wait_for(|yes| *yes).await {
            Ok(_) => println!("works after {:.1?}", start.elapsed()),
            Err(_) => println!("the tunnel ended before it worked"),
        }
        std::future::pending::<()>().await;
    };
    let (mut input, mut rest) = (tokio::io::stdin(), Vec::new());
    tokio::select! {
        () = works => {}
        _ = input.read_to_end(&mut rest) => {}
    }
    Ok(())
}
