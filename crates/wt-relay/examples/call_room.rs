use std::io;
use wt_relay::{Relay, RelayConfig};

#[tokio::main]
async fn main() -> io::Result<()> {
    let port = std::env::args().nth(1).expect("call relay port");
    let relay = Relay::start(RelayConfig {
        port: 0,
        ..RelayConfig::default()
    })
    .await?;
    relay.set_call_relay(Some(port.parse().expect("port number")));
    println!("{}", relay.port());
    io::stdin().read_line(&mut String::new())?;
    Ok(())
}
