//! Verre liquide : le fond se courbe près des bords, un trait de lumière en suit le contour.
//!
//! `refracter` calcule point par point sur le processeur, donc seulement pour le mode photo. À l'écran, `vitre` fait le
//! même effet sur la carte graphique, avec la forme, la courbure et la lumière d'ici.

/// Direction d'où vient la lumière : le haut gauche.
const LUMIERE: (f32, f32) = (
    -std::f32::consts::FRAC_1_SQRT_2,
    -std::f32::consts::FRAC_1_SQRT_2,
);

/// Part du reflet encore visible là où le contour tourne le dos à la lumière.
const AMBIANT: f32 = 0.15;

/// Part du reflet qui s'étale sur toute la bande courbée, le reste tenant dans le trait du bord.
const DIFFUS: f32 = 0.25;

/// Morceau de verre aux coins arrondis, en pixels de l'écran.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Forme {
    pub x: i32,
    pub y: i32,
    pub largeur: i32,
    pub hauteur: i32,
    pub rayon: f32,
}

/// Ce que le verre fait au fond. `bord` et `refraction` sont en pixels, le reste va de 0 à 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lentille {
    /// Largeur de la bande courbée, le long du contour.
    pub bord: f32,
    /// Décalage du fond au ras du contour.
    pub refraction: f32,
    /// Écart entre le rouge et le bleu, en part du décalage.
    pub dispersion: f32,
    /// Couleur ajoutée à celle du fond.
    pub saturation: f32,
}

impl Forme {
    /// Distance du centre d'un pixel au contour, positive dedans, et direction qui sort par le plus court chemin.
    pub fn contour(&self, x: i32, y: i32) -> (f32, (f32, f32)) {
        let demi = (self.largeur as f32 / 2.0, self.hauteur as f32 / 2.0);
        let rayon = self.rayon.min(demi.0).min(demi.1).max(0.0);
        let ecart = (
            (x - self.x) as f32 + 0.5 - demi.0,
            (y - self.y) as f32 + 0.5 - demi.1,
        );
        // Position par rapport au centre du coin le plus proche.
        let coin = (
            ecart.0.abs() - (demi.0 - rayon),
            ecart.1.abs() - (demi.1 - rayon),
        );
        let signe = (1_f32.copysign(ecart.0), 1_f32.copysign(ecart.1));
        if coin.0 > 0.0 && coin.1 > 0.0 {
            let longueur = coin.0.hypot(coin.1);
            let normale = (signe.0 * coin.0 / longueur, signe.1 * coin.1 / longueur);
            (rayon - longueur, normale)
        } else if coin.0 > coin.1 {
            (rayon - coin.0, (signe.0, 0.0))
        } else {
            (rayon - coin.1, (0.0, signe.1))
        }
    }

    /// Bande courbée ramenée à la demi-épaisseur : au-delà, les deux bords se croiseraient en une couture au milieu.
    pub fn bande(&self, bord: f32) -> f32 {
        bord.min(self.largeur.min(self.hauteur) as f32 / 2.0)
    }

    /// Pixels du cadre de la forme qui tombent dans une image de cette taille.
    fn pixels(&self, largeur: i32, hauteur: i32) -> impl Iterator<Item = (i32, i32)> + use<> {
        let colonnes = self.x.max(0)..(self.x + self.largeur).min(largeur);
        let lignes = self.y.max(0)..(self.y + self.hauteur).min(hauteur);
        lignes.flat_map(move |y| colonnes.clone().map(move |x| (x, y)))
    }
}

/// Image de l'écran, une ligne après l'autre, en `0xAARRVVBB`.
#[derive(Clone, Copy)]
pub struct Fond<'a> {
    pub pixels: &'a [u32],
    pub largeur: i32,
    pub hauteur: i32,
}

impl Fond<'_> {
    fn pixel(&self, x: i32, y: i32) -> u32 {
        let x = x.clamp(0, self.largeur - 1).cast_unsigned() as usize;
        let y = y.clamp(0, self.hauteur - 1).cast_unsigned() as usize;
        self.pixels[y * self.largeur.cast_unsigned() as usize + x]
    }

    /// Composante lue entre quatre pixels ; hors de l'écran, le bord se prolonge.
    fn lire(&self, x: f32, y: f32, decalage: u32) -> f32 {
        let (gauche, haut) = (x.floor(), y.floor());
        let (part_x, part_y) = (x - gauche, y - haut);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "position d'écran, bornée par `pixel`"
        )]
        let (gauche, haut) = (gauche as i32, haut as i32);
        let voisin = |dx, dy| composante(self.pixel(gauche + dx, haut + dy), decalage);
        let ligne = |dy| melanger(voisin(0, dy), voisin(1, dy), part_x);
        melanger(ligne(0), ligne(1), part_y)
    }
}

/// Rend le fond tel qu'on le voit à travers chaque forme ; il ne change pas ailleurs.
pub fn refracter(fond: Fond, formes: &[Forme], lentille: Lentille) -> Vec<u32> {
    let mut sortie = fond.pixels.to_vec();
    if lentille.refraction <= 0.0 && lentille.saturation <= 0.0 {
        return sortie;
    }
    for forme in formes {
        let bord = forme.bande(lentille.bord);
        for (x, y) in forme.pixels(fond.largeur, fond.hauteur) {
            let (distance, normale) = forme.contour(x, y);
            if distance <= -1.0 {
                continue;
            }
            let decalage = lentille.refraction * courbure(distance, bord);
            let lire = |part: f32, rang| {
                let vers_le_centre = decalage * part;
                fond.lire(
                    normale.0.mul_add(-vers_le_centre, x as f32),
                    normale.1.mul_add(-vers_le_centre, y as f32),
                    rang,
                )
            };
            let teinte = [
                lire(1.0 - lentille.dispersion, 16),
                lire(1.0, 8),
                lire(1.0 + lentille.dispersion, 0),
            ];
            sortie[(y * fond.largeur + x).cast_unsigned() as usize] =
                assembler(saturer(teinte, lentille.saturation), 255.0);
        }
    }
    sortie
}

/// Rend la lumière que le contour renvoie : du blanc prémultiplié, transparent partout ailleurs.
pub fn eclairer(
    (largeur, hauteur): (i32, i32),
    formes: &[Forme],
    reflet: f32,
    trait_: f32,
    bord: f32,
) -> Vec<u32> {
    let mut sortie = vec![0; (largeur * hauteur).cast_unsigned() as usize];
    for forme in formes {
        let bord = forme.bande(bord);
        for (x, y) in forme.pixels(largeur, hauteur) {
            let (distance, normale) = forme.contour(x, y);
            if distance <= -1.0 {
                continue;
            }
            let face = normale.0.mul_add(LUMIERE.0, normale.1 * LUMIERE.1).abs();
            let force = (1.0 - AMBIANT).mul_add(face * face, AMBIANT);
            // Le trait s'arrête en fondu sur un pixel, pour ne pas dessiner d'escalier.
            let net = (trait_ + 0.5 - distance).clamp(0.0, 1.0);
            let large = courbure(distance, bord);
            let blanc = 255.0 * reflet * force * net.mul_add(1.0 - DIFFUS, large * DIFFUS);
            sortie[(y * largeur + x).cast_unsigned() as usize] = assembler([blanc; 3], blanc);
        }
    }
    sortie
}

/// Pente du verre : nulle au-delà de `bord`, elle monte jusqu'à 1 au ras du contour comme le flanc d'une goutte.
pub fn courbure(distance: f32, bord: f32) -> f32 {
    if bord <= 0.0 {
        return 0.0;
    }
    let part = 1.0 - (distance / bord).clamp(0.0, 1.0);
    1.0 - part.mul_add(-part, 1.0).sqrt()
}

/// Éloigne chaque composante du gris de même clarté.
fn saturer([r, v, b]: [f32; 3], saturation: f32) -> [f32; 3] {
    let gris = 0.2126_f32.mul_add(r, 0.7152_f32.mul_add(v, 0.0722 * b));
    [r, v, b].map(|teinte| (teinte - gris).mul_add(1.0 + saturation, gris))
}

fn melanger(debut: f32, fin: f32, part: f32) -> f32 {
    (fin - debut).mul_add(part, debut)
}

fn composante(pixel: u32, decalage: u32) -> f32 {
    f32::from((pixel >> decalage) as u8)
}

fn assembler([r, v, b]: [f32; 3], alpha: f32) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "valeur bornée à un octet"
    )]
    let octet = |valeur: f32| u32::from(valeur.round().clamp(0.0, 255.0) as u8);
    octet(alpha) << 24 | octet(r) << 16 | octet(v) << 8 | octet(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LARGEUR: i32 = 80;
    const HAUTEUR: i32 = 60;
    const FORME: Forme = Forme {
        x: 10,
        y: 10,
        largeur: 60,
        hauteur: 40,
        rayon: 16.0,
    };
    const LENTILLE: Lentille = Lentille {
        bord: 12.0,
        refraction: 10.0,
        dispersion: 0.2,
        saturation: 0.0,
    };

    /// Dégradé où deux pixels ne se ressemblent jamais.
    fn degrade() -> Vec<u32> {
        (0..HAUTEUR)
            .flat_map(|y| (0..LARGEUR).map(move |x| (x, y)))
            .map(|(x, y)| 0xFF00_0000 | ((x * 3) << 16 | (y * 4) << 8 | (x + y)).cast_unsigned())
            .collect()
    }

    fn voir(pixels: &[u32], lentille: Lentille) -> Vec<u32> {
        let fond = Fond {
            pixels,
            largeur: LARGEUR,
            hauteur: HAUTEUR,
        };
        refracter(fond, &[FORME], lentille)
    }

    fn en(pixels: &[u32], x: i32, y: i32) -> u32 {
        pixels[(y * LARGEUR + x).cast_unsigned() as usize]
    }

    #[test]
    fn un_verre_eteint_laisse_le_fond_intact() {
        let fond = degrade();
        assert_eq!(voir(&fond, Lentille::default()), fond);
    }

    #[test]
    fn le_bord_courbe_le_fond_mais_pas_le_centre_ni_le_dehors() {
        let fond = degrade();
        let vu = voir(&fond, LENTILLE);
        assert_eq!(en(&vu, 40, 30), en(&fond, 40, 30));
        assert_eq!(en(&vu, 5, 30), en(&fond, 5, 30));
        // Le coin du cadre est hors de l'arrondi.
        assert_eq!(en(&vu, 10, 10), en(&fond, 10, 10));
        // À gauche, on voit ce qui se trouve plus à droite.
        assert!(composante(en(&vu, 10, 30), 16) > composante(en(&fond, 10, 30), 16) + 9.0);
        assert!(composante(en(&vu, 69, 30), 16) < composante(en(&fond, 69, 30), 16) - 9.0);
    }

    #[test]
    fn un_bord_plus_large_que_le_verre_ne_laisse_pas_de_couture() {
        let fond = degrade();
        let large = Lentille {
            bord: 40.0,
            ..LENTILLE
        };
        let vu = voir(&fond, large);
        // Les deux lignes qui se touchent au milieu du verre, où la direction du bord s'inverse.
        for y in [29, 30] {
            assert_eq!(en(&vu, 40, y), en(&fond, 40, y));
        }
        assert_ne!(en(&vu, 40, 12), en(&fond, 40, 12));
    }

    #[test]
    fn la_saturation_epargne_les_gris() {
        assert_eq!(saturer([80.0; 3], 0.5).map(f32::round), [80.0; 3]);
        let [r, _, b] = saturer([200.0, 100.0, 50.0], 0.5);
        assert!(r > 200.0 && b < 50.0);
    }

    #[test]
    fn la_lumiere_vient_du_haut_gauche_et_reste_au_bord() {
        let lumiere = eclairer((LARGEUR, HAUTEUR), &[FORME], 1.0, 1.0, 12.0);
        // Pixels des quatre arrondis, sur leur diagonale.
        let (pres, loin) = (15, 5);
        let haut_gauche = en(&lumiere, pres, pres) >> 24;
        let haut_droite = en(&lumiere, LARGEUR - 1 - pres, pres) >> 24;
        let bas_droite = en(&lumiere, LARGEUR - 1 - pres, HAUTEUR - 1 - pres) >> 24;
        assert!(haut_gauche > 2 * haut_droite, "{haut_gauche} {haut_droite}");
        assert_eq!(haut_gauche, bas_droite);
        assert_eq!(en(&lumiere, 40, 30), 0);
        assert_eq!(en(&lumiere, loin, 30), 0);
    }

    #[test]
    fn une_forme_qui_depasse_de_l_ecran_reste_sans_danger() {
        let fond = degrade();
        let depasse = Forme {
            x: -20,
            y: 40,
            largeur: 200,
            ..FORME
        };
        let vu = refracter(
            Fond {
                pixels: &fond,
                largeur: LARGEUR,
                hauteur: HAUTEUR,
            },
            &[depasse],
            LENTILLE,
        );
        assert_eq!(vu.len(), fond.len());
    }
}
