//! For someone who has not chosen a name.

use crate::system;

/// Without one the program takes a word from the texts.
pub async fn of_the_user() -> Option<String> {
    let (full, login) = system::account().await;
    short(full.as_deref(), login.as_deref())
}

/// The first name in the account, else the login. In a company the login can be a number, which tells friends nothing.
fn short(full: Option<&str>, login: Option<&str>) -> Option<String> {
    let first = full.and_then(|full| full.split_whitespace().next());
    [first, login]
        .into_iter()
        .flatten()
        .map(without_domain)
        .find(|name| name.chars().any(char::is_alphabetic))
        .map(str::to_owned)
}

/// On a computer of a company the login can be `ana@corp.example` or `CORP\ana`, and where somebody works is not for the room.
fn without_domain(login: &str) -> &str {
    let login = login.rsplit('\\').next().unwrap_or_default();
    login.split('@').next().unwrap_or_default().trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_does_not_say_where_somebody_works() {
        for login in ["ana", "ana@corp.example", r"CORP\ana", " ana "] {
            assert_eq!(without_domain(login), "ana", "{login}");
        }
        assert_eq!(without_domain("@corp.example"), "");
    }

    #[test]
    fn it_is_one_that_friends_know() {
        let with = |full, login| short(Some(full), Some(login));
        for full in ["Zoé Example Example", "Zoé", " Zoé  Example "] {
            assert_eq!(with(full, "12345@corp.example").unwrap(), "Zoé", "{full}");
        }
        // Without a full name, or with one that is only the login once more.
        for full in ["", " ", "12345", "12345@corp.example"] {
            assert_eq!(with(full, "ana@corp.example").unwrap(), "ana", "{full}");
            assert_eq!(with(full, "12345@corp.example"), None, "{full}");
        }
        assert_eq!(with("zoé@corp.example", "12345").unwrap(), "zoé");
        assert_eq!(short(None, Some("ana")).unwrap(), "ana");
        assert_eq!(short(None, None), None);
    }
}
