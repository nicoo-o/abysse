//! Thème : toutes les valeurs visuelles d'Abysse, lues dans un fichier TOML.
//!
//! `themes/defaut.toml` est intégré à l'exécutable ; `theme.toml`, dans le dossier de données, le remplace en entier.
//! Au moindre défaut de ce fichier, le thème par défaut sert et une ligne du journal dit pourquoi.

use std::fs::File;
use std::io::{ErrorKind, Read as _};
use std::ops::RangeInclusive;
use std::path::Path;

use abysse_systeme::contexte::Contexte;
use abysse_systeme::journal;
use serde::Deserialize;
use windows::UI::Color;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

use crate::apparence::Apparence;
use crate::fond::Couleurs;

const NOM: &str = "theme.toml";
const DEFAUT: &str = include_str!("../themes/defaut.toml");

/// Les variantes du mélange choisi par l'auteur : chacune n'est qu'un fichier de thème.
const DIRECTIONS: [(&str, &str); 3] = [
    ("melange", include_str!("../themes/melange.toml")),
    (
        "melange-trame",
        include_str!("../themes/melange-trame.toml"),
    ),
    (
        "melange-couleur",
        include_str!("../themes/melange-couleur.toml"),
    ),
];
/// Directions des deux premiers tours, gardées jusqu'à l'accord de l'auteur : plus dessinées, mais toujours lisibles.
#[cfg(test)]
const ANCIENNES: [(&str, &str); 8] = [
    ("points", include_str!("../themes/points.toml")),
    ("verre", include_str!("../themes/verre.toml")),
    ("profondeur", include_str!("../themes/profondeur.toml")),
    ("relief", include_str!("../themes/relief.toml")),
    ("goutte", include_str!("../themes/goutte.toml")),
    ("matrice", include_str!("../themes/matrice.toml")),
    ("bulles", include_str!("../themes/bulles.toml")),
    ("fume", include_str!("../themes/fume.toml")),
];
/// Bien plus qu'un thème complet et commenté, en octets.
const TAILLE_MAX: u64 = 64 * 1024;
/// Une raison peut citer le fichier : elle reste courte dans le journal.
const RAISON_MAX: usize = 200;

/// Mesures en DIP, durées en millisecondes. Le sens de chaque valeur est écrit dans `themes/defaut.toml`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    pub formes: Formes,
    pub tailles: Tailles,
    pub polices: Polices,
    pub durees: Durees,
    pub matiere: Matiere,
    pub clair: Palette,
    pub sombre: Palette,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Formes {
    pub rayon: f32,
    pub contour: f32,
    pub ilots: bool,
    pub bulles: bool,
    pub plein: f32,
    pub grain: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tailles {
    pub barre: f32,
    pub icone: f32,
    pub marge: f32,
    pub ecart: f32,
    pub temoin: f32,
    pub temoin_actif: f32,
    pub dessin: f32,
    pub detachement: f32,
    pub point: f32,
    pub ombre: f32,
    pub chute: f32,
    pub flou: f32,
    pub bord: f32,
    pub refraction: f32,
    pub grille: f32,
    pub survol: f32,
    pub rebond: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Polices {
    pub famille: String,
    pub corps: f32,
    pub graisse: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Durees {
    pub survol: u16,
    pub apparition: u16,
    pub lancement: u16,
    pub ouverture: u16,
    pub fermeture: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Matiere {
    pub opacite: f32,
    pub tuile: f32,
    pub filet: f32,
    pub lueur: f32,
    pub ombre: f32,
    pub monochrome: f32,
    pub reflet: f32,
    pub dispersion: f32,
    pub saturation: f32,
    pub grille: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Palette {
    pub fond: Couleur,
    pub teinte: Couleur,
    pub encre: Couleur,
    pub accent: Couleur,
    pub tuile: Couleur,
    pub filet: Couleur,
    pub ombre: Couleur,
}

/// Couleur opaque, écrite `#RRVVBB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Couleur {
    pub rouge: u8,
    pub vert: u8,
    pub bleu: u8,
}

impl TryFrom<String> for Couleur {
    type Error = String;

    fn try_from(texte: String) -> Result<Self, String> {
        texte
            .strip_prefix('#')
            // `from_str_radix` accepterait un signe.
            .filter(|hexa| hexa.len() == 6 && hexa.bytes().all(|c| c.is_ascii_hexdigit()))
            .and_then(|hexa| u32::from_str_radix(hexa, 16).ok())
            .map(|valeur| {
                let [_, rouge, vert, bleu] = valeur.to_be_bytes();
                Self { rouge, vert, bleu }
            })
            .ok_or_else(|| format!("couleur « {texte} », attendue sous la forme #RRVVBB"))
    }
}

impl Couleur {
    /// Pour Composition, avec une opacité de 0 à 1.
    #[must_use]
    pub fn composition(self, opacite: f32) -> Color {
        Color {
            A: (opacite * 255.0).round() as u8,
            R: self.rouge,
            G: self.vert,
            B: self.bleu,
        }
    }

    /// Pour Direct2D, opaque.
    #[must_use]
    pub fn direct2d(self) -> D2D1_COLOR_F {
        let canal = |valeur| f32::from(valeur) / 255.0;
        D2D1_COLOR_F {
            r: canal(self.rouge),
            g: canal(self.vert),
            b: canal(self.bleu),
            a: 1.0,
        }
    }
}

impl Theme {
    /// Thème en vigueur : celui de l'utilisateur s'il est valide, sinon celui par défaut, avec une ligne au journal.
    ///
    /// Lit le disque : à appeler au démarrage, pas depuis une fenêtre.
    #[must_use]
    pub fn charger(contexte: &Contexte) -> Self {
        Self::depuis(contexte.dossier(), |raison| {
            journal::noter(contexte, "theme", raison);
        })
    }

    /// Thème intégré à l'exécutable.
    #[must_use]
    #[expect(
        clippy::expect_used,
        reason = "texte figé à la compilation, lu par un test"
    )]
    pub fn defaut() -> Self {
        Self::lire(DEFAUT).expect("themes/defaut.toml est valide")
    }

    /// Rend les directions visuelles proposées, avec leur nom.
    #[must_use]
    #[expect(
        clippy::expect_used,
        reason = "textes figés à la compilation, lus par un test"
    )]
    pub fn directions() -> [(&'static str, Self); 3] {
        DIRECTIONS.map(|(nom, texte)| (nom, Self::lire(texte).expect("direction valide")))
    }

    /// Couleurs du mode clair ou sombre de Windows.
    #[must_use]
    pub const fn palette(&self, apparence: &Apparence) -> &Palette {
        if apparence.sombre {
            &self.sombre
        } else {
            &self.clair
        }
    }

    /// Couleurs du fond d'une fenêtre.
    #[must_use]
    pub fn fond(&self, apparence: &Apparence) -> Couleurs {
        let palette = self.palette(apparence);
        Couleurs {
            teinte: palette.teinte.composition(self.matiere.opacite),
            unie: palette.fond.composition(1.0),
        }
    }

    fn depuis(dossier: &Path, noter: impl FnOnce(&str)) -> Self {
        lire_fichier(&dossier.join(NOM))
            .and_then(|texte| Self::lire(&texte))
            .unwrap_or_else(|raison| {
                noter(&format!("thème par défaut, {NOM} {}", abreger(&raison)));
                Self::defaut()
            })
    }

    /// Lit un thème complet et vérifie ses bornes.
    fn lire(texte: &str) -> Result<Self, String> {
        let theme: Self = toml::from_str(texte).map_err(|erreur| {
            let debut = erreur.span().and_then(|zone| texte.get(..zone.start));
            let ligne = debut.map_or(1, |debut| debut.matches('\n').count() + 1);
            format!("refusé vers la ligne {ligne} : {}", erreur.message())
        })?;
        theme.verifier()?;
        Ok(theme)
    }

    fn verifier(&self) -> Result<(), String> {
        let Self {
            formes,
            tailles,
            polices,
            durees,
            matiere,
            // Une couleur lue est toujours valable.
            clair: _,
            sombre: _,
        } = self;
        borner("formes.rayon", formes.rayon, 0.0..=64.0)?;
        borner("formes.contour", formes.contour, 0.0..=4.0)?;
        borner("formes.plein", formes.plein, 0.0..=1.0)?;
        borner("formes.grain", formes.grain, 0.0..=1.0)?;
        borner("tailles.barre", tailles.barre, 24.0..=96.0)?;
        borner("tailles.icone", tailles.icone, 16.0..=128.0)?;
        borner("tailles.marge", tailles.marge, 0.0..=48.0)?;
        borner("tailles.ecart", tailles.ecart, 0.0..=48.0)?;
        borner("tailles.temoin", tailles.temoin, 0.0..=16.0)?;
        borner("tailles.temoin_actif", tailles.temoin_actif, 0.0..=32.0)?;
        borner("tailles.dessin", tailles.dessin, 16.0..=128.0)?;
        borner("tailles.detachement", tailles.detachement, 0.0..=24.0)?;
        borner("tailles.point", tailles.point, 0.0..=4.0)?;
        borner("tailles.ombre", tailles.ombre, 0.0..=32.0)?;
        borner("tailles.chute", tailles.chute, 0.0..=32.0)?;
        borner("tailles.flou", tailles.flou, 0.0..=60.0)?;
        borner("tailles.bord", tailles.bord, 0.0..=32.0)?;
        borner("tailles.refraction", tailles.refraction, 0.0..=48.0)?;
        borner("tailles.grille", tailles.grille, 0.0..=16.0)?;
        borner("tailles.survol", tailles.survol, 16.0..=192.0)?;
        borner("tailles.rebond", tailles.rebond, 0.0..=64.0)?;
        borner("polices.corps", polices.corps, 8.0..=48.0)?;
        borner("polices.graisse", polices.graisse, 100..=900)?;
        borner("durees.survol", durees.survol, 0..=1000)?;
        borner("durees.apparition", durees.apparition, 0..=1000)?;
        borner("durees.lancement", durees.lancement, 0..=1000)?;
        borner("durees.ouverture", durees.ouverture, 0..=1000)?;
        borner("durees.fermeture", durees.fermeture, 0..=1000)?;
        borner("matiere.opacite", matiere.opacite, 0.0..=1.0)?;
        borner("matiere.tuile", matiere.tuile, 0.0..=1.0)?;
        borner("matiere.filet", matiere.filet, 0.0..=1.0)?;
        borner("matiere.lueur", matiere.lueur, 0.0..=1.0)?;
        borner("matiere.ombre", matiere.ombre, 0.0..=1.0)?;
        borner("matiere.monochrome", matiere.monochrome, 0.0..=1.0)?;
        borner("matiere.reflet", matiere.reflet, 0.0..=1.0)?;
        borner("matiere.dispersion", matiere.dispersion, 0.0..=1.0)?;
        borner("matiere.saturation", matiere.saturation, 0.0..=1.0)?;
        borner("matiere.grille", matiere.grille, 0.0..=1.0)?;
        // Un nom de police non installée n'est pas une erreur : DirectWrite la remplace.
        let famille = &polices.famille;
        if famille.trim().is_empty()
            || famille.chars().count() > 64
            || famille.contains(char::is_control)
        {
            return Err("hors bornes : polices.famille, 1 à 64 caractères attendus".into());
        }
        Ok(())
    }
}

/// Refuse aussi `nan`, qui n'est dans aucun intervalle.
fn borner<T: PartialOrd + std::fmt::Display>(
    cle: &str,
    valeur: T,
    bornes: RangeInclusive<T>,
) -> Result<(), String> {
    if bornes.contains(&valeur) {
        return Ok(());
    }
    let (min, max) = bornes.into_inner();
    Err(format!(
        "hors bornes : {cle} vaut {valeur}, {min} à {max} attendu"
    ))
}

fn lire_fichier(chemin: &Path) -> Result<String, String> {
    let fichier = File::open(chemin).map_err(|erreur| {
        if erreur.kind() == ErrorKind::NotFound {
            "absent".to_owned()
        } else {
            format!("illisible : {erreur}")
        }
    })?;
    let mut octets = Vec::new();
    fichier
        .take(TAILLE_MAX + 1)
        .read_to_end(&mut octets)
        .map_err(|erreur| format!("illisible : {erreur}"))?;
    if octets.len() as u64 > TAILLE_MAX {
        return Err(format!("refusé : plus de {TAILLE_MAX} octets"));
    }
    String::from_utf8(octets).map_err(|_| "refusé : le texte n'est pas en UTF-8".to_owned())
}

/// Sur une seule ligne, sans dépasser `RAISON_MAX` caractères.
fn abreger(raison: &str) -> String {
    let ligne = raison.split_whitespace().collect::<Vec<_>>().join(" ");
    ligne.chars().take(RAISON_MAX).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;

    /// Dossier temporaire effacé à la fin ; `nom` est propre à chaque test.
    pub(crate) struct Dossier(pub(crate) PathBuf);

    impl Dossier {
        pub(crate) fn nouveau(nom: &str) -> Self {
            let chemin =
                std::env::temp_dir().join(format!("abysse-theme-{}-{nom}", std::process::id()));
            fs::create_dir_all(&chemin).unwrap();
            Self(chemin)
        }

        /// Écrit `theme.toml`, puis rend le thème chargé et les lignes notées.
        fn charger(&self, contenu: impl AsRef<[u8]>) -> (Theme, Vec<String>) {
            fs::write(self.0.join(NOM), contenu).unwrap();
            charger(&self.0)
        }
    }

    impl Drop for Dossier {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn charger(dossier: &Path) -> (Theme, Vec<String>) {
        let mut lignes = Vec::new();
        let theme = Theme::depuis(dossier, |ligne| lignes.push(ligne.to_owned()));
        (theme, lignes)
    }

    /// `defaut.toml` avec une ligne remplacée : `cle` est le début de cette ligne, dans la section donnée.
    fn modifier(section: &str, cle: &str, remplacement: &str) -> String {
        let mut dans_section = false;
        let mut trouvees = 0;
        let lignes: Vec<&str> = DEFAUT
            .lines()
            .map(|ligne| {
                if ligne.starts_with('[') {
                    dans_section = ligne == format!("[{section}]");
                }
                if dans_section && ligne.starts_with(&format!("{cle} =")) {
                    trouvees += 1;
                    remplacement
                } else {
                    ligne
                }
            })
            .collect();
        assert_eq!(trouvees, 1, "{section}.{cle}");
        lignes.join("\n")
    }

    /// Chaque clé de `defaut.toml`, avec sa section.
    fn cles() -> Vec<(&'static str, &'static str)> {
        let mut section = "";
        let mut cles = Vec::new();
        for ligne in DEFAUT.lines() {
            if let Some(reste) = ligne.strip_prefix('[') {
                section = reste.trim_end_matches(']');
            } else if !ligne.starts_with('#')
                && let Some((cle, _)) = ligne.split_once(" =")
            {
                cles.push((section, cle));
            }
        }
        cles
    }

    fn verifier_repli(dossier: &Dossier, contenu: impl AsRef<[u8]>, attendu: &str) {
        let (theme, lignes) = dossier.charger(contenu);
        assert_eq!(theme, Theme::defaut(), "{attendu}");
        assert_eq!(lignes.len(), 1, "{attendu} : {lignes:?}");
        let ligne = &lignes[0];
        assert!(ligne.contains(attendu), "{attendu} : {ligne}");
        assert!(!ligne.contains(char::is_control), "{ligne:?}");
        assert!(ligne.chars().count() <= RAISON_MAX + 50, "{ligne}");
    }

    #[test]
    fn le_theme_integre_est_valide() {
        assert_eq!(Theme::lire(DEFAUT), Ok(Theme::defaut()));
    }

    #[test]
    fn les_directions_sont_valides_et_differentes() {
        for (nom, texte) in DIRECTIONS.into_iter().chain(ANCIENNES) {
            if let Err(erreur) = Theme::lire(texte) {
                panic!("{nom} : {erreur}");
            }
        }
        let directions = Theme::directions();
        for (rang, (_, theme)) in directions.iter().enumerate() {
            assert!(
                directions[rang + 1..]
                    .iter()
                    .all(|(_, autre)| autre != theme)
            );
        }
    }

    #[test]
    fn un_theme_valide_remplace_celui_par_defaut_sans_rien_noter() {
        let dossier = Dossier::nouveau("valide");
        let mut attendu = Theme::defaut();
        attendu.formes.rayon = 20.5;
        let contenu = modifier("formes", "rayon", "rayon = 20.5");
        assert_eq!(dossier.charger(&contenu), (attendu.clone(), vec![]));
        // Le Bloc-notes peut ajouter une marque d'ordre et des fins de ligne Windows.
        let windows = format!("\u{feff}{}", contenu.replace('\n', "\r\n"));
        assert_eq!(dossier.charger(windows), (attendu, vec![]));
    }

    #[test]
    fn un_fichier_absent_rend_le_theme_par_defaut() {
        let dossier = Dossier::nouveau("absent");
        let attendu = vec!["thème par défaut, theme.toml absent".to_owned()];
        assert_eq!(charger(&dossier.0), (Theme::defaut(), attendu.clone()));
        let sans_dossier = dossier.0.join("jamais-cree");
        assert_eq!(charger(&sans_dossier), (Theme::defaut(), attendu));
    }

    #[test]
    fn un_fichier_abime_rend_le_theme_par_defaut() {
        let dossier = Dossier::nouveau("abime");
        let coupe = &DEFAUT[..DEFAUT.find("Segoe").unwrap()];
        verifier_repli(&dossier, coupe, "refusé vers la ligne");
        verifier_repli(&dossier, "{ \"formes\": 1 }", "refusé vers la ligne 1");
        verifier_repli(&dossier, b"\0\0\0\0", "refusé vers la ligne 1");
        verifier_repli(&dossier, b"\xff\xfe[\0f\0", "UTF-8");
        verifier_repli(&dossier, "a = ".to_owned() + &"[".repeat(30_000), "refusé");
        verifier_repli(&dossier, " ".repeat(65 * 1024), "65536 octets");
        // Une clé démesurée ne remplit pas le journal.
        verifier_repli(&dossier, "z".repeat(30_000) + " = 1", "refusé");
    }

    #[test]
    fn un_dossier_a_la_place_du_fichier_rend_le_theme_par_defaut() {
        let dossier = Dossier::nouveau("dossier");
        fs::create_dir(dossier.0.join(NOM)).unwrap();
        let (theme, lignes) = charger(&dossier.0);
        assert_eq!(theme, Theme::defaut());
        assert_eq!(lignes.len(), 1);
        assert!(lignes[0].contains("illisible"), "{lignes:?}");
    }

    #[test]
    fn un_fichier_incomplet_rend_le_theme_par_defaut() {
        let dossier = Dossier::nouveau("incomplet");
        verifier_repli(&dossier, "", "formes");
        let cles = cles();
        assert_eq!(cles.len(), 55);
        for (section, cle) in cles {
            verifier_repli(&dossier, modifier(section, cle, ""), cle);
            let vide = modifier(section, cle, &format!("{cle} = []"));
            verifier_repli(&dossier, vide, "refusé vers la ligne");
        }
    }

    #[test]
    fn une_cle_inconnue_rend_le_theme_par_defaut() {
        let dossier = Dossier::nouveau("inconnue");
        verifier_repli(&dossier, DEFAUT.to_owned() + "rayn = 3\n", "rayn");
        verifier_repli(&dossier, DEFAUT.to_owned() + "[ombres]\n", "ombres");
    }

    #[test]
    fn une_valeur_hors_bornes_rend_le_theme_par_defaut() {
        let dossier = Dossier::nouveau("bornes");
        for (section, cle, valeurs) in [
            ("formes", "rayon", ["-0.1", "64.1"]),
            ("formes", "contour", ["-1", "4.5"]),
            ("formes", "plein", ["-0.01", "1.01"]),
            ("formes", "grain", ["-0.01", "1.01"]),
            ("tailles", "barre", ["23", "97"]),
            ("tailles", "icone", ["15", "129"]),
            ("tailles", "marge", ["-1", "49"]),
            ("tailles", "ecart", ["-1", "49"]),
            ("tailles", "temoin", ["-1", "17"]),
            ("polices", "corps", ["7.9", "49"]),
            ("tailles", "temoin_actif", ["-0.1", "32.1"]),
            ("tailles", "dessin", ["15.9", "128.1"]),
            ("tailles", "detachement", ["-0.1", "24.1"]),
            ("tailles", "point", ["-0.1", "4.1"]),
            ("tailles", "survol", ["15.9", "192.1"]),
            ("tailles", "rebond", ["-0.1", "64.1"]),
            ("tailles", "ombre", ["-0.1", "32.1"]),
            ("tailles", "chute", ["-0.1", "32.1"]),
            ("tailles", "flou", ["-0.1", "60.1"]),
            ("tailles", "bord", ["-0.1", "32.1"]),
            ("tailles", "refraction", ["-0.1", "48.1"]),
            ("tailles", "grille", ["-0.1", "16.1"]),
            ("matiere", "opacite", ["-0.01", "1.01"]),
            ("matiere", "tuile", ["-0.01", "1.01"]),
            ("matiere", "filet", ["-0.01", "1.01"]),
            ("matiere", "lueur", ["-0.01", "1.01"]),
            ("matiere", "ombre", ["-0.01", "1.01"]),
            ("matiere", "monochrome", ["-0.01", "1.01"]),
            ("matiere", "reflet", ["-0.01", "1.01"]),
            ("matiere", "dispersion", ["-0.01", "1.01"]),
            ("matiere", "saturation", ["-0.01", "1.01"]),
            ("matiere", "grille", ["-0.01", "1.01"]),
        ] {
            for valeur in valeurs.into_iter().chain(["nan", "inf", "-inf", "1e300"]) {
                let contenu = modifier(section, cle, &format!("{cle} = {valeur}"));
                verifier_repli(&dossier, contenu, &format!("{section}.{cle}"));
            }
        }
        for (section, cle, valeur, attendu) in [
            ("polices", "graisse", "99", "polices.graisse"),
            ("polices", "graisse", "901", "polices.graisse"),
            ("polices", "famille", "\" \"", "polices.famille"),
            ("polices", "famille", r#""a\u0000b""#, "polices.famille"),
            ("durees", "survol", "1001", "durees.survol"),
            ("durees", "apparition", "1001", "durees.apparition"),
            ("durees", "lancement", "1001", "durees.lancement"),
            ("durees", "ouverture", "1001", "durees.ouverture"),
            ("durees", "fermeture", "1001", "durees.fermeture"),
            // Hors du type lui-même.
            ("durees", "survol", "-1", "refusé vers la ligne"),
            ("durees", "survol", "70000", "refusé vers la ligne"),
        ] {
            let contenu = modifier(section, cle, &format!("{cle} = {valeur}"));
            verifier_repli(&dossier, contenu, attendu);
        }
    }

    #[test]
    fn une_couleur_mal_ecrite_rend_le_theme_par_defaut() {
        let dossier = Dossier::nouveau("couleur");
        for couleur in [
            "",
            "#",
            "FFFFFF",
            "#FFF",
            "#FFFFFFFF",
            "#+12345",
            "#GG0000",
            "#ééé",
        ] {
            let contenu = modifier("sombre", "encre", &format!("encre = \"{couleur}\""));
            verifier_repli(&dossier, contenu, "#RRVVBB");
        }
    }

    #[test]
    fn le_fond_suit_le_mode_de_windows() {
        let mut theme = Theme::defaut();
        theme.matiere.opacite = 0.5;
        theme.sombre.fond = Couleur::try_from("#010203".to_owned()).unwrap();
        theme.sombre.teinte = Couleur::try_from("#0a0B0c".to_owned()).unwrap();
        let mut apparence = Apparence {
            sombre: true,
            transparence: true,
            animations: true,
            contraste_eleve: false,
            economie: false,
        };
        let couleur = |[a, r, g, b]: [u8; 4]| Color {
            A: a,
            R: r,
            G: g,
            B: b,
        };
        let attendu = Couleurs {
            teinte: couleur([128, 10, 11, 12]),
            unie: couleur([255, 1, 2, 3]),
        };
        assert_eq!(theme.fond(&apparence), attendu);
        assert_eq!(theme.palette(&apparence), &theme.sombre);
        apparence.sombre = false;
        assert_eq!(theme.palette(&apparence), &theme.clair);
    }
}
