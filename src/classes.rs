//! Les classes de DOFUS : nom et portrait officiel (encyclopédie de dofus.com), recadré en 128 × 128.
//! L'id est celui de la table breeds du jeu, que le paquet tableau-de-bord publie.

use eframe::egui;
use std::collections::HashMap;

const CLASSES: [(i64, &str, &[u8]); 19] = [
    (1, "Féca", include_bytes!("../classes/1.png")),
    (2, "Osamodas", include_bytes!("../classes/2.png")),
    (3, "Enutrof", include_bytes!("../classes/3.png")),
    (4, "Sram", include_bytes!("../classes/4.png")),
    (5, "Xélor", include_bytes!("../classes/5.png")),
    (6, "Écaflip", include_bytes!("../classes/6.png")),
    (7, "Eniripsa", include_bytes!("../classes/7.png")),
    (8, "Iop", include_bytes!("../classes/8.png")),
    (9, "Crâ", include_bytes!("../classes/9.png")),
    (10, "Sadida", include_bytes!("../classes/10.png")),
    (11, "Sacrieur", include_bytes!("../classes/11.png")),
    (12, "Pandawa", include_bytes!("../classes/12.png")),
    (13, "Roublard", include_bytes!("../classes/13.png")),
    (14, "Zobal", include_bytes!("../classes/14.png")),
    (15, "Steamer", include_bytes!("../classes/15.png")),
    (16, "Eliotrope", include_bytes!("../classes/16.png")),
    (17, "Huppermage", include_bytes!("../classes/17.png")),
    (18, "Ouginak", include_bytes!("../classes/18.png")),
    (20, "Forgelance", include_bytes!("../classes/20.png")),
];

pub fn nom(id: i64) -> Option<&'static str> {
    CLASSES.iter().find(|c| c.0 == id).map(|c| c.1)
}

/// Les noms qu'a la classe `id` dans la liste des personnages du serveur (« SACRIER », « CRA »…).
const NOMS_SERVEUR: [(i64, &[&str]); 19] = [
    (1, &["FECA"]),
    (2, &["OSAMODAS"]),
    (3, &["ENUTROF"]),
    (4, &["SRAM"]),
    (5, &["XELOR"]),
    (6, &["ECAFLIP"]),
    (7, &["ENIRIPSA"]),
    (8, &["IOP"]),
    (9, &["CRA"]),
    (10, &["SADIDA"]),
    (11, &["SACRIER", "SACRIEUR"]),
    (12, &["PANDAWA"]),
    (13, &["ROGUE", "ROUBLARD"]),
    (14, &["MASQUERAIDER", "ZOBAL"]),
    (15, &["FOGGERNAUT", "STEAMER"]),
    (16, &["ELIOTROPE"]),
    (17, &["HUPPERMAGE"]),
    (18, &["OUGINAK"]),
    (20, &["FORGELANCE"]),
];

/// La classe `id` est-elle celle que le serveur nomme `nom` ?
pub fn meme_classe(id: i64, nom: &str) -> bool {
    NOMS_SERVEUR
        .iter()
        .any(|(i, noms)| *i == id && noms.iter().any(|n| n.eq_ignore_ascii_case(nom)))
}

/// Les portraits, décodés à la première demande puis gardés.
#[derive(Default)]
pub struct Portraits {
    textures: HashMap<i64, Option<egui::TextureHandle>>,
}

impl Portraits {
    pub fn portrait(&mut self, ctx: &egui::Context, id: i64) -> Option<egui::TextureHandle> {
        self.textures
            .entry(id)
            .or_insert_with(|| {
                let octets = CLASSES.iter().find(|c| c.0 == id)?.2;
                let image = decoder(octets)?;
                Some(ctx.load_texture(format!("classe-{id}"), image, egui::TextureOptions::LINEAR))
            })
            .clone()
    }
}

fn decoder(octets: &[u8]) -> Option<egui::ColorImage> {
    let mut d = png::Decoder::new(octets);
    d.set_transformations(png::Transformations::normalize_to_color8());
    let mut lecteur = d.read_info().ok()?;
    let mut tampon = vec![0; lecteur.output_buffer_size()];
    let info = lecteur.next_frame(&mut tampon).ok()?;
    let pixels = &tampon[..info.buffer_size()];
    let taille = [info.width as usize, info.height as usize];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => pixels.to_vec(),
        png::ColorType::Rgb => pixels
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        _ => return None,
    };
    Some(egui::ColorImage::from_rgba_unmultiplied(taille, &rgba))
}

#[cfg(test)]
mod tests {
    #[test]
    fn les_portraits_sont_complets() {
        assert_eq!(super::CLASSES.len(), 19);
        for (_, nom, png) in super::CLASSES {
            let image = super::decoder(png).expect(nom);
            assert_eq!(image.size, [128, 128], "{nom}");
        }
    }
}
