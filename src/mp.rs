//! Les messages privés du personnage : lus dans le chat du bot (/botmanager/{bot}/chat, ses 500 dernières lignes)
//! et dans les alarmes d'Asterobot (/alarms : ses règles par défaut se déclenchent à chaque MP et à chaque message
//! d'un modérateur). Les alarmes sont légères : je les lis à chaque tour, et le chat, plus lourd, quand elles
//! annoncent un message ou toutes les 30 s. Le tableau de bord garde son propre historique, enregistré avec ses
//! réglages : le chat d'Asterobot oublie vite (les lignes d'expérience des combats le remplissent).

use chrono::DateTime;
use serde_json::Value;

/// Un message privé, reçu ou envoyé.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Mp {
    pub heure_ms: i64,
    pub de_moi: bool,
    /// L'autre personne : qui a écrit, ou à qui le personnage a répondu.
    pub avec: String,
    pub texte: String,
    /// Écrit par un membre du staff (modérateur).
    pub staff: bool,
    /// Le canal, pour un modérateur qui parle en public plutôt qu'en MP.
    #[serde(default)]
    pub canal: Option<String>,
    /// Parti du tableau de bord, pas encore confirmé par le serveur.
    #[serde(default)]
    pub envoi: bool,
}

/// L'historique gardé : les 300 derniers messages.
const GARDES: usize = 300;
/// Deux lectures du même message (alarme et chat, ou envoi et confirmation) ont moins de 2 minutes d'écart.
const ECART_MEME_MP_MS: i64 = 120_000;

fn ms(v: &Value) -> Option<i64> {
    DateTime::parse_from_rfc3339(v.as_str()?)
        .ok()
        .map(|d| d.timestamp_millis())
}

/// Les MP et messages de modérateurs des alarmes de ce bot, et l'heure de la plus récente.
pub fn lire_alarmes(v: &Value, bot: &str) -> (Vec<Mp>, i64) {
    let mut plus_recente = 0;
    let mps = v["recent"]
        .as_array()
        .map(|l| {
            l.iter()
                .filter_map(|a| {
                    let ev = &a["event"];
                    if !ev["bot"]
                        .as_str()
                        .is_some_and(|b| b.eq_ignore_ascii_case(bot))
                    {
                        return None;
                    }
                    let staff = ev["name"].as_str() == Some("staff");
                    if !staff && ev["name"].as_str() != Some("whisper") {
                        return None;
                    }
                    let heure_ms = ms(&ev["at"])?;
                    plus_recente = plus_recente.max(heure_ms);
                    let f = &ev["fields"];
                    let avec = f["sender"]
                        .as_str()
                        .or(f["who"].as_str())
                        .unwrap_or("")
                        .to_string();
                    let canal = f["channel"]
                        .as_str()
                        .filter(|c| !c.is_empty() && *c != "PRIVATE")
                        .map(String::from);
                    Some(Mp {
                        heure_ms,
                        de_moi: false,
                        avec,
                        texte: f["text"].as_str().unwrap_or("").to_string(),
                        staff,
                        canal,
                        envoi: false,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    (mps, plus_recente)
}

/// Les MP du chat du bot : reçus, envoyés, et ce que dit un modérateur où que ce soit.
pub fn lire_chat(v: &Value) -> Vec<Mp> {
    v["lines"]
        .as_array()
        .map(|l| {
            l.iter()
                .filter_map(|x| {
                    let heure_ms = ms(&x["time"])?;
                    let texte = x["content"].as_str().unwrap_or("").to_string();
                    let staff = x["fromAdmin"].as_bool().unwrap_or(false);
                    let canal = x["channel"].as_str().unwrap_or("");
                    match x["kind"].as_str()? {
                        "whisper" => Some(Mp {
                            heure_ms,
                            de_moi: true,
                            avec: x["targetName"].as_str()?.to_string(),
                            texte,
                            staff: false,
                            canal: None,
                            envoi: false,
                        }),
                        "message" if canal == "PRIVATE" || staff => Some(Mp {
                            heure_ms,
                            de_moi: false,
                            avec: x["senderName"].as_str()?.to_string(),
                            texte,
                            staff,
                            canal: (canal != "PRIVATE").then(|| canal.to_string()),
                            envoi: false,
                        }),
                        _ => None,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Le même message lu deux fois. Le texte d'une alarme peut écrire autrement les objets liés : s'il en contient,
/// l'expéditeur et l'heure suffisent.
fn meme(a: &Mp, b: &Mp) -> bool {
    a.de_moi == b.de_moi
        && a.avec.eq_ignore_ascii_case(&b.avec)
        && (a.heure_ms - b.heure_ms).abs() < ECART_MEME_MP_MS
        && (a.texte == b.texte || a.texte.contains("{chatitem") || b.texte.contains("{chatitem"))
}

/// Ajoute à l'historique les messages qu'il n'a pas encore et rend les nouveaux reçus. Un envoi confirmé par le
/// serveur remplace celui qui attendait.
pub fn fusionner(historique: &mut Vec<Mp>, lus: Vec<Mp>) -> Vec<Mp> {
    let mut nouveaux = Vec::new();
    for m in lus {
        if m.avec.is_empty() {
            continue;
        }
        if let Some(e) = historique.iter_mut().find(|e| meme(e, &m)) {
            if e.envoi && !m.envoi {
                *e = m;
            } else {
                e.staff |= m.staff;
            }
            continue;
        }
        if !m.de_moi {
            nouveaux.push(m.clone());
        }
        let i = historique.partition_point(|e| e.heure_ms <= m.heure_ms);
        historique.insert(i, m);
    }
    let trop = historique.len().saturating_sub(GARDES);
    historique.drain(..trop);
    nouveaux
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn chat_et_alarme_du_meme_mp_ne_comptent_qu_une_fois() {
        let chat = json!({"lines": [
            {"id": 1, "time": "2024-01-02T09:00:00+01:00", "kind": "message", "channel": "PRIVATE", "channelId": 9, "senderName": "ExempleA", "content": "salut"},
            {"id": 2, "time": "2024-01-02T09:00:30+01:00", "kind": "whisper", "channel": "PRIVATE", "channelId": 9, "targetName": "ExempleA", "content": "yo"},
            {"id": 3, "time": "2024-01-02T09:01:00+01:00", "kind": "message", "channel": "GLOBAL", "channelId": 0, "senderName": "ExempleB", "content": "pub"},
            {"id": 4, "time": "2024-01-02T09:02:00+01:00", "kind": "message", "channel": "GLOBAL", "channelId": 0, "senderName": "[Modo]", "content": "contrôle", "fromAdmin": true}
        ]});
        let alarmes = json!({"recent": [
            {"rule": "Messages", "at": "2024-01-02T08:00:01Z", "event": {"name": "whisper", "bot": "exemple", "at": "2024-01-02T08:00:01Z", "fields": {"sender": "ExempleA", "text": "salut"}}},
            {"rule": "Messages", "at": "2024-01-02T08:05:00Z", "event": {"name": "mention", "bot": "exemple", "at": "2024-01-02T08:05:00Z", "fields": {"sender": "ExempleC", "text": "hey"}}}
        ]});
        let mut h = Vec::new();
        let (a, recente) = lire_alarmes(&alarmes, "exemple");
        assert_eq!(a.len(), 1);
        assert!(recente > 0);
        let mut lus = lire_chat(&chat);
        assert_eq!(lus.len(), 3);
        lus.extend(a);
        let nouveaux = fusionner(&mut h, lus);
        assert_eq!(
            h.len(),
            3,
            "le MP d'ExempleA une seule fois, la réponse, le modérateur"
        );
        assert_eq!(nouveaux.len(), 2);
        assert!(h[2].staff && h[2].canal.as_deref() == Some("GLOBAL"));
        // Un envoi en attente est remplacé par sa confirmation.
        let t = h[1].heure_ms + 5_000;
        fusionner(
            &mut h,
            vec![Mp {
                heure_ms: t,
                de_moi: true,
                avec: "exemplea".into(),
                texte: "encore".into(),
                staff: false,
                canal: None,
                envoi: true,
            }],
        );
        assert_eq!(h.len(), 4);
        let conf = Mp {
            envoi: false,
            ..h.iter().find(|m| m.envoi).unwrap().clone()
        };
        assert!(fusionner(&mut h, vec![conf]).is_empty());
        assert_eq!(h.len(), 4);
        assert!(h.iter().all(|m| !m.envoi));
    }

    #[test]
    #[ignore = "affiche une vraie notification Windows"]
    fn notification_windows() {
        crate::notif::mps(&[Mp {
            heure_ms: 0,
            de_moi: false,
            avec: "Test".into(),
            texte: "Test des notifications du tableau de bord : tu peux ignorer ce message.".into(),
            staff: false,
            canal: None,
            envoi: false,
        }]);
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}
