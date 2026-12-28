use wt_i18n::{LANGUAGES, Texts, supported};

const FULL: &str = "Ce salon est plein (20 personnes maximum).";
const TUNNEL: &str = "Accès Internet impossible ({0}). Vérifie ta connexion puis réessaie.";

#[test]
fn a_text_in_each_language() {
    let t = |lang, fr| Texts::new(lang).t(fr);
    assert_eq!(t("fr", FULL), FULL);
    assert_eq!(t("en", FULL), "This room is full (20 people maximum).");
    assert_eq!(t("es", FULL), "Esta sala está llena (máximo 20 personas).");
    assert_eq!(t("cs", "Stremio ne répond pas."), "Stremio neodpovídá.");
    assert_eq!(t("es", "pas dans la table"), "pas dans la table");
}

#[test]
fn an_unknown_language_is_english() {
    for lang in ["", "sv", "FR", "fr-FR"] {
        let texts = Texts::new(lang);
        assert_eq!(texts.lang(), "en");
        assert_eq!(
            texts.t("Stremio ne répond pas."),
            "Stremio is not responding."
        );
        assert!(!supported(lang));
    }
}

#[test]
fn a_choice_wins_over_the_system() {
    assert_eq!(Texts::for_user(Some("bn")).lang(), "bn");
    assert_eq!(Texts::for_user(Some("xx")).lang(), wt_i18n::system_lang());
    assert_eq!(Texts::for_user(None).lang(), wt_i18n::system_lang());
}

#[test]
fn languages_name_themselves() {
    assert_eq!(LANGUAGES[0], ("fr", "Français"));
    assert_eq!(LANGUAGES[6], ("ar", "العربية"));
    for (code, _) in LANGUAGES {
        assert_eq!(Texts::new(code).lang(), code);
        assert_eq!(Texts::new(code).is_right_to_left(), code == "ar");
    }
}

#[test]
fn arguments_are_put_in_once() {
    assert_eq!(
        Texts::new("en").f(TUNNEL, &["{0} {1}"]),
        "Internet access failed ({0} {1}). Check your connection and try again."
    );
}

#[test]
fn formats_as_dotnet() {
    let texts = Texts::new("fr");
    let golden = include_str!("golden/dotnet.tsv");
    let mut seen = 0;
    for line in golden.lines().filter_map(|l| l.strip_prefix("format\t")) {
        let (text, expected) = line.split_once('\t').unwrap();
        // .NET throws on these; a program should not stop over a text, so it is shown as it is.
        let expected = expected.strip_prefix('=').unwrap_or(text);
        assert_eq!(texts.f(text, &["a", "{1}", "c"]), expected, "{text}");
        seen += 1;
    }
    assert!(seen > 20);
}

#[test]
fn the_page_gets_every_text() {
    let page = Texts::new("de").for_page();
    assert!(page.len() >= 341);
    assert!(page.contains(&("Stremio ne répond pas.", "Stremio antwortet nicht.")));
    assert!(page.iter().all(|(_, text)| !text.is_empty()));
}
