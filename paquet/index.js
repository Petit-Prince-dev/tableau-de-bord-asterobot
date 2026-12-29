// tableau-de-bord : ce qu'un script publie pour l'application « Tableau de bord Asterobot ».
//
// N'importe quel script s'en sert en quelques lignes :
//   import { suivre, activite, progression, compter } from "tableau-de-bord";
//   suivre({ script: "Exemple de combat", genre: "combat", seuilBanque: () => values.banque });
//   suivre({ script: "Exemple de récolte", genre: "recolte", compteurs: ["Plantes récoltées"] });
//   activite("Se déplace", "vers la prochaine carte");
//   progression(20, 52, "Trajet de démonstration");
//   compter("Plantes récoltées", 3);
//
// Le genre choisit la vue de l'application : « combat » (combats toutes les 5 minutes), « recolte »
// (le premier compteur toutes les 5 minutes, et les ressources récoltées) ou « vente » (le premier compteur,
// les kamas gagnés, toutes les 5 minutes, le deuxième à côté, et les kamas par ressource que vendu() a notés).
// Tout le reste est relevé tout seul, toutes les 3 s : personnage (classe, niveau, kamas, énergie, vie, y compris
// en combat, pods, position, métiers et leurs niveaux), « En combat » pendant les combats, « Attend la map » puis « Bloqué » quand une
// map ne se charge pas, combats gagnés et perdus, objets ramassés, et l'historique par tranches de 5 minutes.
// Le tout est écrit dans la mémoire du bot, clé « tableau-de-bord ».
import { currentMap, memory } from "asterobot:bot";
import { sleep } from "asterobot:timers";
import { on } from "asterobot:protocol";
import { character, items, jobLevel } from "asterobot:character";
import { onFight, state } from "asterobot:fight";
import { record, text } from "asterobot:gamedata";

const CLE = "tableau-de-bord";
// La classe n'est donnée qu'en combat : elle est retenue à part, pour tous les scripts qui suivent.
const CLE_CLASSE = "tableau-de-bord/classe";
const TRANCHE = 5 * 60000;
const TRANCHES_MAX = 288;        // 24 h
// Un même script relancé moins de 30 min après sa dernière publication reprend ses chiffres.
const REPRISE = 30 * 60000;
// Une map se charge en 0,4 à 2,4 s : au-delà de 6 s, on l'attend ; au-delà de 30 s, le bot est bloqué.
const CHARGEMENT = 6000;
const BLOQUE = 30000;
// Les métiers du jeu (table jobs), sans « Base ».
const METIERS = [2, 11, 13, 15, 16, 24, 26, 27, 28, 36, 41, 44, 48, 60, 62, 63, 64, 65, 74, 75, 78, 79];

let e = null;
let seuil = null;
let enCombatDepuis = null;
let chargeDepuis = null;  // depuis quand la map en cours n'est pas chargée
let inventaire = null;
// Fenêtre de l'HDV ou de la banque ouverte : la liste d'objets du personnage y mêle ceux de la banque. Je ne
// relève pas le butin pendant ce temps, ni quelques secondes après la fermeture, le temps que la liste redevienne
// celle des sacs : je reprends seulement l'état de l'inventaire comme nouveau point de départ.
let fenetre = false;
let reprendreApres = 0;
let ecouteFenetres = false;
const APRES_FERMETURE = 5000;
// Garde-fou : plus que ça d'un objet en un relevé (3 s), ce n'est pas une récolte mais un mouvement de banque.
const SAUT_MAX = 1500;
let butinAuto = true;
let classe = null;     // id de la classe (table breeds)
let position = null;   // la dernière hors combat : en combat, la map est celle du combat
const noms = new Map();
const lieux = new Map();
const nomsMetiers = new Map();

/** À appeler une fois, au tout début du script, avant connect() : l'application voit ainsi le démarrage. */
// butin : "auto" (par défaut) relève le butin en comparant l'inventaire toutes les 3 s ; "script" le laisse au
// script, qui le déclare avec recolte(). « script » est le seul juste pour un script qui passe à la banque ou à
// l'HDV : la liste d'objets d'Asterobot y mêle la banque et garde des piles déjà déposées.
export function suivre({ script, genre = "combat", compteurs = [], seuilBanque = null, butin = "auto" } = {}) {
  const maintenant = Date.now();
  suivreFenetres();
  const ancien = memory.get(CLE);
  const vue = ["recolte", "vente"].includes(genre) ? genre : "combat";
  // Une autre vue repart de zéro : le butin d'une vue « récolte » n'a rien à voir avec des ventes.
  const reprise = ancien && ancien.v === 1 && ancien.script === script && (ancien.genre ?? "combat") === vue
    && maintenant - (ancien.maj ?? 0) < REPRISE;
  e = reprise ? { ...ancien } : nouveau(script, maintenant);
  if (!e.ventes) e.ventes = {};
  // En vue « vente », seules les ventes notées par vendu() (marquées v) restent dans la liste.
  if (vue === "vente") e.butin = Object.fromEntries(Object.entries(e.butin ?? {}).filter(([, b]) => b?.v === true));
  const valeurs = new Map((e.compteurs ?? []).map((c) => [c.nom, c.valeur]));
  e.compteurs = compteurs.map((nom) => ({ nom, valeur: valeurs.get(nom) ?? 0 }));
  e.genre = vue;
  e.activite = { titre: "Démarre", detail: "", depuis: maintenant };
  e.progression = null;
  seuil = seuilBanque;
  butinAuto = butin !== "script";
  classe = memory.get(CLE_CLASSE) ?? null;
  inventaire = compterInventaire();
  suivreCombats();
  void publierEnBoucle();
}

/** Ce que fait le bot : un titre court (« Se déplace ») et un détail (« vers la prochaine carte »). Pour une attente,
 *  { jusqua: heure de fin en ms } : l'application montre un compte à rebours (« prochain tour dans 6 min 50 »). */
export function activite(titre, detail = "", { jusqua = null } = {}) {
  if (!e) return;
  if (e.activite.titre !== titre || e.activite.detail !== detail || (e.activite.jusqua ?? null) !== jusqua) {
    e.activite = { titre, detail, depuis: Date.now(), ...(jusqua ? { jusqua } : {}) };
  }
  publier();
}

/** Où il en est : progression(20, 52, "Boucle des Landes"). Sans argument, l'efface. */
export function progression(n, total, libelle = "") {
  if (!e) return;
  e.progression = n === undefined || n === null ? null : { n, total, libelle };
}

/** Ajoute n à un compteur déclaré dans suivre(). */
export function compter(nom, n = 1) {
  if (!e || !(n > 0)) return;
  const c = e.compteurs.find((x) => x.nom === nom);
  if (!c) return;
  c.valeur += n;
  const t = tranche();
  t.c = { ...t.c, [nom]: (t.c?.[nom] ?? 0) + n };
  publier();
}

/** Une vente à l'HDV : les kamas qu'elle a rapportés, comptés par ressource (vue « vente »). */
/** Ce que le script vient de récolter, pour la liste du butin (avec suivre({ butin: "script" })). */
export function recolte(itemId, n) {
  if (!e || !(n > 0)) return;
  const cle = String(itemId);
  const avant = e.butin[cle];
  e.butin = { ...e.butin, [cle]: { n: (avant?.n ?? 0) + n, nom: avant?.nom ?? nomObjet(Number(itemId)) } };
}

// Les kamas d'une vente, par ressource : seulement en vue « vente », où la liste du butin montre ce que chaque
// ressource a rapporté. Dans une vue « récolte », elle compte des ressources : les kamas n'y ont pas leur place.
export function vendu(itemId, kamas) {
  if (!e || e.genre !== "vente" || !(kamas > 0)) return;
  const cle = String(itemId);
  const avant = e.butin[cle];
  e.butin = { ...e.butin, [cle]: { n: (avant?.n ?? 0) + kamas, nom: avant?.nom ?? nomObjet(Number(itemId)), v: true } };
  publier();
}

/** Les chiffres depuis le début : { debut, compteurs: { nom: valeur }, gagnes, perdus }. */
export function chiffres() {
  if (!e) return { debut: Date.now(), compteurs: {}, gagnes: 0, perdus: 0 };
  return {
    debut: e.debut,
    compteurs: Object.fromEntries(e.compteurs.map((c) => [c.nom, c.valeur])),
    gagnes: e.combats.gagnes,
    perdus: e.combats.perdus,
  };
}

/** Remet tous les chiffres à zéro (compteurs, combats, butin, historique). */
export function remettreAZero() {
  if (!e) return;
  const neuf = nouveau(e.script, Date.now());
  neuf.compteurs = e.compteurs.map((c) => ({ nom: c.nom, valeur: 0 }));
  neuf.genre = e.genre;
  neuf.activite = e.activite;
  neuf.progression = e.progression;
  e = neuf;
  publier();
}

function nouveau(script, maintenant) {
  return {
    v: 1, script: script ?? "", debut: maintenant, kamasDebut: character().kamas ?? null,
    compteurs: [], combats: { gagnes: 0, perdus: 0 }, butin: {}, ventes: {}, tranches: [],
    activite: { titre: "Démarre", detail: "", depuis: maintenant }, progression: null,
  };
}

function tranche() {
  const t = Math.floor(Date.now() / TRANCHE) * TRANCHE;
  const der = e.tranches[e.tranches.length - 1];
  if (der && der.t === t) return der;
  const neuve = { t, c: {}, g: 0, p: 0 };
  e.tranches = [...e.tranches, neuve].slice(-TRANCHES_MAX);
  return neuve;
}

function suivreCombats() {
  onFight((ev) => {
    try {
      if (!e) return;
      if (ev.type === "started") { enCombatDepuis = Date.now(); return; }
      if (ev.type !== "ended") return;
      enCombatDepuis = null;
      const t = tranche();
      if (ev.summary?.alive) { e.combats.gagnes++; t.g++; } else { e.combats.perdus++; t.p++; }
      publier();
    } catch (err) { /* le compte de ce combat est perdu, le script continue */ }
  });
}

// La quantité vraiment dans les sacs. Fenêtre de l'HDV ou de la banque ouverte, l'inventaire mêle les objets de la
// banque (storageQuantities) : ils ne doivent pas compter comme ramassés.
function dansLesSacs(s) {
  const stockages = s.storageQuantities ?? [];
  if (stockages.length === 0) return s.quantity;
  return stockages.filter((q) => q.storage === "STORAGE_INVENTORY").reduce((t, q) => t + Number(q.quantity ?? 0), 0);
}

// Chaque lot vendu à l'HDV, quel que soit le script : le jeu l'annonce (« Banque : + %0 Kamas (vente : %3 %2). »,
// messages 65 et 73 ; paramètres 0 = kamas, 2 = objet, 3 = quantité). Je le note dans e.ventes, par objet :
// quantité vendue et kamas gagnés.
const MESSAGES_VENTE = [65, 73];
function noterVente(t) {
  if (!e || !MESSAGES_VENTE.includes(Number(t.payload?.messageId))) return;
  const p = t.payload?.parameters ?? [];
  const kamas = Number(p[0]), id = Number(p[2]), n = Number(p[3]);
  if (!(kamas > 0) || !(id > 0)) return;
  const cle = String(id);
  const avant = (e.ventes ?? {})[cle];
  e.ventes = { ...(e.ventes ?? {}), [cle]: { n: (avant?.n ?? 0) + (n > 0 ? n : 0), k: (avant?.k ?? 0) + kamas, nom: avant?.nom ?? nomObjet(id) } };
}

function suivreFenetres() {
  if (ecouteFenetres) return;
  ecouteFenetres = true;
  try {
    on((t) => t.direction === "inbound" && t.type === "TextInformationEvent", (t) => { try { noterVente(t); } catch (err) { /* vente non notée */ } });
    on((t) => (t.direction === "outbound" && t.type === "InventoryUpdateMergedInventoryTypeRequest")
      || (t.direction === "inbound" && ["ExchangeBidBuyerStartedEvent", "ExchangeBidSellerStartedEvent", "StorageInventoryContentEvent"].includes(t.type)),
    () => { fenetre = true; });
    on((t) => t.direction === "inbound" && t.type === "ExchangeLeaveEvent", () => {
      if (fenetre) reprendreApres = Date.now() + APRES_FERMETURE;
      fenetre = false;
    });
  } catch (err) { ecouteFenetres = false; }
}

function compterInventaire() {
  const liste = items();
  if (!liste) return null;
  const m = new Map();
  for (const s of liste) m.set(s.itemId, (m.get(s.itemId) ?? 0) + dansLesSacs(s));
  return m;
}

// Objets ramassés : ce qui apparaît dans l'inventaire entre deux relevés. Ce qui part (banque, ventes) ne compte pas.
function releverButin() {
  const apres = compterInventaire();
  if (!apres) return;
  if (fenetre || Date.now() < reprendreApres) { inventaire = apres; return; }
  if (inventaire) {
    for (const [id, n] of apres) {
      const d = n - (inventaire.get(id) ?? 0);
      if (d <= 0 || d > SAUT_MAX) continue;
      const cle = String(id);
      const avant = e.butin[cle];
      e.butin = { ...e.butin, [cle]: { n: (avant?.n ?? 0) + d, nom: avant?.nom ?? nomObjet(id) } };
    }
  }
  inventaire = apres;
}

function nomObjet(id) {
  if (!noms.has(id)) {
    let nom = null;
    try { nom = text(record("items", id)?.name_id) ?? null; } catch (err) { /* nom inconnu */ }
    noms.set(id, nom ?? `Objet n°${id}`);
  }
  return noms.get(id);
}

// Les métiers que le personnage a, du plus haut niveau au plus bas : [{ nom, niveau }]. Null tant que le serveur
// ne les a pas envoyés.
function metiers() {
  const liste = [];
  for (const id of METIERS) {
    const niveau = jobLevel(id);
    if (niveau === undefined) return null;
    if (niveau > 0) liste.push({ nom: nomMetier(id), niveau });
  }
  return liste.sort((a, b) => b.niveau - a.niveau || a.nom.localeCompare(b.nom));
}

function nomMetier(id) {
  if (!nomsMetiers.has(id)) {
    let nom = null;
    try { nom = text(record("jobs", id)?.name_id) ?? null; } catch (err) { /* nom inconnu */ }
    nomsMetiers.set(id, nom ?? `Métier n°${id}`);
  }
  return nomsMetiers.get(id);
}

function lieu(mapId) {
  const cle = String(mapId);
  if (!lieux.has(cle)) {
    let l = null;
    try {
      const m = record("maps_information", Number(mapId));
      if (m) {
        const zone = m.sub_area_id ? text(record("sub_areas", m.sub_area_id)?.name_id) : undefined;
        l = { x: m.pos_x, y: m.pos_y, zone: zone ?? null };
      }
    } catch (err) { /* map inconnue */ }
    lieux.set(cle, l);
  }
  return lieux.get(cle);
}

function publier() {
  if (!e) return;
  try {
    if (e.genre !== "vente" && butinAuto) releverButin();
    const c = character();
    if (e.kamasDebut === null && c.kamas !== undefined) e.kamasDebut = c.kamas;
    const combat = c.inFight === true;
    const map = combat ? undefined : currentMap();
    if (map) position = lieu(map.mapId) ?? position;
    if (combat && enCombatDepuis === null) enCombatDepuis = Date.now();
    if (!combat) enCombatDepuis = null;
    // En combat, la vie du personnage n'est à jour que dans l'état du combat.
    let vie = c.life, vieMax = c.maxLife;
    if (combat) {
      const f = state();
      const moi = f?.fighters?.find((x) => String(x.id) === String(f.characterId));
      if (moi?.life !== undefined) { vie = moi.life; vieMax = moi.maxLife ?? vieMax; }
      if (moi?.breed !== undefined && moi.breed !== classe) { classe = moi.breed; memory.set(CLE_CLASSE, classe); }
    }
    // La map est chargée une fois que son contenu est arrivé : avant, le personnage n'a pas de cellule.
    const chargee = combat || map?.cellId !== undefined;
    if (chargee) chargeDepuis = null;
    else if (chargeDepuis === null) chargeDepuis = Date.now();
    const s = typeof seuil === "function" ? seuil() : seuil;
    memory.set(CLE, {
      ...e,
      maj: Date.now(),
      activite: activiteVue(combat),
      seuilBanque: typeof s === "number" ? s : null,
      perso: {
        classe, niveau: c.level ?? null, kamas: c.kamas ?? null, energie: c.energy ?? null,
        vie: vie ?? null, vieMax: vieMax ?? null, pods: c.weight ?? null, podsMax: c.maxWeight ?? null,
        x: position?.x ?? null, y: position?.y ?? null, zone: position?.zone ?? null,
        metiers: metiers(),
      },
    });
  } catch (err) { /* l'application attendra la prochaine publication */ }
}

// Ce que l'application montre : le combat et une map qui ne se charge pas passent avant l'activité du script.
function activiteVue(combat) {
  const maintenant = Date.now();
  if (combat) return { titre: "En combat", detail: "", depuis: enCombatDepuis ?? maintenant };
  const attente = chargeDepuis === null ? 0 : maintenant - chargeDepuis;
  if (attente >= BLOQUE) {
    return { titre: "Bloqué", detail: "la map ne se charge pas : regarde le client DOFUS", depuis: chargeDepuis, alerte: true };
  }
  if (attente >= CHARGEMENT) return { titre: "Attend la map", detail: "elle n'est pas encore chargée", depuis: chargeDepuis };
  return e.activite;
}

async function publierEnBoucle() {
  for (;;) {
    publier();
    await sleep(3000);
  }
}
