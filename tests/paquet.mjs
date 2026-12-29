// Aucune connexion. Les objets du jeu et l'horloge sont simulés en mémoire.
import { strict as assert } from "node:assert";
import { readFileSync, writeFileSync } from "node:fs";
import vm from "node:vm";

const source = path => readFileSync(new URL(path, import.meta.url), "utf8");
const maintenant = Date.UTC(2024, 0, 1, 12);
const context = vm.createContext({ Date: class extends Date { static now() { return maintenant; } } });
const cache = new Map(), ecoutes = [];
let combat;
const donnees = {
  "asterobot:bot": { currentMap: () => ({mapId: 1, cellId: 2}), memory: cache },
  "asterobot:timers": { sleep: () => new Promise(() => {}) },
  "asterobot:protocol": { on: (filtre, fn) => ecoutes.push([filtre,fn]) },
  "asterobot:character": {
    character: () => ({level: 1, life: 15, maxLife: 20, kamas: 100, weight: 5, maxWeight: 10}),
    items: () => [], jobLevel: () => 0
  },
  "asterobot:fight": { onFight: fn => { combat = fn; }, state: () => ({}) },
  "asterobot:gamedata": { record: () => ({}), text: () => "Objet fictif" }
};
const modules = {};
for (const [nom, fonctions] of Object.entries(donnees)) {
  modules[nom] = new vm.SyntheticModule(Object.keys(fonctions), function () {
    for (const [cle, valeur] of Object.entries(fonctions)) this.setExport(cle, valeur);
  }, {context});
}
async function charger(chemin) {
  const m = new vm.SourceTextModule(source(chemin), {context});
  await m.link(id => modules[id]);
  await m.evaluate();
  return m;
}
const lib = modules["tableau-de-bord"] = await charger("../paquet/index.js");
const t = lib.namespace, lire = () => cache.get("tableau-de-bord");
const demo = await charger("../exemple/index.js");
void demo.namespace.default();
assert.equal(lire().compteurs[0].valeur, 1);
assert.equal(lire().progression.total, 6);
t.suivre({script:"Exemple de lecture", genre:"recolte", compteurs:["Objets"], butin:"script"});
t.activite("Essai local"); t.progression(2, 4, "Simulation");
t.recolte(1, 3); t.compter("Objets", 3);
assert.equal(lire().tranches[0].c.Objets, 3);
assert.equal(lire().butin[1].n, 3);
assert.equal(lire().perso.vie, 15);
const fixture = new URL("exemple-fictif.json", import.meta.url);
if (process.argv.includes("--generer")) writeFileSync(fixture, JSON.stringify(lire(), null, 2)+"\n");
assert.deepEqual(JSON.parse(JSON.stringify(lire())), JSON.parse(readFileSync(fixture, "utf8")));
t.suivre({script:"Exemple de combat", genre:"combat"});
combat({type:"ended", summary:{alive:true}});
assert.equal(lire().combats.gagnes, 1);
t.suivre({script:"Exemple de vente", genre:"vente", compteurs:["Kamas"]});
const vente = {direction:"inbound", type:"TextInformationEvent",payload:{messageId:65,parameters:[100,0,1,2]}};
for (const [accepte,fn] of ecoutes) if (accepte(vente)) fn(vente);
t.vendu(1,100); t.compter("Kamas",100);
assert.equal(lire().ventes[1].n,2);
assert.equal(lire().butin[1].n,100);
t.remettreAZero();
assert.equal(lire().compteurs[0].valeur,0);
console.log("Exemple et suivi hors ligne validés en récolte, combat et vente.");
