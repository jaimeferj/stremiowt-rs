//! The host is a role, and it can go to someone else. The relay says who has it (`docs/FAST.md`, section 8).

use crate::harness::*;

const NEED_SYNC: &str = r#"{"type":"need-sync"}"#;
const PLAYING_AT_5: &str = r##"{"hash":"#/player/a","paused":false,"time":5000,"length":60000}"##;

/// What the relay says to whoever is not the host.
fn host_is(who: &str, rest: &str) -> String {
    format!(r#"{{"type":"host-is","who":"{who}","you":false,"admin":false{rest}}}"#)
}

/// What it says to the host.
fn you_are(name: &str, rest: &str) -> String {
    format!(r#"{{"type":"host-is","who":"{name}","you":true,"admin":false{rest}}}"#)
}

fn asked(name: &str, yes: bool) -> String {
    let rest = format!(r#","can":["{name}"],"asked":"{name}","yes":{yes}"#);
    you_are("Hote", &rest)
}

fn pass_to(name: &str, kept: &str) -> String {
    format!(r#"{{"type":"host-pass","to":{name},"kept":{{{kept}}}}}"#)
}

fn toast(text: &str) -> String {
    format!(r#"{{"type":"toast","text":"{text}"}}"#)
}

fn status(members: &[&str], admin: bool, host: bool) -> String {
    let list = members.join("\",\"");
    format!(
        r#"{{"type":"status","room":"ABC123","connected":true,"members":["{list}"],"admin":{admin},"host":{host}}}"#
    )
}

fn from(who: &str, rest: &str) -> String {
    format!(r#"{{{rest},"from":"{who}"}}"#)
}

impl Someone {
    /// "Hote", whose relay knows that the role can go to "Invite".
    async fn who_can_pass() -> Self {
        let mut me = Someone::host_of(&["Hote", "Invite"]).await;
        me.server
            .say(&[&you_are("Hote", r#","can":["Invite"],"asked":null"#)]);
        me.nothing_more().await;
        me
    }

    /// "Hote" gave the role to "Invite". What the page and the room were told is read.
    async fn who_gave_it() -> Self {
        let mut me = Someone::who_can_pass().await;
        me.server.say(&[&asked("Invite", true)]);
        assert!(me.posted().await.contains("host-pass"));
        me.server.say(&[&host_is("Invite", "")]);
        assert_eq!(me.shown().await, toast("Invite est l'hôte maintenant."));
        let is_guest = status(&["Hote", "Invite"], false, false);
        assert_eq!(me.shown().await, is_guest);
        me
    }

    /// "Invite", in the room of "Hote" and of a relay that knows of the role.
    async fn who_can_be_asked() -> Self {
        let mut me = Someone::guest().await;
        me.server.say(&[&host_is("Hote", "")]);
        me.nothing_more().await;
        me
    }

    /// "Invite" has the role and nothing else. What the page and the room were told is read.
    async fn host_elsewhere(kept: &str) -> Self {
        let mut me = Someone::who_can_be_asked().await;
        me.is_host_now(kept).await;
        me
    }

    async fn is_host_now(&mut self, kept: &str) {
        let rest = format!(r#","can":["Hote"],"asked":null,"kept":{{{kept}}}"#);
        self.server.say(&[&you_are("Invite", &rest)]);
        assert_eq!(self.shown().await, toast("Tu es l'hôte maintenant."));
        let is_host = status(&["Hote", "Invite"], false, true);
        assert_eq!(self.shown().await, is_host);
        assert!(self.session.state().is_host);
        assert!(
            now(self.roulette.recv())
                .await
                .unwrap()
                .starts_with("take over")
        );
    }

    fn can(&self) -> Vec<String> {
        self.session.state().role.unwrap().can
    }

    async fn has_posted_nothing(&mut self) {
        settle().await;
        assert!(self.server.posts.try_recv().is_err());
    }
}

// ---- Passing it ----

#[tokio::test(start_paused = true)]
async fn it_goes_to_whoever_says_yes() {
    let mut me = Someone::who_can_pass().await;
    assert_eq!(me.can(), ["Invite"]);
    // Not in the room, or not able to.
    me.session.pass_host(Some("Zoe"));
    me.session.pass_host(Some("Invite"));
    assert_eq!(me.posted().await, r#"{"type":"host-ask","to":"Invite"}"#);
    me.server.say(&[&asked("Invite", false)]);
    me.nothing_more().await;
    assert_eq!(me.session.state().role.unwrap().asked.unwrap(), "Invite");

    *me.refused.lock().unwrap() = Some(vec!["tt1".to_owned()]);
    me.server.say(&[&asked("Invite", true)]);
    let passed = pass_to(r#""Invite""#, r#""notWaited":[],"refused":["tt1"]"#);
    assert_eq!(me.posted().await, passed);
    assert!(me.session.state().is_host, "until the relay says so");

    me.server.say(&[&host_is("Invite", "")]);
    assert_eq!(me.shown().await, toast("Invite est l'hôte maintenant."));
    let is_guest = status(&["Hote", "Invite"], false, false);
    assert_eq!(me.shown().await, is_guest);
    assert!(!me.session.state().is_host);
    me.nothing_more().await;
    // Nothing that is the host's: neither the sync of every 5 s, nor the pass once more.
    *me.page.state.lock().unwrap() = Some(PLAYING_AT_5.to_owned());
    pass(secs(12.0)).await;
    me.server.say(&[&from("Invite", r#""type":"need-sync""#)]);
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn it_stays_while_someone_is_waited_for() {
    let mut me = Someone::who_can_pass().await;
    me.server
        .say(&[&from("Invite", r#""type":"buffer","on":true"#)]);
    assert!(me.posted().await.contains("wait"));
    me.server.say(&[&asked("Invite", true)]);
    pass(secs(2.0)).await;
    me.has_posted_nothing().await;
    me.server
        .say(&[&from("Invite", r#""type":"buffer","on":false"#)]);
    assert!(me.posted().await.contains(r#""type":"go""#));
    let (passed, after) = flow(me.server.posted()).await;
    assert!(passed.contains("host-pass"), "{passed}");
    assert!(after <= secs(0.4), "{after:?}");
}

/// The film would stop for everyone as soon as it is theirs.
#[tokio::test(start_paused = true)]
async fn it_stays_while_the_next_one_loads_though_nobody_waits_for_them() {
    let mut me = Someone::who_can_pass().await;
    me.session.toggle_dont_wait("Invite");
    me.server.say(&[
        &from("Invite", r#""type":"buffer","on":true"#),
        &asked("Invite", true),
    ]);
    pass(secs(2.0)).await;
    me.has_posted_nothing().await;
    me.server
        .say(&[&from("Invite", r#""type":"buffer","on":false"#)]);
    let (passed, _) = flow(me.server.posted()).await;
    assert!(passed.contains("host-pass"), "{passed}");
}

#[tokio::test(start_paused = true)]
async fn it_stays_while_the_wheel_turns() {
    let mut me = Someone::who_can_pass().await;
    *me.refused.lock().unwrap() = None;
    me.server.say(&[&asked("Invite", true)]);
    pass(secs(2.0)).await;
    me.has_posted_nothing().await;
    *me.refused.lock().unwrap() = Some(vec![]);
    let (passed, after) = flow(me.server.posted()).await;
    assert!(passed.contains("host-pass"), "{passed}");
    assert!(after <= secs(0.4), "{after:?}");
}

/// The connection was lost with it: nobody would ever be the host again if the old one just waited.
#[tokio::test(start_paused = true)]
async fn a_pass_that_nobody_answers_is_said_again() {
    let mut me = Someone::who_can_pass().await;
    me.server.say(&[&asked("Invite", true)]);
    assert!(me.posted().await.contains("host-pass"));
    let (again, after) = flow(me.server.posted()).await;
    assert!(again.contains("host-pass"), "{again}");
    assert!((9.9..10.5).contains(&after.as_secs_f64()), "{after:?}");
    // The relay always answers, also when the role stays.
    me.server
        .say(&[&you_are("Hote", r#","can":[],"asked":null"#)]);
    let stays = toast("Invite ne sera pas l'hôte.");
    // The sync of every 5 s looks at the page.
    while me.shown().await != stays {}
    pass(secs(12.0)).await;
    me.has_posted_nothing().await;
    assert!(me.session.state().is_host);
}

#[tokio::test(start_paused = true)]
async fn the_question_can_be_taken_back() {
    let mut me = Someone::who_can_pass().await;
    *me.refused.lock().unwrap() = None;
    me.server.say(&[&asked("Invite", true)]);
    // Taken back before we hear the yes, it would be there again until the relay answers.
    me.nothing_more().await;
    me.session.pass_host(None);
    assert_eq!(me.posted().await, r#"{"type":"host-ask","to":null}"#);
    assert_eq!(me.session.state().role.unwrap().asked, None);
    *me.refused.lock().unwrap() = Some(vec![]);
    // Nobody said no, so there is nothing to tell.
    me.server
        .say(&[&you_are("Hote", r#","can":["Invite"],"asked":null"#)]);
    pass(secs(2.0)).await;
    me.nothing_more().await;
}

// ---- Taking it ----

#[tokio::test(start_paused = true)]
async fn whoever_is_asked_says_yes_and_goes_on_from_there() {
    let mut me = Someone::who_can_be_asked().await;
    // Nobody asked.
    me.session.answer_host(true);
    me.server
        .say(&[&host_is("Hote", r#","asks":true,"yes":false"#)]);
    // The page shows the question until it is answered, from the state.
    me.nothing_more().await;
    assert!(me.session.state().role.unwrap().asks_me);
    me.session.answer_host(true);
    assert_eq!(me.posted().await, r#"{"type":"host-answer","yes":true}"#);
    me.server
        .say(&[&host_is("Hote", r#","asks":true,"yes":true"#)]);
    me.nothing_more().await;
    assert!(!me.session.state().is_host, "until the relay says so");

    let kept = r#""notWaited":["Hote","Invite"],"refused":["tt1","tt2"]"#;
    let rest = format!(r#","can":["Hote"],"asked":null,"kept":{{{kept}}}"#);
    me.server.say(&[&you_are("Invite", &rest)]);
    assert_eq!(me.shown().await, toast("Tu es l'hôte maintenant."));
    let is_host = status(&["Hote", "Invite"], false, true);
    assert_eq!(me.shown().await, is_host);
    assert_eq!(
        now(me.roulette.recv()).await.unwrap(),
        r#"take over ["tt1", "tt2"]"#
    );
    // We always wait for ourselves.
    assert_eq!(me.session.state().not_waited, ["Hote"]);
    me.server
        .say(&[&from("Hote", r#""type":"buffer","on":true"#)]);
    me.server
        .say(&[&from("Hote", r#""type":"buffer","on":false"#)]);
    me.nothing_more().await;

    *me.page.state.lock().unwrap() = Some(PLAYING_AT_5.to_owned());
    let (sync, after) = flow(me.server.posted()).await;
    assert!(sync.contains(r#""type":"sync","force":false"#), "{sync}");
    assert!(after <= secs(5.0), "{after:?}");
    assert!(me.shown().await.contains("?state"));

    // The relay is not here to be told: it reads the message.
    me.session.set_admin(true);
    assert_eq!(me.posted().await, r#"{"type":"admin","on":true}"#);
    assert!(me.relay.admin.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn whoever_says_no_stays_a_guest() {
    let mut me = Someone::who_can_be_asked().await;
    me.server
        .say(&[&host_is("Hote", r#","asks":true,"yes":false"#)]);
    me.nothing_more().await;
    me.session.answer_host(false);
    assert_eq!(me.posted().await, r#"{"type":"host-answer","yes":false}"#);
    assert!(!me.session.state().role.unwrap().asks_me);
    me.server.say(&[&host_is("Hote", "")]);
    me.nothing_more().await;
}

/// Someone asked where the host is, and the host went before they said it.
#[tokio::test(start_paused = true)]
async fn the_next_host_owes_the_answers() {
    let ask = from("Zoe", r#""type":"need-sync""#);
    let answer = from(
        "Hote",
        r#""type":"sync","time":1,"paused":true,"force":true"#,
    );
    let end_of_a_wait = from("Hote", r#""type":"go","time":1,"paused":true"#);
    for answer in [None, Some(answer), Some(end_of_a_wait)] {
        let mut me = Someone::who_can_be_asked().await;
        *me.page.state.lock().unwrap() = Some(PLAYING_AT_5.to_owned());
        me.server.say(&[&ask]);
        if let Some(answer) = &answer {
            me.server.say(&[answer]);
            assert_eq!(me.shown().await, *answer);
        }
        let rest = r#","can":[],"asked":null"#;
        me.server.say(&[&you_are("Invite", rest)]);
        if answer.is_some() {
            me.has_posted_nothing().await;
        } else {
            let sync = me.posted().await;
            assert!(sync.contains(r#""time":5000"#), "{sync}");
            assert!(sync.contains(r#""type":"sync","force":true"#), "{sync}");
        }
    }
}

// ---- When it is lost ----

/// The relay misses the host after 45 s, and the role goes home.
#[tokio::test(start_paused = true)]
async fn at_home_a_wait_of_the_lost_host_is_ended() {
    for paused in [false, true] {
        let mut me = Someone::who_gave_it().await;
        let state = PLAYING_AT_5.replace("false", &paused.to_string());
        *me.page.state.lock().unwrap() = Some(state);
        me.server.say(&[
            &from("Zoe", r#""type":"buffer","on":true"#),
            &from("Invite", r#""type":"wait","names":["Zoe"],"progress":{}"#),
        ]);
        assert_eq!(me.shown().await, "?state");
        assert!(me.shown().await.contains(r#""type":"wait""#));
        // The wait paused it.
        *me.page.state.lock().unwrap() = Some(PLAYING_AT_5.replace("false", "true"));
        me.server
            .say(&[&from("Zoe", r#""type":"buffer","on":false,"time":4000"#)]);
        me.has_posted_nothing().await;

        let rest = r#","can":[],"asked":null"#;
        me.server.say(&[&you_are("Hote", rest)]);
        let go = format!(
            r##"{{"type":"go","paused":{paused},"time":4000,"hash":"#/player/a","exact":true}}"##
        );
        assert_eq!(me.posted().await, go);
        let mut told = Vec::new();
        while told.last() != Some(&go) {
            told.push(me.shown().await);
        }
        assert!(told.contains(&toast("Tu es l'hôte maintenant.")));
        me.nothing_more().await;
    }
}

/// They began to load just before they heard that they are the host. That it is over was only theirs to know.
#[tokio::test(start_paused = true)]
async fn at_home_nobody_waits_for_the_last_host() {
    let mut me = Someone::who_gave_it().await;
    me.server
        .say(&[&from("Invite", r#""type":"buffer","on":true"#)]);
    let rest = r#","can":["Invite"],"asked":null"#;
    me.server.say(&[&you_are("Hote", rest)]);
    me.has_posted_nothing().await;
    // Unless they still do: then they say it now.
    me.server
        .say(&[&from("Invite", r#""type":"buffer","on":true"#)]);
    assert!(me.posted().await.contains(r#""names":["Invite"]"#));
}

/// Still loading when the role came home: the wait goes on, and is told once more because it is another's now.
#[tokio::test(start_paused = true)]
async fn at_home_the_wait_goes_on_for_who_still_loads() {
    let mut me = Someone::who_gave_it().await;
    me.server.say(&[
        &from("Zoe", r#""type":"buffer","on":true"#),
        &from("Invite", r#""type":"wait","names":["Zoe"],"progress":{}"#),
    ]);
    me.has_posted_nothing().await;
    me.server
        .say(&[&you_are("Hote", r#","can":[],"asked":null"#)]);
    assert_eq!(
        me.posted().await,
        r#"{"type":"wait","names":["Zoe"],"progress":{}}"#
    );
    me.server
        .say(&[&from("Zoe", r#""type":"buffer","on":false"#)]);
    assert_eq!(me.posted().await, r#"{"type":"go","paused":false}"#);
}

/// It is our own video, so nothing paused our player. Everyone hears "paused" from us all the same until they go on, Zoe too,
/// who asked the last host.
#[tokio::test(start_paused = true)]
async fn at_home_they_still_wait_for_our_own_video() {
    let mut me = Someone::who_gave_it().await;
    *me.page.state.lock().unwrap() = Some(PLAYING_AT_5.to_owned());
    me.page_says(r#"{"type":"buffer","on":true}"#);
    assert_eq!(me.posted().await, r#"{"type":"buffer","on":true}"#);
    let wait = r#""type":"wait","names":["Hote"],"progress":{}"#;
    me.server.say(&[
        &from("Invite", wait),
        &from("Zoe", r#""type":"need-sync""#),
        &you_are("Hote", r#","can":[],"asked":null"#),
    ]);
    let answer = |force: bool, paused: bool| {
        format!(
            r##"{{"hash":"#/player/a","paused":{paused},"time":5000,"length":60000,"type":"sync","force":{force}}}"##
        )
    };
    let told = [me.posted().await, me.posted().await];
    assert!(told.contains(&format!("{{{wait}}}")), "{told:?}");
    assert!(told.contains(&answer(true, true)), "{told:?}");
    assert_eq!(flow(me.server.posted()).await.0, answer(false, true));

    me.page_says(r#"{"type":"buffer","on":false}"#);
    let go = r##"{"type":"go","paused":false,"time":5000,"hash":"#/player/a"}"##;
    assert_eq!(me.posted().await, go);
    assert_eq!(flow(me.server.posted()).await.0, answer(false, false));
}

/// The other side of it: our connection was away for too long, and we hear that we are not the host any more.
#[tokio::test(start_paused = true)]
async fn whoever_lost_the_role_goes_where_the_room_is() {
    let mut me = Someone::host_elsewhere(r#""notWaited":[],"refused":[]"#).await;
    me.page_says(r#"{"type":"buffer","on":true}"#);
    assert_eq!(
        me.posted().await,
        r#"{"type":"wait","names":["Invite"],"progress":{}}"#
    );
    assert_eq!(me.shown().await, "?state");
    assert!(me.shown().await.contains(r#""type":"wait""#));
    me.server.say(&[&host_is("Hote", "")]);
    // The wait that only we knew of ends, paused until we hear where the others are.
    assert_eq!(me.shown().await, r#"{"type":"go","paused":true}"#);
    assert_eq!(me.shown().await, toast("Hote est l'hôte maintenant."));
    let is_guest = status(&["Hote", "Invite"], false, false);
    assert_eq!(me.shown().await, is_guest);
    assert_eq!(me.posted().await, NEED_SYNC);
    // The room only ever heard of it from the wait.
    assert_eq!(me.posted().await, r#"{"type":"buffer","on":true}"#);
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn a_host_elsewhere_gives_it_back_and_nobody_else_does() {
    let kept = r#""notWaited":["Hote"],"refused":[]"#;
    let mut me = Someone::host_elsewhere(kept).await;
    // On the way out nothing holds it up.
    *me.refused.lock().unwrap() = None;
    now(me.session.give_back()).await;
    assert_eq!(me.posted().await, pass_to("null", kept));

    let mut guest = Someone::who_can_be_asked().await;
    now(guest.session.give_back()).await;
    guest.has_posted_nothing().await;
    let mut home = Someone::who_can_pass().await;
    now(home.session.give_back()).await;
    home.has_posted_nothing().await;
}

// ---- What stays as it was ----

/// An original one, or an older one of ours: it would pass these on to the whole room.
#[tokio::test(start_paused = true)]
async fn a_relay_that_does_not_know_of_it_never_hears_of_it() {
    for mut me in [
        Someone::host_of(&["Hote", "Invite"]).await,
        Someone::guest().await,
    ] {
        assert_eq!(me.session.state().role, None);
        for name in ["Hote", "Invite"] {
            me.session.pass_host(Some(name));
        }
        me.session.pass_host(None);
        me.session.answer_host(true);
        now(me.session.give_back()).await;
        me.nothing_more().await;
    }
}

#[tokio::test(start_paused = true)]
async fn nobody_in_the_room_says_who_the_host_is() {
    let mut me = Someone::who_can_be_asked().await;
    let said = r#"{"type":"host-is","who":"Invite","you":true,"from":"Zoe"}"#;
    me.server.say(&[said]);
    assert_eq!(me.shown().await, said);
    assert!(!me.session.state().is_host);
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn the_switch_goes_along() {
    let mut me = Someone::who_can_be_asked().await;
    let on = |text: String| text.replace(r#""admin":false"#, r#""admin":true"#);
    // Someone who missed the message hears it from the relay.
    me.server.say(&[&on(host_is("Hote", ""))]);
    assert_eq!(
        me.shown().await,
        r#"{"type":"admin","on":true,"isHost":false}"#
    );
    let members = ["Hote", "Invite"];
    assert_eq!(me.shown().await, status(&members, true, false));
    let rest = r#","can":["Hote"],"asked":null"#;
    me.server.say(&[&on(you_are("Invite", rest))]);
    assert_eq!(me.shown().await, toast("Tu es l'hôte maintenant."));
    assert_eq!(me.shown().await, status(&members, true, true));
    // Whoever comes in hears it from the new host.
    me.server.say(&[
        r#"{"type":"presence","event":"join","who":"Zoe","members":["Hote","Invite","Zoe"]}"#,
    ]);
    assert_eq!(me.posted().await, r#"{"type":"admin","on":true}"#);
    me.session.set_admin(false);
    while me.posted().await != r#"{"type":"admin","on":false}"# {}
}
