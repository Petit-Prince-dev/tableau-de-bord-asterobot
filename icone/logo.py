"""Dessine le logo du Tableau de bord Asterobot : tuile gris-noir, trois barres montantes.
Usage : py -I logo.py <dossier de sortie>  → logo.png (256), logo.ico (16 à 256), apercu.png."""
import os
import sys
from PIL import Image, ImageDraw

sortie = sys.argv[1]
os.makedirs(sortie, exist_ok=True)
N = 1024  # dessin en grand, réduit ensuite : bords lisses


def tuile():
    im = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    marge = int(N * 0.04)
    rayon = int(N * 0.23)
    # Fond : dégradé vertical gris-noir.
    fond = Image.new("RGBA", (N, N))
    d = ImageDraw.Draw(fond)
    haut, bas = (0x2a, 0x2c, 0x33), (0x12, 0x13, 0x16)
    for y in range(N):
        t = y / (N - 1)
        d.line([(0, y), (N, y)], fill=tuple(round(a + (b - a) * t) for a, b in zip(haut, bas)) + (255,))
    masque = Image.new("L", (N, N), 0)
    ImageDraw.Draw(masque).rounded_rectangle([marge, marge, N - marge, N - marge], rayon, fill=255)
    im.paste(fond, (0, 0), masque)
    # Liseré clair.
    ImageDraw.Draw(im).rounded_rectangle([marge, marge, N - marge, N - marge], rayon,
                                         outline=(0x3a, 0x3c, 0x44, 255), width=int(N * 0.012))

    # Trois barres montantes : bleu, vert, or.
    d = ImageDraw.Draw(im)
    bas_barres = int(N * 0.76)
    largeur = int(N * 0.155)
    ecart = int(N * 0.07)
    total = 3 * largeur + 2 * ecart
    x0 = (N - total) // 2
    hauteurs = [0.30, 0.46, 0.62]
    couleurs = [(0x4c, 0x8d, 0xff), (0x3e, 0xcf, 0x74), (0xf8, 0xc6, 0x4a)]
    for i, (h, c) in enumerate(zip(hauteurs, couleurs)):
        x = x0 + i * (largeur + ecart)
        d.rounded_rectangle([x, bas_barres - int(N * h), x + largeur, bas_barres], largeur // 2.6, fill=c + (255,))
    return im


grand = tuile()
grand.resize((256, 256), Image.LANCZOS).save(os.path.join(sortie, "logo.png"))
tailles = [16, 20, 24, 32, 40, 48, 64, 128, 256]
grand.resize((256, 256), Image.LANCZOS).save(os.path.join(sortie, "logo.ico"), sizes=[(t, t) for t in tailles])

# Aperçu : chaque taille sur fond sombre et sur fond clair.
ap = Image.new("RGB", (sum(t + 16 for t in tailles) + 16, 2 * 272), (0x20, 0x20, 0x20))
ImageDraw.Draw(ap).rectangle([0, 272, ap.width, ap.height], fill=(0xee, 0xee, 0xee))
x = 16
for t in tailles:
    petit = grand.resize((t, t), Image.LANCZOS)
    ap.paste(petit, (x, 16), petit)
    ap.paste(petit, (x, 272 + 16), petit)
    x += t + 16
ap.save(os.path.join(sortie, "apercu.png"))
print("ok")
