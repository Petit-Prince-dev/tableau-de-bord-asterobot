//! Lecture de l'API d'Asterobot, dans un fil à part pour ne jamais figer la fenêtre.
//!
//! Toutes les 3 s : l'état du bot (/botmanager) et sa mémoire (/botmanager/{bot}/memory), où le
//! paquet tableau-de-bord écrit, sous la clé « tableau-de-bord », ce que publie le script en cours.
//! Toutes les 9 s : la console du bot, pour le journal.
//! Quand le script ne publie pas (en pause, arrêté, figé) : le module de combat (/botmanager/{bot}/fight),
//! pour savoir si le personnage est quand même en combat.
//! Au démarrage et à chaque ouverture de la liste : les paquets installés (/library/packages).
//! À chaque tour aussi, les messages privés (voir mp.rs) ; sur le PC, un MP reçu fenêtre en arrière-plan devient
//! une notification. Sur le téléphone, appli en arrière-plan, je ne lis plus rien : le service de veille Java
//! notifie les MP à ma place.
//! Les commandes (lancer, pause, décharger, connecter, attendre le jeu, déconnecter) partent chacune
//! dans leur propre fil, puis forcent une lecture.

use crate::mp::{self, Mp};
use chrono::{DateTime, Local};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Clé de la mémoire du bot où le paquet tableau-de-bord publie.
const CLE: &str = "tableau-de-bord";
/// Au-delà de ce silence, le script ne publie plus : on regarde le module de combat.
const SILENCE_MS: i64 = 10_000;

#[derive(Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Reglages {
    pub url: String,
    pub bot: String,
}

impl Reglages {
    /// L'utilisateur fournit son propre hôte. Aucun repli sur une adresse de développement.
    pub fn valider(&self) -> Result<Self, &'static str> {
        let brut = self.url.trim();
        let nom = self.bot.trim();
        if brut.is_empty() || nom.is_empty() {
            return Err("Indique l’adresse du serveur et le nom du bot.");
        }
        let u = url::Url::parse(brut).map_err(|_| "Adresse du serveur invalide.")?;
        let local = cfg!(windows)
            && u.scheme() == "http"
            && matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        if !u.has_host()
            || !(u.scheme() == "https" || local)
            || !u.username().is_empty()
            || u.password().is_some()
            || u.query().is_some()
            || u.fragment().is_some()
            || u.path() != "/"
            || brut.contains(['@', '\\'])
            || brut.chars().any(char::is_control)
        {
            return Err("Indique l’adresse HTTPS seule, sans identifiant ni chemin.");
        }
        if matches!(nom, "." | "..")
            || nom.contains(['/', '\\'])
            || nom.chars().any(char::is_control)
        {
            return Err("Nom de bot invalide.");
        }
        Ok(Self {
            url: u.origin().ascii_serialization(),
            bot: nom.to_owned(),
        })
    }

    pub fn segment(&self) -> String {
        let mut s = String::new();
        for b in self.bot.trim().bytes() {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                s.push(b as char);
            } else {
                s.push_str(&format!("%{b:02X}"));
            }
        }
        s
    }
}

#[derive(Clone, Default)]
pub struct Bot {
    pub reseau: String,
    pub script_actif: bool,
    pub erreur: Option<String>,
    /// Le paquet sélectionné pour ce bot : nom et version.
    pub paquet: Option<(String, String)>,
    /// Session relayée d'un client DOFUS (MITM) : la déconnecter coupe aussi la partie du joueur.
    pub relais: bool,
    /// Le bot a un compte Ankama et peut donc se connecter seul.
    pub compte: bool,
    pub erreur_connexion: Option<String>,
    /// Les personnages du compte sur le serveur de la session, pour retrouver le pseudo de celui qui joue.
    pub personnages: Vec<Personnage>,
}

#[derive(Clone, Default)]
pub struct Personnage {
    pub nom: String,
    /// La classe telle que la liste du serveur la nomme : « SACRIER », « CRA »…
    pub classe: String,
    pub niveau: i64,
    /// Sa dernière connexion, date ISO.
    pub derniere: String,
}

#[derive(Clone, Default)]
pub struct Activite {
    pub titre: String,
    pub detail: String,
    pub depuis_ms: i64,
    /// Une attente qui finit à cette heure : le bandeau montre un compte à rebours au lieu de « depuis ».
    pub jusqua_ms: Option<i64>,
    /// Le bot est bloqué : le titre s'affiche en orange.
    pub alerte: bool,
}

#[derive(Clone, Default)]
pub struct Progression {
    pub n: i64,
    pub total: i64,
    pub libelle: String,
}

#[derive(Clone, Default)]
pub struct Perso {
    /// La classe, par son id dans la table breeds du jeu ; connue après le premier combat.
    pub classe: Option<i64>,
    pub niveau: Option<i64>,
    pub kamas: Option<i64>,
    pub energie: Option<i64>,
    pub vie: Option<i64>,
    pub vie_max: Option<i64>,
    pub pods: Option<i64>,
    pub pods_max: Option<i64>,
    pub x: Option<i64>,
    pub y: Option<i64>,
    pub zone: Option<String>,
    /// Les métiers du personnage et leur niveau, du plus haut au plus bas ; None tant que le script ne les publie pas.
    pub metiers: Option<Vec<(String, i64)>>,
}

/// Une tranche de 5 minutes : début, compteurs, combats gagnés et perdus.
#[derive(Clone, Default)]
pub struct Tranche {
    pub debut_ms: i64,
    pub compteurs: HashMap<String, i64>,
    pub gagnes: i64,
    pub perdus: i64,
}

/// Ce que le script en cours publie par le paquet tableau-de-bord.
#[derive(Clone, Default)]
pub struct Tableau {
    pub maj_ms: i64,
    /// « combat », « recolte » ou « vente » : la vue de l'application.
    pub genre: String,
    pub debut_ms: i64,
    pub kamas_debut: Option<i64>,
    pub activite: Activite,
    pub progression: Option<Progression>,
    pub compteurs: Vec<(String, i64)>,
    pub gagnes: i64,
    pub perdus: i64,
    /// Nom et quantité, du plus ramassé au moins ramassé.
    pub butin: Vec<(String, i64)>,
    /// Ressources vendues : nom, quantité vendue, kamas gagnés ; de celle qui a rapporté le plus à la moins.
    pub ventes: Vec<(String, i64, i64)>,
    pub tranches: Vec<Tranche>,
    pub seuil_banque: Option<f64>,
    pub perso: Perso,
}

/// Ce que dit le module de combat d'Asterobot, lu seulement quand le script ne publie pas.
#[derive(Clone, Default)]
pub struct Combat {
    /// Début du combat en cours, None hors combat.
    pub depuis_ms: Option<i64>,
    /// Le module de combat est activé : il joue le combat sans script.
    pub module_actif: bool,
}

#[derive(Clone)]
pub struct Ligne {
    pub heure: DateTime<Local>,
    pub niveau: String,
    pub texte: String,
    pub du_script: bool,
}

#[derive(Default)]
pub struct Donnees {
    pub bot: Option<Bot>,
    pub tableau: Option<Tableau>,
    /// None quand il n'a pas été lu : le script publie lui-même « En combat ».
    pub combat: Option<Combat>,
    pub lignes: Vec<Ligne>,
    pub erreur: Option<String>,
    /// Les paquets qu'on peut lancer : nom et version.
    pub paquets: Vec<(String, String)>,
    /// Une commande est partie et n'a pas encore répondu.
    pub commande_en_cours: bool,
    /// Le résultat de la dernière commande : texte, réussite, moment.
    pub retour: Option<(String, bool, Instant)>,
    /// L'historique des messages privés, du plus ancien au plus récent.
    pub mps: Vec<Mp>,
    /// Les MP reçus depuis la dernière image, que l'interface annonce puis vide.
    pub mps_nouveaux: Vec<Mp>,
    /// Un MP qu'Asterobot a refusé : à qui, le texte, pourquoi.
    pub mp_rate: Option<(String, String, String)>,
}

pub struct Partage {
    pub reglages: Reglages,
    pub donnees: Donnees,
    /// Relire la liste des paquets au prochain tour.
    pub relire_paquets: bool,
    /// Sur un téléphone.
    pub mobile: bool,
    /// La fenêtre a le focus et n'est pas réduite, à la dernière image ; et l'heure de cette image.
    pub premier_plan: bool,
    pub image_ms: i64,
    /// Relire le chat à chaque tour jusqu'à cette heure : un MP vient de partir, j'attends sa confirmation.
    pub lire_chat_jusqua: i64,
    /// Le plus récent des MP enregistrés à la dernière fermeture : ceux arrivés depuis sont nouveaux.
    pub mps_connu_ms: i64,
    /// Le chat a été lu au moins une fois : ce qui arrive ensuite est nouveau.
    pub mps_charges: bool,
}

impl Partage {
    /// L'interface est à l'écran : elle s'est dessinée il y a moins de 3 s avec le focus.
    pub fn visible(&self) -> bool {
        self.premier_plan && Local::now().timestamp_millis() - self.image_ms < 3000
    }
}

/// Paquets qui ne se lancent pas seuls : la bibliothèque d'Asterobot et celle du tableau de bord.
const BIBLIOTHEQUES: [&str; 2] = ["@asterobot:base", "tableau-de-bord"];

#[derive(Clone)]
pub enum Commande {
    Lancer(String, String),
    Pause,
    Decharger,
    Connecter,
    Attendre,
    Deconnecter,
}

impl Commande {
    fn faite(&self) -> &'static str {
        match self {
            Commande::Lancer(..) => "Script lancé.",
            Commande::Pause => "Script en pause.",
            Commande::Decharger => "Paquet déchargé.",
            Commande::Connecter => "Connexion lancée.",
            Commande::Attendre => "J'attends que tu lances DOFUS.",
            Commande::Deconnecter => "Bot déconnecté.",
        }
    }
}

/// Envoie une commande dans son propre fil ; le résultat arrive dans `retour`, puis une lecture est forcée.
pub fn commander(
    partage: Arc<Mutex<Partage>>,
    rafraichir: Arc<AtomicBool>,
    ctx: eframe::egui::Context,
    c: Commande,
) {
    let reglages = {
        let mut p = partage.lock().unwrap();
        if p.donnees.commande_en_cours || p.reglages.valider().is_err() {
            return;
        }
        p.donnees.commande_en_cours = true;
        p.reglages.clone()
    };
    std::thread::spawn(move || {
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(20))
            .build();
        let api = format!(
            "{}/api/botmanager/{}",
            reglages.url.trim().trim_end_matches('/'),
            reglages.segment()
        );
        let poster = |chemin: &str, corps: Option<Value>| -> Result<(), String> {
            let req = agent.post(&format!("{api}/{chemin}"));
            let r = match corps {
                Some(c) => req.send_json(c),
                None => req.call(),
            };
            match r {
                Ok(_) => Ok(()),
                Err(ureq::Error::Status(code, rep)) => {
                    let msg = rep
                        .into_json::<Value>()
                        .ok()
                        .and_then(|v| v["message"].as_str().map(String::from));
                    Err(msg.unwrap_or_else(|| format!("Asterobot a répondu {code}")))
                }
                Err(e) => Err(format!("Asterobot est injoignable ({})", e.kind())),
            }
        };
        let resultat = match &c {
            Commande::Lancer(nom, version) => poster(
                "behavior/reload",
                Some(serde_json::json!({ "packageName": nom, "packageVersion": version })),
            ),
            Commande::Pause => poster("behavior/stop", None),
            Commande::Decharger => {
                poster("behavior/stop", None).and_then(|_| poster("behavior/unload", None))
            }
            // Depuis Asterobot 0.8.4, « connect » s'arrête au choix du serveur (loginConnected) : j'attends cette
            // étape puis je lance l'entrée en jeu, comme l'interface officielle.
            Commande::Connecter => poster("connect", None).and_then(|_| {
                let liste = format!(
                    "{}/api/botmanager",
                    reglages.url.trim().trim_end_matches('/')
                );
                let debut = Instant::now();
                loop {
                    std::thread::sleep(Duration::from_millis(500));
                    let bot = agent
                        .get(&liste)
                        .call()
                        .ok()
                        .and_then(|r| r.into_json::<Value>().ok())
                        .and_then(|v| {
                            v.as_array()?
                                .iter()
                                .find(|b| b["name"].as_str() == Some(reglages.bot.trim()))
                                .cloned()
                        });
                    let etat = bot
                        .as_ref()
                        .and_then(|b| b["networkState"].as_str())
                        .unwrap_or("");
                    match etat {
                        "loginConnected" => break poster("connect/game", None),
                        "connected" => break Ok(()),
                        "awaitingLoginAnswer" => break Err(
                            "Asterobot attend le choix du serveur : choisis-le dans Asteroboard."
                                .into(),
                        ),
                        "disconnected" if debut.elapsed() > Duration::from_secs(2) => {
                            let e = bot
                                .as_ref()
                                .and_then(|b| b["connectError"].as_str())
                                .unwrap_or("la connexion a échoué");
                            break Err(format!("Connexion impossible : {e}"));
                        }
                        _ if debut.elapsed() > Duration::from_secs(90) => {
                            break Err("La connexion ne répond pas après 90 s.".into())
                        }
                        _ => {}
                    }
                }
            }),
            Commande::Attendre => poster("wait", None),
            Commande::Deconnecter => poster("disconnect", None),
        };
        {
            let mut p = partage.lock().unwrap();
            if p.reglages != reglages {
                return;
            }
            p.donnees.commande_en_cours = false;
            p.donnees.retour = Some(match resultat {
                Ok(()) => (c.faite().to_string(), true, Instant::now()),
                Err(e) => (e, false, Instant::now()),
            });
        }
        rafraichir.store(true, Ordering::Relaxed);
        ctx.request_repaint();
    });
}

/// Lance le fil de lecture. `rafraichir` force une lecture immédiate (après un changement de réglages).
pub fn lancer(
    partage: Arc<Mutex<Partage>>,
    rafraichir: Arc<AtomicBool>,
    ctx: eframe::egui::Context,
) {
    std::thread::spawn(move || {
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(10))
            .build();
        let mut precedente = Reglages::default();
        let mut tic: u64 = 0;
        let mut veille = VeilleMp::default();
        let mut export = crate::scans::Export::default();
        loop {
            let (reglages, relire, visible, mobile, forcer_chat) = {
                let mut p = partage.lock().unwrap();
                let relire = p.relire_paquets || p.donnees.paquets.is_empty();
                p.relire_paquets = false;
                let forcer = Local::now().timestamp_millis() < p.lire_chat_jusqua;
                (p.reglages.clone(), relire, p.visible(), p.mobile, forcer)
            };
            if reglages.valider().is_err() {
                std::thread::sleep(Duration::from_millis(300));
                continue;
            }
            if precedente != reglages {
                precedente = reglages.clone();
                tic = 0;
                veille = VeilleMp::default();
                export = crate::scans::Export::default();
            }
            if mobile && !visible {
                // Appli en arrière-plan : le service de veille surveille les MP, je ne consomme rien.
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }
            // Sur le PC, une fois par minute : les scans de l'HDV finis vont dans un fichier.
            if !mobile && tic.is_multiple_of(20) {
                let ecrits = crate::scans::exporter(&agent, &reglages, &mut export);
                if let Some(f) = ecrits.last() {
                    let nom = f
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    partage.lock().unwrap().donnees.retour = Some((
                        format!("Scan de l'HDV enregistré : Documents › Scans HDV › {nom}"),
                        true,
                        Instant::now(),
                    ));
                }
            }
            let mps = lire_mps(&agent, &reglages, &mut veille, forcer_chat);
            let resultat = tout_lire(&agent, &reglages, tic.is_multiple_of(3));
            let paquets = if relire {
                lire_paquets(&agent, &reglages)
            } else {
                None
            };
            {
                let mut p = partage.lock().unwrap();
                // Des réglages changés pendant la lecture rendent ce résultat périmé.
                if p.reglages == reglages {
                    if let Some(l) = paquets {
                        p.donnees.paquets = l;
                    }
                    if let Some((lus, chat_lu)) = mps {
                        let nouveaux = mp::fusionner(&mut p.donnees.mps, lus);
                        // Au premier passage, le chat rend des MP déjà vus : seuls ceux arrivés depuis la
                        // dernière fermeture sont nouveaux (aucun la toute première fois).
                        let connu = p.mps_connu_ms;
                        let charges = p.mps_charges;
                        let nouveaux: Vec<Mp> = nouveaux
                            .into_iter()
                            .filter(|m| charges || (connu > 0 && m.heure_ms > connu))
                            .collect();
                        p.mps_charges |= chat_lu;
                        if !nouveaux.is_empty() {
                            if !p.mobile && !p.visible() {
                                crate::notif::mps(&nouveaux);
                            }
                            p.donnees.mps_nouveaux.extend(nouveaux);
                        }
                    }
                    match resultat {
                        Ok(lu) => {
                            appliquer(&mut p.donnees, lu);
                            p.donnees.erreur = None;
                        }
                        Err(e) => p.donnees.erreur = Some(e),
                    }
                }
            }
            ctx.request_repaint();
            tic += 1;
            for _ in 0..12 {
                if rafraichir.swap(false, Ordering::Relaxed) {
                    tic = 0;
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    });
}

struct Lu {
    bot: Bot,
    tableau: Option<Tableau>,
    combat: Option<Combat>,
    lignes: Option<Vec<Ligne>>,
}

/// Où en est la lecture des MP : l'alarme la plus récente vue, et le compte des tours avant de relire le chat.
#[derive(Default)]
struct VeilleMp {
    derniere_alarme: i64,
    tour: u32,
}

/// Le chat n'est relu que tous les 10 tours (30 s), sauf quand une alarme annonce un message.
const TOURS_CHAT: u32 = 10;

/// Les MP des alarmes et, si besoin, du chat ; et si le chat a été lu.
fn lire_mps(
    agent: &ureq::Agent,
    r: &Reglages,
    veille: &mut VeilleMp,
    forcer_chat: bool,
) -> Option<(Vec<Mp>, bool)> {
    let api = format!("{}/api", r.url.trim().trim_end_matches('/'));
    let nom = r.bot.trim();
    let segment = r.segment();
    let (alarmes, recente) = lire(agent, &format!("{api}/alarms"))
        .map(|v| mp::lire_alarmes(&v, nom))
        .unwrap_or_default();
    let annonce = recente > veille.derniere_alarme;
    veille.derniere_alarme = veille.derniere_alarme.max(recente);
    let chat = if forcer_chat || annonce || veille.tour == 0 {
        lire(agent, &format!("{api}/botmanager/{segment}/chat"))
            .ok()
            .map(|v| mp::lire_chat(&v))
    } else {
        None
    };
    veille.tour = (veille.tour + 1) % TOURS_CHAT;
    let chat_lu = chat.is_some();
    // Le chat d'abord : c'est lui qui a le texte exact.
    let mut tout = chat.unwrap_or_default();
    tout.extend(alarmes);
    (chat_lu || !tout.is_empty()).then_some((tout, chat_lu))
}

/// Envoie un MP par le garde-fou du chat d'Asterobot, dans son propre fil. Réussi, il entre dans l'historique en
/// attente de confirmation ; refusé, il revient dans `mp_rate`.
pub fn envoyer_mp(
    partage: Arc<Mutex<Partage>>,
    rafraichir: Arc<AtomicBool>,
    ctx: eframe::egui::Context,
    a: String,
    texte: String,
) {
    let reglages = partage.lock().unwrap().reglages.clone();
    if reglages.valider().is_err() {
        return;
    }
    std::thread::spawn(move || {
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(Duration::from_secs(20))
            .build();
        let url = format!(
            "{}/api/botmanager/{}/chat/send",
            reglages.url.trim().trim_end_matches('/'),
            reglages.segment()
        );
        let r = agent
            .post(&url)
            .send_json(serde_json::json!({ "to": a, "content": texte }));
        {
            let mut p = partage.lock().unwrap();
            if p.reglages != reglages {
                return;
            }
            match r {
                Ok(_) => {
                    let m = Mp {
                        heure_ms: Local::now().timestamp_millis(),
                        de_moi: true,
                        avec: a,
                        texte,
                        staff: false,
                        canal: None,
                        envoi: true,
                    };
                    mp::fusionner(&mut p.donnees.mps, vec![m]);
                    p.lire_chat_jusqua = Local::now().timestamp_millis() + 20_000;
                }
                Err(e) => {
                    let pourquoi = match e {
                        ureq::Error::Status(409, _) => "le personnage n'est pas en jeu".to_string(),
                        ureq::Error::Status(code, rep) => rep
                            .into_json::<Value>()
                            .ok()
                            .and_then(|v| v["message"].as_str().map(String::from))
                            .unwrap_or_else(|| format!("Asterobot a répondu {code}")),
                        e => format!("Asterobot est injoignable ({})", e.kind()),
                    };
                    p.donnees.mp_rate = Some((a, texte, pourquoi));
                }
            }
        }
        rafraichir.store(true, Ordering::Relaxed);
        ctx.request_repaint();
    });
}

fn appliquer(d: &mut Donnees, lu: Lu) {
    d.bot = Some(lu.bot);
    d.tableau = lu.tableau;
    d.combat = lu.combat;
    if let Some(l) = lu.lignes {
        d.lignes = l;
    }
}

fn lire(agent: &ureq::Agent, url: &str) -> Result<Value, String> {
    match agent.get(url).call() {
        Ok(r) => r
            .into_json::<Value>()
            .map_err(|e| format!("réponse illisible d'Asterobot ({e})")),
        Err(ureq::Error::Status(code, _)) => Err(format!("Asterobot a répondu {code}")),
        Err(e) => Err(format!("Asterobot est injoignable ({})", e.kind())),
    }
}

/// Les personnages du compte sur le serveur choisi pour la session.
fn lire_personnages(session: &Value) -> Vec<Personnage> {
    let Some(serveur) = session["selectedServerId"].as_i64() else {
        return Vec::new();
    };
    session["servers"]
        .as_array()
        .and_then(|l| l.iter().find(|s| s["id"].as_i64() == Some(serveur)))
        .and_then(|s| s["characters"].as_array())
        .map(|l| {
            l.iter()
                .filter_map(|c| {
                    Some(Personnage {
                        nom: c["name"].as_str()?.to_string(),
                        classe: c["breed"].as_str().unwrap_or("").to_string(),
                        niveau: c["level"].as_i64().unwrap_or(0),
                        derniere: c["lastConnectionDate"].as_str().unwrap_or("").to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn tout_lire(agent: &ureq::Agent, r: &Reglages, console: bool) -> Result<Lu, String> {
    let api = format!("{}/api", r.url.trim().trim_end_matches('/'));
    let nom = r.bot.trim();
    let segment = r.segment();

    let bots = lire(agent, &format!("{api}/botmanager"))?;
    let b = bots
        .as_array()
        .and_then(|l| l.iter().find(|b| b["name"].as_str() == Some(nom)))
        .ok_or_else(|| format!("Asterobot n'a aucun bot nommé « {nom} »"))?;
    let bot = Bot {
        reseau: b["networkState"].as_str().unwrap_or("").to_string(),
        script_actif: b["behaviorRunning"].as_bool().unwrap_or(false),
        erreur: b["behaviorError"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(String::from),
        paquet: b["packageName"].as_str().map(|n| {
            (
                n.to_string(),
                b["packageVersion"].as_str().unwrap_or("").to_string(),
            )
        }),
        relais: b["sessionShared"].as_bool().unwrap_or(false),
        compte: b["loginId"].as_str().is_some_and(|s| !s.is_empty()),
        erreur_connexion: b["connectError"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(String::from),
        personnages: lire_personnages(&b["gameSession"]),
    };

    let memoire = lire(agent, &format!("{api}/botmanager/{segment}/memory"))?;
    let tableau = memoire["entries"]
        .as_array()
        .and_then(|l| l.iter().find(|e| e["key"].as_str() == Some(CLE)))
        .map(|e| lire_tableau(&e["value"]));

    // Un script qui publie dit lui-même « En combat » : le module de combat n'est lu que sans lui.
    let publie = bot.script_actif
        && tableau
            .as_ref()
            .is_some_and(|t| Local::now().timestamp_millis() - t.maj_ms < SILENCE_MS);
    let combat = if bot.reseau == "connected" && !publie {
        lire(agent, &format!("{api}/botmanager/{segment}/fight"))
            .ok()
            .map(|f| lire_combat(&f))
    } else {
        None
    };

    let lignes = if console {
        Some(lire_lignes(&lire(
            agent,
            &format!("{api}/botmanager/{segment}/console/system"),
        )?))
    } else {
        None
    };
    Ok(Lu {
        bot,
        tableau,
        combat,
        lignes,
    })
}

/// Le combat en cours est le dernier du journal du module, tant qu'il n'a pas de fin.
fn lire_combat(f: &Value) -> Combat {
    let dernier = f["log"].as_array().and_then(|l| l.last());
    let en_cours = dernier.filter(|c| c["endedAt"].is_null());
    let depuis_ms = en_cours
        .and_then(|c| date(&c["startedAt"]))
        .map(|d| d.timestamp_millis());
    Combat {
        depuis_ms,
        module_actif: f["inEffect"]["enabled"].as_bool().unwrap_or(false),
    }
}

fn lire_paquets(agent: &ureq::Agent, r: &Reglages) -> Option<Vec<(String, String)>> {
    let api = format!("{}/api", r.url.trim().trim_end_matches('/'));
    let v = lire(agent, &format!("{api}/library/packages")).ok()?;
    let mut l: Vec<(String, String)> = v
        .as_array()?
        .iter()
        .filter_map(|p| {
            Some((
                p["name"].as_str()?.to_string(),
                p["version"].as_str()?.to_string(),
            ))
        })
        .filter(|(n, _)| !BIBLIOTHEQUES.contains(&n.as_str()))
        .collect();
    l.sort();
    Some(l)
}

fn ent(v: &Value, chemin: &[&str]) -> Option<i64> {
    let mut x = v;
    for c in chemin {
        x = x.get(*c)?;
    }
    x.as_i64().or_else(|| x.as_f64().map(|f| f.round() as i64))
}

fn texte(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn lire_tableau(v: &Value) -> Tableau {
    let p = &v["perso"];
    let mut butin: Vec<(String, i64)> = v["butin"]
        .as_object()
        .map(|o| {
            o.iter()
                .filter_map(|(id, b)| {
                    let nom = b["nom"]
                        .as_str()
                        .map(String::from)
                        .unwrap_or_else(|| format!("Objet n°{id}"));
                    Some((nom, ent(b, &["n"])?))
                })
                .collect()
        })
        .unwrap_or_default();
    butin.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut ventes: Vec<(String, i64, i64)> = v["ventes"]
        .as_object()
        .map(|o| {
            o.iter()
                .map(|(id, b)| {
                    let nom = b["nom"]
                        .as_str()
                        .map(String::from)
                        .unwrap_or_else(|| format!("Objet n°{id}"));
                    (
                        nom,
                        ent(b, &["n"]).unwrap_or(0),
                        ent(b, &["k"]).unwrap_or(0),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    ventes.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    Tableau {
        maj_ms: ent(v, &["maj"]).unwrap_or(0),
        genre: texte(&v["genre"]),
        debut_ms: ent(v, &["debut"]).unwrap_or(0),
        kamas_debut: ent(v, &["kamasDebut"]),
        activite: Activite {
            titre: texte(&v["activite"]["titre"]),
            detail: texte(&v["activite"]["detail"]),
            depuis_ms: ent(v, &["activite", "depuis"]).unwrap_or(0),
            jusqua_ms: ent(v, &["activite", "jusqua"]),
            alerte: v["activite"]["alerte"].as_bool().unwrap_or(false),
        },
        progression: v
            .get("progression")
            .filter(|x| x.is_object())
            .map(|x| Progression {
                n: ent(x, &["n"]).unwrap_or(0),
                total: ent(x, &["total"]).unwrap_or(0),
                libelle: texte(&x["libelle"]),
            }),
        compteurs: v["compteurs"]
            .as_array()
            .map(|l| {
                l.iter()
                    .map(|c| (texte(&c["nom"]), ent(c, &["valeur"]).unwrap_or(0)))
                    .collect()
            })
            .unwrap_or_default(),
        gagnes: ent(v, &["combats", "gagnes"]).unwrap_or(0),
        perdus: ent(v, &["combats", "perdus"]).unwrap_or(0),
        butin,
        ventes,
        tranches: v["tranches"]
            .as_array()
            .map(|l| {
                l.iter()
                    .map(|t| Tranche {
                        debut_ms: ent(t, &["t"]).unwrap_or(0),
                        compteurs: t["c"]
                            .as_object()
                            .map(|o| {
                                o.iter()
                                    .filter_map(|(k, n)| Some((k.clone(), ent(n, &[])?)))
                                    .collect()
                            })
                            .unwrap_or_default(),
                        gagnes: ent(t, &["g"]).unwrap_or(0),
                        perdus: ent(t, &["p"]).unwrap_or(0),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        seuil_banque: v["seuilBanque"].as_f64(),
        perso: Perso {
            classe: ent(p, &["classe"]),
            niveau: ent(p, &["niveau"]),
            kamas: ent(p, &["kamas"]),
            energie: ent(p, &["energie"]),
            vie: ent(p, &["vie"]),
            vie_max: ent(p, &["vieMax"]),
            pods: ent(p, &["pods"]),
            pods_max: ent(p, &["podsMax"]),
            x: ent(p, &["x"]),
            y: ent(p, &["y"]),
            zone: p["zone"].as_str().map(String::from),
            metiers: p["metiers"].as_array().map(|a| {
                a.iter()
                    .filter_map(|m| Some((m["nom"].as_str()?.to_string(), m["niveau"].as_i64()?)))
                    .collect()
            }),
        },
    }
}

fn date(v: &Value) -> Option<DateTime<Local>> {
    DateTime::parse_from_rfc3339(v.as_str()?)
        .ok()
        .map(|d| d.with_timezone(&Local))
}

fn lire_lignes(v: &Value) -> Vec<Ligne> {
    let mut lignes: Vec<Ligne> = v["lines"]
        .as_array()
        .map(|l| {
            l.iter()
                .filter(|x| x["level"].as_str() != Some("debug"))
                .filter_map(|x| {
                    let du_script = x["attributes"]
                        .as_array()
                        .map(|a| {
                            a.iter().any(|at| {
                                at["name"].as_str() == Some("source")
                                    && at["value"].as_str() == Some("javascript")
                            })
                        })
                        .unwrap_or(false);
                    Some(Ligne {
                        heure: date(&x["time"])?,
                        niveau: x["level"].as_str().unwrap_or("info").to_string(),
                        texte: texte(&x["message"]),
                        du_script,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let trop = lignes.len().saturating_sub(400);
    lignes.drain(..trop);
    lignes
}

#[cfg(test)]
mod configuration_publique {
    use super::*;
    #[test]
    fn aucune_cible_implicite() {
        let r = Reglages::default();
        assert!(r.url.is_empty() && r.bot.is_empty());
        assert!(r.valider().is_err());
    }
    #[test]
    fn adresse_et_chemin() {
        let mut r = Reglages {
            url: " https://serveur.example:8443/ ".into(),
            bot: " Test 1#é ".into(),
        };
        let cible = r.valider().unwrap();
        assert_eq!(cible.url, "https://serveur.example:8443");
        assert_eq!(cible.segment(), "Test%201%23%C3%A9");
        for valeur in [
            "http://serveur.example",
            "https://serveur.example/mcp",
            "https://serveur.example/api",
            "https://serveur.example/?param",
            "https://serveur.example/#fragment",
            &format!("https://{}{}serveur.example", "exemple", "@"),
        ] {
            r.url = valeur.into();
            assert!(r.valider().is_err());
        }
    }
}

#[cfg(test)]
mod compatibilite {
    use super::*;
    #[test]
    fn lit_les_donnees_de_la_bibliotheque() {
        let v = serde_json::from_str(include_str!("../tests/exemple-fictif.json")).unwrap();
        let t = lire_tableau(&v);
        assert_eq!(t.genre, "recolte");
        assert_eq!(t.activite.titre, "Essai local");
        let p = t.progression.unwrap();
        assert_eq!((p.n, p.total), (2, 4));
        assert_eq!(t.perso.vie, Some(15));
        assert_eq!(t.butin[0], ("Objet fictif".into(), 3));
        assert_eq!(t.compteurs[0], ("Objets".into(), 3));
        assert_eq!(t.tranches[0].compteurs["Objets"], 3);
    }
}
