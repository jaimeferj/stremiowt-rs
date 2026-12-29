//! What our script contacts while it runs in the page of the real Stremio: `interop/native/page.mjs` records it, step by step.
#![cfg(target_os = "linux")]

use std::process::Command;

use wt_privacy::{By, SERVICES, root};

#[test]
#[ignore = "takes three minutes, and needs the Stremio app from Flathub"]
fn the_page_contacts_only_what_is_on_the_list() {
    let output = Command::new(root().join("interop/native/page.sh"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}\n{errors}");
    let contacted: Vec<_> = said
        .lines()
        .find_map(|line| line.strip_prefix("contacted: "))
        .expect("the hosts")
        .split(' ')
        .collect();

    // The page asks the catalogue too, not only the program.
    let of_the_page: Vec<_> = SERVICES
        .iter()
        .filter(|service| service.by == By::Page || service.host == "v3-cinemeta.strem.io")
        .collect();
    for host in &contacted {
        assert!(
            of_the_page.iter().any(|service| service.covers_host(host)),
            "{host} is not on the list"
        );
    }
    for service in of_the_page {
        assert!(
            contacted.iter().any(|host| service.covers_host(host)),
            "no step contacts {}",
            service.host
        );
    }
}
