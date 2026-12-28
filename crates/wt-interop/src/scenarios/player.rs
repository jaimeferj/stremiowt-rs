//! Playing, pausing and seeking together.

use super::{FILM, scenarios};

scenarios! {
    /// The host opens a film: everyone's Stremio opens it, waits for the last one, and all play on together.
    async fn host_opens_a_film(room) {
        let [ana, bea] = room.gather(["Ana", "Bea"]).await?;
        room.step("Ana opens a film");
        ana.page.go(FILM);
        let open = format!(r#""type":"open","private":false,"hash":"{FILM}""#);
        ana.posts(&format!("{{{open}}}")).await?;
        bea.hears(&format!(r#"{{{open},"from":"Ana"}}"#)).await?;
        bea.sees(&format!(r#"{{{open},"from":"Ana","receivedAt":*}}"#)).await?;
        room.wait(6000).await;
        Ok(())
    }
}
