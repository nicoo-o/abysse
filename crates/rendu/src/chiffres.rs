//! Chiffres en matrice de points, dessinés par nous sur une grille de 5 × 7.
//!
//! Ce module ne connaît que des colonnes et des lignes : la taille d'un point vient du thème, son tracé de `maquette`.

/// Nombre de lignes d'un caractère.
pub const LIGNES: u16 = 7;

/// Colonnes vides entre deux caractères.
const ESPACE: u16 = 1;

/// Rend les points allumés de `texte` (colonne, ligne) et sa largeur en colonnes.
///
/// Un caractère sans grille laisse un vide de la largeur du deux-points.
pub fn points(texte: &str) -> (Vec<(u16, u16)>, u16) {
    let mut allumes = Vec::new();
    let mut colonne = 0;
    for caractere in texte.chars() {
        let grille = grille(caractere);
        let largeur = grille.map_or(1, |lignes| largeur(&lignes));
        for (ligne, rangee) in (0..).zip(grille.unwrap_or([""; LIGNES as usize])) {
            for (decalage, case) in (0..).zip(rangee.bytes()) {
                if case == b'#' {
                    allumes.push((colonne + decalage, ligne));
                }
            }
        }
        colonne += largeur + ESPACE;
    }
    (allumes, colonne.saturating_sub(ESPACE))
}

fn largeur(lignes: &[&str; LIGNES as usize]) -> u16 {
    u16::try_from(lignes[0].len()).unwrap_or(0)
}

#[rustfmt::skip]
const fn grille(caractere: char) -> Option<[&'static str; LIGNES as usize]> {
    Some(match caractere {
        '0' => [" ### ", "#   #", "#   #", "#   #", "#   #", "#   #", " ### "],
        '1' => ["  #  ", " ##  ", "  #  ", "  #  ", "  #  ", "  #  ", " ### "],
        '2' => [" ### ", "#   #", "    #", "  ## ", " #   ", "#    ", "#####"],
        '3' => [" ### ", "#   #", "    #", "  ## ", "    #", "#   #", " ### "],
        '4' => ["   # ", "  ## ", " # # ", "#  # ", "#####", "   # ", "   # "],
        '5' => ["#####", "#    ", "#### ", "    #", "    #", "#   #", " ### "],
        '6' => [" ### ", "#    ", "#    ", "#### ", "#   #", "#   #", " ### "],
        '7' => ["#####", "    #", "   # ", "   # ", "  #  ", "  #  ", "  #  "],
        '8' => [" ### ", "#   #", "#   #", " ### ", "#   #", "#   #", " ### "],
        '9' => [" ### ", "#   #", "#   #", " ####", "    #", "    #", " ### "],
        ':' => [" ", " ", "#", " ", "#", " ", " "],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_grille_est_rectangulaire_et_differente() {
        let grilles: Vec<_> = "0123456789:"
            .chars()
            .map(|c| grille(c).expect("grille présente"))
            .collect();
        for lignes in &grilles {
            assert!(lignes.iter().all(|l| l.len() == lignes[0].len()));
        }
        for (rang, lignes) in grilles.iter().enumerate() {
            assert!(!grilles[rang + 1..].contains(lignes));
        }
    }

    #[test]
    fn la_largeur_compte_les_caracteres_et_leurs_espaces() {
        // Quatre chiffres de 5, un deux-points de 1 et quatre espaces.
        let (allumes, largeur) = points("10:24");
        assert_eq!(largeur, 25);
        assert!(
            allumes
                .iter()
                .all(|&(colonne, ligne)| colonne < largeur && ligne < LIGNES)
        );
        assert!(allumes.contains(&(12, 2)) && allumes.contains(&(12, 4)));
    }

    #[test]
    fn un_texte_vide_n_a_aucun_point() {
        assert_eq!(points(""), (Vec::new(), 0));
    }
}
