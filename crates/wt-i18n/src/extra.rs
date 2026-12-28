//! Texts the original does not have. Add yours here, by hand; `table.rs` is generated.

use crate::LANGUAGES;

/// French first, it is the key, then the other languages in the order of [`LANGUAGES`]:
/// fr, en, es, pt, zh, hi, ar, bn, ru, id, de, it, tr, pl, cs. Leave `""` for one that is missing: English is shown
/// instead, so always give that one.
pub(crate) static EXTRA: &[[&str; LANGUAGES.len()]] = &[
    // Direct connections: a room that can't be reached.
    [
        "Plus de connexion au salon depuis une minute. On continue d'essayer ; si ça dure, demande une nouvelle invitation à ton ami.",
        "No connection to the room for a minute now. We keep trying; if this goes on, ask your friend for a new invite.",
        "Llevas un minuto sin conexión con la sala. Seguimos intentándolo; si no vuelve, pide otra invitación a tu amigo.",
        "Sem conexão com a sala há um minuto. Continuamos tentando; se demorar, peça um novo convite ao seu amigo.",
        "与房间的连接已中断一分钟。我们会继续尝试；如果一直连不上，请向朋友要一个新邀请。",
        "एक मिनट से रूम से कनेक्शन नहीं है। हम कोशिश जारी रखे हुए हैं; अगर ऐसा ही रहे, तो अपने दोस्त से नया न्योता मांगें।",
        "لا يوجد اتصال بالغرفة منذ دقيقة. نواصل المحاولة؛ إذا استمر ذلك فاطلب من صديقك دعوة جديدة.",
        "এক মিনিট ধরে রুমের সাথে সংযোগ নেই। আমরা চেষ্টা চালিয়ে যাচ্ছি; এমনই চলতে থাকলে বন্ধুর কাছে নতুন আমন্ত্রণ চান।",
        "Уже минуту нет связи с комнатой. Мы продолжаем попытки; если это затянется, попросите у друга новое приглашение.",
        "Sudah satu menit tidak ada koneksi ke ruangan. Kami terus mencoba; kalau tetap begini, minta undangan baru ke temanmu.",
        "Seit einer Minute keine Verbindung zum Raum. Wir versuchen es weiter; wenn das so bleibt, bitte deinen Freund um eine neue Einladung.",
        "Nessuna connessione alla stanza da un minuto. Continuiamo a provare; se dura, chiedi al tuo amico un nuovo invito.",
        "Bir dakikadır odayla bağlantı yok. Denemeye devam ediyoruz; böyle sürerse arkadaşından yeni bir davet iste.",
        "Od minuty nie ma połączenia z pokojem. Próbujemy dalej; jeśli to potrwa, poproś znajomego o nowe zaproszenie.",
        "Už minutu není spojení s místností. Zkoušíme to dál; jestli to potrvá, požádej kamaráda o novou pozvánku.",
    ],
    [
        "Impossible de joindre le salon. Demande une nouvelle invitation à ton ami, puis réessaie.",
        "The room can't be reached. Ask your friend for a new invite, then try again.",
        "No se puede conectar con la sala. Pide otra invitación a tu amigo y vuelve a intentarlo.",
        "Não foi possível conectar à sala. Peça um novo convite ao seu amigo e tente de novo.",
        "无法连接到房间。请向朋友要一个新邀请，然后重试。",
        "रूम तक पहुंचा नहीं जा सका। अपने दोस्त से नया न्योता मांगें, फिर दोबारा कोशिश करें।",
        "تعذّر الوصول إلى الغرفة. اطلب من صديقك دعوة جديدة ثم أعد المحاولة.",
        "রুমে পৌঁছানো যাচ্ছে না। বন্ধুর কাছে নতুন আমন্ত্রণ চান, তারপর আবার চেষ্টা করুন।",
        "Не удаётся подключиться к комнате. Попросите у друга новое приглашение и попробуйте ещё раз.",
        "Ruangan tidak bisa dihubungi. Minta undangan baru ke temanmu, lalu coba lagi.",
        "Der Raum ist nicht erreichbar. Bitte deinen Freund um eine neue Einladung und versuch es noch einmal.",
        "Impossibile raggiungere la stanza. Chiedi al tuo amico un nuovo invito, poi riprova.",
        "Odaya ulaşılamıyor. Arkadaşından yeni bir davet iste, sonra tekrar dene.",
        "Nie można połączyć się z pokojem. Poproś znajomego o nowe zaproszenie, a potem spróbuj ponownie.",
        "K místnosti se nejde připojit. Požádej kamaráda o novou pozvánku a zkus to znovu.",
    ],
];
