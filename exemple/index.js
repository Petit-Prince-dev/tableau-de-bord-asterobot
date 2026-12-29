// Démonstration avec des compteurs fictifs. Ne lance aucune action en jeu.
// La clé de suivi est commune aux scripts du même bot. Réserver cet exemple à un bot de test.
import { suivre, activite, progression, compter } from "tableau-de-bord";
import { sleep } from "asterobot:timers";

export default async function demonstration() {
  suivre({ script: "Exemple", genre: "recolte", compteurs: ["Exemples"], butin: "script" });
  activite("Démonstration", "Compteurs fictifs");
  for (let n = 1; n <= 6; n++) {
    progression(n, 6, "Exemple");
    compter("Exemples", 1);
    await sleep(3000);
  }
  progression(null);
  activite("Démonstration terminée");
  await sleep(6000);
}
