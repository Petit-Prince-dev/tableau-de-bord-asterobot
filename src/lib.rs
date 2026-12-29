//! Tableau de bord natif d'un bot Asterobot : sur Windows dans une fenêtre de taille fixe (960 × 640), sur Android
//! en plein écran, les mêmes cartes empilées sur une colonne qui défile.
//!
//! Trois vues, choisies par le script : « combat » (combats toutes les 5 minutes, butin), « vente » (kamas gagnés
//! à l'HDV toutes les 5 minutes, ressources vendues) et « recolte »
//! (récoltes toutes les 5 minutes, ressources récoltées). Le script publie ce qu'il fait par le paquet
//! Asterobot « tableau-de-bord » ; la connexion, l'état du script et le journal marchent avec n'importe quel script.
mod classes;
mod donnees;
mod messagerie;
mod mp;
mod notif;
mod scans;

use chrono::{Local, TimeZone};
use donnees::{Commande, Donnees, Partage, Progression, Reglages, Tableau};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, FontFamily, FontId, Layout, Painter,
    Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

// Palette : fond gris-noir, cartes un ton plus clair, couleurs vives pour ce qui compte.
const PAGE: Color32 = Color32::from_rgb(0x0f, 0x10, 0x12);
const CARTE: Color32 = Color32::from_rgb(0x18, 0x19, 0x1c);
const CARTE_2: Color32 = Color32::from_rgb(0x23, 0x24, 0x28);
const BORDURE: Color32 = Color32::from_rgb(0x27, 0x28, 0x2d);
const TEXTE: Color32 = Color32::from_rgb(0xf1, 0xf1, 0xf3);
const TEXTE_2: Color32 = Color32::from_rgb(0x93, 0x95, 0x9c);
const GRILLE: Color32 = Color32::from_rgb(0x27, 0x28, 0x2c);
const AXE: Color32 = Color32::from_rgb(0x3c, 0x3d, 0x43);
const VERT: Color32 = Color32::from_rgb(0x3e, 0xcf, 0x74);
const ROUGE: Color32 = Color32::from_rgb(0xf2, 0x60, 0x5e);
const AMBRE: Color32 = Color32::from_rgb(0xf6, 0xb7, 0x3c);
const BLEU: Color32 = Color32::from_rgb(0x4c, 0x8d, 0xff);
const BLEU_SURVOL: Color32 = Color32::from_rgb(0x7a, 0xaa, 0xff);
const ROUGE_SURVOL: Color32 = Color32::from_rgb(0xf7, 0x8c, 0x8a);
const VIOLET: Color32 = Color32::from_rgb(0xa6, 0x78, 0xf5);
const OR: Color32 = Color32::from_rgb(0xf8, 0xc6, 0x4a);
const GRIS: Color32 = Color32::from_rgb(0x70, 0x72, 0x7a);

// La fenêtre et sa grille : marge extérieure, gouttière, colonne de gauche.
const LARGEUR: f32 = 960.0;
const HAUTEUR: f32 = 640.0;
const MARGE: f32 = 16.0;
const GOUTTIERE: f32 = 10.0;
const GAUCHE: f32 = 548.0;
const PADDING: f32 = 16.0;
const ARRONDI: f32 = 14.0;
/// Sur le téléphone : marge autour de la colonne de cartes.
const MARGE_MOBILE: f32 = 12.0;

const TRANCHE_MS: i64 = 5 * 60_000;
/// Au-delà, l'état publié est considéré comme figé.
const FIGE_MS: i64 = 20_000;
/// Le graphique montre les 30 dernières minutes : six tranches de 5 minutes.
const CASES_GRAPHIQUE: i64 = 6;
/// L'énergie maximale d'un personnage dans DOFUS.
const ENERGIE_MAX: i64 = 10_000;
const NIVEAU_METIER_MAX: f32 = 200.0;

/// Lance le tableau de bord dans sa fenêtre Windows.
pub fn lancer_bureau() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default().with_title("Tableau de bord Asterobot");
    // Le logo de la fenêtre et de la barre des tâches ; celui de l'exe vient de build.rs.
    if let Ok(logo) = eframe::icon_data::from_png_bytes(include_bytes!("../icone/logo.png")) {
        viewport = viewport.with_icon(logo);
    }
    let options = eframe::NativeOptions {
        viewport: viewport
            .with_inner_size([LARGEUR, HAUTEUR])
            .with_min_inner_size([LARGEUR, HAUTEUR])
            .with_max_inner_size([LARGEUR, HAUTEUR])
            .with_resizable(false)
            .with_maximize_button(false)
            // Pas de barre de titre Windows : réduire et fermer sont dans la barre d'outils.
            .with_decorations(false),
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "Tableau de bord Asterobot Public",
        options,
        Box::new(|cc| Ok(Box::new(Appli::nouvelle(cc, false)))),
    )
}

/// L'appli Android : la même, en plein écran, mise en page pour un téléphone.
#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    let _ = ANDROID.set(app.clone());
    let options = eframe::NativeOptions {
        // Vulkan : voir Cargo.toml, le rendu OpenGL ES abîme le texte.
        renderer: eframe::Renderer::Wgpu,
        persistence_path: app.internal_data_path().map(|d| d.join("reglages.ron")),
        android_app: Some(app),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "Tableau de bord Asterobot Public",
        options,
        Box::new(|cc| Ok(Box::new(Appli::nouvelle(cc, true)))),
    );
}

/// L'activité Android, pour montrer et cacher le clavier.
#[cfg(target_os = "android")]
static ANDROID: std::sync::OnceLock<winit::platform::android::activity::AndroidApp> =
    std::sync::OnceLock::new();

/// La hauteur de la bande que l'encoche de la caméra rend inutilisable en haut de l'écran, en pixels ; 0 sans
/// encoche. None tant qu'Android ne la connaît pas (la fenêtre n'est pas encore attachée).
#[cfg(target_os = "android")]
fn encoche_haut() -> Option<f32> {
    use jni::objects::JObject;
    let app = ANDROID.get()?;
    // SAFETY : la machine virtuelle et l'activité viennent d'android-activity et vivent autant que l'appli ;
    // l'activité est une référence globale qu'on ne libère pas.
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }.ok()?;
    let mut env = vm.attach_current_thread().ok()?;
    let activite = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    let fenetre = env
        .call_method(&activite, "getWindow", "()Landroid/view/Window;", &[])
        .ok()?
        .l()
        .ok()?;
    let vue = env
        .call_method(&fenetre, "getDecorView", "()Landroid/view/View;", &[])
        .ok()?
        .l()
        .ok()?;
    let marges = env
        .call_method(
            &vue,
            "getRootWindowInsets",
            "()Landroid/view/WindowInsets;",
            &[],
        )
        .ok()?
        .l()
        .ok()?;
    if marges.is_null() {
        return None;
    }
    let encoche = env
        .call_method(
            &marges,
            "getDisplayCutout",
            "()Landroid/view/DisplayCutout;",
            &[],
        )
        .ok()?
        .l()
        .ok()?;
    if encoche.is_null() {
        return Some(0.0);
    }
    // Le bas du trou de la caméra : plus juste que la marge de sécurité, qui vaut toute la barre d'état.
    let trou = env
        .call_method(
            &encoche,
            "getBoundingRectTop",
            "()Landroid/graphics/Rect;",
            &[],
        )
        .ok()
        .and_then(|v| v.l().ok());
    // Android 9 n'a pas cette méthode : l'exception levée doit être effacée avant l'appel suivant.
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    if let Some(trou) = trou.filter(|t| !t.is_null()) {
        if let Some(bas) = env
            .get_field(&trou, "bottom", "I")
            .ok()
            .and_then(|v| v.i().ok())
        {
            return Some(bas.max(0) as f32);
        }
    }
    let haut = env
        .call_method(&encoche, "getSafeInsetTop", "()I", &[])
        .ok()?
        .i()
        .ok()?;
    Some(haut.max(0) as f32)
}

/// Les retours Android (geste ou bouton) comptés par l'activité Java depuis la dernière image ; remet le compte à zéro.
#[cfg(target_os = "android")]
fn retours_android() -> i32 {
    use jni::objects::JObject;
    let Some(app) = ANDROID.get() else { return 0 };
    // SAFETY : comme encoche_haut.
    let Ok(vm) = (unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }) else {
        return 0;
    };
    let Ok(mut env) = vm.attach_current_thread() else {
        return 0;
    };
    let activite = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    let Ok(classe) = env.get_object_class(&activite) else {
        return 0;
    };
    let n = env
        .get_static_field(&classe, "retours", "I")
        .ok()
        .and_then(|v| v.i().ok())
        .unwrap_or(0);
    if n > 0 {
        if let Ok(champ) = env.get_static_field_id(&classe, "retours", "I") {
            let _ = env.set_static_field(&classe, champ, jni::objects::JValue::Int(0));
        }
    }
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    n
}

/// Rien de plus à fermer : l'appli passe en arrière-plan, comme un retour normal sur l'écran d'accueil d'une appli.
#[cfg(target_os = "android")]
fn arriere_plan_android() {
    use jni::objects::JObject;
    let Some(app) = ANDROID.get() else { return };
    let Ok(vm) = (unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }) else {
        return;
    };
    let Ok(mut env) = vm.attach_current_thread() else {
        return;
    };
    let activite = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    let _ = env.call_method(
        &activite,
        "moveTaskToBack",
        "(Z)Z",
        &[jni::objects::JValue::Bool(1)],
    );
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
}

#[cfg(not(target_os = "android"))]
fn retours_android() -> i32 {
    0
}

#[cfg(not(target_os = "android"))]
fn arriere_plan_android() {}

#[cfg(not(target_os = "android"))]
fn encoche_haut() -> Option<f32> {
    Some(0.0)
}

/// Android ne sort pas le clavier tout seul : je le montre quand un champ de texte a le focus.
fn montrer_clavier(_visible: bool) {
    #[cfg(target_os = "android")]
    if let Some(app) = ANDROID.get() {
        if _visible {
            app.show_soft_input(true);
        } else {
            app.hide_soft_input(false);
        }
    }
}

struct Appli {
    partage: Arc<Mutex<Partage>>,
    rafraichir: Arc<AtomicBool>,
    reglages: Reglages,
    brouillon: Reglages,
    montrer_reglages: bool,
    tout_le_journal: bool,
    /// Carte des ressources : la liste des ventes au lieu de celle des récoltes.
    onglet_ventes: bool,
    /// Le paquet choisi dans la liste, à lancer.
    choix: Option<(String, String)>,
    /// Une commande qui attend d'être confirmée (déconnexion).
    a_confirmer: Option<Commande>,
    portraits: classes::Portraits,
    /// Sur un téléphone : cartes empilées sur une colonne qui défile.
    mobile: bool,
    /// Le clavier du téléphone est sorti.
    clavier: bool,
    /// La bande de l'encoche de la caméra, en points ; demandée à Android jusqu'à ce qu'il la connaisse.
    encoche: Option<f32>,
    essais_encoche: u32,
    /// Le défilement de la page du téléphone, avec son élan quand on lâche.
    defilement: Defilement,
    /// Les coins arrondis et la bordure de Windows 11 sont demandés une fois, à la première image.
    fenetre_habillee: bool,
    /// Les messages privés.
    messagerie: messagerie::Messagerie,
    /// Le service de veille des MP du téléphone est lancé avec les réglages actuels.
    veille_lancee: bool,
}

/// Les données et leur fil de lecture, un seul par processus : sur Android, l'activité peut être recréée alors
/// que le processus (tenu par le service de veille) continue.
static PARTAGE: OnceLock<(Arc<Mutex<Partage>>, Arc<AtomicBool>)> = OnceLock::new();

/// Les clés de l'historique des MP et de ce qui en est lu, enregistrés avec les réglages.
const CLE_MPS: &str = "mps";
const CLE_LUS: &str = "mps-lus";

/// L'élan du défilement au doigt. egui en a un, mais sur un écran tactile il perd la vitesse du doigt au moment
/// où on le lève (le pointeur disparaît), et la page s'arrête net : je le refais ici.
#[derive(Default)]
struct Defilement {
    /// Le décalage de la page à la dernière image, en points.
    decalage: f32,
    /// La vitesse du doigt, lissée, en points par seconde (positive vers le bas).
    vitesse: f32,
    /// L'élan après le lâcher, en points par seconde ; 0 à l'arrêt.
    elan: f32,
    /// Le doigt fait défiler (il a assez bougé pour que ce ne soit pas un appui).
    glisse: bool,
    /// L'heure de la dernière image, en secondes.
    heure: f64,
    /// L'heure du dernier mouvement du doigt : un doigt immobile avant d'être levé ne lance pas la page.
    bouge: f64,
}

/// Le freinage de l'élan, par seconde : à 3, un lancer à 3 000 points/s fait défiler d'environ 1 000 points.
const FREINAGE: f32 = 3.0;

impl Defilement {
    /// Suit le doigt et rend le décalage à imposer à la page pour cette image (pendant l'élan), sinon None.
    fn avancer(&mut self, ctx: &egui::Context) -> Option<f32> {
        let (heure, bas, appui, relache, glisse, dy) = ctx.input(|i| {
            (
                i.time,
                i.pointer.any_down(),
                i.pointer.any_pressed(),
                i.pointer.any_released(),
                i.pointer.is_decidedly_dragging(),
                i.pointer.delta().y,
            )
        });
        let dt = ((heure - self.heure) as f32).clamp(0.001, 0.05);
        self.heure = heure;
        if appui {
            // Un doigt qui se pose attrape la page.
            *self = Defilement {
                decalage: self.decalage,
                heure,
                ..Default::default()
            };
        }
        if bas {
            self.glisse |= glisse;
            if dy != 0.0 {
                self.vitesse = self.vitesse * 0.5 + (dy / dt) * 0.5;
                self.bouge = heure;
            }
            return None;
        }
        if relache && self.glisse {
            let immobile = heure - self.bouge > 0.08;
            self.elan = if immobile {
                0.0
            } else {
                self.vitesse.clamp(-8000.0, 8000.0)
            };
            self.glisse = false;
        }
        if self.elan.abs() < 15.0 {
            self.elan = 0.0;
            return None;
        }
        let cible = self.decalage - self.elan * dt;
        self.elan *= (-FREINAGE * dt).exp();
        ctx.request_repaint();
        Some(cible.max(0.0))
    }

    /// Le décalage réel après l'image : la page s'arrête aux bords, l'élan aussi.
    fn constater(&mut self, decalage: f32, voulu: Option<f32>) {
        if voulu.is_some_and(|v| (v - decalage).abs() > 0.5) {
            self.elan = 0.0;
        }
        self.decalage = decalage;
    }
}

/// La police du système : Segoe UI sous Windows, Roboto sous Android ; sinon celle d'egui.
fn polices(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    // Le premier fichier qui existe parmi `fichiers`.
    let mut charger = |nom: &str, fichiers: &[&str]| -> bool {
        for fichier in fichiers {
            if let Ok(o) = std::fs::read(fichier) {
                f.font_data
                    .insert(nom.into(), Arc::new(egui::FontData::from_owned(o)));
                return true;
            }
        }
        false
    };
    let (normales, grasses): (&[&str], &[&str]) = if cfg!(target_os = "android") {
        (
            &[
                "/system/fonts/RobotoStatic-Regular.ttf",
                "/system/fonts/Roboto-Regular.ttf",
            ],
            &[
                "/system/fonts/RobotoStatic-Medium.ttf",
                "/system/fonts/Roboto-Medium.ttf",
                "/system/fonts/RobotoStatic-Bold.ttf",
                "/system/fonts/Roboto-Bold.ttf",
            ],
        )
    } else {
        (
            &["C:\\Windows\\Fonts\\segoeui.ttf"],
            &["C:\\Windows\\Fonts\\seguisb.ttf"],
        )
    };
    let normale = charger("segoe", normales);
    let grasse = charger("segoe-sb", grasses);
    // Android : ni la Roboto du système ni les polices d'egui n'ont les flèches (→) ; les polices de symboles du
    // téléphone les fournissent.
    let mut secours = Vec::new();
    if cfg!(target_os = "android") {
        for fichier in [
            "/system/fonts/Roboto-Regular.ttf",
            "/system/fonts/NotoSansSymbols-Regular-Subsetted.ttf",
            "/system/fonts/NotoSansSymbols-Regular-Subsetted2.ttf",
            "/system/fonts/NotoSansMath-Regular.ttf",
        ] {
            let nom = format!("secours-{}", fichier.rsplit('/').next().unwrap_or(fichier));
            if charger(&nom, &[fichier]) {
                secours.push(nom);
            }
        }
        // Noto Sans Symbols dessine ses flèches petites et bas à côté de Roboto (mesuré : centre de → 0,175 cadratin
        // sous celui du trait d'union) : je les grossis un peu et les remonte au milieu des chiffres.
        for (nom, donnees) in f.font_data.iter_mut() {
            if nom.starts_with("secours-NotoSansSymbols") {
                *donnees = Arc::new((**donnees).clone().tweak(egui::FontTweak {
                    scale: 1.1,
                    y_offset_factor: -0.115,
                    ..Default::default()
                }));
            }
        }
    }
    let proportionnelle = f.families.entry(FontFamily::Proportional).or_default();
    // En dernier recours : les symboles d'egui (✉, ⚙, ▶…) gardent leur dessin, seuls ceux qui manquent viennent du
    // téléphone.
    proportionnelle.extend(secours);
    if normale {
        proportionnelle.insert(0, "segoe".into());
    }
    let mut gras = f
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if grasse {
        gras.insert(0, "segoe-sb".into());
    }
    f.families.insert(FontFamily::Name("gras".into()), gras);
    ctx.set_fonts(f);
}

fn gras(taille: f32) -> FontId {
    FontId::new(taille, FontFamily::Name("gras".into()))
}

fn normal(taille: f32) -> FontId {
    FontId::proportional(taille)
}

impl Appli {
    fn nouvelle(cc: &eframe::CreationContext<'_>, mobile: bool) -> Self {
        let reglages: Reglages = cc
            .storage
            .and_then(|s| eframe::get_value::<Reglages>(s, eframe::APP_KEY))
            .and_then(|r| r.valider().ok())
            .unwrap_or_default();
        polices(&cc.egui_ctx);
        let mut v = egui::Visuals::dark();
        v.panel_fill = PAGE;
        v.window_fill = CARTE;
        v.window_stroke = Stroke::new(1.0_f32, BORDURE);
        v.window_corner_radius = CornerRadius::same(ARRONDI as u8);
        v.override_text_color = Some(TEXTE);
        v.extreme_bg_color = PAGE;
        v.selection.bg_fill = melange(CARTE, BLEU, 0.45);
        v.widgets.inactive.weak_bg_fill = CARTE_2;
        v.widgets.inactive.bg_fill = CARTE_2;
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x2e, 0x2f, 0x34);
        v.widgets.active.weak_bg_fill = Color32::from_rgb(0x37, 0x38, 0x3e);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDURE);
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(8);
            w.bg_stroke = Stroke::NONE;
        }
        cc.egui_ctx.set_visuals(v);
        // Taille fixe : pas de zoom au clavier (Ctrl + / Ctrl -), qui laisserait un bord vide ou couperait le contenu.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        cc.egui_ctx.set_zoom_factor(1.0);
        cc.egui_ctx.style_mut(|s| {
            // Un tableau de bord se lit : aucun texte ne se sélectionne.
            s.interaction.selectable_labels = false;
            s.interaction.multi_widget_text_select = false;
            s.text_styles.insert(egui::TextStyle::Body, normal(13.0));
            s.text_styles.insert(egui::TextStyle::Button, normal(13.0));
            s.spacing.button_padding = vec2(12.0, 5.0);
            s.spacing.interact_size.y = 26.0;
            if mobile {
                // Au doigt : des boutons plus hauts, et les infobulles s'ouvrent dès l'appui.
                s.spacing.button_padding = vec2(12.0, 8.0);
                s.spacing.interact_size.y = 34.0;
                s.interaction.tooltip_delay = 0.0;
                s.interaction.show_tooltips_only_when_still = false;
            }
        });

        let mps: Vec<mp::Mp> = cc
            .storage
            .and_then(|s| eframe::get_value(s, CLE_MPS))
            .unwrap_or_default();
        let (lus, depuis_ms): (std::collections::HashMap<String, i64>, i64) = cc
            .storage
            .and_then(|s| eframe::get_value(s, CLE_LUS))
            .unwrap_or_else(|| (Default::default(), maintenant_ms()));
        let (partage, rafraichir) = PARTAGE
            .get_or_init(|| {
                let connu = mps.iter().map(|m| m.heure_ms).max().unwrap_or(0);
                let partage = Arc::new(Mutex::new(Partage {
                    reglages: reglages.clone(),
                    donnees: Donnees {
                        mps,
                        ..Default::default()
                    },
                    relire_paquets: true,
                    mobile,
                    premier_plan: true,
                    image_ms: maintenant_ms(),
                    lire_chat_jusqua: 0,
                    mps_connu_ms: connu,
                    mps_charges: false,
                }));
                let rafraichir = Arc::new(AtomicBool::new(false));
                donnees::lancer(partage.clone(), rafraichir.clone(), cc.egui_ctx.clone());
                (partage, rafraichir)
            })
            .clone();
        Self {
            partage,
            rafraichir,
            brouillon: reglages.clone(),
            montrer_reglages: reglages.valider().is_err(),
            reglages,
            tout_le_journal: false,
            onglet_ventes: false,
            choix: None,
            a_confirmer: None,
            portraits: classes::Portraits::default(),
            mobile,
            clavier: false,
            encoche: None,
            essais_encoche: 0,
            defilement: Defilement::default(),
            fenetre_habillee: mobile,
            messagerie: messagerie::Messagerie {
                lus,
                depuis_ms,
                ..Default::default()
            },
            veille_lancee: false,
        }
    }
}

impl eframe::App for Appli {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if !self.fenetre_habillee {
            habiller_fenetre(frame);
            self.fenetre_habillee = true;
        }
        // Les durées affichées avancent même sans nouvelle donnée.
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
        self.suivre_mps(ctx);
        #[cfg(target_os = "android")]
        if !self.veille_lancee && self.reglages.valider().is_ok() {
            if let Some(app) = ANDROID.get() {
                notif::veille(app, &self.reglages.url, &self.reglages.bot);
            }
            self.veille_lancee = true;
        }
        // Windows peut agrandir la fenêtre malgré sa taille fixe (aimantation, changement d'échelle) : je la recale.
        let taille = ctx.input(|i| i.viewport().inner_rect.map(|r| r.size()));
        if !self.mobile
            && taille.is_some_and(|t| (t.x - LARGEUR).abs() > 0.5 || (t.y - HAUTEUR).abs() > 0.5)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(LARGEUR, HAUTEUR)));
        }

        let mut actions = Vec::new();
        if self.mobile {
            // Le bouton (ou geste) retour d'Android : il remonte d'un cran, d'une conversation à la liste des MP,
            // de la liste au tableau de bord ; il ferme aussi une confirmation ou les réglages.
            // Le retour compté côté Java ne réveille pas l'interface : sur une page qu'il referme, je relis souvent.
            if self.messagerie.ouverte || self.montrer_reglages || self.a_confirmer.is_some() {
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
            }
            let en_arriere = retours_android() > 0
                || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            if en_arriere {
                if self.a_confirmer.is_some() {
                    self.a_confirmer = None;
                } else if self.montrer_reglages {
                    self.montrer_reglages = false;
                } else if self.messagerie.avec.is_some() {
                    self.messagerie.avec = None;
                    self.messagerie.brouillon.clear();
                } else if self.messagerie.ouverte {
                    self.messagerie.ouverte = false;
                } else {
                    arriere_plan_android();
                }
                ctx.request_repaint();
            }
            // Android ne connaît l'encoche qu'une fois la fenêtre attachée : je redemande, une fois par image,
            // pendant les 300 premières.
            if self.encoche.is_none() && self.essais_encoche < 300 {
                self.essais_encoche += 1;
                self.encoche = encoche_haut().map(|px| px / ctx.pixels_per_point());
                ctx.request_repaint();
            }
            let encoche = self.encoche.unwrap_or(0.0);
            let voulu = self.defilement.avancer(ctx);
            let mut decalage = self.defilement.decalage;
            egui::CentralPanel::default()
                .frame(egui::Frame::default().fill(PAGE))
                .show(ctx, |ui| {
                    let p = self.partage.lock().unwrap();
                    let d = &p.donnees;
                    if self.choix.is_none() {
                        self.choix = d.bot.as_ref().and_then(|b| b.paquet.clone());
                    }
                    let classe = d.tableau.as_ref().and_then(|t| t.perso.classe);
                    let portrait = classe.and_then(|c| self.portraits.portrait(ctx, c));
                    let non_lus = self.messagerie.non_lus(&d.mps);
                    if self.messagerie.ouverte {
                        let connecte = d.bot.as_ref().is_some_and(|b| b.reseau == "connected");
                        let (envoi, decal) = page_messages_mobile(
                            ui,
                            &mut self.messagerie,
                            &d.mps,
                            connecte,
                            encoche,
                            voulu,
                        );
                        decalage = decal;
                        if let Some((a, texte)) = envoi {
                            actions.push(Action::EnvoyerMp(a, texte));
                        }
                    } else {
                        (actions, decalage) = page_mobile(
                            ui,
                            d,
                            &mut self.choix,
                            &mut self.tout_le_journal,
                            &mut self.onglet_ventes,
                            portrait.as_ref(),
                            encoche,
                            voulu,
                            non_lus,
                        );
                    }
                    retour(ctx, d);
                });
            self.defilement.constater(decalage, voulu);
        } else {
            egui::CentralPanel::default()
                .frame(egui::Frame::default().fill(PAGE))
                .show(ctx, |ui| {
                    let p = self.partage.lock().unwrap();
                    let d = &p.donnees;
                    if self.choix.is_none() {
                        self.choix = d.bot.as_ref().and_then(|b| b.paquet.clone());
                    }
                    let o = ui.max_rect().min;
                    let r = |x0: f32, y0: f32, x1: f32, y1: f32| {
                        Rect::from_min_max(o + vec2(x0, y0), o + vec2(x1, y1))
                    };
                    let droite = LARGEUR - MARGE;
                    let x_milieu = MARGE + GAUCHE;

                    // Toute la barre du haut déplace la fenêtre ; les boutons, posés par-dessus, gardent leurs clics.
                    let haut = ui.interact(
                        r(0.0, 0.0, LARGEUR, 46.0),
                        ui.id().with("deplacer"),
                        Sense::drag(),
                    );
                    if haut.drag_started_by(egui::PointerButton::Primary) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    let non_lus = self.messagerie.non_lus(&d.mps);
                    actions = barre_outils(
                        ui,
                        r(MARGE, 10.0, droite - 80.0, 40.0),
                        d,
                        &mut self.choix,
                        non_lus,
                    );
                    boutons_fenetre(ui, ctx, r(droite - 66.0, 10.0, droite, 40.0));
                    let classe = d.tableau.as_ref().and_then(|t| t.perso.classe);
                    let portrait = classe.and_then(|c| self.portraits.portrait(ctx, c));
                    profil(ui, r(MARGE, 50.0, droite, 136.0), d, portrait.as_ref());
                    en_cours(ui, r(MARGE, 146.0, droite, 204.0), d, false);
                    let vue = Vue::de(d.tableau.as_ref());
                    chiffres(
                        ui,
                        r(MARGE, 214.0, droite, 280.0),
                        d.tableau.as_ref(),
                        vue,
                        4,
                    );
                    graphique(
                        ui,
                        r(MARGE, 290.0, x_milieu, 458.0),
                        d.tableau.as_ref(),
                        vue,
                    );
                    butin(
                        ui,
                        r(x_milieu + GOUTTIERE, 290.0, droite, 458.0),
                        d.tableau.as_ref(),
                        vue,
                        &mut self.onglet_ventes,
                    );
                    journal(
                        ui,
                        r(MARGE, 468.0, droite, HAUTEUR - MARGE),
                        d,
                        &mut self.tout_le_journal,
                    );
                    retour(ctx, d);
                });
        }

        for a in actions {
            match a {
                Action::Reglages => {
                    self.montrer_reglages = !self.montrer_reglages;
                    self.brouillon = self.reglages.clone();
                }
                Action::RelirePaquets => {
                    self.partage.lock().unwrap().relire_paquets = true;
                    self.rafraichir.store(true, Ordering::Relaxed);
                }
                Action::Confirmer(c) => self.a_confirmer = Some(c),
                Action::Envoyer(c) => donnees::commander(
                    self.partage.clone(),
                    self.rafraichir.clone(),
                    ctx.clone(),
                    c,
                ),
                Action::Messages => {
                    self.messagerie.ouverte = !self.messagerie.ouverte;
                    self.defilement = Defilement::default();
                }
                Action::EnvoyerMp(a, texte) => donnees::envoyer_mp(
                    self.partage.clone(),
                    self.rafraichir.clone(),
                    ctx.clone(),
                    a,
                    texte,
                ),
            }
        }

        // La fenêtre des MP du PC, sous la barre d'outils, à droite.
        if !self.mobile && self.messagerie.ouverte {
            let mut ouverte = true;
            let mut envoi = None;
            egui::Window::new("Messages privés")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .fixed_size(vec2(400.0, 520.0))
                .anchor(Align2::RIGHT_TOP, vec2(-MARGE, 50.0))
                .frame(egui::Frame::window(&ctx.style()).inner_margin(14.0))
                .show(ctx, |ui| {
                    let p = self.partage.lock().unwrap();
                    let connecte = p
                        .donnees
                        .bot
                        .as_ref()
                        .is_some_and(|b| b.reseau == "connected");
                    let (e, fermer) = messagerie::dessiner(
                        ui,
                        &mut self.messagerie,
                        &p.donnees.mps,
                        connecte,
                        false,
                    );
                    envoi = e;
                    ouverte &= !fermer;
                });
            self.messagerie.ouverte = ouverte;
            if let Some((a, texte)) = envoi {
                donnees::envoyer_mp(
                    self.partage.clone(),
                    self.rafraichir.clone(),
                    ctx.clone(),
                    a,
                    texte,
                );
            }
        }

        if let Some(c) = self.a_confirmer.clone() {
            let relais = self
                .partage
                .lock()
                .unwrap()
                .donnees
                .bot
                .as_ref()
                .is_some_and(|b| b.relais);
            let mut fermer = false;
            let ecran = ctx.screen_rect().width();
            egui::Window::new("Déconnecter le bot ?")
                .collapsible(false)
                .resizable(false)
                .max_width(if self.mobile { ecran - 2.0 * MARGE_MOBILE - 36.0 } else { f32::INFINITY })
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .frame(egui::Frame::window(&ctx.style()).inner_margin(18.0))
                .show(ctx, |ui| {
                    ui.label(if relais {
                        "Le script s'arrête, et ta partie DOFUS relayée par Asterobot est coupée aussi."
                    } else {
                        "Le script s'arrête et le personnage quitte le jeu."
                    });
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(egui::RichText::new("Déconnecter").color(PAGE)).fill(ROUGE)).clicked() {
                            donnees::commander(self.partage.clone(), self.rafraichir.clone(), ctx.clone(), c.clone());
                            fermer = true;
                        }
                        if ui.button("Annuler").clicked() {
                            fermer = true;
                        }
                    });
                });
            if fermer {
                self.a_confirmer = None;
            }
        }

        if self.montrer_reglages {
            let mut ouvert = true;
            let mut appliquer = false;
            let mobile = self.mobile;
            let largeur_mobile = ctx.screen_rect().width() - 2.0 * MARGE_MOBILE - 32.0;
            egui::Window::new("Réglages")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .anchor(
                    if mobile {
                        Align2::CENTER_TOP
                    } else {
                        Align2::RIGHT_TOP
                    },
                    vec2(
                        if mobile { 0.0 } else { -MARGE },
                        if mobile { 60.0 } else { 46.0 },
                    ),
                )
                .frame(egui::Frame::window(&ctx.style()).inner_margin(16.0))
                .show(ctx, |ui| {
                    let ((), fermer) = avec_entete(ui, "Réglages", mobile, |ui| {
                        if mobile {
                            // Sur le téléphone, chaque libellé au-dessus de son champ, sur toute la largeur.
                            ui.set_width(largeur_mobile);
                            ui.label(egui::RichText::new("Adresse d'Asterobot").color(TEXTE_2));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.brouillon.url)
                                    .desired_width(f32::INFINITY),
                            );
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new("Nom du bot").color(TEXTE_2));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.brouillon.bot)
                                    .desired_width(f32::INFINITY),
                            );
                        } else {
                            egui::Grid::new("reglages")
                                .num_columns(2)
                                .spacing([12.0, 8.0])
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new("Adresse d'Asterobot").color(TEXTE_2),
                                    );
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.brouillon.url)
                                            .desired_width(300.0),
                                    );
                                    ui.end_row();
                                    ui.label(egui::RichText::new("Nom du bot").color(TEXTE_2));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.brouillon.bot)
                                            .desired_width(300.0),
                                    );
                                    ui.end_row();
                                });
                        }
                        ui.add_space(10.0);
                        let valide = self.brouillon.valider();
                        if let Err(message) = &valide {
                            ui.label(egui::RichText::new(*message).color(TEXTE_2));
                        }
                        if ui
                            .add_enabled(
                                valide.is_ok(),
                                egui::Button::new(egui::RichText::new("Appliquer").color(PAGE))
                                    .fill(BLEU),
                            )
                            .clicked()
                        {
                            appliquer = true;
                        }
                    });
                    ouvert &= !fermer;
                });
            if let Some(cible) = self.brouillon.valider().ok().filter(|_| appliquer) {
                let meme_bot = cible == self.reglages;
                self.reglages = cible;
                if !meme_bot {
                    self.messagerie = messagerie::Messagerie {
                        depuis_ms: maintenant_ms(),
                        ..Default::default()
                    };
                    self.choix = None;
                    self.a_confirmer = None;
                    self.tout_le_journal = false;
                }
                let mut p = self.partage.lock().unwrap();
                p.reglages = self.reglages.clone();
                p.relire_paquets = true;
                p.lire_chat_jusqua = 0;
                let mps = if meme_bot {
                    std::mem::take(&mut p.donnees.mps)
                } else {
                    Vec::new()
                };
                p.donnees = Donnees {
                    mps,
                    ..Default::default()
                };
                p.mps_charges = false;
                p.mps_connu_ms = p.donnees.mps.iter().map(|m| m.heure_ms).max().unwrap_or(0);
                drop(p);
                self.veille_lancee = false;
                self.rafraichir.store(true, Ordering::Relaxed);
                ouvert = false;
            }
            self.montrer_reglages = ouvert;
        }

        if self.mobile {
            let veut = ctx.wants_keyboard_input();
            if veut != self.clavier {
                montrer_clavier(veut);
                self.clavier = veut;
            }
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.reglages);
        eframe::set_value(storage, CLE_MPS, &self.partage.lock().unwrap().donnees.mps);
        eframe::set_value(
            storage,
            CLE_LUS,
            &(&self.messagerie.lus, self.messagerie.depuis_ms),
        );
    }
}

impl Appli {
    /// Dit au fil de lecture si la fenêtre est à l'écran, annonce les MP arrivés (dans l'appli : les notifications
    /// du système viennent du fil de lecture sur le PC, du service de veille sur le téléphone) et rend son texte à
    /// un MP refusé.
    fn suivre_mps(&mut self, ctx: &egui::Context) {
        let premier_plan = ctx.input(|i| {
            i.viewport().focused.unwrap_or(true) && !i.viewport().minimized.unwrap_or(false)
        });
        let mut p = self.partage.lock().unwrap();
        p.premier_plan = premier_plan;
        p.image_ms = maintenant_ms();
        let nouveaux = std::mem::take(&mut p.donnees.mps_nouveaux);
        if let Some(m) = nouveaux
            .iter()
            .rev()
            .find(|m| !self.messagerie.regarde(&m.avec))
        {
            let qui = if m.staff {
                format!("Message d'un modérateur : {}", m.avec)
            } else {
                format!("Nouveau MP de {}", m.avec)
            };
            p.donnees.retour = Some((qui, true, std::time::Instant::now()));
        }
        if let Some((a, texte, pourquoi)) = p.donnees.mp_rate.take() {
            if self.messagerie.regarde(&a) && self.messagerie.brouillon.is_empty() {
                self.messagerie.brouillon = texte;
            }
            p.donnees.retour = Some((
                format!("MP non envoyé : {pourquoi}."),
                false,
                std::time::Instant::now(),
            ));
        }
    }
}

/// La vue que le script a choisie.
#[derive(Clone, Copy, PartialEq)]
enum Vue {
    Combat,
    Recolte,
    Vente,
}

impl Vue {
    fn de(t: Option<&Tableau>) -> Vue {
        match t {
            Some(t) if t.genre == "recolte" => Vue::Recolte,
            Some(t) if t.genre == "vente" => Vue::Vente,
            _ => Vue::Combat,
        }
    }
}

// ---------- Dessin ----------

/// Écrit un texte et rend sa largeur.
fn ecrire(
    p: &Painter,
    pos: Pos2,
    ancre: Align2,
    texte: &str,
    font: FontId,
    couleur: Color32,
) -> f32 {
    p.text(pos, ancre, texte, font, couleur).width()
}

fn largeur(p: &Painter, texte: &str, font: &FontId) -> f32 {
    p.layout_no_wrap(texte.to_string(), font.clone(), TEXTE)
        .size()
        .x
}

/// Coupe un texte avec « … » pour qu'il tienne dans `max` points.
fn ajuster(p: &Painter, texte: &str, font: &FontId, max: f32) -> String {
    if largeur(p, texte, font) <= max {
        return texte.to_string();
    }
    let mut s: Vec<char> = texte.chars().collect();
    while !s.is_empty() {
        s.pop();
        let essai = format!("{}…", s.iter().collect::<String>().trim_end());
        if largeur(p, &essai, font) <= max {
            return essai;
        }
    }
    String::new()
}

/// Une couleur entre `a` (t = 0) et `b` (t = 1), opaque.
fn melange(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Couleur d'une jauge selon son état : 0 = mauvais (rouge), 0,5 = moyen (ambre), 1 = bon (vert).
fn couleur_etat(bon: f32) -> Color32 {
    let b = bon.clamp(0.0, 1.0);
    if b < 0.5 {
        melange(ROUGE, AMBRE, b * 2.0)
    } else {
        melange(AMBRE, VERT, (b - 0.5) * 2.0)
    }
}

fn fond_carte(ui: &Ui, r: Rect) {
    ui.painter().rect_filled(r, ARRONDI, CARTE);
    ui.painter().rect_stroke(
        r,
        ARRONDI,
        Stroke::new(1.0_f32, BORDURE),
        StrokeKind::Inside,
    );
}

fn titre_carte(ui: &Ui, r: Rect, titre: &str) {
    ecrire(
        ui.painter(),
        r.min + vec2(PADDING + 2.0, 14.0),
        Align2::LEFT_TOP,
        titre,
        gras(14.0),
        TEXTE,
    );
}

fn message_vide(ui: &Ui, r: Rect, texte: &str) {
    let p = ui.painter();
    let t = ajuster(p, texte, &normal(12.5), r.width() - 2.0 * PADDING);
    ecrire(
        p,
        r.center() + vec2(0.0, 10.0),
        Align2::CENTER_CENTER,
        &t,
        normal(12.5),
        TEXTE_2,
    );
}

/// Le milieu des lettres d'un texte centré sur `y` : la boîte du texte garde de la place au-dessus pour
/// les accents, donc les lettres sont un dixième de leur taille plus bas que son milieu.
fn milieu_lettres(y: f32, taille: f32) -> f32 {
    y + taille * 0.1
}

/// Une pastille : fond teinté, point de couleur, libellé ; rend son rectangle.
fn pastille(p: &Painter, gauche: Pos2, couleur: Color32, texte: &str) -> Rect {
    let w = largeur(p, texte, &gras(12.0)) + 30.0;
    let r = Rect::from_min_size(gauche, vec2(w, 22.0));
    p.rect_filled(r, 11.0, melange(CARTE, couleur, 0.18));
    let y = r.center().y;
    p.circle_filled(pos2(r.left() + 11.0, milieu_lettres(y, 12.0)), 3.5, couleur);
    ecrire(
        p,
        pos2(r.left() + 20.0, y),
        Align2::LEFT_CENTER,
        texte,
        gras(12.0),
        melange(TEXTE, couleur, 0.35),
    );
    r
}

/// Une pastille sans point, terminée par un « i » cerclé : son survol montre plus de détails.
fn pastille_info(p: &Painter, gauche: Pos2, couleur: Color32, texte: &str) -> Rect {
    let w = largeur(p, texte, &gras(12.0)) + 40.0;
    let r = Rect::from_min_size(gauche, vec2(w, 22.0));
    p.rect_filled(r, 11.0, melange(CARTE, couleur, 0.18));
    let y = r.center().y;
    let encre = melange(TEXTE, couleur, 0.35);
    ecrire(
        p,
        pos2(r.left() + 11.0, y),
        Align2::LEFT_CENTER,
        texte,
        gras(12.0),
        encre,
    );
    let c = pos2(r.right() - 15.0, y);
    p.circle_stroke(c, 6.0, Stroke::new(1.3_f32, couleur));
    p.circle_filled(pos2(c.x, c.y - 2.8), 1.0, couleur);
    p.line_segment(
        [pos2(c.x, c.y - 0.8), pos2(c.x, c.y + 3.2)],
        Stroke::new(1.5_f32, couleur),
    );
    r
}

/// Jauge épaisse aux bouts ronds ; `repere` en fraction.
fn jauge(p: &Painter, r: Rect, frac: f32, couleur: Color32, piste: Color32, repere: Option<f32>) {
    let rayon = r.height() / 2.0;
    p.rect_filled(r, rayon, piste);
    let f = frac.clamp(0.0, 1.0);
    if f > 0.0 {
        let plein = Rect::from_min_max(
            r.min,
            pos2(r.left() + (r.width() * f).max(r.height()), r.bottom()),
        );
        p.rect_filled(plein, rayon, couleur);
    }
    if let Some(m) = repere {
        let x = r.left() + r.width() * m.clamp(0.0, 1.0);
        p.line_segment(
            [pos2(x, r.top() - 4.0), pos2(x, r.bottom() + 4.0)],
            Stroke::new(2.0_f32, TEXTE),
        );
    }
}

/// Un rond de couleur avec un symbole au centre.
fn icone(p: &Painter, centre: Pos2, rayon: f32, fond: Color32, symbole: &str, couleur: Color32) {
    p.circle_filled(centre, rayon, fond);
    // Les emojis (🚶, 💰…) sont dessinés plus petits que les symboles (⚔, ✔…) : je les grossis.
    let taille = if symbole.chars().any(|c| c as u32 >= 0x1F000) {
        rayon * 1.25
    } else {
        rayon
    };
    let g = p.layout_no_wrap(symbole.to_string(), normal(taille), couleur);
    symbole_centre(p, centre, g, symbole == "▶", couleur);
}

/// Le rectangle de l'encre d'un texte mis en page, depuis son coin haut gauche. Sa boîte, elle, garde de la place
/// pour les accents et les jambages : un symbole centré sur sa boîte paraît décalé.
fn encre(g: &egui::Galley) -> Option<Rect> {
    g.rows
        .iter()
        .flat_map(|r| r.glyphs.iter())
        .filter(|x| !x.uv_rect.is_nothing())
        .map(|x| Rect::from_min_size(x.pos + x.uv_rect.offset, x.uv_rect.size))
        .reduce(|a, b| a.union(b))
}

/// Dessine un symbole déjà mis en page, son encre centrée sur `centre`. Un triangle (▶) paraît centré quand il est
/// un peu à droite du milieu de sa boîte : son poids est du côté plat.
fn symbole_centre(
    p: &Painter,
    centre: Pos2,
    g: std::sync::Arc<egui::Galley>,
    triangle: bool,
    couleur: Color32,
) {
    let e = encre(&g).unwrap_or(g.rect);
    let mut milieu = e.center();
    if triangle {
        milieu.x -= e.width() * 0.09;
    }
    p.galley(centre - milieu.to_vec2(), g, couleur);
}

/// Le contenu d'une fenêtre sous un en-tête : son titre, et une croix dans une case assez grande pour le doigt (celle
/// d'egui est minuscule). La case se place au bord droit une fois le contenu dessiné, sans élargir la fenêtre.
/// Rend ce que rend `contenu`, et vrai si on a cliqué la croix.
fn avec_entete<R>(
    ui: &mut Ui,
    titre: &str,
    mobile: bool,
    contenu: impl FnOnce(&mut Ui) -> R,
) -> (R, bool) {
    let cote = if mobile { 40.0 } else { 30.0 };
    let font = gras(if mobile { 17.0 } else { 15.0 });
    let titre_largeur = largeur(ui.painter(), titre, &font);
    let (_, rangee) = ui.allocate_space(vec2(titre_largeur + 16.0 + cote, cote));
    ui.add_space(8.0);
    let r = contenu(ui);
    let case = Rect::from_min_size(
        pos2(ui.min_rect().right() - cote, rangee.top()),
        vec2(cote, cote),
    );
    let rep = ui
        .interact(case, ui.id().with(("fermer", titre)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    ecrire(
        p,
        pos2(rangee.left(), rangee.center().y),
        Align2::LEFT_CENTER,
        titre,
        font,
        TEXTE,
    );
    let fond = if rep.hovered() || rep.is_pointer_button_down_on() {
        melange(CARTE_2, ROUGE, 0.4)
    } else {
        CARTE_2
    };
    p.rect_filled(case, 8.0, fond);
    p.rect_stroke(case, 8.0, Stroke::new(1.0_f32, BORDURE), StrokeKind::Inside);
    let c = case.center();
    let d = cote * 0.16;
    let trait_ = Stroke::new(if mobile { 2.0 } else { 1.6_f32 }, TEXTE);
    p.line_segment([c + vec2(-d, -d), c + vec2(d, d)], trait_);
    p.line_segment([c + vec2(-d, d), c + vec2(d, -d)], trait_);
    (r, rep.clicked())
}

// ---------- Blocs ----------

#[cfg(not(windows))]
fn habiller_fenetre(_frame: &eframe::Frame) {}

/// Windows 11 : coins arrondis et bordure discrète pour la fenêtre sans barre de titre. Sans effet ailleurs.
#[cfg(windows)]
fn habiller_fenetre(frame: &eframe::Frame) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };
    let Ok(poignee) = frame.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(w) = poignee.as_raw() else {
        return;
    };
    let hwnd = w.hwnd.get() as windows_sys::Win32::Foundation::HWND;
    let coins = DWMWCP_ROUND;
    // COLORREF : 0x00BBGGRR.
    let bordure = (BORDURE.b() as u32) << 16 | (BORDURE.g() as u32) << 8 | BORDURE.r() as u32;
    // SAFETY : hwnd est la fenêtre vivante de l'application ; chaque valeur est un entier de 4 octets.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&coins as *const i32).cast(),
            4,
        );
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            (&bordure as *const u32).cast(),
            4,
        );
    }
}

/// Réduire et fermer, à droite de la barre d'outils.
fn boutons_fenetre(ui: &mut Ui, ctx: &egui::Context, r: Rect) {
    let p = ui.painter().clone();
    p.line_segment(
        [
            pos2(r.left() - 6.0, r.top() + 6.0),
            pos2(r.left() - 6.0, r.bottom() - 6.0),
        ],
        Stroke::new(1.0_f32, BORDURE),
    );
    let cote = r.height();
    let reduire = Rect::from_min_size(
        pos2(r.right() - 2.0 * cote - 6.0, r.top()),
        vec2(cote, cote),
    );
    let fermer = Rect::from_min_size(pos2(r.right() - cote, r.top()), vec2(cote, cote));
    for (zone, est_fermer) in [(reduire, false), (fermer, true)] {
        let rep = ui
            .interact(zone, ui.id().with(("fenetre", est_fermer)), Sense::click())
            .on_hover_text(if est_fermer { "Fermer" } else { "Réduire" });
        let survol = rep.hovered();
        if survol {
            p.rect_filled(zone, 8.0, if est_fermer { ROUGE } else { CARTE_2 });
        }
        let c = zone.center();
        let trait_ = Stroke::new(1.5_f32, if survol { TEXTE } else { TEXTE_2 });
        if est_fermer {
            p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], trait_);
            p.line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], trait_);
        } else {
            p.line_segment([c + vec2(-6.0, 0.0), c + vec2(6.0, 0.0)], trait_);
        }
        if rep.clicked() {
            ctx.send_viewport_cmd(if est_fermer {
                egui::ViewportCommand::Close
            } else {
                egui::ViewportCommand::Minimized(true)
            });
        }
    }
}

/// Ce que la barre d'outils demande à l'application.
enum Action {
    Reglages,
    RelirePaquets,
    Envoyer(Commande),
    Confirmer(Commande),
    /// Ouvrir ou fermer les messages privés.
    Messages,
    /// Envoyer un MP : à qui, le texte.
    EnvoyerMp(String, String),
}

/// Le bouton des messages privés, en bleu avec leur nombre quand il y en a de non lus.
fn bouton_messages(ui: &mut Ui, non_lus: usize) -> bool {
    let (couleur, fond) = if non_lus > 0 {
        (Some(PAGE), Some(BLEU))
    } else {
        (Some(TEXTE), Some(CARTE_2))
    };
    bouton_symbole(
        ui,
        "✉",
        (non_lus > 0).then(|| non_lus.to_string()),
        couleur,
        fond,
    )
    .on_hover_text("Messages privés")
    .clicked()
}

fn bouton_reglages(ui: &mut Ui) -> egui::Response {
    bouton_symbole(ui, "⚙", None, None, None)
}

/// Un bouton à symbole (✉, ⚙), suivi d'un nombre s'il y en a un. Les symboles ont tous l'encombrement de la roue
/// dentée : dans la police, l'enveloppe est bien plus petite qu'elle. Chacun est centré sur son encre.
fn bouton_symbole(
    ui: &mut Ui,
    symbole: &str,
    nombre: Option<String>,
    couleur: Option<Color32>,
    fond: Option<Color32>,
) -> egui::Response {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let p = ui.painter().clone();
    let roue = p.layout_no_wrap("⚙".into(), font.clone(), TEXTE);
    let cible = encre(&roue).map_or(roue.size().x, |e| e.width());
    let essai = p.layout_no_wrap(symbole.into(), font.clone(), TEXTE);
    // L'enveloppe, plus large que haute, un peu plus large que la roue pour paraître aussi grande.
    let largeur_voulue = if symbole == "⚙" {
        cible
    } else {
        cible * 1.12
    };
    let taille = encre(&essai).map_or(font.size, |e| {
        font.size * largeur_voulue / e.width().max(1.0)
    });
    let ecart = 6.0;
    let nombre_largeur = nombre
        .as_ref()
        .map_or(0.0, |n| ecart + largeur(&p, n, &font));
    let place = roue.size().x.max(largeur_voulue);
    let pad = ui.spacing().button_padding;
    let min = vec2(
        place + nombre_largeur + 2.0 * pad.x,
        ui.spacing()
            .interact_size
            .y
            .max(roue.size().y + 2.0 * pad.y),
    );
    let mut bouton = egui::Button::new("").min_size(min);
    if let Some(f) = fond {
        bouton = bouton.fill(f);
    }
    let rep = ui.add(bouton);
    let encre_couleur = couleur.unwrap_or_else(|| ui.style().interact(&rep).text_color());
    let r = rep.rect;
    let gauche = r.center().x - (place + nombre_largeur) / 2.0;
    let g = p.layout_no_wrap(
        symbole.into(),
        FontId::new(taille, font.family.clone()),
        encre_couleur,
    );
    symbole_centre(
        &p,
        pos2(gauche + place / 2.0, r.center().y),
        g,
        false,
        encre_couleur,
    );
    if let Some(n) = nombre {
        ecrire(
            &p,
            pos2(gauche + place + ecart, r.center().y),
            Align2::LEFT_CENTER,
            &n,
            font,
            encre_couleur,
        );
    }
    rep
}

/// Paquet (liste, Lancer, Pause, Décharger) à gauche ; connexion et réglages à droite.
fn barre_outils(
    ui: &mut Ui,
    r: Rect,
    d: &Donnees,
    choix: &mut Option<(String, String)>,
    non_lus: usize,
) -> Vec<Action> {
    let mut actions = Vec::new();
    let bot = d.bot.as_ref();
    let occupe = d.commande_en_cours;
    let reseau = bot.map(|b| b.reseau.as_str()).unwrap_or("");
    let connecte = reseau == "connected";
    let actif = bot.is_some_and(|b| b.script_actif);
    let charge = bot.and_then(|b| b.paquet.clone());

    // À gauche : le paquet.
    let gauche = Rect::from_min_max(r.min, pos2(r.left() + 600.0, r.bottom()));
    let mut g = ui.new_child(
        UiBuilder::new()
            .max_rect(gauche)
            .layout(Layout::left_to_right(Align::Center)),
    );
    g.spacing_mut().item_spacing.x = 8.0;
    g.label(egui::RichText::new("Paquet").color(TEXTE_2));
    let texte = match choix {
        Some((n, _)) => n.clone(),
        None => "Choisir un paquet".into(),
    };
    let liste = egui::ComboBox::from_id_salt("paquet")
        .width(180.0)
        .selected_text(texte)
        .show_ui(&mut g, |ui| {
            if d.paquets.is_empty() {
                ui.label(egui::RichText::new("Aucun paquet installé").color(TEXTE_2));
            }
            for p in &d.paquets {
                let nom = if Some(p) == charge.as_ref() {
                    format!("{}  (chargé)", p.0)
                } else {
                    p.0.clone()
                };
                ui.selectable_value(choix, Some(p.clone()), nom);
            }
        });
    if liste.response.clicked() {
        actions.push(Action::RelirePaquets);
    }
    g.add_space(4.0);
    let lancer = connecte && choix.is_some() && !(actif && *choix == charge) && !occupe;
    let bouton_lancer = egui::Button::new(egui::RichText::new("▶  Lancer").color(if lancer {
        PAGE
    } else {
        TEXTE_2
    }))
    .fill(if lancer { VERT } else { CARTE_2 });
    let b = g
        .add_enabled(lancer, bouton_lancer)
        .on_disabled_hover_text(if !connecte {
            "Le bot doit être connecté."
        } else if choix.is_none() {
            "Choisis d'abord un paquet."
        } else {
            "Ce paquet tourne déjà."
        });
    if b.clicked() {
        if let Some((n, v)) = choix.clone() {
            actions.push(Action::Envoyer(Commande::Lancer(n, v)));
        }
    }
    if g.add_enabled(actif && !occupe, egui::Button::new("⏸  Pause"))
        .on_hover_text("Arrête le script sans déconnecter le personnage.")
        .clicked()
    {
        actions.push(Action::Envoyer(Commande::Pause));
    }
    if g.add_enabled(
        charge.is_some() && !occupe,
        egui::Button::new("⏏  Décharger"),
    )
    .on_hover_text("Arrête le script et retire le paquet du bot.")
    .clicked()
    {
        actions.push(Action::Envoyer(Commande::Decharger));
    }

    // À droite : réglages et connexion.
    let droite = Rect::from_min_max(pos2(r.right() - 360.0, r.top()), r.max);
    let mut dr = ui.new_child(
        UiBuilder::new()
            .max_rect(droite)
            .layout(Layout::right_to_left(Align::Center)),
    );
    dr.spacing_mut().item_spacing.x = 8.0;
    if bouton_reglages(&mut dr).on_hover_text("Réglages").clicked() {
        actions.push(Action::Reglages);
    }
    if bouton_messages(&mut dr, non_lus) {
        actions.push(Action::Messages);
    }
    if bot.is_some() {
        if matches!(reseau, "disconnected" | "") {
            if dr
                .add_enabled(!occupe, egui::Button::new("Attendre le jeu"))
                .on_hover_text(
                    "Asterobot attend que tu lances DOFUS, puis relaie ta partie (MITM).",
                )
                .clicked()
            {
                actions.push(Action::Envoyer(Commande::Attendre));
            }
            if bot.is_some_and(|b| b.compte)
                && dr
                    .add_enabled(
                        !occupe,
                        egui::Button::new(egui::RichText::new("Connecter").color(PAGE)).fill(BLEU),
                    )
                    .on_hover_text("Le bot se connecte seul avec son compte.")
                    .clicked()
            {
                actions.push(Action::Envoyer(Commande::Connecter));
            }
        } else if dr
            .add_enabled(!occupe, egui::Button::new("Déconnecter"))
            .clicked()
        {
            actions.push(Action::Confirmer(Commande::Deconnecter));
        }
    }
    actions
}

/// L'état de la connexion : couleur, libellé, explication au survol.
fn connexion(d: &Donnees) -> (Color32, &'static str, Option<String>) {
    match (&d.erreur, d.bot.as_ref()) {
        (Some(e), _) => (ROUGE, "Asterobot injoignable", Some(e.clone())),
        (None, Some(b)) => match b.reseau.as_str() {
            "connected" if b.relais => (
                VERT,
                "MITM",
                Some("Partie relayée : le bot passe par ton client DOFUS.".into()),
            ),
            "connected" => (
                VERT,
                "Socket",
                Some("Le bot est connecté seul, sans client DOFUS.".into()),
            ),
            "waitingForClient" => (
                AMBRE,
                "En attente du jeu",
                Some("Lance DOFUS : Asterobot relaiera ta partie.".into()),
            ),
            "connecting" | "loginConnected" => (AMBRE, "Connexion en cours", None),
            "awaitingLoginAnswer" => (
                AMBRE,
                "Choix du serveur",
                Some("Asterobot attend qu'on choisisse un serveur, dans Asteroboard.".into()),
            ),
            _ => match &b.erreur_connexion {
                Some(e) => (ROUGE, "Échec de connexion", Some(e.clone())),
                None => (GRIS, "Déconnecté", None),
            },
        },
        (None, None) => (GRIS, "Connexion…", None),
    }
}

/// Le pseudo du personnage qui joue, parmi ceux du compte sur le serveur de la session : celui de sa classe
/// et de son niveau ; à égalité, le dernier connecté.
fn pseudo(d: &Donnees) -> Option<String> {
    let pe = d.tableau.as_ref().map(|t| &t.perso);
    let classe = pe.and_then(|pe| pe.classe);
    let niveau = pe.and_then(|pe| pe.niveau);
    d.bot
        .as_ref()?
        .personnages
        .iter()
        .max_by_key(|c| {
            let meme_classe = classe.is_some_and(|id| classes::meme_classe(id, &c.classe));
            let ecart = niveau.map(|n| -(n - c.niveau).abs()).unwrap_or(0);
            (meme_classe, ecart, c.derniere.clone())
        })
        .map(|c| c.nom.clone())
}

/// Le personnage : portrait de classe, pseudo, niveau, position, connexion, énergie, vie, pods et kamas.
fn profil(ui: &mut Ui, r: Rect, d: &Donnees, portrait: Option<&egui::TextureHandle>) {
    fond_carte(ui, r);
    let p = ui.painter().clone();
    let t = d.tableau.as_ref();
    let pe = t.map(|t| &t.perso);
    let (couleur, etat, aide) = connexion(d);

    // Portrait dans un anneau à la couleur de la connexion.
    let centre = pos2(r.left() + PADDING + 34.0, r.center().y);
    p.circle_filled(centre, 37.5, melange(CARTE, couleur, 0.25));
    p.circle_stroke(centre, 35.5, Stroke::new(3.0_f32, couleur));
    let disque = Rect::from_center_size(centre, vec2(62.0, 62.0));
    match portrait {
        Some(tex) => {
            egui::Image::from_texture(egui::load::SizedTexture::from_handle(tex))
                .corner_radius(CornerRadius::same(31))
                .paint_at(ui, disque);
        }
        None => icone(&p, centre, 31.0, CARTE_2, "?", TEXTE_2),
    }
    let classe = pe.and_then(|pe| pe.classe).and_then(classes::nom);
    ui.interact(disque, ui.id().with("portrait"), Sense::hover())
        .on_hover_text(classe.unwrap_or("La classe s'affiche après le premier combat du script."));

    // Pseudo, niveau et position ; puis connexion et énergie.
    let x = r.left() + PADDING + 86.0;
    let nom = pseudo(d)
        .or(classe.map(String::from))
        .unwrap_or_else(|| "Personnage".into());
    let nom = ajuster(&p, &nom, &gras(19.0), 300.0);
    ecrire(
        &p,
        pos2(x, r.top() + 12.0),
        Align2::LEFT_TOP,
        &nom,
        gras(19.0),
        TEXTE,
    );
    let ligne = match pe {
        None => "Le script ne publie pas le personnage.".to_string(),
        Some(pe) => {
            let niveau = pe.niveau.map(|n| format!("Niveau {n}"));
            let lieu = pe.x.zip(pe.y).map(|(px, py)| match &pe.zone {
                Some(z) => format!("[{px},{py}] {z}"),
                None => format!("[{px},{py}]"),
            });
            [niveau, lieu]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ")
        }
    };
    let ligne = ajuster(&p, &ligne, &normal(12.5), 300.0);
    ecrire(
        &p,
        pos2(x, r.top() + 37.0),
        Align2::LEFT_TOP,
        &ligne,
        normal(12.5),
        TEXTE_2,
    );
    let haut = r.top() + 58.0;
    let pc = pastille(&p, pos2(x, haut), couleur, etat);
    if let Some(a) = aide {
        ui.interact(pc, ui.id().with("connexion"), Sense::hover())
            .on_hover_text(a);
    }
    let mut droite = pc.right();
    if let Some(e) = pe.and_then(|pe| pe.energie) {
        let basse = e < 1000;
        let texte = format!("Énergie {} / {}", entier(e), entier(ENERGIE_MAX));
        let pe_ = pastille(
            &p,
            pos2(droite + 8.0, haut),
            if basse { AMBRE } else { VIOLET },
            &texte,
        );
        droite = pe_.right();
        if basse {
            ui.interact(pe_, ui.id().with("energie"), Sense::hover())
                .on_hover_text("Énergie basse : une défaite de plus peut le rendre fantôme.");
        }
    }
    // Les métiers : une pastille dont le survol ouvre la liste avec les niveaux.
    if let Some(m) = pe.and_then(|pe| pe.metiers.as_ref()) {
        let pm = pastille_info(&p, pos2(droite + 8.0, haut), BLEU, "Métiers");
        ui.interact(pm.expand(2.0), ui.id().with("metiers"), Sense::hover())
            .on_hover_cursor(egui::CursorIcon::Help)
            .on_hover_ui(|ui| liste_metiers(ui, m, 2));
    }

    // Vie et pods.
    let gb = r.left() + 430.0;
    let db = r.right() - 200.0;
    let rangee = |y: f32,
                  nom: &str,
                  valeur: String,
                  pct: f32,
                  couleur: Color32,
                  repere: Option<f32>|
     -> Rect {
        ecrire(&p, pos2(gb, y), Align2::LEFT_CENTER, nom, gras(12.5), TEXTE);
        let wp = ecrire(
            &p,
            pos2(db, y),
            Align2::RIGHT_CENTER,
            &format!("{pct:.0} %"),
            gras(12.5),
            TEXTE,
        );
        ecrire(
            &p,
            pos2(db - wp - 10.0, y),
            Align2::RIGHT_CENTER,
            &valeur,
            normal(12.5),
            TEXTE_2,
        );
        let barre = Rect::from_min_max(pos2(gb, y + 11.0), pos2(db, y + 20.0));
        jauge(
            &p,
            barre,
            pct / 100.0,
            couleur,
            melange(CARTE, couleur, 0.16),
            repere,
        );
        barre
    };
    if let Some((v, m)) = pe.and_then(|pe| pe.vie.zip(pe.vie_max)) {
        let pct = if m > 0 {
            v as f32 * 100.0 / m as f32
        } else {
            0.0
        };
        rangee(
            r.top() + 18.0,
            "Vie",
            format!("{} / {} PV", entier(v), entier(m)),
            pct,
            couleur_etat(pct / 100.0),
            None,
        );
    }
    if let Some((pd, m)) = pe.and_then(|pe| pe.pods.zip(pe.pods_max)) {
        let pct = if m > 0 {
            pd as f32 * 100.0 / m as f32
        } else {
            0.0
        };
        let seuil = t.and_then(|t| t.seuil_banque).map(|s| s as f32);
        let barre = rangee(
            r.top() + 52.0,
            "Pods",
            format!("{} / {}", entier(pd), entier(m)),
            pct,
            couleur_etat(1.0 - pct / 100.0),
            seuil.map(|s| s / 100.0),
        );
        if let Some(s) = seuil {
            ui.interact(barre.expand(6.0), ui.id().with("pods"), Sense::hover())
                .on_hover_text(format!("Le repère marque le retour en banque, à {s:.0} %."));
        }
    }

    // Kamas, et ce qu'ils ont gagné ou perdu depuis le début.
    if let Some(k) = pe.and_then(|pe| pe.kamas) {
        let dr = r.right() - PADDING - 4.0;
        ecrire(
            &p,
            pos2(dr, r.top() + 12.0),
            Align2::RIGHT_TOP,
            &entier(k),
            gras(26.0),
            OR,
        );
        let wk = ecrire(
            &p,
            pos2(dr, r.top() + 52.0),
            Align2::RIGHT_TOP,
            "kamas",
            normal(12.5),
            TEXTE_2,
        );
        let ecart = t
            .and_then(|t| t.kamas_debut)
            .map(|d| k - d)
            .filter(|e| *e != 0);
        if let Some(e) = ecart {
            let (s, c) = if e > 0 {
                (format!("+{}", entier(e)), VERT)
            } else {
                (entier(e), ROUGE)
            };
            ecrire(
                &p,
                pos2(dr - wk - 8.0, r.top() + 52.0),
                Align2::RIGHT_TOP,
                &s,
                gras(12.5),
                c,
            );
        }
    }
}

/// La liste des métiers, ouverte au survol de leur pastille : nom, niveau et une jauge jusqu'au niveau 200.
fn liste_metiers(ui: &mut Ui, metiers: &[(String, i64)], colonnes: usize) {
    ui.label(egui::RichText::new("Métiers").font(gras(13.0)).color(TEXTE));
    if metiers.is_empty() {
        ui.label(egui::RichText::new("Aucun métier.").color(TEXTE_2));
        return;
    }
    ui.add_space(4.0);
    // Sur le PC, deux colonnes, la première remplie d'abord : la liste tient dans la fenêtre. Sur le téléphone, une
    // seule : l'écran est étroit mais haut.
    let lignes = metiers.len().div_ceil(colonnes.clamp(1, 2));
    let case = |ui: &mut Ui, (nom, niveau): &(String, i64)| {
        ui.label(egui::RichText::new(nom).font(normal(12.5)).color(TEXTE));
        ui.label(
            egui::RichText::new(format!("Niv. {niveau}"))
                .font(gras(12.5))
                .color(TEXTE),
        );
        let (r, _) = ui.allocate_exact_size(vec2(60.0, 6.0), Sense::hover());
        let frac = (*niveau as f32 / NIVEAU_METIER_MAX).clamp(0.0, 1.0);
        jauge(
            ui.painter(),
            r,
            frac,
            BLEU,
            melange(CARTE, BLEU, 0.16),
            None,
        );
    };
    egui::Grid::new("metiers")
        .num_columns(7)
        .spacing(vec2(10.0, 4.0))
        .show(ui, |ui| {
            for i in 0..lignes {
                case(ui, &metiers[i]);
                ui.add_space(8.0);
                if let Some(m) = metiers.get(i + lignes) {
                    case(ui, m);
                }
                ui.end_row();
            }
        });
}

/// Le ton du bandeau « En cours ».
#[derive(Clone, Copy)]
enum Ton {
    Actif,
    Combat,
    Alerte,
    Erreur,
    Repos,
}

impl Ton {
    fn couleur(self) -> Color32 {
        match self {
            Ton::Actif => BLEU,
            Ton::Combat => VERT,
            Ton::Alerte => AMBRE,
            Ton::Erreur => ROUGE,
            Ton::Repos => GRIS,
        }
    }
}

/// Le symbole d'une activité, d'après son ton et son titre.
fn symbole(titre: &str, ton: Ton) -> &'static str {
    match ton {
        Ton::Combat => "⚔",
        Ton::Alerte => "⚠",
        Ton::Erreur => "✖",
        Ton::Repos if titre == "En pause" => "⏸",
        Ton::Repos => "⏹",
        Ton::Actif => {
            let t = titre.to_lowercase();
            if t.contains("banque") {
                "💰"
            } else if t.contains("récolte") {
                "✿"
            } else if t.contains("téléport") || t.contains("zaap") {
                "🌀"
            } else if t.contains("déplace") || t.starts_with("va ") {
                "🚶"
            } else if t.contains("cherche") {
                "🔍"
            } else {
                "▶"
            }
        }
    }
}

/// Ce que fait le bot, depuis quand, et où il en est.
fn en_cours(ui: &mut Ui, r: Rect, d: &Donnees, mobile: bool) {
    let (titre, detail, ton, progression) = etat_en_cours(d);
    bandeau(ui, r, &titre, &detail, ton, progression.as_ref(), mobile);
}

/// Le titre, le détail, le ton et la progression du bandeau « En cours ».
fn etat_en_cours(d: &Donnees) -> (String, String, Ton, Option<Progression>) {
    let maintenant = maintenant_ms();
    let t = d.tableau.as_ref();
    let (titre, detail, ton) = match (&d.bot, &d.erreur) {
        (None, Some(e)) => (
            "Hors ligne".to_string(),
            format!("{e}. Je réessaie toutes les 3 secondes."),
            Ton::Erreur,
        ),
        (None, None) => ("Connexion…".to_string(), String::new(), Ton::Repos),
        (Some(b), _) => {
            // Hors jeu, ce que dit le script ne compte plus : le personnage n'est nulle part.
            if b.reseau != "connected" {
                let (titre, detail, ton) = match (b.reseau.as_str(), &b.erreur_connexion) {
                    ("waitingForClient", _) => (
                        "En attente du jeu",
                        "Le personnage n'est pas en jeu : lance DOFUS et connecte-toi, Asterobot relaiera ta partie.".to_string(),
                        Ton::Alerte,
                    ),
                    ("connecting" | "loginConnected" | "awaitingLoginAnswer", _) => {
                        ("Connexion en cours", "Le personnage entre en jeu.".to_string(), Ton::Alerte)
                    }
                    (_, Some(e)) => ("Échec de connexion", e.clone(), Ton::Erreur),
                    _ => (
                        "Déconnecté",
                        "Le personnage n'est pas en jeu : Connecter ou Attendre le jeu, en haut à droite.".to_string(),
                        Ton::Repos,
                    ),
                };
                return (titre.to_string(), detail, ton, None);
            }
            let publie = t.filter(|t| b.script_actif && maintenant - t.maj_ms < FIGE_MS);
            // Sans script qui publie, c'est le module de combat d'Asterobot qui dit si le personnage se bat.
            let combat = d.combat.as_ref().filter(|_| publie.is_none());
            let script = match (&b.paquet, b.script_actif) {
                (_, true) => "le script ne répond plus",
                (Some(_), false) => "le script est en pause",
                (None, false) => "aucun script",
            };
            if let Some((depuis, c)) = combat.and_then(|c| c.depuis_ms.map(|m| (m, c))) {
                let qui = if c.module_actif {
                    "Asterobot joue le combat"
                } else {
                    "personne ne joue ce combat"
                };
                let ton = if c.module_actif {
                    Ton::Combat
                } else {
                    Ton::Alerte
                };
                let detail = format!(
                    "{qui}, {script} · depuis {}",
                    duree_courte(maintenant - depuis)
                );
                return ("En combat".to_string(), detail, ton, None);
            }
            let hors_combat = if combat.is_some() {
                ", hors combat"
            } else {
                ""
            };
            match (b.script_actif, publie, &b.erreur) {
                (true, Some(t), _) => {
                    let depuis = match t.activite.jusqua_ms {
                        Some(j) if j > maintenant => {
                            format!("dans {}", duree_courte(j - maintenant))
                        }
                        Some(_) => "maintenant".to_string(),
                        None => {
                            format!("depuis {}", duree_courte(maintenant - t.activite.depuis_ms))
                        }
                    };
                    let detail = if t.activite.detail.is_empty() {
                        depuis
                    } else {
                        format!("{} · {depuis}", t.activite.detail)
                    };
                    let ton = if t.activite.alerte {
                        Ton::Alerte
                    } else if t.activite.titre == "En combat" {
                        Ton::Combat
                    } else {
                        Ton::Actif
                    };
                    (t.activite.titre.clone(), detail, ton)
                }
                (true, None, _) => match t {
                    Some(t) if t.maj_ms > 0 => (
                        "Ne répond plus".to_string(),
                        format!(
                            "Le script n'a rien publié depuis {}.",
                            duree_courte(maintenant - t.maj_ms)
                        ),
                        Ton::Alerte,
                    ),
                    _ => (
                        "Script en cours".to_string(),
                        "Ce script n'utilise pas le paquet tableau-de-bord.".to_string(),
                        Ton::Actif,
                    ),
                },
                (false, _, Some(e)) => {
                    ("Arrêté sur une erreur".to_string(), e.clone(), Ton::Erreur)
                }
                (false, _, None) => match &b.paquet {
                    Some((n, _)) => (
                        "En pause".to_string(),
                        format!("{n} est chargé{hors_combat} : Lancer le reprend."),
                        Ton::Repos,
                    ),
                    None => (
                        "Arrêté".to_string(),
                        format!("Aucun paquet chargé{hors_combat} : choisis-en un puis Lancer."),
                        Ton::Repos,
                    ),
                },
            }
        }
    };
    let actif = d.bot.as_ref().is_some_and(|b| b.script_actif);
    let progression = t
        .filter(|_| actif)
        .and_then(|t| t.progression.clone())
        .filter(|p| p.total > 0);
    (titre, detail, ton, progression)
}

/// La hauteur du bandeau : sur le téléphone, la progression passe sous le titre.
const HAUTEUR_BANDEAU: f32 = 58.0;
const HAUTEUR_PROGRESSION_MOBILE: f32 = 40.0;
/// Où commence le texte du bandeau, et la marge à droite.
const TEXTE_BANDEAU: f32 = 68.0;
const FIN_BANDEAU: f32 = PADDING + 4.0;

/// Sur le téléphone, le détail du bandeau passe à la ligne au lieu d'être coupé : sa mise en page, et la hauteur
/// qu'il ajoute à une seule ligne.
fn detail_mobile(p: &Painter, detail: &str, largeur: f32) -> (Arc<egui::Galley>, f32) {
    let doux = melange(TEXTE_2, TEXTE, 0.45);
    let g = p.layout(detail.to_string(), normal(13.0), doux, largeur);
    let une = p
        .layout_no_wrap("Ag".to_string(), normal(13.0), doux)
        .size()
        .y;
    let plus = (g.size().y - une).max(0.0);
    (g, plus)
}

/// La hauteur du bandeau du téléphone pour cette largeur.
fn hauteur_bandeau_mobile(ui: &Ui, w: f32, d: &Donnees) -> f32 {
    let (_, detail, _, progression) = etat_en_cours(d);
    let (_, plus) = detail_mobile(ui.painter(), &detail, w - TEXTE_BANDEAU - FIN_BANDEAU);
    HAUTEUR_BANDEAU
        + plus
        + if progression.is_some() {
            HAUTEUR_PROGRESSION_MOBILE
        } else {
            0.0
        }
}

/// Le bandeau coloré « En cours » : symbole, titre, détail et la progression, à droite (sous le titre sur le
/// téléphone).
fn bandeau(
    ui: &mut Ui,
    r: Rect,
    titre: &str,
    detail: &str,
    ton: Ton,
    progression: Option<&Progression>,
    mobile: bool,
) {
    let c = ton.couleur();
    let p = ui.painter();
    p.rect_filled(r, ARRONDI, melange(CARTE, c, 0.2));
    p.rect_stroke(
        r,
        ARRONDI,
        Stroke::new(1.0_f32, melange(CARTE, c, 0.5)),
        StrokeKind::Inside,
    );
    let x = r.left() + TEXTE_BANDEAU;
    let doux = melange(TEXTE_2, TEXTE, 0.45);
    let mut fin = r.right() - FIN_BANDEAU;
    // Sur le téléphone, le titre reste en haut et le détail descend sur autant de lignes qu'il faut ; le symbole
    // se centre sur le tout.
    let detail_long = mobile.then(|| detail_mobile(p, detail, fin - x));
    let plus = detail_long.as_ref().map_or(0.0, |(_, plus)| *plus);
    let y = if mobile {
        r.top() + HAUTEUR_BANDEAU / 2.0
    } else {
        r.center().y
    };
    icone(
        p,
        pos2(r.left() + 36.0, y + plus / 2.0),
        19.0,
        c,
        symbole(titre, ton),
        PAGE,
    );
    if let (true, Some(pr)) = (mobile, progression) {
        let g = r.left() + PADDING + 2.0;
        let barre = Rect::from_min_max(pos2(g, r.bottom() - 18.0), pos2(fin, r.bottom() - 10.0));
        jauge(
            p,
            barre,
            pr.n as f32 / pr.total as f32,
            c,
            melange(CARTE, c, 0.4),
            None,
        );
        let ligne = barre.top() - 12.0;
        let compte = format!("{} / {}", pr.n, pr.total);
        let wc = ecrire(
            p,
            pos2(fin, ligne),
            Align2::RIGHT_CENTER,
            &compte,
            gras(13.0),
            TEXTE,
        );
        let lib = ajuster(p, &pr.libelle, &normal(12.5), fin - g - wc - 8.0);
        ecrire(
            p,
            pos2(g, ligne),
            Align2::LEFT_CENTER,
            &lib,
            normal(12.5),
            doux,
        );
    } else if let Some(pr) = progression {
        let barre = Rect::from_min_max(pos2(fin - 240.0, y + 5.0), pos2(fin, y + 13.0));
        jauge(
            p,
            barre,
            pr.n as f32 / pr.total as f32,
            c,
            melange(CARTE, c, 0.4),
            None,
        );
        let compte = format!("{} / {}", pr.n, pr.total);
        let wc = ecrire(
            p,
            pos2(fin, y - 7.0),
            Align2::RIGHT_CENTER,
            &compte,
            gras(13.0),
            TEXTE,
        );
        let lib = ajuster(p, &pr.libelle, &normal(12.5), 240.0 - wc - 8.0);
        ecrire(
            p,
            pos2(barre.left(), y - 7.0),
            Align2::LEFT_CENTER,
            &lib,
            normal(12.5),
            doux,
        );
        fin = barre.left() - 24.0;
    }
    let titre = ajuster(p, titre, &gras(17.0), fin - x);
    ecrire(
        p,
        pos2(x, y + 1.0),
        Align2::LEFT_BOTTOM,
        &titre,
        gras(17.0),
        TEXTE,
    );
    if let Some((g, _)) = detail_long {
        p.galley(pos2(x, y + 1.0), g, doux);
    } else {
        let detail = ajuster(p, detail, &normal(13.0), fin - x);
        ecrire(
            p,
            pos2(x, y + 1.0),
            Align2::LEFT_TOP,
            &detail,
            normal(13.0),
            doux,
        );
    }
}

/// Ce qui suit un chiffre, en petit.
enum Precision {
    /// Un texte, dans sa couleur : l'heure de début.
    Texte(String, Color32),
    /// Un état grave : point rouge et libellé, jamais la couleur seule.
    Alerte(String),
}

/// Une tuile de chiffre : libellé, valeur, précision, couleur et symbole.
struct Tuile {
    libelle: String,
    valeur: String,
    precision: Option<Precision>,
    couleur: Color32,
    symbole: &'static str,
}

fn tuile(
    libelle: &str,
    valeur: String,
    precision: Option<Precision>,
    couleur: Color32,
    symbole: &'static str,
) -> Tuile {
    Tuile {
        libelle: libelle.to_string(),
        valeur,
        precision,
        couleur,
        symbole,
    }
}

/// Quatre tuiles : symbole coloré, libellé, valeur et une précision.
fn chiffres(ui: &mut Ui, r: Rect, t: Option<&Tableau>, vue: Vue, colonnes: usize) {
    let Some(t) = t else {
        fond_carte(ui, r);
        message_vide(
            ui,
            r.translate(vec2(0.0, -10.0)),
            "Les chiffres arrivent dès que le script les publie.",
        );
        return;
    };
    let ms = (maintenant_ms() - t.debut_ms).max(0);
    let par_heure = |n: i64| -> String {
        if ms >= 10 * 60_000 {
            entier(((n as f64) * 3_600_000.0 / ms as f64).round() as i64)
        } else {
            "—".into()
        }
    };
    let debut = Local
        .timestamp_millis_opt(t.debut_ms)
        .single()
        .map(|d| Precision::Texte(d.format("depuis %H:%M").to_string(), TEXTE_2));
    let duree = tuile("Durée", duree_longue(ms), debut, VIOLET, "⏱");
    let tuiles = match vue {
        Vue::Combat => [
            tuile("Combats gagnés", entier(t.gagnes), None, VERT, "✔"),
            tuile("Combats perdus", entier(t.perdus), None, ROUGE, "✖"),
            tuile(
                "Combats par heure",
                par_heure(t.gagnes + t.perdus),
                None,
                BLEU,
                "⚔",
            ),
            duree,
        ],
        Vue::Recolte => {
            let (nom, n) =
                t.compteurs.first().cloned().unwrap_or_else(|| {
                    ("Objets ramassés".into(), t.butin.iter().map(|b| b.1).sum())
                });
            let perdus = (t.perdus > 0)
                .then(|| Precision::Alerte(format!("{} perdu{}", t.perdus, pluriel(t.perdus))));
            [
                tuile(&nom, entier(n), None, VERT, "✿"),
                tuile("Par heure", par_heure(n), None, BLEU, "📈"),
                tuile("Combats gagnés", entier(t.gagnes), perdus, AMBRE, "⚔"),
                duree,
            ]
        }
        Vue::Vente => {
            let (nom, n) = t
                .compteurs
                .first()
                .cloned()
                .unwrap_or_else(|| ("Kamas gagnés".into(), 0));
            let (nom2, n2) = t
                .compteurs
                .get(1)
                .cloned()
                .unwrap_or_else(|| ("Ventes".into(), 0));
            [
                tuile(&nom, entier(n), None, OR, "K"),
                tuile("Kamas par heure", par_heure(n), None, BLEU, "📈"),
                tuile(&nom2, entier(n2), None, VERT, "✔"),
                duree,
            ]
        }
    };

    // Une ligne de quatre tuiles sur le PC, deux lignes de deux sur le téléphone.
    let colonnes = colonnes.max(1);
    let rangees = tuiles.len().div_ceil(colonnes);
    let w = (r.width() - (colonnes - 1) as f32 * GOUTTIERE) / colonnes as f32;
    let h = (r.height() - (rangees - 1) as f32 * GOUTTIERE) / rangees as f32;
    for (i, tu) in tuiles.iter().enumerate() {
        let (col, rang) = ((i % colonnes) as f32, (i / colonnes) as f32);
        let tr = Rect::from_min_size(
            pos2(
                r.left() + col * (w + GOUTTIERE),
                r.top() + rang * (h + GOUTTIERE),
            ),
            vec2(w, h),
        );
        fond_carte(ui, tr);
        let p = ui.painter();
        icone(
            p,
            pos2(tr.left() + PADDING + 18.0, tr.center().y),
            18.0,
            melange(CARTE, tu.couleur, 0.22),
            tu.symbole,
            tu.couleur,
        );
        let x = tr.left() + PADDING + 46.0;
        // Une valeur trop longue pour la tuile (« moins d'1 min » dans une tuile du téléphone) rapetisse jusqu'à
        // 15 points, puis se coupe.
        let dispo = tr.right() - x - 10.0;
        let mut taille = 22.0;
        while taille > 15.0 && largeur(p, &tu.valeur, &gras(taille)) > dispo {
            taille -= 1.0;
        }
        let valeur = ajuster(p, &tu.valeur, &gras(taille), dispo);
        let wv = ecrire(
            p,
            pos2(x, tr.bottom() - 9.0),
            Align2::LEFT_BOTTOM,
            &valeur,
            gras(taille),
            TEXTE,
        );
        let px = x + wv + 8.0;
        let y = tr.bottom() - 18.0;
        // La précision suit le chiffre ; si elle n'a pas la place (tuile étroite du téléphone), elle monte à
        // droite du libellé.
        let texte_precision = match &tu.precision {
            Some(Precision::Alerte(s)) => Some((s, 12.0)),
            Some(Precision::Texte(s, _)) => Some((s, 0.0)),
            None => None,
        };
        let en_haut = texte_precision.is_some_and(|(s, pastille)| {
            px + pastille + largeur(p, s, &normal(12.0)) > tr.right() - 8.0
        });
        let mut fin_libelle = tr.right() - 10.0;
        if en_haut {
            let (s, _) = texte_precision.unwrap();
            let yh = tr.top() + 11.0;
            let wp = ecrire(
                p,
                pos2(tr.right() - 10.0, yh),
                Align2::RIGHT_TOP,
                s,
                normal(12.0),
                match &tu.precision {
                    Some(Precision::Texte(_, c)) => *c,
                    _ => TEXTE_2,
                },
            );
            if matches!(tu.precision, Some(Precision::Alerte(_))) {
                p.circle_filled(
                    pos2(tr.right() - 10.0 - wp - 8.0, milieu_lettres(yh + 8.0, 12.0)),
                    3.5,
                    ROUGE,
                );
                fin_libelle -= 12.0;
            }
            fin_libelle -= wp + 8.0;
        }
        let lib = ajuster(p, &tu.libelle, &normal(12.0), fin_libelle - x);
        ecrire(
            p,
            pos2(x, tr.top() + 11.0),
            Align2::LEFT_TOP,
            &lib,
            normal(12.0),
            TEXTE_2,
        );
        if en_haut {
            continue;
        }
        match &tu.precision {
            Some(Precision::Alerte(s)) => {
                p.circle_filled(pos2(px + 4.0, milieu_lettres(y, 12.0)), 3.5, ROUGE);
                ecrire(
                    p,
                    pos2(px + 12.0, y),
                    Align2::LEFT_CENTER,
                    s,
                    normal(12.0),
                    TEXTE_2,
                );
            }
            Some(Precision::Texte(s, c)) => {
                let s = ajuster(p, s, &normal(12.0), tr.right() - px - 8.0);
                ecrire(p, pos2(px, y), Align2::LEFT_CENTER, &s, normal(12.0), *c);
            }
            None => {}
        }
    }
}

/// Le pas de la grille : 1, 2, 2,5 ou 5 fois une puissance de 10, pour 3 lignes au plus au-dessus de zéro.
fn pas_de_grille(plus_haut: i64) -> i64 {
    let mut puissance = 1i64;
    loop {
        for f in [10, 20, 25, 50] {
            let s = puissance * f / 10;
            if s > 0 && (plus_haut + s - 1) / s <= 3 {
                return s;
            }
        }
        puissance = puissance.saturating_mul(10);
    }
}

/// Combats (vue combat), récoltes (vue récolte) ou kamas gagnés (vue vente) par tranches de 5 minutes ; une seule série.
fn graphique(ui: &mut Ui, r: Rect, t: Option<&Tableau>, vue: Vue) {
    fond_carte(ui, r);
    let nom_compteur = t.and_then(|t| t.compteurs.first().map(|c| c.0.clone()));
    let titre = match (vue, &nom_compteur) {
        (Vue::Combat, _) => "Combats toutes les 5 minutes".to_string(),
        (Vue::Recolte | Vue::Vente, Some(n)) => format!("{n} toutes les 5 minutes"),
        (Vue::Recolte, None) => "Récoltes toutes les 5 minutes".to_string(),
        (Vue::Vente, None) => "Ventes toutes les 5 minutes".to_string(),
    };
    titre_carte(ui, r, &titre);
    let Some(t) = t else {
        message_vide(ui, r, "Pas encore d'historique.");
        return;
    };

    let maintenant = maintenant_ms();
    let slots = CASES_GRAPHIQUE;
    let p = ui.painter().clone();
    // Vue combat : deux séries empilées, gagnés en bleu et perdus en rouge, d'où la légende.
    if vue == Vue::Combat {
        let y = r.top() + 22.0;
        let mut x = r.right() - PADDING - 2.0;
        for (nom, couleur) in [("Perdus", ROUGE), ("Gagnés", BLEU)] {
            let w = ecrire(
                &p,
                pos2(x, y),
                Align2::RIGHT_CENTER,
                nom,
                normal(12.0),
                TEXTE_2,
            );
            p.circle_filled(pos2(x - w - 8.0, milieu_lettres(y, 12.0)), 4.0, couleur);
            x -= w + 24.0;
        }
    }

    let actuelle = maintenant.div_euclid(TRANCHE_MS) * TRANCHE_MS;
    let premiere = actuelle - (slots - 1) * TRANCHE_MS;
    let debut_session = t.debut_ms.div_euclid(TRANCHE_MS) * TRANCHE_MS;
    let valeur = |tr: &donnees::Tranche| -> i64 {
        match (vue, &nom_compteur) {
            (Vue::Combat, _) => tr.gagnes + tr.perdus,
            (Vue::Recolte | Vue::Vente, Some(n)) => tr.compteurs.get(n).copied().unwrap_or(0),
            (Vue::Recolte | Vue::Vente, None) => 0,
        }
    };
    // (début, valeur, tranche) par case ; pas de valeur avant le début de la session.
    let cases: Vec<(i64, Option<i64>, Option<&donnees::Tranche>)> = (0..slots)
        .map(|i| {
            let debut = premiere + i * TRANCHE_MS;
            let tr = t.tranches.iter().find(|x| x.debut_ms == debut);
            let v = if debut < debut_session {
                None
            } else {
                Some(tr.map(valeur).unwrap_or(0))
            };
            (debut, v, tr)
        })
        .collect();

    let plus_haut = cases.iter().filter_map(|c| c.1).max().unwrap_or(0).max(1);
    let pas = pas_de_grille(plus_haut);
    let haut = ((plus_haut + pas - 1) / pas).max(1) * pas;
    // La marge de gauche s'élargit avec la graduation la plus large (« 100 000 » ne tient pas dans 46 points).
    let graduation = largeur(&p, &entier(haut), &normal(11.5));
    let gauche = (PADDING + graduation + 10.0).max(46.0);
    let trace = Rect::from_min_max(
        r.min + vec2(gauche, 56.0),
        r.max - vec2(PADDING + 2.0, 30.0),
    );
    let mut g = 0;
    while g <= haut {
        let y = trace.bottom() - trace.height() * g as f32 / haut as f32;
        p.line_segment(
            [pos2(trace.left(), y), pos2(trace.right(), y)],
            Stroke::new(1.0_f32, if g == 0 { AXE } else { GRILLE }),
        );
        ecrire(
            &p,
            pos2(trace.left() - 10.0, y),
            Align2::RIGHT_CENTER,
            &entier(g),
            normal(11.5),
            TEXTE_2,
        );
        g += pas;
    }

    let case = trace.width() / slots as f32;
    let barre = (case * 0.42).clamp(3.0, 30.0);
    for (i, (debut, v, tr)) in cases.iter().enumerate() {
        let cx = trace.left() + case * (i as f32 + 0.5);
        let heure = Local.timestamp_millis_opt(*debut).single();
        if let Some(h) = heure {
            ecrire(
                &p,
                pos2(cx, trace.bottom() + 7.0),
                Align2::CENTER_TOP,
                &h.format("%H:%M").to_string(),
                normal(11.5),
                TEXTE_2,
            );
        }
        let Some(v) = v else { continue };
        let survol = ui
            .interact(
                Rect::from_min_max(
                    pos2(cx - case / 2.0, trace.top()),
                    pos2(cx + case / 2.0, trace.bottom()),
                ),
                ui.id().with(("tranche", i)),
                Sense::hover(),
            )
            .on_hover_ui(|ui| {
                let de = heure
                    .map(|h| h.format("%H:%M").to_string())
                    .unwrap_or_default();
                let a = Local
                    .timestamp_millis_opt(debut + TRANCHE_MS)
                    .single()
                    .map(|h| h.format("%H:%M").to_string())
                    .unwrap_or_default();
                let en_cours = if *debut == actuelle {
                    " (en cours)"
                } else {
                    ""
                };
                ui.label(egui::RichText::new(format!("{de} – {a}{en_cours}")).color(TEXTE_2));
                let (gg, pp) = tr.map(|x| (x.gagnes, x.perdus)).unwrap_or((0, 0));
                match (vue, &nom_compteur) {
                    (Vue::Combat, _) => {
                        ui.label(
                            egui::RichText::new(format!("{v} combat{}", pluriel(*v)))
                                .font(gras(13.0)),
                        );
                        ui.label(format!(
                            "{gg} gagné{}, {pp} perdu{}",
                            pluriel(gg),
                            pluriel(pp)
                        ));
                    }
                    (Vue::Recolte | Vue::Vente, n) => {
                        let n = n.as_deref().unwrap_or("récoltes").to_lowercase();
                        ui.label(
                            egui::RichText::new(format!("{} {n}", entier(*v))).font(gras(13.0)),
                        );
                    }
                }
            });
        if *v == 0 {
            continue;
        }
        // En vue combat, les perdus s'empilent en rouge sur les gagnés, séparés de 2 points ; seul le haut est arrondi.
        let perdus = if vue == Vue::Combat {
            tr.map(|x| x.perdus).unwrap_or(0).min(*v)
        } else {
            0
        };
        let echelle = |n: i64| trace.height() * n as f32 / haut as f32;
        let h = echelle(*v).max(4.0);
        let haut_barre = trace.bottom() - h;
        let arrondi = (barre / 2.0).min(6.0) as u8;
        let rond = CornerRadius {
            nw: arrondi,
            ne: arrondi,
            sw: 0,
            se: 0,
        };
        let (bleu, rouge) = if survol.hovered() {
            (BLEU_SURVOL, ROUGE_SURVOL)
        } else {
            (BLEU, ROUGE)
        };
        let gauche = cx - barre / 2.0;
        let droite = cx + barre / 2.0;
        if perdus > 0 {
            let limite = (trace.bottom() - echelle(*v - perdus)).min(trace.bottom());
            p.rect_filled(
                Rect::from_min_max(pos2(gauche, haut_barre), pos2(droite, limite - 1.0)),
                rond,
                rouge,
            );
            if perdus < *v {
                p.rect_filled(
                    Rect::from_min_max(pos2(gauche, limite + 1.0), pos2(droite, trace.bottom())),
                    0.0,
                    bleu,
                );
            }
        } else {
            p.rect_filled(
                Rect::from_min_max(pos2(gauche, haut_barre), pos2(droite, trace.bottom())),
                rond,
                bleu,
            );
        }
        ecrire(
            &p,
            pos2(cx, haut_barre - 3.0),
            Align2::CENTER_BOTTOM,
            &entier(*v),
            gras(12.0),
            TEXTE,
        );
    }
}

/// La carte des ressources, avec deux onglets quel que soit le script : ce qui a été récolté ou ramassé, et ce qui a
/// été vendu à l'HDV (quantité et kamas). En vue « vente », la liste est déjà celle des ventes.
fn butin(ui: &mut Ui, r: Rect, t: Option<&Tableau>, vue: Vue, onglet_ventes: &mut bool) {
    fond_carte(ui, r);
    let avec_ventes = vue != Vue::Vente;
    if !avec_ventes {
        *onglet_ventes = false;
        titre_carte(
            ui,
            r,
            match vue {
                Vue::Recolte => "Ressources récoltées",
                Vue::Vente => "Ressources vendues (kamas)",
                Vue::Combat => "Butin",
            },
        );
    } else {
        // Deux onglets cliquables à la place du titre.
        let mut x = r.left() + PADDING + 2.0;
        let premier = if vue == Vue::Recolte {
            "Récoltées"
        } else {
            "Butin"
        };
        for (i, libelle) in [premier, "Vendues"].into_iter().enumerate() {
            let actif = (i == 1) == *onglet_ventes;
            let w = largeur(ui.painter(), libelle, &gras(14.0));
            let zone = Rect::from_min_size(pos2(x - 8.0, r.top() + 7.0), vec2(w + 16.0, 28.0));
            let rep = ui
                .interact(zone, ui.id().with(("onglet-ressources", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if rep.clicked() {
                *onglet_ventes = i == 1;
            }
            let p = ui.painter();
            if actif {
                p.rect_filled(zone, 8.0, melange(CARTE, OR, 0.14));
            } else if rep.hovered() {
                p.rect_filled(zone, 8.0, CARTE_2);
            }
            ecrire(
                p,
                zone.center(),
                Align2::CENTER_CENTER,
                libelle,
                gras(14.0),
                if actif { TEXTE } else { TEXTE_2 },
            );
            x += w + 24.0;
        }
    }
    let Some(t) = t else {
        message_vide(ui, r, "Le script ne publie pas ce qu'il ramasse.");
        return;
    };
    // Les lignes : nom, ce qu'affiche la pastille, et le total en haut à droite.
    let (lignes_carte, total): (Vec<(String, String)>, String) = if *onglet_ventes {
        let kamas: i64 = t.ventes.iter().map(|v| v.2).sum();
        let qte: i64 = t.ventes.iter().map(|v| v.1).sum();
        (
            t.ventes
                .iter()
                .map(|(nom, n, k)| {
                    (
                        format!("{nom} ×{}", entier(*n)),
                        format!("{} k", entier(*k)),
                    )
                })
                .collect(),
            format!("{} vendues · {} kamas", entier(qte), entier(kamas)),
        )
    } else {
        let unite = if vue == Vue::Vente { " kamas" } else { "" };
        (
            t.butin
                .iter()
                .map(|(nom, n)| (nom.clone(), entier(*n)))
                .collect(),
            format!(
                "{}{unite} au total",
                entier(t.butin.iter().map(|b| b.1).sum())
            ),
        )
    };
    if lignes_carte.is_empty() {
        message_vide(
            ui,
            r,
            if *onglet_ventes {
                "Aucune vente à l'HDV pour l'instant."
            } else {
                "Rien pour l'instant."
            },
        );
        return;
    }
    let p = ui.painter();
    ecrire(
        p,
        pos2(r.right() - PADDING - 2.0, r.top() + 15.0),
        Align2::RIGHT_TOP,
        &total,
        normal(12.0),
        TEXTE_2,
    );
    let g = r.left() + PADDING;
    let d = r.right() - PADDING;
    let haut_ligne = 22.0;
    let premiere = r.top() + 52.0;
    let lignes = ((r.bottom() - 12.0 - premiere) / haut_ligne).floor() as usize + 1;
    let trop = lignes_carte.len() > lignes;
    let montres = if trop { lignes - 1 } else { lignes_carte.len() };
    for (i, (nom, pastille)) in lignes_carte.iter().take(montres).enumerate() {
        let y = premiere + i as f32 * haut_ligne;
        if i % 2 == 0 {
            let fond = Rect::from_min_max(pos2(g - 6.0, y - 10.0), pos2(d + 6.0, y + 10.0));
            p.rect_filled(fond, 6.0, melange(CARTE, CARTE_2, 0.55));
        }
        let wq = largeur(p, pastille, &gras(12.0)) + 14.0;
        let pil = Rect::from_min_max(pos2(d - wq, y - 9.0), pos2(d, y + 9.0));
        p.rect_filled(pil, 9.0, melange(CARTE, OR, 0.16));
        ecrire(
            p,
            pil.center(),
            Align2::CENTER_CENTER,
            pastille,
            gras(12.0),
            OR,
        );
        let nom = ajuster(p, nom, &normal(12.5), d - g - wq - 12.0);
        ecrire(
            p,
            pos2(g + 2.0, y),
            Align2::LEFT_CENTER,
            &nom,
            normal(12.5),
            TEXTE,
        );
    }
    if trop {
        let y = premiere + montres as f32 * haut_ligne;
        let reste = (lignes_carte.len() - montres) as i64;
        let w = ecrire(
            p,
            pos2(g + 2.0, y),
            Align2::LEFT_CENTER,
            &format!("et {reste} autre{} objet{}", pluriel(reste), pluriel(reste)),
            normal(12.5),
            TEXTE_2,
        );
        // Tant que la souris est dessus : les objets qui ne tiennent pas dans la carte, dans un petit popup
        // au-dessus du texte. Pas une infobulle egui (qui se ferme au clic) : une zone qui ignore la souris.
        let zone = Rect::from_min_max(pos2(g - 2.0, y - 10.0), pos2(g + w + 8.0, y + 10.0));
        if !ui.rect_contains_pointer(zone) {
            return;
        }
        egui::Area::new(ui.id().with("autres-objets"))
            .order(egui::Order::Tooltip)
            .pivot(Align2::LEFT_BOTTOM)
            .fixed_pos(pos2(g - 6.0, y - 14.0))
            .interactable(false)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    const MAX: usize = 18;
                    egui::Grid::new("autres-objets-liste")
                        .num_columns(2)
                        .spacing([18.0, 3.0])
                        .show(ui, |ui| {
                            for (nom, pastille) in lignes_carte.iter().skip(montres).take(MAX) {
                                ui.label(egui::RichText::new(nom).size(12.5).color(TEXTE));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        egui::RichText::new(pastille).size(12.5).strong().color(OR),
                                    );
                                });
                                ui.end_row();
                            }
                        });
                    let cache = lignes_carte.len() - montres;
                    if cache > MAX {
                        let n = (cache - MAX) as i64;
                        ui.label(
                            egui::RichText::new(format!("et {n} autre{}…", pluriel(n)))
                                .size(12.0)
                                .color(TEXTE_2),
                        );
                    }
                })
            });
    }
}

fn journal(ui: &mut Ui, r: Rect, d: &Donnees, tout: &mut bool) {
    fond_carte(ui, r);
    titre_carte(ui, r, "Journal");
    let case = Rect::from_min_max(
        pos2(r.right() - 280.0, r.top() + 9.0),
        pos2(r.right() - PADDING + 4.0, r.top() + 35.0),
    );
    ui.new_child(
        UiBuilder::new()
            .max_rect(case)
            .layout(Layout::right_to_left(Align::Center)),
    )
    .checkbox(
        tout,
        egui::RichText::new("Lignes d'Asterobot et du combat")
            .size(12.0)
            .color(TEXTE_2),
    );

    let zone = Rect::from_min_max(
        pos2(r.left() + PADDING + 2.0, r.top() + 42.0),
        pos2(r.right() - 8.0, r.bottom() - 10.0),
    );
    let mut enfant = ui.new_child(
        UiBuilder::new()
            .max_rect(zone)
            .layout(Layout::top_down(Align::Min)),
    );
    let lignes: Vec<_> = d
        .lignes
        .iter()
        .rev()
        .filter(|l| *tout || l.du_script || l.niveau != "info")
        .take(80)
        .collect();
    if lignes.is_empty() {
        enfant.label(
            egui::RichText::new("Rien dans la console pour l'instant.")
                .size(12.5)
                .color(TEXTE_2),
        );
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt("journal")
        .auto_shrink([false, false])
        .show(&mut enfant, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.set_width(zone.width() - 12.0);
            for l in lignes {
                ui.add(egui::Label::new(ligne_journal(l)).wrap());
            }
        });
}

/// Une ligne du journal : l'heure, un badge pour les avertissements et les erreurs, le texte.
fn ligne_journal(l: &donnees::Ligne) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let fmt = |font: FontId, couleur: Color32| egui::TextFormat {
        font_id: font,
        color: couleur,
        ..Default::default()
    };
    job.append(
        &l.heure.format("%H:%M").to_string(),
        0.0,
        fmt(normal(12.0), TEXTE_2),
    );
    let badge = |couleur: Color32| egui::TextFormat {
        font_id: gras(12.0),
        color: couleur,
        background: melange(CARTE, couleur, 0.2),
        ..Default::default()
    };
    match l.niveau.as_str() {
        "warn" => job.append(" Attention ", 10.0, badge(AMBRE)),
        "error" => job.append(" Erreur ", 10.0, badge(ROUGE)),
        _ => {}
    }
    job.append(&l.texte, 10.0, fmt(normal(12.5), TEXTE));
    job
}

/// Le résultat de la dernière commande, en bas de la fenêtre, pendant 5 s.
fn retour(ctx: &egui::Context, d: &Donnees) {
    let Some((texte, ok, quand)) = &d.retour else {
        return;
    };
    if quand.elapsed().as_secs() >= 5 {
        return;
    }
    egui::Area::new(egui::Id::new("retour"))
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -26.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::default()
                .fill(CARTE_2)
                .stroke(Stroke::new(1.0_f32, BORDURE))
                .corner_radius(12.0)
                .inner_margin(egui::Margin::symmetric(16, 9))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (point, _) = ui.allocate_exact_size(vec2(10.0, 16.0), Sense::hover());
                        let rep = ui.label(texte);
                        let c = pos2(point.center().x, milieu_lettres(rep.rect.center().y, 13.0));
                        ui.painter()
                            .circle_filled(c, 4.0, if *ok { VERT } else { ROUGE });
                    });
                });
        });
}

// ---------- Téléphone ----------

/// La page du téléphone : les cartes du PC, dans le même ordre, empilées sur une colonne qui défile.
fn page_mobile(
    ui: &mut Ui,
    d: &Donnees,
    choix: &mut Option<(String, String)>,
    tout: &mut bool,
    onglet_ventes: &mut bool,
    portrait: Option<&egui::TextureHandle>,
    encoche: f32,
    decalage: Option<f32>,
    non_lus: usize,
) -> (Vec<Action>, f32) {
    let mut actions = Vec::new();
    let m = MARGE_MOBILE as i8;
    // Le fond remplit tout l'écran, encoche comprise ; le contenu commence sous la caméra.
    let haut = (10.0 + encoche).round().clamp(0.0, 127.0) as i8;
    // On fait défiler au doigt : pas de barre sur le côté.
    let mut page = egui::ScrollArea::vertical()
        .id_salt("page")
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
    if let Some(y) = decalage {
        page = page.vertical_scroll_offset(y);
    }
    let sortie = page.show(ui, |ui| {
        egui::Frame::default()
            .inner_margin(egui::Margin {
                left: m,
                right: m,
                top: haut,
                bottom: 28,
            })
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = GOUTTIERE;
                let w = ui.available_width();
                let bloc =
                    |ui: &mut Ui, h: f32| ui.allocate_exact_size(vec2(w, h), Sense::hover()).0;

                actions = barre_outils_mobile(ui, d, choix, non_lus);
                let r = bloc(ui, hauteur_profil_mobile(ui, w, d));
                profil_mobile(ui, r, d, portrait);
                let r = bloc(ui, hauteur_bandeau_mobile(ui, w, d));
                en_cours(ui, r, d, true);
                let vue = Vue::de(d.tableau.as_ref());
                let r = bloc(ui, 2.0 * 66.0 + GOUTTIERE);
                chiffres(ui, r, d.tableau.as_ref(), vue, 2);
                let r = bloc(ui, 200.0);
                graphique(ui, r, d.tableau.as_ref(), vue);
                // Toutes les ressources, jusqu'à 40 lignes : la page défile.
                let lignes = d
                    .tableau
                    .as_ref()
                    .map(|t| t.butin.len().max(t.ventes.len()).min(40))
                    .unwrap_or(0);
                let r = bloc(
                    ui,
                    if lignes == 0 {
                        110.0
                    } else {
                        56.0 + lignes as f32 * 22.0
                    },
                );
                butin(ui, r, d.tableau.as_ref(), vue, onglet_ventes);
                journal_mobile(ui, d, tout);
            });
    });
    (actions, sortie.state.offset.y)
}

/// Les messages privés du téléphone, en plein écran : « Fermer » ramène au tableau de bord.
fn page_messages_mobile(
    ui: &mut Ui,
    etat: &mut messagerie::Messagerie,
    mps: &[mp::Mp],
    connecte: bool,
    encoche: f32,
    _decalage: Option<f32>,
) -> (Option<(String, String)>, f32) {
    // La page ne défile pas : la liste et le fil défilent chacun dans leur zone, sous l'en-tête fixe.
    let m = MARGE_MOBILE as i8;
    let haut = (12.0 + encoche).round().clamp(0.0, 127.0) as i8;
    let mut envoi = None;
    egui::Frame::default()
        .inner_margin(egui::Margin {
            left: m,
            right: m,
            top: haut,
            bottom: 16,
        })
        .show(ui, |ui| {
            let (e, fermer) = messagerie::dessiner(ui, etat, mps, connecte, true);
            envoi = e;
            if fermer {
                etat.ouverte = false;
            }
        });
    (envoi, 0.0)
}

/// Le journal du téléphone : la même carte, mais ses lignes font partie de la page, qui défile d'un seul tenant
/// (une zone qui défile dans une page qui défile se manie mal au doigt).
fn journal_mobile(ui: &mut Ui, d: &Donnees, tout: &mut bool) {
    egui::Frame::default()
        .fill(CARTE)
        .stroke(Stroke::new(1.0_f32, BORDURE))
        .corner_radius(ARRONDI)
        .inner_margin(egui::Margin {
            left: (PADDING + 2.0) as i8,
            right: PADDING as i8,
            top: 12,
            bottom: 14,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Journal").font(gras(14.0)).color(TEXTE));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.checkbox(
                        tout,
                        egui::RichText::new("Lignes d'Asterobot et du combat")
                            .size(12.0)
                            .color(TEXTE_2),
                    );
                });
            });
            ui.add_space(6.0);
            ui.spacing_mut().item_spacing.y = 4.0;
            let lignes: Vec<_> = d
                .lignes
                .iter()
                .rev()
                .filter(|l| *tout || l.du_script || l.niveau != "info")
                .take(60)
                .collect();
            if lignes.is_empty() {
                ui.label(
                    egui::RichText::new("Rien dans la console pour l'instant.")
                        .size(12.5)
                        .color(TEXTE_2),
                );
            }
            for l in lignes {
                ui.add(egui::Label::new(ligne_journal(l)).wrap());
            }
        });
}

/// La barre d'outils du téléphone, sur trois lignes : le paquet et les réglages ; la connexion ; puis Lancer,
/// Pause et Décharger. Mêmes boutons, mêmes règles que sur le PC.
fn barre_outils_mobile(
    ui: &mut Ui,
    d: &Donnees,
    choix: &mut Option<(String, String)>,
    non_lus: usize,
) -> Vec<Action> {
    let mut actions = Vec::new();
    let bot = d.bot.as_ref();
    let occupe = d.commande_en_cours;
    let reseau = bot.map(|b| b.reseau.as_str()).unwrap_or("");
    let connecte = reseau == "connected";
    let actif = bot.is_some_and(|b| b.script_actif);
    let charge = bot.and_then(|b| b.paquet.clone());

    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 34.0),
        Layout::right_to_left(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if bouton_reglages(ui).clicked() {
                actions.push(Action::Reglages);
            }
            if bouton_messages(ui, non_lus) {
                actions.push(Action::Messages);
            }
            let texte = match choix {
                Some((n, _)) => n.clone(),
                None => "Choisir un paquet".into(),
            };
            let liste = egui::ComboBox::from_id_salt("paquet")
                .width(ui.available_width() - 8.0)
                .selected_text(texte)
                .show_ui(ui, |ui| {
                    if d.paquets.is_empty() {
                        ui.label(egui::RichText::new("Aucun paquet installé").color(TEXTE_2));
                    }
                    for p in &d.paquets {
                        let nom = if Some(p) == charge.as_ref() {
                            format!("{}  (chargé)", p.0)
                        } else {
                            p.0.clone()
                        };
                        ui.selectable_value(choix, Some(p.clone()), nom);
                    }
                });
            if liste.response.clicked() {
                actions.push(Action::RelirePaquets);
            }
        },
    );

    // La connexion a sa propre ligne : deux boutons (Attendre le jeu, Connecter) ne tiennent pas à côté de la liste
    // des paquets sur un téléphone, qui débordait alors à gauche et décalait tout l'écran.
    if bot.is_some() {
        ui.add_space(6.0);
        if matches!(reseau, "disconnected" | "") {
            let avec_compte = bot.is_some_and(|b| b.compte);
            ui.columns(if avec_compte { 2 } else { 1 }, |c| {
                let t = vec2(c[0].available_width(), 34.0);
                if c[0]
                    .add_enabled_ui(!occupe, |ui| {
                        ui.add_sized(t, egui::Button::new("Attendre le jeu"))
                    })
                    .inner
                    .clicked()
                {
                    actions.push(Action::Envoyer(Commande::Attendre));
                }
                if avec_compte {
                    let t = vec2(c[1].available_width(), 34.0);
                    let b =
                        egui::Button::new(egui::RichText::new("Connecter").color(PAGE)).fill(BLEU);
                    if c[1]
                        .add_enabled_ui(!occupe, |ui| ui.add_sized(t, b))
                        .inner
                        .clicked()
                    {
                        actions.push(Action::Envoyer(Commande::Connecter));
                    }
                }
            });
        } else {
            let t = vec2(ui.available_width(), 34.0);
            if ui
                .add_enabled_ui(!occupe, |ui| {
                    ui.add_sized(t, egui::Button::new("Déconnecter"))
                })
                .inner
                .clicked()
            {
                actions.push(Action::Confirmer(Commande::Deconnecter));
            }
        }
        ui.add_space(6.0);
    }

    ui.columns(3, |c| {
        let taille = |c: &Ui| vec2(c.available_width(), 34.0);
        let lancer = connecte && choix.is_some() && !(actif && *choix == charge) && !occupe;
        let bouton_lancer = egui::Button::new(egui::RichText::new("▶  Lancer").color(if lancer {
            PAGE
        } else {
            TEXTE_2
        }))
        .fill(if lancer { VERT } else { CARTE_2 });
        let t = taille(&c[0]);
        if c[0]
            .add_enabled_ui(lancer, |ui| ui.add_sized(t, bouton_lancer))
            .inner
            .clicked()
        {
            if let Some((n, v)) = choix.clone() {
                actions.push(Action::Envoyer(Commande::Lancer(n, v)));
            }
        }
        let t = taille(&c[1]);
        if c[1]
            .add_enabled_ui(actif && !occupe, |ui| {
                ui.add_sized(t, egui::Button::new("⏸  Pause"))
            })
            .inner
            .clicked()
        {
            actions.push(Action::Envoyer(Commande::Pause));
        }
        let t = taille(&c[2]);
        if c[2]
            .add_enabled_ui(charge.is_some() && !occupe, |ui| {
                ui.add_sized(t, egui::Button::new("⏏  Décharger"))
            })
            .inner
            .clicked()
        {
            actions.push(Action::Envoyer(Commande::Decharger));
        }
    });
    actions
}

/// Les pastilles du profil (connexion, énergie, métiers) : couleur, libellé, largeur, et si c'est celle des métiers.
fn pastilles_profil(p: &Painter, d: &Donnees) -> Vec<(Color32, String, f32, bool)> {
    let pe = d.tableau.as_ref().map(|t| &t.perso);
    let (couleur, etat, _) = connexion(d);
    let mut v = vec![(couleur, etat.to_string(), false)];
    if let Some(e) = pe.and_then(|pe| pe.energie) {
        v.push((
            if e < 1000 { AMBRE } else { VIOLET },
            format!("Énergie {} / {}", entier(e), entier(ENERGIE_MAX)),
            false,
        ));
    }
    if pe.is_some_and(|pe| pe.metiers.is_some()) {
        v.push((BLEU, "Métiers".to_string(), true));
    }
    v.into_iter()
        .map(|(c, t, m)| {
            let w = largeur(p, &t, &gras(12.0)) + if m { 40.0 } else { 30.0 };
            (c, t, w, m)
        })
        .collect()
}

/// Où vont les pastilles, de gauche à droite, à la ligne quand la carte est pleine : décalages depuis le coin.
fn placer_pastilles(largeurs: &[f32], max: f32) -> (Vec<Pos2>, f32) {
    let (mut x, mut y) = (0.0, 0.0);
    let mut pos = Vec::new();
    for &w in largeurs {
        if x > 0.0 && x + w > max {
            x = 0.0;
            y += 28.0;
        }
        pos.push(pos2(x, y));
        x += w + 8.0;
    }
    (pos, if largeurs.is_empty() { 0.0 } else { y + 22.0 })
}

const HAUT_PASTILLES_MOBILE: f32 = 92.0;

fn hauteur_profil_mobile(ui: &Ui, w: f32, d: &Donnees) -> f32 {
    let largeurs: Vec<f32> = pastilles_profil(ui.painter(), d)
        .iter()
        .map(|x| x.2)
        .collect();
    let (_, h) = placer_pastilles(&largeurs, w - 2.0 * PADDING);
    HAUT_PASTILLES_MOBILE + h + 134.0
}

/// Le personnage sur le téléphone : portrait, pseudo, niveau et position ; les pastilles ; vie et pods sur toute
/// la largeur ; les kamas en bas.
fn profil_mobile(ui: &mut Ui, r: Rect, d: &Donnees, portrait: Option<&egui::TextureHandle>) {
    fond_carte(ui, r);
    let p = ui.painter().clone();
    let t = d.tableau.as_ref();
    let pe = t.map(|t| &t.perso);
    let (couleur, _, aide) = connexion(d);

    let centre = pos2(r.left() + PADDING + 34.0, r.top() + 14.0 + 35.0);
    p.circle_filled(centre, 37.5, melange(CARTE, couleur, 0.25));
    p.circle_stroke(centre, 35.5, Stroke::new(3.0_f32, couleur));
    let disque = Rect::from_center_size(centre, vec2(62.0, 62.0));
    match portrait {
        Some(tex) => {
            egui::Image::from_texture(egui::load::SizedTexture::from_handle(tex))
                .corner_radius(CornerRadius::same(31))
                .paint_at(ui, disque);
        }
        None => icone(&p, centre, 31.0, CARTE_2, "?", TEXTE_2),
    }
    let classe = pe.and_then(|pe| pe.classe).and_then(classes::nom);
    ui.interact(disque, ui.id().with("portrait"), Sense::hover())
        .on_hover_text(classe.unwrap_or("La classe s'affiche après le premier combat du script."));

    let x = r.left() + PADDING + 86.0;
    let place = r.right() - PADDING - x;
    let nom = pseudo(d)
        .or(classe.map(String::from))
        .unwrap_or_else(|| "Personnage".into());
    let nom = ajuster(&p, &nom, &gras(19.0), place);
    ecrire(
        &p,
        pos2(x, centre.y - 24.0),
        Align2::LEFT_TOP,
        &nom,
        gras(19.0),
        TEXTE,
    );
    let ligne = match pe {
        None => "Le script ne publie pas le personnage.".to_string(),
        Some(pe) => {
            let niveau = pe.niveau.map(|n| format!("Niveau {n}"));
            let lieu = pe.x.zip(pe.y).map(|(px, py)| match &pe.zone {
                Some(z) => format!("[{px},{py}] {z}"),
                None => format!("[{px},{py}]"),
            });
            [niveau, lieu]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ")
        }
    };
    let ligne = ajuster(&p, &ligne, &normal(12.5), place);
    ecrire(
        &p,
        pos2(x, centre.y + 2.0),
        Align2::LEFT_TOP,
        &ligne,
        normal(12.5),
        TEXTE_2,
    );

    // Les pastilles, sous l'en-tête, à la ligne si besoin.
    let pastilles = pastilles_profil(&p, d);
    let largeurs: Vec<f32> = pastilles.iter().map(|x| x.2).collect();
    let (positions, h) = placer_pastilles(&largeurs, r.width() - 2.0 * PADDING);
    let origine = pos2(r.left() + PADDING, r.top() + HAUT_PASTILLES_MOBILE);
    for ((c, texte, _, metiers), pos) in pastilles.iter().zip(positions) {
        let coin = origine + pos.to_vec2();
        if *metiers {
            let pm = pastille_info(&p, coin, *c, texte);
            // Au doigt, un appui ouvre la liste ; un appui ailleurs la ferme.
            let rep = ui.interact(pm.expand(4.0), ui.id().with("metiers"), Sense::click());
            let id = ui.id().with("metiers-liste");
            if rep.clicked() {
                ui.memory_mut(|m| m.toggle_popup(id));
            }
            if let Some(m) = pe.and_then(|pe| pe.metiers.as_ref()) {
                egui::popup_below_widget(
                    ui,
                    id,
                    &rep,
                    egui::PopupCloseBehavior::CloseOnClickOutside,
                    |ui| liste_metiers(ui, m, 1),
                );
            }
        } else {
            let rect = pastille(&p, coin, *c, texte);
            let energie_basse = texte.starts_with("Énergie") && *c == AMBRE;
            if energie_basse {
                ui.interact(rect, ui.id().with("energie"), Sense::hover())
                    .on_hover_text("Énergie basse : une défaite de plus peut le rendre fantôme.");
            } else if let (Some(a), true) = (&aide, *c == couleur && !texte.starts_with("Énergie"))
            {
                ui.interact(rect, ui.id().with("connexion"), Sense::hover())
                    .on_hover_text(a);
            }
        }
    }

    // Vie et pods, sur toute la largeur.
    let gb = r.left() + PADDING;
    let db = r.right() - PADDING;
    let rangee = |y: f32,
                  nom: &str,
                  valeur: String,
                  pct: f32,
                  couleur: Color32,
                  repere: Option<f32>|
     -> Rect {
        ecrire(&p, pos2(gb, y), Align2::LEFT_CENTER, nom, gras(12.5), TEXTE);
        let wp = ecrire(
            &p,
            pos2(db, y),
            Align2::RIGHT_CENTER,
            &format!("{pct:.0} %"),
            gras(12.5),
            TEXTE,
        );
        ecrire(
            &p,
            pos2(db - wp - 10.0, y),
            Align2::RIGHT_CENTER,
            &valeur,
            normal(12.5),
            TEXTE_2,
        );
        let barre = Rect::from_min_max(pos2(gb, y + 11.0), pos2(db, y + 20.0));
        jauge(
            &p,
            barre,
            pct / 100.0,
            couleur,
            melange(CARTE, couleur, 0.16),
            repere,
        );
        barre
    };
    let y_vie = origine.y + h + 22.0;
    if let Some((v, m)) = pe.and_then(|pe| pe.vie.zip(pe.vie_max)) {
        let pct = if m > 0 {
            v as f32 * 100.0 / m as f32
        } else {
            0.0
        };
        rangee(
            y_vie,
            "Vie",
            format!("{} / {} PV", entier(v), entier(m)),
            pct,
            couleur_etat(pct / 100.0),
            None,
        );
    }
    let y_pods = y_vie + 36.0;
    if let Some((pd, m)) = pe.and_then(|pe| pe.pods.zip(pe.pods_max)) {
        let pct = if m > 0 {
            pd as f32 * 100.0 / m as f32
        } else {
            0.0
        };
        let seuil = t.and_then(|t| t.seuil_banque).map(|s| s as f32);
        let barre = rangee(
            y_pods,
            "Pods",
            format!("{} / {}", entier(pd), entier(m)),
            pct,
            couleur_etat(1.0 - pct / 100.0),
            seuil.map(|s| s / 100.0),
        );
        if let Some(s) = seuil {
            ui.interact(barre.expand(6.0), ui.id().with("pods"), Sense::hover())
                .on_hover_text(format!("Le repère marque le retour en banque, à {s:.0} %."));
        }
    }

    // Les kamas, et ce qu'ils ont gagné ou perdu depuis le début.
    if let Some(k) = pe.and_then(|pe| pe.kamas) {
        let y = y_pods + 32.0;
        let wk = ecrire(
            &p,
            pos2(gb, y),
            Align2::LEFT_TOP,
            &entier(k),
            gras(26.0),
            OR,
        );
        let base = y + 30.0;
        let wl = ecrire(
            &p,
            pos2(gb + wk + 8.0, base),
            Align2::LEFT_BOTTOM,
            "kamas",
            normal(12.5),
            TEXTE_2,
        );
        let ecart = t
            .and_then(|t| t.kamas_debut)
            .map(|d| k - d)
            .filter(|e| *e != 0);
        if let Some(e) = ecart {
            let (s, c) = if e > 0 {
                (format!("+{}", entier(e)), VERT)
            } else {
                (entier(e), ROUGE)
            };
            ecrire(&p, pos2(db, base), Align2::RIGHT_BOTTOM, &s, gras(12.5), c);
        }
        let _ = wl;
    }
}

// ---------- Formats ----------

fn maintenant_ms() -> i64 {
    Local::now().timestamp_millis()
}

fn pluriel(n: i64) -> &'static str {
    if n > 1 {
        "s"
    } else {
        ""
    }
}

/// 12345678 → « 12 345 678 ».
fn entier(n: i64) -> String {
    let s = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}

/// « 12 s », « 3 min 05 », « 1 h 04 ».
fn duree_courte(ms: i64) -> String {
    let s = (ms / 1000).max(0);
    if s < 60 {
        format!("{s} s")
    } else if s < 3600 {
        format!("{} min {:02}", s / 60, s % 60)
    } else {
        format!("{} h {:02}", s / 3600, (s % 3600) / 60)
    }
}

/// « 45 min », « 2 h 05 », « 2 h ».
fn duree_longue(ms: i64) -> String {
    let min = (ms / 60_000).max(0);
    if min < 1 {
        "moins d'1 min".into()
    } else if min < 60 {
        format!("{min} min")
    } else if min % 60 == 0 {
        format!("{} h", min / 60)
    } else {
        format!("{} h {:02}", min / 60, min % 60)
    }
}

#[cfg(test)]
mod tests_symboles {
    use super::*;

    /// L'enveloppe du bouton des MP a l'encombrement de la roue dentée des réglages.
    #[test]
    fn enveloppe_aussi_large_que_la_roue() {
        let ctx = egui::Context::default();
        polices(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let font = egui::TextStyle::Button.resolve(ui.style());
                let p = ui.painter();
                let roue = encre(&p.layout_no_wrap("⚙".into(), font.clone(), TEXTE)).unwrap();
                let env = encre(&p.layout_no_wrap("✉".into(), font.clone(), TEXTE)).unwrap();
                let taille = font.size * roue.width() * 1.12 / env.width();
                let grande = encre(&p.layout_no_wrap(
                    "✉".into(),
                    FontId::new(taille, font.family.clone()),
                    TEXTE,
                ))
                .unwrap();
                println!(
                    "roue {:?} enveloppe {:?} agrandie {:?}",
                    roue.size(),
                    env.size(),
                    grande.size()
                );
                assert!((grande.width() - roue.width() * 1.12).abs() < 1.5);
            });
        });
    }
}
