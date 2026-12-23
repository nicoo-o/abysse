# Plan d'Abysse

## État actuel (2026-12-23)

- **Phase 1 terminée** : état d'origine, garde, reprise et masquage (`abysse --masquer-barre`, éteint par défaut). Les six cas
  de retour passent sur une fausse barre et sur la **vraie**, avec et sans masquage automatique d'origine
  (`tools/essai-origine.ps1` pour le second cas). Masquée 60 s, la vraie barre le reste, même quand Win+T la fait
  remonter (`tools/mesure-tenue.ps1`). À la souris, l'auteur ne la voit pas revenir et elle ne réagit pas au clic.
- Explorer redémarré : la barre recréée est masquée à nouveau, puis bien rendue, mais elle reste visible environ 2,4 s
  (`tools/essai-explorer.ps1`). À réduire avec le dock et la barre d'Abysse.
- Espace réservé en bord d'écran : Windows le rend seul en moins de 0,3 s si le programme est tué
  (`tools/mesure-espace.ps1`). Le garde n'a rien à faire pour un Abysse mort ; un Abysse figé reste à essayer.
- Identité des fenêtres, musique et luminosité sont lisibles ; la luminosité s'écrit aussi sans administrateur
  (70, 60, puis 70 %, baisse vue par l'auteur) : `docs/mesures.md`.
- **Suite : la phase 2**, qui ne touche pas à la barre de Windows. Aucun essai ne la bloque ; ceux qui restent sont dans
  `docs/mesures.md`. Les accords donnés pour la phase 1 valaient pour ses essais : un nouveau masquage de la vraie barre
  ou un nouveau redémarrage d'Explorer se redemande.
- Non vérifié : le passage à Opus en mode plan (`opusplan`). La CLI 2.1.319 donne Sonnet 5.5 au lieu de 5.6 ; la
  2.1.355 de l'application donne bien Sonnet 5.6.

## Décisions de l'auteur (2026-12-23)

| Sujet | Choix |
|---|---|
| Code | Tout de zéro, rien repris de Muelle ; Muelle+ n'est pas touché |
| Premières surfaces | Dock en bas, puis barre fine en haut |
| Profondeur | Par paliers : de l'extérieur, puis une DLL dans Explorer, puis des fenêtres choisies |
| Style | Identité Abysse, mélange de Nothing et de macOS, trouvée par essais visuels |
| Panneaux | Ceux de Windows d'abord, puis les nôtres : son, calendrier, batterie, réseau, Bluetooth |
| Touche Windows | Lanceur Abysse après le dock, éteint par défaut |
| Diffusion | Pour l'auteur, mais publiable |

**Résultat visé** : la fin de la phase 4 est la première version utilisable au quotidien (dock et barre). Les phases 1
à 4 sont détaillées ; les suivantes sont cadrées, et chacune sera replanifiée avant d'être codée.

## Architecture

| Crate | Rôle | Phase |
|---|---|---|
| `crates/systeme` (existe) | Appels Windows partagés : fenêtres, écrans, barre Windows, événements. Garde `build_windows()` et `est_windows_11()` | 1 |
| `crates/garde` | Second exécutable, `abysse-garde.exe` : rend l'état d'origine si Abysse meurt | 1 |
| `crates/rendu` | Direct2D, DirectWrite, `Windows.UI.Composition`, thème, mode photo | 2 |
| `crates/dock`, `crates/barre` | Une surface chacune | 3, 4 |
| `crates/panneaux`, `crates/lanceur` | Panneaux, puis lanceur | 5, 6 |
| `crates/abysse` (existe) | Assemblage : réglages, démarrage, boucle de messages | toutes |

- **Rendu** : le même code Direct2D dessine à l'écran ou dans un PNG. Les animations passent par Composition, donc rien
  ne tourne au repos. Pas de bibliothèque d'interface.
- **Données** : des fichiers dans `%LOCALAPPDATA%\Abysse` (`reglages.toml`, `theme.toml`, `etat-origine.json`,
  journal). Rien dans le registre.
- **Suivi des fenêtres** : `EnumWindows` au départ, puis `SetWinEventHook` hors contexte.
- **Écran** : dock et barre sur l'écran principal d'abord ; plusieurs écrans plus tard.

## Phase 1 : le filet de sécurité

Rien ne masque la barre Windows avant que tous les retours soient prouvés.

1. **État d'origine** : lire le masquage automatique (`ABM_GETSTATE`), l'écrire sur disque de façon atomique, une seule
   fois. Le fichier n'est effacé qu'après un retour relu et confirmé (`ABM_SETSTATE` répond toujours « vrai »).
2. **Garde** : `abysse-garde.exe` attend la fin d'Abysse, puis rend la barre. Il porte lui-même le raccourci
   Ctrl+Alt+Maj+F11 (F12 est réservé au débogueur), qui marche donc même si Abysse est figé. Abysse relance le garde
   s'il meurt, et rend la barre s'il n'y parvient pas. Un retour non confirmé se redemande sans fin : toutes les 3 s
   cinq fois, puis toutes les 15 s. L'état d'origine n'est effacé qu'après un retour relu et confirmé.
3. **Reprise** : au lancement, un état resté sur disque est rendu avant toute autre action. `abysse-garde --rendre`
   fait la même chose à la main.
4. **Masquage** : masquage automatique, puis barre transparente qui laisse passer les clics. Jamais
   `ShowWindow(SW_HIDE)`, qu'Explorer annule. Éteint par défaut.
5. **Essais des inconnues**, dans `crates/systeme/examples/`, résultats dans `docs/mesures.md` :
   - ~~espace réservé si le programme meurt sans `ABM_REMOVE`~~ : mesuré, Windows le rend seul ;
   - barre masquée qui revient, ou non, par-dessus le dock ;
   - identité (AUMID) lisible sur les fenêtres des autres programmes ;
   - musique en cours sans paquet MSIX ; luminosité sans droits administrateur.

**Terminé quand** : la barre revient après une fermeture normale, un arrêt forcé d'Abysse, un arrêt forcé du garde, un
arrêt forcé des deux suivi d'un lancement, et le raccourci, même avec Abysse figé. Le script `tools/essai-retour.ps1`
rejoue ces six cas.

**Pire cas** : si tout meurt et que le PC redémarre, il reste une barre en masquage automatique, donc utilisable.

**Piège des sessions Claude** : l'application isole les écritures dans `%LOCALAPPDATA%`. Un Abysse lancé par les outils
de Claude pourrait donc enregistrer un état invisible pour un Abysse lancé par l'auteur. Les essais réels passent par le
panneau Terminal, et les tests automatiques par un dossier temporaire.

## Phase 2 : le rendu et l'identité

1. **Socle** : fenêtre sans bordure, DPI par écran, Direct2D et Composition, perte de carte graphique récupérée. Fond
   flou de Windows, avec un fond opaque quand la transparence est coupée.
2. **Thème** : un seul fichier pour les couleurs, rayons, tailles, polices et durées. Aucune valeur visuelle ailleurs.
3. **Mode photo** : `abysse --photo <dossier>` rend le dock et la barre en PNG, sans toucher au bureau.
4. **Essais d'identité** : quatre directions, chacune en clair et en sombre, sur le même fond d'écran.

| Direction | Idée |
|---|---|
| Points | Noir et blanc, heure en matrice de points, une touche de rouge |
| Verre | Dock en verre dépoli à la macOS ; les points seulement pour les chiffres et les témoins |
| Profondeur | Bleu nuit presque noir, traits fins, lueur froide sur l'élément actif |
| Relief | Surfaces mates et claires, ombres courtes, icônes monochromes |

L'auteur choisit une direction, ou un mélange, puis vient un second tour plus fin. Une fenêtre de démonstration montre
ensuite les mouvements de la direction retenue. Les chiffres en points sont dessinés par notre code : aucune police
de Nothing ni image d'Apple n'est reprise.

**Terminé quand** : l'auteur a validé une identité et `theme.toml` la contient.

## Phase 3 : le dock

1. **Fenêtres** : liste des applications ouvertes et regroupement par application (AUMID, sinon chemin de l'exécutable).
   Les fenêtres masquées par Windows et celles des autres bureaux virtuels sont filtrées.
2. **Affichage** : icônes nettes, point sous les applications ouvertes, applications épinglées, corbeille.
3. **Actions** : lancer, activer, réduire, choisir entre plusieurs fenêtres, menu du clic droit (épingler, fermer).
   Applications du Store comprises.
4. **Clavier** : un raccourci donne la main au dock, puis flèches, Entrée et Échap. Claude peut ainsi le tester sans souris.
5. **Animations** : survol, lancement, ouverture et fermeture, selon l'identité. Respect du réglage Windows qui coupe
   les animations.
6. **Place** : le dock réserve son espace et passe derrière une application en plein écran.
7. **Remplacement** : l'option « masquer la barre Windows » se branche ici, éteinte par défaut.
8. **Miniatures** des fenêtres au survol.

**Terminé quand** : une journée d'usage avec la barre Windows masquée se passe sans perte de fenêtre ni de barre.

## Phase 4 : la barre du haut

1. **Contenu** : application active à gauche ; réseau, son, batterie et heure à droite. Chaque élément se met à jour
   par événement, sans minuterie permanente (l'heure se réveille une fois par minute).
2. **Clics** : ouverture du panneau Windows correspondant. Les adresses rapides (`ms-actioncenter:`,
   `ms-availablenetworks:`) ne sont pas documentées : si l'essai échoue, la page des Paramètres s'ouvre à la place.
3. **Icônes de notification** : Windows n'offre aucune API publique pour lire celles des autres programmes. Un bouton de
   la barre fait donc réapparaître la barre Windows le temps d'y accéder.

**Terminé quand** : dock et barre tournent ensemble, y compris en plein écran et après un changement d'échelle.

## Phases suivantes

| Phase | Contenu | Point dur |
|---|---|---|
| 5. Panneaux | Son, calendrier, batterie, puis Wi-Fi et Bluetooth | Autorisations du Wi-Fi et connexion Bluetooth à vérifier dans la doc avant de promettre |
| 6. Lanceur | Applications, puis fichiers ; touche Windows en option | Intercepter la touche demande un crochet clavier |
| 7. Fenêtres, de l'extérieur | Coins, bordures et couleurs par attributs DWM | Effet sur les fenêtres des autres à prouver |
| 8. Dialogues | Exécuter, couleurs, polices : le nôtre pilote l'original, qui revient s'il ne répond pas | Jamais l'UAC, les mots de passe ni le formatage |
| 9. DLL dans Explorer | Menus et détails impossibles de l'extérieur | Stabilité, alertes Defender |
| 10. DLL dans des fenêtres choisies | Barres de titre | Jeux et programmes administrateur toujours exclus |

- Le centre de notifications reste celui de Windows : lire les notifications exige un paquet signé.
- Avant la phase 7, l'auteur devra éteindre dans Windhawk `win11-accent-border`, `invisible-borders` et
  `wobbly-windows`, qui modifient les mêmes fenêtres. Aucun mod actif ne gêne le dock ni la barre.

## Accord de l'auteur à redemander avant

- tout nouveau masquage de la vraie barre et tout nouveau redémarrage d'Explorer ;
- le démarrage automatique avec Windows, le crochet sur la touche Windows, chaque DLL.

Le plan validé autorise un commit local à la fin de chaque point terminé, sans jamais rien publier.

## Modèles

Sonnet code les points ci-dessus. Opus, en mode plan, pour le garde et le masquage (phase 1), l'ouverture
de chaque phase à partir de la 5, et tout bogue encore là après deux essais. `rust-reviewer` relit `unsafe` à la fin de
chaque phase ; `regard` compare les PNG de la phase 2.

## Vérification

- **À chaque point** : `./tools/verifier.ps1` (format, clippy, tests) avec un code de sortie 0, et `cargo build --release`.
- **Tests automatiques** : la logique pure est séparée de Windows (état à rendre, filtre et regroupement des fenêtres,
  placement selon l'écran, thème, réglages abîmés).
- **Sécurité** : `tools/essai-retour.ps1` repasse avant chaque commit qui touche à la barre Windows.
- **Visuel** : mode photo, comparé avant et après ; captures sans souris pour le reste.
- **Repos** : `tools/mesure-repos.ps1`, 60 secondes sans rien toucher. Objectif : aucune image dessinée et processeur
  sous 0,1 %. La mémoire est notée dans `docs/mesures.md`.
- **Pour l'auteur, à la souris** : survol, clic droit, glisser pour réordonner, miniatures. La liste précise est donnée à la
  fin de chaque phase.
