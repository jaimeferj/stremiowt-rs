//! Texts the original does not have. Add yours here, by hand; `table.rs` is generated.

use crate::LANGUAGES;

/// French first, it is the key, then the other languages in the order of [`LANGUAGES`]:
/// fr, en, es, pt, zh, hi, ar, bn, ru, id, de, it, tr, pl, cs. Leave `""` for one that is missing: English is shown
/// instead, so always give that one.
pub(crate) static EXTRA: &[[&str; LANGUAGES.len()]] = &[
    // The errors of wt-stremio.
    [
        "Flatpak n'est pas installé : stremiowt-rs utilise l'appli Stremio de Flathub.",
        "Flatpak is not installed: stremiowt-rs uses the Stremio app from Flathub.",
        "Flatpak no está instalado: stremiowt-rs usa la app de Stremio de Flathub.",
        "O Flatpak não está instalado: o stremiowt-rs usa a app Stremio do Flathub.",
        "未安装 Flatpak：stremiowt-rs 使用 Flathub 上的 Stremio 应用。",
        "Flatpak इंस्टॉल नहीं है: stremiowt-rs Flathub वाले Stremio ऐप का उपयोग करता है।",
        "Flatpak غير مثبّت: يستخدم stremiowt-rs تطبيق Stremio من Flathub.",
        "Flatpak ইনস্টল করা নেই: stremiowt-rs Flathub-এর Stremio অ্যাপ ব্যবহার করে।",
        "Flatpak не установлен: stremiowt-rs использует приложение Stremio с Flathub.",
        "Flatpak belum terpasang: stremiowt-rs memakai aplikasi Stremio dari Flathub.",
        "Flatpak ist nicht installiert: stremiowt-rs benutzt die Stremio-App von Flathub.",
        "Flatpak non è installato: stremiowt-rs usa l'app Stremio di Flathub.",
        "Flatpak yüklü değil: stremiowt-rs, Flathub'daki Stremio uygulamasını kullanır.",
        "Flatpak nie jest zainstalowany: stremiowt-rs używa aplikacji Stremio z Flathuba.",
        "Flatpak není nainstalovaný: stremiowt-rs používá aplikaci Stremio z Flathubu.",
    ],
    [
        "L'appli Stremio de Flathub n'est pas installée. Pour l'installer : flatpak install flathub com.stremio.Stremio",
        "The Stremio app from Flathub is not installed. To install it: flatpak install flathub com.stremio.Stremio",
        "La app de Stremio de Flathub no está instalada. Para instalarla: flatpak install flathub com.stremio.Stremio",
        "A app Stremio do Flathub não está instalada. Para a instalar: flatpak install flathub com.stremio.Stremio",
        "未安装 Flathub 上的 Stremio 应用。安装命令：flatpak install flathub com.stremio.Stremio",
        "Flathub वाला Stremio ऐप इंस्टॉल नहीं है। इंस्टॉल करने के लिए: flatpak install flathub com.stremio.Stremio",
        "تطبيق Stremio من Flathub غير مثبّت. لتثبيته: flatpak install flathub com.stremio.Stremio",
        "Flathub-এর Stremio অ্যাপ ইনস্টল করা নেই। ইনস্টল করতে: flatpak install flathub com.stremio.Stremio",
        "Приложение Stremio с Flathub не установлено. Чтобы установить: flatpak install flathub com.stremio.Stremio",
        "Aplikasi Stremio dari Flathub belum terpasang. Untuk memasangnya: flatpak install flathub com.stremio.Stremio",
        "Die Stremio-App von Flathub ist nicht installiert. So installierst du sie: flatpak install flathub com.stremio.Stremio",
        "L'app Stremio di Flathub non è installata. Per installarla: flatpak install flathub com.stremio.Stremio",
        "Flathub'daki Stremio uygulaması yüklü değil. Yüklemek için: flatpak install flathub com.stremio.Stremio",
        "Aplikacja Stremio z Flathuba nie jest zainstalowana. Aby ją zainstalować: flatpak install flathub com.stremio.Stremio",
        "Aplikace Stremio z Flathubu není nainstalovaná. Nainstaluješ ji takto: flatpak install flathub com.stremio.Stremio",
    ],
    [
        "Stremio n'a pas pu démarrer.",
        "Stremio could not start.",
        "Stremio no ha podido arrancar.",
        "Não foi possível iniciar o Stremio.",
        "Stremio 无法启动。",
        "Stremio शुरू नहीं हो सका।",
        "تعذّر تشغيل Stremio.",
        "Stremio চালু করা যায়নি।",
        "Не удалось запустить Stremio.",
        "Stremio tidak bisa dimulai.",
        "Stremio konnte nicht gestartet werden.",
        "Impossibile avviare Stremio.",
        "Stremio başlatılamadı.",
        "Nie udało się uruchomić Stremio.",
        "Stremio se nepodařilo spustit.",
    ],
];
