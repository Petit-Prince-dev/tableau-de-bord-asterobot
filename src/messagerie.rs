//! La messagerie : la liste des conversations, puis une conversation avec sa zone de réponse. La même, en-tête
//! compris, sert dans la fenêtre « Messages privés » du PC et dans la page du téléphone ; le téléphone n'a que des
//! cibles et des textes plus grands, pour le doigt.

use crate::mp::Mp;
use crate::{gras, melange, normal, BLEU, BORDURE, CARTE, CARTE_2, PAGE, ROUGE, TEXTE, TEXTE_2};
use chrono::{Local, TimeZone};
use eframe::egui::{self, vec2, Align, Layout, Sense, Stroke, StrokeKind, Ui};
use std::collections::HashMap;

/// Ce que la messagerie retient d'une image à l'autre ; `lus` et `depuis_ms` sont enregistrés avec les réglages.
#[derive(Default)]
pub struct Messagerie {
    pub ouverte: bool,
    /// La conversation ouverte, par le nom de l'autre personne.
    pub avec: Option<String>,
    pub brouillon: String,
    /// Pour chaque conversation (nom en minuscules), l'heure du dernier message lu.
    pub lus: HashMap<String, i64>,
    /// Les messages plus anciens que la première ouverture du tableau de bord sont lus.
    pub depuis_ms: i64,
    /// La liste à l'écran : depuis quand (secondes de l'interface) et à quelle image elle a été dessinée en dernier.
    pub liste_depuis: f64,
    pub liste_image: u64,
}

/// Une conversation : l'autre personne et ses messages, du plus ancien au plus récent.
pub struct Conversation<'a> {
    pub nom: String,
    pub mps: Vec<&'a Mp>,
    pub staff: bool,
    pub non_lus: usize,
}

fn cle(nom: &str) -> String {
    nom.to_lowercase()
}

impl Messagerie {
    fn lu_jusqua(&self, nom: &str) -> i64 {
        self.lus
            .get(&cle(nom))
            .copied()
            .unwrap_or(0)
            .max(self.depuis_ms)
    }

    /// Les conversations, de la plus récente à la plus ancienne.
    pub fn conversations<'a>(&self, mps: &'a [Mp]) -> Vec<Conversation<'a>> {
        let mut l: Vec<Conversation<'a>> = Vec::new();
        for m in mps {
            match l.iter_mut().find(|c| c.nom.eq_ignore_ascii_case(&m.avec)) {
                Some(c) => c.mps.push(m),
                None => l.push(Conversation {
                    nom: m.avec.clone(),
                    mps: vec![m],
                    staff: false,
                    non_lus: 0,
                }),
            }
        }
        for c in &mut l {
            c.staff = c.mps.iter().any(|m| m.staff);
            let lu = self.lu_jusqua(&c.nom);
            c.non_lus = c
                .mps
                .iter()
                .filter(|m| !m.de_moi && m.heure_ms > lu)
                .count();
        }
        l.sort_by_key(|c| std::cmp::Reverse(c.mps.last().map_or(0, |m| m.heure_ms)));
        l
    }

    pub fn non_lus(&self, mps: &[Mp]) -> usize {
        mps.iter()
            .filter(|m| !m.de_moi && m.heure_ms > self.lu_jusqua(&m.avec))
            .count()
    }

    /// Marque toutes les conversations comme lues.
    pub fn tout_lire(&mut self, mps: &[Mp]) {
        for m in mps.iter().filter(|m| !m.de_moi) {
            let lu = self.lus.entry(cle(&m.avec)).or_insert(0);
            *lu = (*lu).max(m.heure_ms);
        }
    }

    /// La conversation avec `nom` est à l'écran.
    pub fn regarde(&self, nom: &str) -> bool {
        self.ouverte
            && self
                .avec
                .as_deref()
                .is_some_and(|a| a.eq_ignore_ascii_case(nom))
    }

    /// Ouvre la conversation avec `nom`.
    pub fn ouvrir(&mut self, nom: &str) {
        self.ouverte = true;
        if !self
            .avec
            .as_deref()
            .is_some_and(|a| a.eq_ignore_ascii_case(nom))
        {
            self.avec = Some(nom.to_string());
            self.brouillon.clear();
        }
    }
}

/// L'heure d'un message : « 14:05 » aujourd'hui, « hier 14:05 », sinon « 03/12 14:05 ».
pub fn heure(ms: i64) -> String {
    let Some(h) = Local.timestamp_millis_opt(ms).single() else {
        return String::new();
    };
    let jours = (Local::now().date_naive() - h.date_naive()).num_days();
    match jours {
        0 => h.format("%H:%M").to_string(),
        1 => h.format("hier %H:%M").to_string(),
        _ => h.format("%d/%m %H:%M").to_string(),
    }
}

/// Le badge des messages de modérateurs.
fn badge_staff(ui: &mut Ui) {
    egui::Frame::default()
        .fill(melange(CARTE, ROUGE, 0.25))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(7, 1))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new("Modérateur")
                    .font(gras(11.5))
                    .color(melange(TEXTE, ROUGE, 0.4)),
            );
        });
}

/// Les tailles qui changent entre le PC et le téléphone.
struct Tailles {
    bouton: f32,
    titre: f32,
    texte: f32,
}

fn tailles(mobile: bool) -> Tailles {
    if mobile {
        Tailles {
            bouton: 40.0,
            titre: 18.0,
            texte: 15.0,
        }
    } else {
        Tailles {
            bouton: 30.0,
            titre: 15.0,
            texte: 13.5,
        }
    }
}

enum Icone {
    Retour,
    Fermer,
    ToutLu,
}

/// Un bouton carré à icône, dans le style des cartes ; teinté au survol (rouge pour fermer, bleu pour revenir).
fn bouton_icone(ui: &mut Ui, cote: f32, icone: Icone) -> egui::Response {
    let (case, rep) = ui.allocate_exact_size(vec2(cote, cote), Sense::click());
    let rep = rep.on_hover_cursor(egui::CursorIcon::PointingHand);
    let teinte = match icone {
        Icone::Retour | Icone::ToutLu => BLEU,
        Icone::Fermer => ROUGE,
    };
    let actif = rep.enabled() && (rep.hovered() || rep.is_pointer_button_down_on());
    let p = ui.painter();
    p.rect_filled(
        case,
        8.0,
        if actif {
            melange(CARTE_2, teinte, 0.4)
        } else {
            CARTE_2
        },
    );
    p.rect_stroke(case, 8.0, Stroke::new(1.0_f32, BORDURE), StrokeKind::Inside);
    let c = case.center();
    let d = cote * 0.16;
    let encre = if rep.enabled() { TEXTE } else { TEXTE_2 };
    let trait_ = Stroke::new(if cote >= 40.0 { 2.0 } else { 1.6_f32 }, encre);
    match icone {
        Icone::Fermer => {
            p.line_segment([c + vec2(-d, -d), c + vec2(d, d)], trait_);
            p.line_segment([c + vec2(-d, d), c + vec2(d, -d)], trait_);
        }
        Icone::Retour => {
            let pointe = c + vec2(-d * 0.6, 0.0);
            p.line_segment([c + vec2(d * 0.5, -d * 1.1), pointe], trait_);
            p.line_segment([pointe, c + vec2(d * 0.5, d * 1.1)], trait_);
        }
        Icone::ToutLu => {
            // Deux coches décalées : « tout lu ».
            for dx in [-d * 0.55, d * 0.55] {
                let o = c + vec2(dx, 0.0);
                p.line_segment(
                    [o + vec2(-d * 0.8, 0.0), o + vec2(-d * 0.2, d * 0.6)],
                    trait_,
                );
                p.line_segment(
                    [o + vec2(-d * 0.2, d * 0.6), o + vec2(d * 0.8, -d * 0.6)],
                    trait_,
                );
            }
        }
    }
    rep
}

/// L'en-tête, le même partout : « Messages privés » sur la liste ; retour, nom et badge dans une conversation ; la
/// croix à droite. Rend vrai si la croix est touchée.
fn entete(ui: &mut Ui, etat: &mut Messagerie, mps: &[Mp], staff: bool, t: &Tailles) -> bool {
    let mut fermer = false;
    let avec = etat.avec.clone();
    ui.horizontal(|ui| {
        ui.set_min_height(t.bouton);
        match &avec {
            Some(nom) => {
                if bouton_icone(ui, t.bouton, Icone::Retour)
                    .on_hover_text("Toutes les conversations")
                    .clicked()
                {
                    etat.avec = None;
                    etat.brouillon.clear();
                }
                ui.add_space(4.0);
                ui.add(egui::Label::new(egui::RichText::new(nom).font(gras(t.titre))).truncate());
                if staff {
                    badge_staff(ui);
                }
            }
            None => {
                ui.label(egui::RichText::new("Messages privés").font(gras(t.titre)));
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if bouton_icone(ui, t.bouton, Icone::Fermer)
                .on_hover_text("Fermer")
                .clicked()
            {
                fermer = true;
            }
            if avec.is_none() {
                let a_lire = etat.non_lus(mps) > 0;
                if ui
                    .add_enabled_ui(a_lire, |ui| bouton_icone(ui, t.bouton, Icone::ToutLu))
                    .inner
                    .on_hover_text("Tout marquer comme lu")
                    .on_disabled_hover_text("Tout est lu")
                    .clicked()
                {
                    etat.tout_lire(mps);
                }
            }
        });
    });
    ui.add_space(10.0);
    let y = ui.cursor().top();
    let r = ui.max_rect();
    ui.painter()
        .hline(r.left()..=r.right(), y, Stroke::new(1.0_f32, BORDURE));
    ui.add_space(11.0);
    fermer
}

/// Dessine la messagerie, en-tête compris. `connecte` : le personnage est en jeu et peut répondre. Rend le MP à
/// envoyer (à qui, texte) et vrai si la croix a été touchée.
pub fn dessiner(
    ui: &mut Ui,
    etat: &mut Messagerie,
    mps: &[Mp],
    connecte: bool,
    mobile: bool,
) -> (Option<(String, String)>, bool) {
    let t = tailles(mobile);
    // La largeur est fixée une fois pour toutes : liste et conversation occupent exactement la même.
    let w = ui.available_width();
    ui.set_width(w);
    let staff = etat.avec.as_deref().is_some_and(|nom| {
        mps.iter()
            .any(|m| m.staff && m.avec.eq_ignore_ascii_case(nom))
    });
    let fermer = entete(ui, etat, mps, staff, &t);
    let envoi = match etat.avec.clone() {
        None => {
            // Au retour sur la liste, egui montre sa barre de défilement un court instant : je la cache pendant la
            // première demi-seconde.
            let image = ui.ctx().cumulative_pass_nr();
            let maintenant = ui.input(|i| i.time);
            if image > etat.liste_image + 1 {
                etat.liste_depuis = maintenant;
            }
            etat.liste_image = image;
            let recente = maintenant - etat.liste_depuis < 0.5;
            if recente {
                ui.ctx().request_repaint();
            }
            egui::ScrollArea::vertical()
                .id_salt("conversations")
                .auto_shrink([false, false])
                .scroll_bar_visibility(if recente {
                    egui::scroll_area::ScrollBarVisibility::AlwaysHidden
                } else {
                    egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
                })
                .show(ui, |ui| liste(ui, etat, mps, &t));
            None
        }
        Some(nom) => conversation(ui, etat, mps, &nom, connecte, &t),
    };
    (envoi, fermer)
}

fn liste(ui: &mut Ui, etat: &mut Messagerie, mps: &[Mp], t: &Tailles) {
    let conversations = etat.conversations(mps);
    if conversations.is_empty() {
        ui.add_space(6.0);
        ui.label(egui::RichText::new("Aucun MP pour l'instant.").font(gras(t.texte + 0.5)));
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(
                    "Dès que quelqu'un écrit au personnage, la conversation arrive ici, avec une notification.",
                )
                .size(t.texte - 1.0)
                .color(TEXTE_2),
            )
            .wrap(),
        );
        return;
    }
    let mut ouvrir = None;
    ui.spacing_mut().item_spacing.y = if t.bouton >= 40.0 { 8.0 } else { 6.0 };
    let marge = if t.bouton >= 40.0 {
        egui::Margin::symmetric(14, 12)
    } else {
        egui::Margin::symmetric(12, 9)
    };
    for c in &conversations {
        let Some(dernier) = c.mps.last() else {
            continue;
        };
        let reponse = egui::Frame::default()
            .fill(if c.non_lus > 0 {
                melange(CARTE, BLEU, 0.12)
            } else {
                CARTE_2
            })
            .corner_radius(10.0)
            .inner_margin(marge)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&c.nom).font(gras(t.texte + 0.5)));
                    if c.staff {
                        badge_staff(ui);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if c.non_lus > 0 {
                            egui::Frame::default()
                                .fill(BLEU)
                                .corner_radius(9.0)
                                .inner_margin(egui::Margin::symmetric(7, 1))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(c.non_lus.to_string())
                                            .font(gras(11.5))
                                            .color(PAGE),
                                    );
                                });
                        }
                        ui.label(
                            egui::RichText::new(heure(dernier.heure_ms))
                                .size(t.texte - 1.5)
                                .color(TEXTE_2),
                        );
                    });
                });
                let apercu = if dernier.de_moi {
                    format!("Toi : {}", dernier.texte)
                } else {
                    dernier.texte.clone()
                };
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(apercu)
                            .size(t.texte - 1.0)
                            .color(TEXTE_2),
                    )
                    .truncate(),
                );
            })
            .response;
        if ui
            .interact(
                reponse.rect,
                ui.id().with(("conversation", &c.nom)),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            ouvrir = Some(c.nom.clone());
        }
    }
    if let Some(nom) = ouvrir {
        etat.ouvrir(&nom);
    }
}

fn conversation(
    ui: &mut Ui,
    etat: &mut Messagerie,
    mps: &[Mp],
    nom: &str,
    connecte: bool,
    t: &Tailles,
) -> Option<(String, String)> {
    let conversations = etat.conversations(mps);
    let messages: Vec<&Mp> = conversations
        .iter()
        .find(|c| c.nom.eq_ignore_ascii_case(nom))
        .map(|c| c.mps.clone())
        .unwrap_or_default();
    // À l'écran : tout est lu.
    if let Some(dernier) = messages
        .iter()
        .filter(|m| !m.de_moi)
        .map(|m| m.heure_ms)
        .max()
    {
        let lu = etat.lus.entry(cle(nom)).or_insert(0);
        *lu = (*lu).max(dernier);
    }

    // Le fil défile au-dessus de la réponse, collé au plus récent ; la réponse reste tout en bas.
    let champ = t.bouton + 2.0;
    let avis = if connecte { 0.0 } else { t.texte + 8.0 };
    let hauteur = (ui.available_height() - champ - 12.0 - avis).max(100.0);
    egui::ScrollArea::vertical()
        .id_salt(("fil", nom))
        .max_height(hauteur)
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            if messages.is_empty() {
                ui.label(
                    egui::RichText::new("Aucun message.")
                        .size(t.texte - 1.0)
                        .color(TEXTE_2),
                );
            }
            bulles(ui, messages.iter(), t);
        });
    ui.add_space(12.0);

    let mut envoi = None;
    ui.add_enabled_ui(connecte, |ui| {
        ui.horizontal(|ui| {
            let bouton = 90.0;
            // desired_width ne compte pas la marge intérieure du champ : sans la retirer, la rangée déborde (fenêtre
            // du PC élargie, bouton coupé par le bord du téléphone).
            let largeur = ui.available_width() - bouton - ui.spacing().item_spacing.x - 20.0;
            let saisie = ui.add(
                egui::TextEdit::singleline(&mut etat.brouillon)
                    .hint_text(format!("Répondre à {nom}"))
                    .font(egui::FontId::proportional(t.texte))
                    .char_limit(256)
                    .margin(egui::Margin::symmetric(10, 0))
                    .background_color(CARTE_2)
                    .min_size(vec2(0.0, champ))
                    .vertical_align(Align::Center)
                    .desired_width(largeur),
            );
            let entree = saisie.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let pret = !etat.brouillon.trim().is_empty();
            let envoyer = ui.add_enabled(
                pret,
                egui::Button::new(
                    egui::RichText::new("Envoyer")
                        .font(gras(t.texte))
                        .color(if pret { PAGE } else { TEXTE_2 }),
                )
                .fill(if pret { BLEU } else { CARTE_2 })
                .corner_radius(8.0)
                .min_size(vec2(bouton, champ)),
            );
            if pret && (envoyer.clicked() || entree) {
                envoi = Some((nom.to_string(), etat.brouillon.trim().to_string()));
                etat.brouillon.clear();
            }
        });
    });
    if !connecte {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new("Le personnage doit être en jeu pour répondre.")
                .size(t.texte - 1.5)
                .color(TEXTE_2),
        );
    }
    envoi
}

/// Les messages en bulles : les siens à droite en bleu, ceux de l'autre à gauche ; l'heure sous chacun.
fn bulles<'a>(ui: &mut Ui, messages: impl Iterator<Item = &'a &'a Mp>, t: &Tailles) {
    let largeur = ui.available_width();
    ui.spacing_mut().item_spacing.y = 2.0;
    for m in messages {
        let alignement = if m.de_moi { Align::Max } else { Align::Min };
        ui.with_layout(Layout::top_down(alignement), |ui| {
            let fond = if m.de_moi {
                melange(CARTE, BLEU, 0.35)
            } else if m.staff {
                melange(CARTE, ROUGE, 0.18)
            } else {
                CARTE_2
            };
            egui::Frame::default()
                .fill(fond)
                .stroke(if m.staff && !m.de_moi {
                    Stroke::new(1.0_f32, melange(CARTE, ROUGE, 0.5))
                } else {
                    Stroke::new(1.0_f32, BORDURE)
                })
                .corner_radius(12.0)
                .inner_margin(egui::Margin::symmetric(11, 7))
                .show(ui, |ui| {
                    ui.set_max_width(largeur * 0.78);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&m.texte)
                                .font(normal(t.texte))
                                .color(TEXTE),
                        )
                        .wrap(),
                    );
                });
            let mut sous = heure(m.heure_ms);
            if let Some(canal) = &m.canal {
                sous = format!("{sous} · en public ({})", canal.to_lowercase());
            }
            if m.envoi {
                sous = format!("{sous} · envoi…");
            }
            ui.label(egui::RichText::new(sous).size(t.texte - 2.5).color(TEXTE_2));
        });
        ui.add_space(6.0);
    }
}
