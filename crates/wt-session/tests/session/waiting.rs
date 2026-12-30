//! Waiting for each other: who is waited for, when everyone starts again, and from where.

use crate::harness::*;

const PAUSED_AT_5: &str = r##"{"hash":"#/player/a","paused":true,"time":5000,"length":60000}"##;

fn buffer(who: &str, rest: &str) -> String {
    format!(r#"{{"type":"buffer",{rest},"from":"{who}"}}"#)
}

fn open(who: &str, hash: &str) -> String {
    format!(r#"{{"type":"open","private":false,"hash":"{hash}","from":"{who}"}}"#)
}

impl Someone {
    /// "Hote" being us: only our own page says so then.
    fn hears_that(&self, who: &str, loads: &str) {
        if who == "Hote" {
            self.page_says(&format!(r#"{{"type":"buffer",{loads}}}"#));
        } else {
            self.server.say(&[&buffer(who, loads)]);
        }
    }

    /// The room, then our own page, are told to wait for these, "Hote" being us.
    async fn waits_for(&mut self, names: &[&str], progress: &str) {
        let list = names.join("\",\"");
        assert_eq!(
            self.posted().await,
            format!(r#"{{"type":"wait","names":["{list}"],"progress":{{{progress}}}}}"#)
        );
        let mine = names.contains(&"Hote");
        let (list, progress) = (list.replace("Hote", "toi"), progress.replace("Hote", "toi"));
        assert_eq!(
            self.shown().await,
            format!(
                r#"{{"type":"wait","names":["{list}"],"mine":{mine},"progress":{{{progress}}}}}"#
            )
        );
    }

    /// The room, then our own page, start again.
    async fn goes(&mut self, go: &str) {
        assert_eq!(self.shown().await, "?state");
        assert_eq!(self.posted().await, go);
        assert_eq!(self.shown().await, go);
    }
}

// ---- The original's own tests ----

#[tokio::test(start_paused = true)]
async fn resumes_at_the_position_of_the_one_we_waited_for() {
    let mut me = Someone::host_of(&["Hote", "Invite"]).await;
    me.server
        .say(&[&buffer("Invite", r#""on":true,"progress":0"#)]);
    assert_eq!(me.shown().await, "?state");
    me.waits_for(&["Invite"], r#""Invite":0"#).await;
    me.server
        .say(&[&buffer("Invite", r#""on":true,"progress":40"#)]);
    me.waits_for(&["Invite"], r#""Invite":40"#).await;
    me.server
        .say(&[&buffer("Invite", r#""on":false,"time":42000.0"#)]);
    me.goes(r#"{"type":"go","paused":false,"time":42000,"exact":true}"#)
        .await;
    assert!(me.session.state().loading.is_empty());
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn old_versions_without_position_still_resume() {
    let mut me = Someone::host_of(&["Hote", "Invite"]).await;
    me.server.say(&[&buffer("Invite", r#""on":true"#)]);
    assert_eq!(me.shown().await, "?state");
    me.waits_for(&["Invite"], "").await;
    me.server.say(&[&buffer("Invite", r#""on":false"#)]);
    me.goes(r#"{"type":"go","paused":false}"#).await;
    me.nothing_more().await;
}

// ---- One person ----

#[tokio::test(start_paused = true)]
async fn a_paused_room_stays_paused_after_the_wait() {
    for who in ["Invite", "Hote"] {
        let mut me = Someone::host_of(&["Hote", "Invite"]).await;
        *me.page.state.lock().unwrap() = Some(PAUSED_AT_5.to_owned());
        me.hears_that(who, r#""on":true"#);
        assert_eq!(me.shown().await, "?state");
        me.waits_for(&[who], "").await;
        // Paused by the wait or not, what counts is how it was before.
        *me.page.state.lock().unwrap() = Some(PAUSED_AT_5.replace("true", "false"));
        me.hears_that(who, r#""on":false"#);
        me.goes(r##"{"type":"go","paused":true,"time":5000,"hash":"#/player/a"}"##)
            .await;
    }
}

/// Our page is loaded again in the middle of a film. Until Stremio has opened that again the page knows nothing.
#[tokio::test(start_paused = true)]
async fn a_paused_room_stays_paused_when_the_host_s_page_is_loaded_again() {
    let pause = r#"{"type":"pause","time":5000}"#;
    let play = r#"{"type":"play","time":5000}"#;
    let again = r##"{"type":"open","hash":"#/player/a"}"##;
    let asked = r#"{"type":"need-sync","from":"Invite"}"#;
    for (did, paused) in [
        (&[pause][..], true),
        (&[pause, play], false),
        // Somebody chose a film, and that plays.
        (&[pause, again], false),
        // It was paused already when the room began, and only the page knew.
        (&[asked], true),
    ] {
        let mut me = Someone::host_of(&["Hote", "Invite"]).await;
        for msg in did {
            if *msg == asked {
                *me.page.state.lock().unwrap() = Some(PAUSED_AT_5.to_owned());
                me.server.say(&[asked]);
                assert!(me.posted().await.contains(r#""paused":true"#));
                *me.page.state.lock().unwrap() = None;
                continue;
            }
            me.page_says(msg);
            assert_eq!(me.posted().await, *msg);
        }
        me.page_says(r#"{"type":"buffer","on":true}"#);
        while !me.shown().await.contains(r#""toi""#) {}
        *me.page.state.lock().unwrap() = Some(PAUSED_AT_5.replace("true", "false"));
        me.page_says(r#"{"type":"buffer","on":false}"#);
        me.server.say(&[asked]);
        let go = loop {
            let shown = me.shown().await;
            if shown.starts_with(r#"{"type":"go""#) {
                break shown;
            }
        };
        assert!(
            go.contains(&format!(r#""paused":{paused}"#)),
            "{did:?}: {go}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn the_loader_s_position_replaces_the_host_s() {
    let mut me = Someone::host_of(&["Hote", "Invite"]).await;
    *me.page.state.lock().unwrap() = Some(PAUSED_AT_5.replace("true", "false"));
    me.server.say(&[&buffer("Invite", r#""on":true"#)]);
    assert_eq!(me.shown().await, "?state");
    me.waits_for(&["Invite"], "").await;
    me.server
        .say(&[&buffer("Invite", r#""on":false,"time":4200.5"#)]);
    me.goes(r##"{"type":"go","paused":false,"time":4200.5,"hash":"#/player/a","exact":true}"##)
        .await;
}

#[tokio::test(start_paused = true)]
async fn positions_that_make_no_sense_are_ignored() {
    for time in ["null", "-1"] {
        let mut me = Someone::host_of(&["Hote", "Invite"]).await;
        me.server.say(&[&buffer("Invite", r#""on":true"#)]);
        assert_eq!(me.shown().await, "?state");
        me.waits_for(&["Invite"], "").await;
        let off = format!(r#""on":false,"time":{time}"#);
        me.server.say(&[&buffer("Invite", &off)]);
        me.goes(r#"{"type":"go","paused":false}"#).await;
    }
}

#[tokio::test(start_paused = true)]
async fn the_same_progress_is_not_told_twice() {
    let mut me = Someone::host_of(&["Hote", "Invite"]).await;
    let half = buffer("Invite", r#""on":true,"progress":50"#);
    me.server.say(&[&half]);
    assert_eq!(me.shown().await, "?state");
    me.waits_for(&["Invite"], r#""Invite":50"#).await;
    me.server
        .say(&[&half, &buffer("Invite", r#""on":true,"progress":50.9"#)]);
    me.nothing_more().await;
    me.server
        .say(&[&buffer("Invite", r#""on":true,"progress":250"#)]);
    me.waits_for(&["Invite"], r#""Invite":100"#).await;
}

#[tokio::test(start_paused = true)]
async fn the_host_itself_loads() {
    let mut me = Someone::host_of(&["Hote", "Invite"]).await;
    me.page_says(r#"{"type":"buffer","on":true,"progress":10}"#);
    assert_eq!(me.shown().await, "?state");
    // Its own `buffer` is not posted: the wait says it all.
    me.waits_for(&["Hote"], r#""Hote":10"#).await;
    assert_eq!(me.session.state().loading, ["Hote"]);
    me.page_says(r#"{"type":"buffer","on":false,"time":1000}"#);
    me.goes(r#"{"type":"go","paused":false,"time":1000,"exact":true}"#)
        .await;
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn done_loading_without_a_wait_starts_nothing() {
    let mut me = Someone::host_of(&["Hote", "Invite"]).await;
    me.server
        .say(&[&buffer("Invite", r#""on":false,"time":1000"#)]);
    me.nothing_more().await;
    // Nor is that position kept for later.
    me.server.say(&[&buffer("Invite", r#""on":true"#)]);
    assert_eq!(me.shown().await, "?state");
    me.waits_for(&["Invite"], "").await;
    me.server.say(&[&buffer("Invite", r#""on":false"#)]);
    me.goes(r#"{"type":"go","paused":false}"#).await;
}

#[tokio::test(start_paused = true)]
async fn changes_during_a_slow_post_end_in_one_go() {
    let mut me = Someone::host_of(&["Hote", "Invite", "Zoe"]).await;
    me.server.next_posts(&[PostFate::NeverAnswered]);
    me.server.say(&[&buffer("Invite", r#""on":true"#)]);
    assert_eq!(me.shown().await, "?state");
    assert_eq!(
        me.posted().await,
        r#"{"type":"wait","names":["Invite"],"progress":{}}"#
    );
    me.server.say(&[
        &buffer("Zoe", r#""on":true"#),
        &buffer("Zoe", r#""on":false,"time":1"#),
        &buffer("Invite", r#""on":false,"time":2"#),
    ]);
    settle().await;
    let (go, after) = flow(me.server.posted()).await;
    assert_eq!(go, r#"{"type":"go","paused":false,"time":2,"exact":true}"#);
    assert!((10.0..10.5).contains(&after.as_secs_f64()), "{after:?}");
    // Our page heard of the first wait and of the end, nothing in between.
    assert_eq!(
        me.shown().await,
        r#"{"type":"wait","names":["Invite"],"mine":false,"progress":{}}"#
    );
    // The question for the `go`.
    assert_eq!(me.shown().await, "?state");
    assert_eq!(me.shown().await, go);
    // The regular sync was due meanwhile.
    assert_eq!(me.shown().await, "?state");
    me.nothing_more().await;
}

// ---- Several people ----

#[tokio::test(start_paused = true)]
async fn everyone_is_waited_for_and_the_last_position_counts() {
    let mut me = Someone::host_of(&["Hote", "Ana", "Zoe"]).await;
    me.server
        .say(&[&buffer("Zoe", r#""on":true,"progress":20"#)]);
    assert_eq!(me.shown().await, "?state");
    me.waits_for(&["Zoe"], r#""Zoe":20"#).await;
    me.server.say(&[&buffer("Ana", r#""on":true"#)]);
    me.waits_for(&["Ana", "Zoe"], r#""Zoe":20"#).await;
    me.page_says(r#"{"type":"buffer","on":true,"progress":0}"#);
    me.waits_for(&["Ana", "Hote", "Zoe"], r#""Hote":0,"Zoe":20"#)
        .await;
    assert_eq!(me.session.state().loading, ["Ana", "Hote", "Zoe"]);

    me.server
        .say(&[&buffer("Zoe", r#""on":false,"time":9000"#)]);
    me.waits_for(&["Ana", "Hote"], r#""Hote":0"#).await;
    me.page_says(r#"{"type":"buffer","on":false,"time":7000}"#);
    me.waits_for(&["Ana"], "").await;
    // The last one says nothing of a position: the one before counts.
    me.server.say(&[&buffer("Ana", r#""on":false"#)]);
    me.goes(r#"{"type":"go","paused":false,"time":7000,"exact":true}"#)
        .await;

    // The next wait starts from nothing.
    me.server.say(&[&buffer("Ana", r#""on":true"#)]);
    assert_eq!(me.shown().await, "?state");
    me.waits_for(&["Ana"], "").await;
    me.server.say(&[&buffer("Ana", r#""on":false"#)]);
    me.goes(r#"{"type":"go","paused":false}"#).await;
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn leaving_while_loading_frees_the_others() {
    let mut me = Someone::host_of(&["Hote", "Ana", "Zoe"]).await;
    me.server.say(&[
        &buffer("Ana", r#""on":true"#),
        &buffer("Zoe", r#""on":true"#),
    ]);
    assert_eq!(me.shown().await, "?state");
    // Both came before the page answered.
    me.waits_for(&["Ana"], "").await;
    me.waits_for(&["Ana", "Zoe"], "").await;

    me.server
        .say(&[r#"{"type":"presence","event":"leave","who":"Ana","members":["Hote","Zoe"]}"#]);
    assert!(me.shown().await.starts_with(r#"{"type":"status""#));
    assert_eq!(
        me.shown().await,
        r#"{"type":"toast","text":"Ana est parti"}"#
    );
    me.waits_for(&["Zoe"], "").await;

    me.server
        .say(&[r#"{"type":"presence","event":"leave","who":"Zoe","members":["Hote"]}"#]);
    assert!(me.shown().await.starts_with(r#"{"type":"status""#));
    assert_eq!(
        me.shown().await,
        r#"{"type":"toast","text":"Zoe est parti"}"#
    );
    me.goes(r#"{"type":"go","paused":false}"#).await;
    me.nothing_more().await;
}

// ---- Who the host does not wait for ----

#[tokio::test(start_paused = true)]
async fn the_host_stops_waiting_for_someone_and_changes_its_mind() {
    let mut me = Someone::host_of(&["Hote", "Ana", "Zoe"]).await;
    me.server.say(&[&buffer("Zoe", r#""on":true"#)]);
    assert_eq!(me.shown().await, "?state");
    me.waits_for(&["Zoe"], "").await;

    me.session.toggle_dont_wait("Zoe");
    me.goes(r#"{"type":"go","paused":false}"#).await;
    let state = me.session.state();
    assert_eq!(state.not_waited, ["Zoe"]);
    assert_eq!(state.loading, ["Zoe"], "shown as loading all the same");

    // Someone else is still waited for, and only they decide where to start again.
    me.server.say(&[&buffer("Ana", r#""on":true"#)]);
    assert_eq!(me.shown().await, "?state");
    me.waits_for(&["Ana"], "").await;
    me.server.say(&[
        &buffer("Zoe", r#""on":true,"progress":50"#),
        &buffer("Zoe", r#""on":false,"time":99000"#),
        &buffer("Ana", r#""on":false"#),
    ]);
    me.goes(r#"{"type":"go","paused":false}"#).await;

    me.server.say(&[&buffer("Zoe", r#""on":true"#)]);
    me.nothing_more().await;
    me.session.toggle_dont_wait("Zoe");
    assert_eq!(me.shown().await, "?state");
    me.waits_for(&["Zoe"], "").await;
    assert!(me.session.state().not_waited.is_empty());
}

#[tokio::test(start_paused = true)]
async fn neither_the_host_nor_a_guest_can_leave_the_host_out() {
    let mut me = Someone::host_of(&["Hote", "Invite"]).await;
    me.session.toggle_dont_wait("Hote");
    assert!(me.session.state().not_waited.is_empty());

    let mut guest = Someone::guest().await;
    guest.session.toggle_dont_wait("Hote");
    assert!(guest.session.state().not_waited.is_empty());
    me.nothing_more().await;
    guest.nothing_more().await;
}

// ---- Opening a video ----

#[tokio::test(start_paused = true)]
async fn whoever_did_not_open_the_video_is_waited_for_until_ready() {
    let mut me = Someone::host_of(&["Hote", "Ana", "Zoe"]).await;
    let video = "#/player/stream/addon/tt1/tt1:1:1";
    me.page_says(&format!(r#"{{"type":"open","hash":"{video}"}}"#));
    assert_eq!(
        me.posted().await,
        format!(r#"{{"type":"open","hash":"{video}"}}"#)
    );
    assert_eq!(me.shown().await, "?state");
    me.waits_for(&["Ana", "Zoe"], "").await;

    // Ready either way: its page asks where we are, or it says it loaded.
    me.server.say(&[r#"{"type":"need-sync","from":"Ana"}"#]);
    me.waits_for(&["Zoe"], "").await;
    assert_eq!(me.shown().await, "?state");
    me.server
        .say(&[&buffer("Zoe", r#""on":true,"progress":30"#)]);
    me.waits_for(&["Zoe"], r#""Zoe":30"#).await;
    // Still filling its reserve, so still waited for.
    me.server.say(&[r#"{"type":"need-sync","from":"Zoe"}"#]);
    assert_eq!(me.shown().await, "?state");
    me.nothing_more().await;
    me.server.say(&[&buffer("Zoe", r#""on":false,"time":0"#)]);
    me.goes(r#"{"type":"go","paused":false,"time":0,"exact":true}"#)
        .await;
    me.nothing_more().await;
}

/// Whoever hears "paused" from the host behind the `go` pauses again, for five seconds or for good. Whoever hears "playing"
/// behind the `wait` does not wait.
#[tokio::test(start_paused = true)]
async fn the_host_says_paused_from_the_wait_to_the_go_and_not_after_it() {
    // Our page needs 100 ms to hear something. The relay hangs, so the regular messages fall in between as well. Ana asks
    // before our page is asked for the `wait` or the `go`, during that, and before our page has heard of it.
    let moments = [0.0, 0.05, 0.15].into_iter();
    for (asked, who) in moments.flat_map(|asked| [(asked, "Zoe"), (asked, "Hote")]) {
        let mut me = Someone::host_of(&["Hote", "Ana", "Zoe"]).await;
        *me.page.trip.lock().unwrap() = secs(0.1);
        // The wait never pauses it when it is our own video that loads.
        let page_is = |paused: bool| {
            let paused = paused && who != "Hote";
            Some(PAUSED_AT_5.replace("true", &paused.to_string()))
        };
        for (loads, kind, paused) in [
            (r#""on":true"#, "wait", true),
            // Someone pressed play meanwhile: this one pauses our page again.
            (r#""on":true,"progress":30"#, "wait", true),
            (r#""on":false"#, "go", false),
        ] {
            *me.page.state.lock().unwrap() = page_is(!paused);
            me.server.next_posts(&[PostFate::NeverAnswered]);
            let need_sync = r#"{"type":"need-sync","from":"Ana"}"#;
            if asked == 0.0 {
                me.server.say(&[need_sync]);
            }
            me.hears_that(who, loads);
            if asked > 0.0 {
                pass(secs(asked)).await;
                me.server.say(&[need_sync]);
            }
            let told = format!(r#"{{"type":"{kind}""#);
            while !flow(me.shown()).await.0.starts_with(&told) {}
            *me.page.state.lock().unwrap() = page_is(paused);

            pass(secs(11.0)).await;
            let mut said = Vec::new();
            while let Ok(msg) = me.server.posts.try_recv() {
                said.push(msg.body);
            }
            let first = said.iter().position(|msg| msg.starts_with(&told));
            let after = &said[first.unwrap() + 1..];
            let paused = format!(r#""paused":{paused},"#);
            let case = format!("{who}: {kind}, asked at {asked}");
            assert!(after.len() >= 2, "{case}: {said:?}");
            assert!(
                said.iter().any(|msg| msg.contains(r#""force":true"#)),
                "Ana has no answer: {said:?}"
            );
            assert!(
                after.iter().all(|msg| msg.contains(&paused)),
                "{case}: {said:?}"
            );
        }
    }
}

/// Somebody does not want to wait for Zoe any longer: everyone plays, and Ana is not stopped again by what we say next.
#[tokio::test(start_paused = true)]
async fn whoever_presses_play_during_a_wait_starts_everyone() {
    let mut me = Someone::host_of(&["Hote", "Ana", "Zoe"]).await;
    me.server.say(&[&buffer("Zoe", r#""on":true"#)]);
    assert_eq!(me.shown().await, "?state");
    me.waits_for(&["Zoe"], "").await;
    *me.page.state.lock().unwrap() = Some(PAUSED_AT_5.replace("true", "false"));
    let (sync, _) = flow(me.server.posted()).await;
    assert!(sync.contains(r#""paused":false,"#), "{sync}");
    assert!(sync.contains(r#""type":"sync""#), "{sync}");
}

#[tokio::test(start_paused = true)]
async fn guests_open_a_video_before_they_wait_for_it() {
    let mut me = Someone::host_of(&["Hote", "Ana", "Zoe"]).await;
    me.server.say(&[&buffer("Zoe", r#""on":true"#)]);
    assert_eq!(me.shown().await, "?state");
    me.waits_for(&["Zoe"], "").await;
    // Already waiting, so the page's state need not be asked first.
    let next = r##"{"type":"open","hash":"#/player/s/addon/k/2"}"##;
    me.page_says(next);
    assert_eq!(me.posted().await, next);
    me.waits_for(&["Ana", "Zoe"], "").await;
}

#[tokio::test(start_paused = true)]
async fn the_same_video_from_another_source_does_not_start_over() {
    let mut me = Someone::host_of(&["Hote", "Ana", "Zoe"]).await;
    // The first five parts tell the video: "#", player, stream, add-on, kind.
    me.server.say(&[&open("Ana", "#/player/s/addon/k/1")]);
    assert_eq!(me.shown().await, "?state");
    assert_eq!(me.shown().await, open("Ana", "#/player/s/addon/k/1"));
    me.waits_for(&["Hote", "Zoe"], "").await;

    // Zoe picks another source for it: that is Zoe being there, not a new video.
    me.server.say(&[&open("Zoe", "#/player/s/addon/k/2")]);
    let shown = [me.shown().await, me.shown().await];
    assert!(shown.contains(&open("Zoe", "#/player/s/addon/k/2")));
    assert!(
        shown.contains(&r#"{"type":"wait","names":["toi"],"mine":true,"progress":{}}"#.to_owned())
    );
    assert_eq!(
        me.posted().await,
        r#"{"type":"wait","names":["Hote"],"progress":{}}"#
    );

    // Our own page is ready too. It asks for the position as any page does, and nobody answers.
    me.page_says(r#"{"type":"need-sync"}"#);
    assert_eq!(me.shown().await, "?state");
    let posted = [me.posted().await, me.posted().await];
    assert!(posted.contains(&r#"{"type":"need-sync"}"#.to_owned()));
    let go = r#"{"type":"go","paused":false}"#;
    assert!(posted.contains(&go.to_owned()));
    assert_eq!(me.shown().await, go);
    me.nothing_more().await;
}

#[tokio::test(start_paused = true)]
async fn leaving_the_player_is_no_video() {
    let mut me = Someone::host_of(&["Hote", "Ana"]).await;
    me.page_says(r##"{"type":"open","hash":"#/detail/series/tt1"}"##);
    assert_eq!(
        me.posted().await,
        r##"{"type":"open","hash":"#/detail/series/tt1"}"##
    );
    me.server.say(&[&open("Ana", "#/")]);
    assert_eq!(me.shown().await, open("Ana", "#/"));
    me.nothing_more().await;
    assert!(me.session.state().loading.is_empty());
}

// ---- A guest ----

#[tokio::test(start_paused = true)]
async fn a_guest_says_when_it_loads_and_never_tells_the_room_to_wait() {
    let mut me = Someone::guest().await;
    for msg in [
        r#"{"type":"buffer","on":true,"progress":12}"#,
        r#"{"type":"buffer","on":false,"time":3000}"#,
    ] {
        me.page_says(msg);
        assert_eq!(me.posted().await, msg);
    }
    // Others' loading only feeds the window.
    me.server.say(&[&buffer("Hote", r#""on":true"#)]);
    me.nothing_more().await;
    assert_eq!(me.session.state().loading, ["Hote"]);
}

#[tokio::test(start_paused = true)]
async fn a_guest_s_page_waits_and_goes_with_the_room() {
    let mut me = Someone::guest().await;
    me.server.say(&[
        r#"{"type":"wait","names":["Invite","Zoe"],"progress":{"Invite":12.7,"Zoe":null},"from":"Hote"}"#,
        r#"{"type":"wait","names":["Zoe"],"from":"Hote"}"#,
        r##"{"type":"go","paused":false,"time":42000,"hash":"#/player/a","exact":true,"from":"Hote"}"##,
    ]);
    assert_eq!(
        me.shown().await,
        r#"{"type":"wait","names":["toi","Zoe"],"mine":true,"progress":{"toi":12}}"#
    );
    assert_eq!(
        me.shown().await,
        r#"{"type":"wait","names":["Zoe"],"mine":false,"progress":{}}"#
    );
    let go = now(me.log.recv()).await.unwrap();
    assert!(go.contains("receivedAt"));
    assert_eq!(
        without_received_at(&go),
        r##"{"type":"go","paused":false,"time":42000,"hash":"#/player/a","exact":true,"from":"Hote"}"##
    );
    me.nothing_more().await;
}
