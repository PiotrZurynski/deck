//! Powiadomienia z innych aplikacji (Discord, Messenger; rozpoznawane też WhatsApp i Telegram) przez bazę
//! powiadomień Windows: %LOCALAPPDATA%\Microsoft\Windows\Notifications\wpndatabase.db (SQLite, tylko do odczytu, co 2 s).
//! Oficjalne API (UserNotificationListener) wymaga aplikacji z tożsamością pakietu (MSIX), więc tu go nie ma.
//! Uwagi: w bazie są tylko powiadomienia leżące w centrum powiadomień (aplikacja musi mieć je włączone w Windows);
//! na telefon idą wyłącznie powiadomienia aplikacji włączonych w oknie Deck (zakładka Widżety).
use crate::status::say;
use rusqlite::{Connection, OpenFlags};
use tokio::sync::broadcast;

/// Czy nadawca to przeglądarka: dokładne człony identyfikatora (np. "Chrome", "MSEdge", "Firefox-308046B0…"),
/// a nie dowolny fragment tekstu ("arc" czy "edge" pasowały do przypadkowych aplikacji).
fn is_browser(app_id: &str) -> bool {
    const TOKENS: [&str; 10] = ["chrome", "msedge", "firefox", "firefoxtoast", "brave", "bravesoftware", "opera", "operasoftware", "vivaldi", "chromium"];
    let a = app_id.to_lowercase();
    a.starts_with("thebrowsercompany.arc") || a.split(|c: char| !c.is_ascii_alphanumeric()).any(|t| TOKENS.contains(&t))
}

/// Podpis źródła toastu z przeglądarki (`<text placement="attribution">messenger.com</text>`).
fn attribution(xml: &str) -> Option<String> {
    let mut rest = xml;
    while let Some(i) = rest.find("<text") {
        let after = &rest[i + 5..];
        let gt = after.find('>')?;
        let attrs = &after[..gt];
        if attrs.contains("placement=\"attribution\"") || attrs.contains("placement='attribution'") {
            let body = &after[gt + 1..];
            return body.find("</text>").map(|e| unescape(body[..e].trim()).to_lowercase());
        }
        rest = &after[gt + 1..];
    }
    None
}

/// Rozpoznaje aplikację po identyfikatorze nadawcy powiadomienia (AUMID / PrimaryId),
/// a dla przeglądarek (messenger.com, web.whatsapp.com… z włączonymi powiadomieniami) po podpisie źródła toastu
/// (nie po całej treści: wiadomość zawierająca „discord.com” nie może udawać innej aplikacji).
fn classify(app_id: &str, xml: &str) -> Option<&'static str> {
    if is_browser(app_id) {
        let x = attribution(xml)?;
        // podpis to sam adres ("messenger.com") albo zdanie z adresem na końcu (Firefox: "via discord.com")
        let site = |d: &str| {
            x.split_whitespace()
                .any(|t| t == d || t.ends_with(&format!(".{d}")) || t.starts_with(&format!("{d}/")) || t.contains(&format!(".{d}/")))
        };
        return if site("messenger.com") || site("facebook.com") {
            Some("messenger")
        } else if site("whatsapp.com") {
            Some("whatsapp")
        } else if site("telegram.org") {
            Some("telegram")
        } else if site("discord.com") {
            Some("discord")
        } else {
            None
        };
    }
    let a = app_id.to_lowercase();
    if a.contains("discord") {
        Some("discord")
    } else if a.contains("messenger") || a.contains("facebook") {
        Some("messenger")
    } else if a.contains("whatsapp") {
        Some("whatsapp")
    } else if a.contains("telegram") {
        Some("telegram")
    } else {
        None
    }
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&#39;", "'").replace("&amp;", "&")
}

/// Teksty z XML-a toastu (`<text>…</text>`): pierwszy to zwykle nadawca/tytuł, reszta to treść.
fn texts(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(i) = rest.find("<text") {
        let after = &rest[i + 5..];
        let Some(gt) = after.find('>') else { break };
        // pusty <text/> i podpis źródła (placement="attribution", np. "messenger.com") pomijamy
        if after[..gt].ends_with('/') || after[..gt].contains("attribution") {
            if let Some(end) = after.find("</text>").filter(|_| !after[..gt].ends_with('/')) {
                rest = &after[end + 7..];
                continue;
            }
            rest = &after[gt + 1..];
            continue;
        }
        let body = &after[gt + 1..];
        let Some(end) = body.find("</text>") else { break };
        let t = unescape(body[..end].trim());
        if !t.is_empty() {
            out.push(t);
        }
        rest = &body[end + 7..];
    }
    out
}

fn db_path() -> Option<String> {
    let base = std::env::var("LOCALAPPDATA").ok()?;
    let p = std::path::Path::new(&base).join("Microsoft").join("Windows").join("Notifications").join("wpndatabase.db");
    // ścieżka idzie do URI SQLite: znaki specjalne URI muszą być zakodowane
    p.exists().then(|| p.to_string_lossy().replace('\\', "/").replace('%', "%25").replace('?', "%3f").replace('#', "%23"))
}

/// Połączenie tylko do odczytu, otwierane na jedno sprawdzenie (stale otwarty plik mógłby przeszkadzać Windows
/// przy czyszczeniu/odtwarzaniu bazy).
fn open(path: &str) -> rusqlite::Result<Connection> {
    Connection::open_with_flags(
        format!("file:{path}?mode=ro"),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
}

/// Nowe toasty (Id > `after`): (Id, PrimaryId aplikacji, XML).
fn read_new(con: &Connection, after: i64) -> rusqlite::Result<Vec<(i64, String, String)>> {
    let mut st = con.prepare(
        "SELECT n.Id, COALESCE(h.PrimaryId, ''), n.Payload FROM Notification n \
         LEFT JOIN NotificationHandler h ON n.HandlerId = h.RecordId \
         WHERE n.Type = 'toast' AND n.Id > ?1 ORDER BY n.Id LIMIT 50",
    )?;
    let rows = st.query_map([after], |r| {
        let payload: Vec<u8> = r.get::<_, Option<Vec<u8>>>(2)?.unwrap_or_default();
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, String::from_utf8_lossy(&payload).into_owned()))
    })?;
    rows.collect()
}

fn max_id(con: &Connection) -> rusqlite::Result<i64> {
    con.query_row("SELECT COALESCE(MAX(Id), 0) FROM Notification", [], |r| r.get(0))
}

/// Czy powiadomienia tej aplikacji mają iść na telefon (włączone w oknie Deck).
fn wanted(app: &str) -> bool {
    let w = crate::settings::get().widgets;
    if app == "discord" { w.discord } else { w.apps.iter().any(|a| a == app) }
}

/// Czy powiadomienia Windows są wyłączone globalnie (Ustawienia → System → Powiadomienia).
fn toasts_disabled() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let mut v: u32 = 1;
    let mut n = 4u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows::core::w!(r"Software\Microsoft\Windows\CurrentVersion\PushNotifications"),
            windows::core::w!("ToastEnabled"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as *mut _),
            Some(&mut n),
        )
    };
    r.is_ok() && v == 0
}

pub fn spawn(tx: broadcast::Sender<String>) {
    std::thread::spawn(move || {
        // bazy może jeszcze nie być (np. świeży profil): sprawdzamy co 30 s
        let path = loop {
            if let Some(p) = db_path() {
                break p;
            }
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| say("Windows notifications: wpndatabase.db not found (checking every 30 s)"));
            std::thread::sleep(std::time::Duration::from_secs(30));
        };
        // stare powiadomienia pomijamy: liczy się tylko to, co przyjdzie od uruchomienia
        let mut last = open(&path).and_then(|c| max_id(&c)).unwrap_or(0);
        let mut last_err = String::new();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let off = toasts_disabled();
            if crate::status::ST.toasts_off.swap(off, std::sync::atomic::Ordering::Relaxed) != off && off {
                say("Windows notifications are turned off: Discord/Messenger/WhatsApp will not show on the phone");
            }
            // jedno połączenie na sprawdzenie (wcześniej drugie, osobne do MAX(Id))
            let con = open(&path);
            match con.as_ref().map_err(|e| e.to_string()).and_then(|c| read_new(c, last).map_err(|e| e.to_string())) {
                Ok(rows) => {
                    if rows.is_empty() {
                        // baza wyczyszczona/odtworzona przez Windows: numeracja zaczyna się od nowa
                        if let Some(m) = con.as_ref().ok().and_then(|c| max_id(c).ok()) {
                            if m < last {
                                last = m;
                            }
                        }
                    }
                    for (id, app_id, xml) in rows {
                        last = last.max(id);
                        let Some(app) = classify(&app_id, &xml) else { continue };
                        if !wanted(app) {
                            say(&format!("notification {app}: skipped (tile turned off in the window)"));
                            continue;
                        }
                        say(&format!("notification {app} → phone")); // bez treści
                        let t = texts(&xml);
                        let from = t.first().cloned().unwrap_or_default();
                        let msg: String = t.iter().skip(1).cloned().collect::<Vec<_>>().join(" ").chars().take(200).collect();
                        let json = serde_json::json!({ "app": app, "from": from, "msg": msg });
                        let _ = tx.send(json.to_string());
                    }
                }
                Err(e) => {
                    if e != last_err {
                        say(&format!("Windows notifications: cannot read the database: {e}"));
                        last_err = e;
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_toast_texts() {
        let xml = r#"<toast><visual><binding template="ToastGeneric"><text>Ania</text><text hint-maxLines="2">Hej &amp; co tam?</text><text/></binding></visual></toast>"#;
        assert_eq!(texts(xml), vec!["Ania".to_string(), "Hej & co tam?".to_string()]);
        assert_eq!(classify("com.squirrel.Discord.Discord", ""), Some("discord"));
        assert_eq!(classify("5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App", ""), Some("whatsapp"));
        assert_eq!(classify("Microsoft.Windows.Explorer", ""), None);
        // Messenger w przeglądarce
        let web = r#"<toast><visual><binding template="ToastGeneric"><text>Ania</text><text>Hej</text><text placement="attribution">messenger.com</text></binding></visual></toast>"#;
        assert_eq!(classify("Chrome", web), Some("messenger"));
        assert_eq!(classify("MSEdge", "<text>x</text>"), None);
        assert_eq!(texts(web), vec!["Ania".to_string(), "Hej".to_string()]);
        // adres w treści wiadomości (nie w podpisie źródła) nie zmienia aplikacji
        let fake = r#"<toast><visual><binding template="ToastGeneric"><text>Ktoś</text><text>zobacz discord.com</text><text placement="attribution">example.com</text></binding></visual></toast>"#;
        assert_eq!(classify("Chrome", fake), None);
        let via = r#"<toast><visual><binding><text>X</text><text placement="attribution">via discord.com</text></binding></visual></toast>"#;
        assert_eq!(classify("Mozilla.Firefox-308046B0AF4A39CB", via), Some("discord"));
        let evil = r#"<toast><visual><binding><text>X</text><text placement="attribution">via notdiscord.com</text></binding></visual></toast>"#;
        assert_eq!(classify("Chrome", evil), None);
        assert_eq!(classify("Mozilla.Firefox-308046B0AF4A39CB", web), Some("messenger"));
        // "arc"/"edge" w nazwie innej aplikacji to nie przeglądarka
        assert!(!is_browser("Contoso.SearchArchive"));
        assert!(!is_browser("KnowledgeEdge.App"));
        assert!(is_browser("TheBrowserCompany.Arc_ttt1ap7aakyb4!Arc"));
    }
}
