//! Les scans de l'HDV du script scan-hdv, écrits dans des fichiers sur le PC.
//!
//! Le script garde chaque scan dans la mémoire du bot (clé « scan-hdv/scans ») en bref : les prix des ressources
//! en vente, et la liste de celles qui ne le sont pas. Une fois un scan fini, je le complète avec les données du
//! jeu (nom, niveau, monstres qui la lâchent) et je l'écris dans Documents\Scans HDV, un fichier par scan, daté.
//! La mémoire d'Asterobot se vide quand il redémarre : le fichier, lui, reste.

use crate::donnees::Reglages;
use chrono::{DateTime, Local};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

const CLE: &str = "scan-hdv/scans";

/// Ce qui a déjà été écrit, pour ne pas refaire un fichier à chaque lecture.
#[derive(Default)]
pub struct Export {
    faits: HashSet<String>,
}

/// Le dossier des scans : Documents\Scans HDV.
pub fn dossier() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|d| PathBuf::from(d).join("Documents").join("Scans HDV"))
}

fn lire(agent: &ureq::Agent, url: &str) -> Option<Value> {
    agent.get(url).call().ok()?.into_json().ok()
}

/// Écrit les scans finis qui n'ont pas encore de fichier. Rend les fichiers écrits.
pub fn exporter(agent: &ureq::Agent, r: &Reglages, etat: &mut Export) -> Vec<PathBuf> {
    let api = format!("{}/api", r.url.trim().trim_end_matches('/'));
    let nom = r.segment();
    let Some(memoire) = lire(agent, &format!("{api}/botmanager/{nom}/memory")) else {
        return Vec::new();
    };
    let Some(entrees) = memoire["entries"].as_array() else {
        return Vec::new();
    };
    let valeur = |cle: &str| {
        entrees
            .iter()
            .find(|e| e["key"].as_str() == Some(cle))
            .map(|e| &e["value"])
    };
    let Some(scans) = valeur(CLE).and_then(Value::as_array) else {
        return Vec::new();
    };
    // Le scan est en morceaux (« scan-hdv/part/<i> », la mémoire refuse plus de 64 Ko par clé) : je les recolle.
    let scans: Vec<Value> = scans
        .iter()
        .map(|s| {
            let mut s = s.clone();
            let parts = s["parts"].as_u64().unwrap_or(0);
            if s["prix"].is_null() {
                s["prix"] = json!({});
            }
            if s["non"].is_null() {
                s["non"] = json!([]);
            }
            for i in 0..parts {
                let Some(m) = valeur(&format!("scan-hdv/part/{i}")) else {
                    continue;
                };
                if m["date"] != s["date"] {
                    continue;
                }
                if let (Some(p), Some(dest)) = (m["prix"].as_object(), s["prix"].as_object_mut()) {
                    dest.extend(p.clone());
                }
                if let (Some(n), Some(dest)) = (m["non"].as_array(), s["non"].as_array_mut()) {
                    dest.extend(n.iter().cloned());
                }
            }
            s
        })
        .collect();
    let Some(dossier) = dossier() else {
        return Vec::new();
    };
    let mut ecrits = Vec::new();
    for scan in scans.iter().filter(|s| s["fini"].as_bool() == Some(true)) {
        let Some(date) = scan["date"].as_str() else {
            continue;
        };
        if etat.faits.contains(date) {
            continue;
        }
        let Ok(quand) = DateTime::parse_from_rfc3339(date) else {
            continue;
        };
        let quand = quand.with_timezone(&Local);
        let suffixe = if scan["interrompu"].as_bool() == Some(true) {
            "_interrompu"
        } else {
            ""
        };
        let fichier = dossier.join(format!(
            "scan-hdv_{}{suffixe}.csv",
            quand.format("%Y-%m-%d_%Hh%M")
        ));
        if fichier.exists() {
            etat.faits.insert(date.to_string());
            continue;
        }
        // Les données du jeu : la version du bot.
        let version = lire(agent, &format!("{api}/botmanager")).and_then(|b| {
            b.as_array()?
                .iter()
                .find(|x| x["name"].as_str() == Some(r.bot.trim()))?["gameVersion"]
                .as_str()
                .map(String::from)
        });
        let Some(version) = version else { continue };
        let Some(infos) = infos(agent, &api, &version, scan) else {
            continue;
        };
        let texte = csv(scan, &infos, &quand.format("%d/%m/%Y %H:%M").to_string());
        if std::fs::create_dir_all(&dossier).is_ok() && std::fs::write(&fichier, texte).is_ok() {
            etat.faits.insert(date.to_string());
            ecrits.push(fichier);
        }
    }
    ecrits
}

/// Ce que les données du jeu disent d'une ressource.
struct Info {
    nom: String,
    niveau: i64,
    monstres: i64,
    niveau_min: Option<i64>,
    taux: Option<f64>,
    lachee_par: String,
}

const SQL: &str = "
WITH niv AS (SELECT monster_id mid, MIN(level) niv FROM monsters__grades GROUP BY monster_id),
dm AS MATERIALIZED (
  SELECT d.object_id gid, d.monster_id mid, MAX(d.percent_drop_for_grade1) taux, niv.niv niv, n.name nom
  FROM monsters__drops d
  LEFT JOIN niv ON niv.mid = d.monster_id
  LEFT JOIN _names n ON n.record_table = 'monsters' AND n.record_id = d.monster_id AND n.language = 'fr'
  WHERE d.object_id IN (SELECT value FROM json_each(?))
  GROUP BY d.object_id, d.monster_id),
classe AS (SELECT gid, nom, niv, ROW_NUMBER() OVER (PARTITION BY gid ORDER BY niv) r FROM dm)
SELECT i.id, n.name, i.level, a.nb, a.niv_min, a.taux_max,
  (SELECT group_concat(nom || ' (' || niv || ')', ', ') FROM classe c WHERE c.gid = i.id AND c.r <= 3) monstres
FROM (SELECT gid, COUNT(*) nb, MIN(niv) niv_min, MAX(taux) taux_max FROM dm GROUP BY gid) a
JOIN items i ON i.id = a.gid
LEFT JOIN _names n ON n.record_table = 'items' AND n.record_id = i.id AND n.language = 'fr'";

fn infos(
    agent: &ureq::Agent,
    api: &str,
    version: &str,
    scan: &Value,
) -> Option<HashMap<i64, Info>> {
    let mut gids: Vec<i64> = scan["prix"]
        .as_object()?
        .keys()
        .filter_map(|k| k.parse().ok())
        .collect();
    gids.extend(scan["non"].as_array()?.iter().filter_map(Value::as_i64));
    let rep: Value = agent
        .post(&format!(
            "{api}/gamedata/dofus/dofus3/windows/{version}/query"
        ))
        .send_json(
            json!({ "sql": SQL, "params": [serde_json::to_string(&gids).ok()?], "limit": 5000 }),
        )
        .ok()?
        .into_json()
        .ok()?;
    Some(
        rep["rows"]
            .as_array()?
            .iter()
            .filter_map(|r| {
                Some((
                    r[0].as_i64()?,
                    Info {
                        nom: r[1].as_str().unwrap_or("").to_string(),
                        niveau: r[2].as_i64().unwrap_or(0),
                        monstres: r[3].as_i64().unwrap_or(0),
                        niveau_min: r[4].as_i64(),
                        taux: r[5].as_f64(),
                        lachee_par: r[6].as_str().unwrap_or("").to_string(),
                    },
                ))
            })
            .collect(),
    )
}

/// Un champ CSV : entre guillemets s'il contient le séparateur, un guillemet ou un retour à la ligne.
fn champ(s: &str) -> String {
    if s.contains([';', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Le fichier : une ligne par ressource, les plus chères à l'unité d'abord, celles qui ne sont pas en vente à la
/// fin. Séparateur « ; » et virgule décimale, pour qu'Excel en français l'ouvre tel quel.
fn csv(scan: &Value, infos: &HashMap<i64, Info>, date: &str) -> String {
    let tailles: Vec<i64> = scan["tailles"]
        .as_array()
        .map(|t| t.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_else(|| vec![1, 10, 100, 1000]);
    struct Ligne<'a> {
        gid: i64,
        prix: Vec<i64>,
        unite: Option<f64>,
        info: Option<&'a Info>,
    }
    let mut lignes: Vec<Ligne> = Vec::new();
    if let Some(p) = scan["prix"].as_object() {
        for (k, v) in p {
            let Ok(gid) = k.parse() else { continue };
            let prix: Vec<i64> = v
                .as_array()
                .map(|a| a.iter().map(|x| x.as_i64().unwrap_or(0)).collect())
                .unwrap_or_default();
            let unite = prix
                .iter()
                .zip(&tailles)
                .filter(|(p, _)| **p > 0)
                .map(|(p, t)| *p as f64 / *t as f64)
                .fold(None, |m: Option<f64>, u| Some(m.map_or(u, |m| m.min(u))));
            lignes.push(Ligne {
                gid,
                prix,
                unite,
                info: infos.get(&gid),
            });
        }
    }
    for gid in scan["non"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
    {
        lignes.push(Ligne {
            gid,
            prix: Vec::new(),
            unite: None,
            info: infos.get(&gid),
        });
    }
    lignes.sort_by(|a, b| b.unite.unwrap_or(-1.0).total_cmp(&a.unite.unwrap_or(-1.0)));

    let decimal = |x: f64| format!("{x:.2}").replace('.', ",");
    let mut s = String::from("\u{feff}");
    let mut entete = vec![
        "Date du scan".to_string(),
        "Ressource".into(),
        "Niveau".into(),
        "En vente".into(),
    ];
    entete.extend(tailles.iter().map(|t| format!("Lot de {t}")));
    entete.extend(
        [
            "Prix à l'unité le plus bas",
            "Monstres qui la lâchent",
            "Niveau du plus faible",
            "Meilleur taux (%)",
            "Lâchée par",
            "gid",
        ]
        .map(String::from),
    );
    s.push_str(&entete.join(";"));
    s.push_str("\r\n");
    for l in &lignes {
        let mut c = vec![
            date.to_string(),
            champ(l.info.map_or("", |i| i.nom.as_str())),
            l.info.map_or(String::new(), |i| i.niveau.to_string()),
            if l.unite.is_some() { "oui" } else { "non" }.to_string(),
        ];
        c.extend((0..tailles.len()).map(|k| {
            l.prix
                .get(k)
                .filter(|p| **p > 0)
                .map_or(String::new(), |p| p.to_string())
        }));
        c.push(l.unite.map_or(String::new(), decimal));
        c.push(l.info.map_or(String::new(), |i| i.monstres.to_string()));
        c.push(
            l.info
                .and_then(|i| i.niveau_min)
                .map_or(String::new(), |n| n.to_string()),
        );
        c.push(l.info.and_then(|i| i.taux).map_or(String::new(), decimal));
        c.push(champ(l.info.map_or("", |i| i.lachee_par.as_str())));
        c.push(l.gid.to_string());
        s.push_str(&c.join(";"));
        s.push_str("\r\n");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_trie_par_prix_a_l_unite() {
        let scan = json!({ "date": "2024-01-03T10:00:00Z", "tailles": [1, 10, 100, 1000], "fini": true,
            "prix": { "287": [50, 300, 0, 0], "289": [0, 0, 900, 0] }, "non": [276] });
        let mut infos = HashMap::new();
        infos.insert(
            287,
            Info {
                nom: "Graine de Sésame".into(),
                niveau: 1,
                monstres: 12,
                niveau_min: Some(11),
                taux: Some(18.0),
                lachee_par: "Piou Rouge (11); x".into(),
            },
        );
        let t = csv(&scan, &infos, "03/01/2024 11:00");
        let l: Vec<&str> = t.lines().collect();
        assert!(l[0].starts_with("\u{feff}Date du scan;Ressource"));
        assert!(
            l[1].contains(
                ";Graine de Sésame;1;oui;50;300;;;30,00;12;11;18,00;\"Piou Rouge (11); x\";287"
            ),
            "{}",
            l[1]
        );
        assert!(l[2].ends_with(";289") && l[2].contains(";9,00;"));
        assert!(l[3].contains(";non;") && l[3].ends_with(";276"));
    }
}
