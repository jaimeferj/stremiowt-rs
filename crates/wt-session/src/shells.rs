//! Which Stremio everyone uses: `4`, `5` or `web`. Stremio 4 describes a torrent link differently, so between it
//! and the others a video opens on its episode's page, where one picks a source. We say so once per person.

use wt_protocol::{Value, room};

use crate::core::Core;

fn label(shell: &str) -> String {
    if shell == "web" {
        "Stremio Web".to_owned()
    } else {
        format!("Stremio {shell}")
    }
}

impl Core {
    pub async fn read_my_shell(&self) {
        let shell = self.eval("window.__wt ? String(window.__wt.shell) : null".to_owned());
        if let Ok(Ok(Value::Str(shell))) = shell.await {
            self.state().my_shell = Some(shell);
        }
    }

    pub fn announce_shell(&self) {
        let shell = self.state().my_shell.clone();
        if let Some(shell) = shell {
            self.post(&room::info(&shell));
        }
    }

    pub fn on_shell_info(&self, who: Option<&str>, shell: Option<&str>) {
        let (Some(who), Some(shell @ ("4" | "5" | "web"))) = (who, shell) else {
            return;
        };
        if who == self.name {
            return;
        }
        let differs = {
            let mut st = self.state();
            st.shells.insert(who.to_owned(), shell.to_owned());
            let mine = st.my_shell.clone();
            mine.filter(|mine| (mine == "4") != (shell == "4"))
                .filter(|_| st.shell_warned.insert(who.to_owned()))
        };
        self.changed();
        if let Some(mine) = differs {
            self.notice(self.texts.f(
                "{0} utilise {1} et toi {2} : avec un torrent, l'un de vous arrivera sur la page de l'épisode et choisira sa source (un clic). Avec Real-Debrid, rien ne change. Pour tout ouvrir directement, prenez la même version de Stremio.",
                &[who, &label(shell), &label(&mine)],
            ));
        }
    }

    pub fn forget_shell(&self, who: &str) {
        let mut st = self.state();
        st.shells.remove(who);
        st.shell_warned.remove(who);
    }
}
