//! The Rust relay as a program, with the arguments, commands and answers of `interop/dotnet/relay/Harness.cs`.

use wt_ports::RelayControl;
use wt_relay::{Relay, RelayConfig, answers};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let config = RelayConfig {
        port: args.first().map_or(0, |port| port.parse().unwrap()),
        lan: args.iter().any(|a| a == "lan"),
        ..RelayConfig::default()
    };
    let relay = Relay::start(config).await.unwrap();
    println!("port {}", relay.port());
    let mut line = String::new();
    // Blocks this thread only: the relay runs on the runtime's others.
    while std::io::stdin().read_line(&mut line).unwrap() > 0 {
        let (command, value) = line.trim_end_matches('\n').split_once(' ').unwrap();
        match command {
            "host" => relay.set_host_id(value),
            "admin" => relay.set_admin(value == "on"),
            "answers" => {
                let found = answers(value.parse().unwrap()).await;
                println!("{}", if found { "True" } else { "False" });
                line.clear();
                continue;
            }
            _ => panic!("unknown command {command}"),
        }
        println!("ok");
        line.clear();
    }
}
