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
- Phase 2, point 1 fait : une fenêtre jamais active obtient bien le flou de ce qui est derrière elle, avec
  `CreateHostBackdropBrush` (`docs/mesures.md`).
- Phase 2, point 2 fait : le socle (`crates/rendu`) affiche une fenêtre nette et la redessine au pixel près après une
  recréation forcée des périphériques, huit passages sur huit (`--example socle`, `docs/mesures.md`). `abysse`
  ne s'en sert que pour `--demonstration`. Une vraie perte de carte et de vrais changements de réglages restent non
  vérifiés.
- Phase 2, point 3 fait : le thème (`crates/rendu/src/theme.rs`, `themes/defaut.toml`) est lu, borné et remplacé en entier
  par celui par défaut au moindre défaut. L'exemple `socle`, `--photo` et `--demonstration` s'en servent.
- Phase 2, point 4 fait : `abysse --photo <dossier> [--fond <image>]` écrit quatre images du dock et de la barre d'exemple,
  identiques octet pour octet d'un passage à l'autre. Il ne touche à rien de Windows.
- Phase 2, point 5 fait : l'auteur a choisi le **mélange Goutte-Matrice**, en liquid glass, après deux tours de quatre
  directions.
- Phase 2, point 6 fait : l'auteur a choisi la variante **Équilibré** (`melange`) ; ses valeurs sont celles de
  `defaut.toml`.
- **Vrai verre dans le socle, sur décision de l'auteur** : `Oeil` capture l'écran sans notre fenêtre, `Fond` y taille un
  verre aux valeurs du thème. Éteint tant que personne n'ouvre d'`Oeil` ; à la moindre erreur, le flou de Windows revient.
  Essais `socle -- verre` et `capture` (`docs/mesures.md`). `abysse` ne s'en sert pas encore.
- **Reste ouvert** : au repos, 0 verre dessiné, mais la capture réveille le programme quand autre chose bouge à l'écran
  (2,4 et 5,7 % d'un cœur mesurés, pour un objectif de 0,1 %). L'auteur l'accepte et veut le vrai verre dès le premier
  lancement ; l'allègement reste à chercher.
- **À décider par l'auteur** : l'accord pour supprimer les thèmes non retenus.
- Phase 2, point 7 fait, **durées validées par l'auteur** : `abysse --demonstration` enchaîne les mouvements du dock et
  de la barre factices avec Ctrl+Alt+Maj+F10. La vraie barre n'est pas masquée.
- Phase 2, point 8 fait : au repos, le fil d'interface ne se réveille pas et le processeur reste sous 0,1 % d'un cœur
  (`docs/mesures.md`). La mesure a révélé un plantage à la fermeture, corrigé et gardé par un test.
- **En attente de l'auteur** : son avis sur la maquette interactive (`maquettes/abysse.html`, à ouvrir dans un navigateur) :
  les mouvements repris de Glass Dock (vague de verre, menus en goutte, entrée en cascade) et leurs réglages. Ce qu'il
  garde ira dans `themes/defaut.toml`. La maquette n'est pas du code d'Abysse : rien n'est encore porté en Rust.
- **Suite, après cet avis : phase 3, point 2 (affichage du dock).** Le point 1 est fait. Les essais qui restent sont
  dans `docs/mesures.md`. Les accords donnés pour la phase 1 valaient pour ses essais : un nouveau masquage de la vraie
  barre ou un nouveau redémarrage d'Explorer se redemande.
- Non vérifié : le passage à Opus en mode plan (`opusplan`). La CLI 2.1.319 donne Sonnet 5.5 au lieu de 5.6 ; la
  2.1.355 de l'application donne bien Sonnet 5.6.

## Décisions de l'auteur (2026-12-23)

| Sujet | Choix |
|---|---|
| Code | Tout de zéro, rien repris de Muelle ; Muelle+ n'est pas touché |
| Premières surfaces | Dock en bas, puis barre fine en haut |
| Profondeur | Par paliers : de l'extérieur, puis une DLL dans Explorer, puis des fenêtres choisies |
| Style | Identité Abysse, vrai mélange de Nothing et de macOS, trouvée par essais visuels |
| Matière | Liquid glass sur toutes les directions |
| Direction | Mélange Goutte-Matrice : gélule et îlots de Goutte, grille de points et icônes d'une encre de Matrice ; variante Équilibré |
| Verre de départ | Préréglage **Plus liquide** |
| Vrai verre | **Allumé dès le premier lancement**, avec sa consommation actuelle. Exception voulue à « toute nouvelle option est éteinte par défaut » |
| Réglage du verre | Plusieurs préréglages, et des curseurs pour qui veut personnaliser (phase 4, point 4) |
| Mouvements de départ | Préréglage **Souple**, avec trois mouvements inspirés de Glass Dock : loupe et vague de verre, menus en goutte, entrée en cascade (phase 3, point 5). Ni halo ni onde au clic |
| Réglage des mouvements | Des préréglages, un curseur de rigide à souple, et des curseurs détaillés (phase 4, point 5) |
| Style après Glass Dock | On garde celui d'Abysse ; on ne prend à Glass Dock que le mouvement et la vie du verre |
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
| `crates/reglages` | Fenêtre de réglages, d'abord pour le verre et les mouvements | 4 |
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

Plan détaillé validé le 2026-12-23. Rien ici ne touche à la barre de Windows, à Explorer ni au registre (lecture seule).

### Choix techniques

| Sujet | Choix |
|---|---|
| Fenêtre | `WS_POPUP`, `WS_EX_NOACTIVATE`, `WS_EX_TOOLWINDOW`, `WS_EX_NOREDIRECTIONBITMAP` |
| Chaîne | D3D11 (matériel, sinon WARP) → Direct2D → `CompositionDrawingSurface` → `DesktopWindowTarget` |
| Fil | Un seul fil d'interface avec `DispatcherQueue`, sur la boucle existante de `Guetteur`. COM reste ouvert jusqu'à la fin (`garder_com`) ; le fil n'a pas d'appartement STA à lui |
| DPI | `SetProcessDpiAwarenessContext` (par moniteur v2), première ligne de `main` ; mesures du thème en DIP |
| Fond | Flou, sinon couleur unie du thème si transparence coupée, économie d'énergie ou contraste élevé |
| Vrai verre | Option éteinte par défaut : `Windows.Graphics.Capture` puis effets Direct2D ; flou de Windows en repli |
| Texte | DirectWrite, anticrénelage en niveaux de gris (fond transparent) |
| Mouvements | Animations Composition seulement ; aucun si Windows les coupe |
| Dépendances nouvelles | `windows-future` et `windows-numerics` (types déjà tirés par `windows`) ; `toml` 1, avec les seules features de lecture. Les PNG passent par WIC |

- **Réveils** : perte de carte (`RegisterDeviceRemovedEvent`), clair ou sombre (`RegNotifyChangeKeyValue`, lecture seule),
  transparence et animations (`UISettings`) signalent un `Evenement` passé à `Guetteur::attendre`. Aucune minuterie.
- **Une direction = un fichier TOML** : les quatre passent par le même code de dessin. Un mélange demandé par l'auteur se
  fait en changeant des valeurs, pas du code.

### Code

Nouvelle crate `crates/rendu` (`abysse-rendu`) :

| Fichier | Rôle |
|---|---|
| `src/theme.rs` | Structures, lecture, bornes, repli ; logique pure |
| `src/apparence.rs` | Clair ou sombre (`SystemUsesLightTheme`), transparence, animations, contraste |
| `src/gpu.rs` | Périphériques D3D11, Direct2D, DirectWrite ; recréation après une perte |
| `src/atelier.rs` | Compositeur, file du fil d'interface et périphériques ; recréation, compteur d'images, arrêt |
| `src/fenetre.rs` | Fenêtre sans bordure, DPI, cible Composition |
| `src/surface.rs` | `BeginDraw` et `EndDraw`, décalage, effacement, échelle |
| `src/fond.rs` | Vrai verre, flou ou uni, découpe arrondie |
| `src/oeil.rs` | Capture de l'écran sans la fenêtre du verre |
| `src/vitre.rs` | Vrai verre : effets Direct2D sur le morceau d'écran capturé, lumière du bord |
| `src/chiffres.rs` | Chiffres en matrice de points ; logique pure |
| `src/maquette.rs` | Dock et barre à partir de données d'exemple ; passera dans `dock` et `barre` ensuite |
| `src/icones.rs` | Icône d'application (`IShellItemImageFactory`) |
| `src/photo.rs` | Rendu hors écran et PNG |
| `src/verre.rs` | Liquid glass des images : déformation, couleurs séparées et lumière du bord ; calcul pur |
| `themes/*.toml` | `melange`, `melange-trame`, `melange-couleur` ; `defaut`, aux valeurs de `melange` ; anciennes, gardées sans être dessinées : `goutte`, `matrice`, `bulles`, `fume`, `points`, `verre`, `profondeur`, `relief` |

À réutiliser : `Evenement`, `Verrou` et `Guetteur` (`attente.rs`), `Contexte` (`contexte.rs`), `journal::noter`, et le modèle
de fenêtre de `crates/systeme/examples/fausse_barre.rs`.

### Points, un commit local chacun

1. **Essai du fond**, l'inconnue principale : Microsoft ne documente pas le flou derrière une fenêtre jamais active, ce
   que seront le dock et la barre. `crates/rendu/examples/fonds.rs` ouvre une mire à nous et, devant elle, trois
   fenêtres jamais actives : `CreateHostBackdropBrush` avec `DWMWA_USE_HOSTBACKDROPBRUSH`, `DWMSBT_TRANSIENTWINDOW`,
   `TryCreateBlurredWallpaperBackdropBrush`. Fermeture seule après quelques secondes ; capture limitée à la mire.
   - La première brosse est floue : on la garde. Nette : on lui ajoute un flou gaussien. Vide : papier peint flouté, sinon
     fond uni.
   - *Fini quand* le résultat est dans `docs/mesures.md` et le choix ici.
   - **Fait. Choix : `CreateHostBackdropBrush` avec `DWMWA_USE_HOSTBACKDROPBRUSH`**, floue sans flou gaussien ajouté. Repli :
     fond uni du thème si la brosse est refusée ou la transparence coupée. `DWMSBT_TRANSIENTWINDOW` est écarté : gris uni
     sur une fenêtre sans cadre et jamais active.
2. **Socle** : `gpu`, `fenetre`, `surface`, `fond`, `apparence`.
   - *Fini quand* une fenêtre d'exemple s'affiche nette à l'échelle du poste et survit à une recréation forcée des
     périphériques. Une vraie perte (`dxcap -forcetdr`) touche tout le poste : pas d'essai, noté non vérifié.
   - **Fait.** L'échelle passe par la transformation et non par `SetDpi`, qui rendait le texte plus ou moins net selon la
     place de la surface (`docs/mesures.md`).
   - Après une perte, refaire tailles **et** dessins : elle a pu interrompre un changement de taille. Des pertes
     rapprochées passent au rendu logiciel après 3 recréations, puis `Atelier::recreer` rend une erreur après 6.
3. **Thème** : sections `formes`, `tailles`, `polices`, `durees`, `matiere`, puis `clair` et `sombre`. `defaut.toml` est
   intégré à l'exécutable ; `%LOCALAPPDATA%\Abysse\theme.toml` le remplace s'il existe. Aucune valeur visuelle ailleurs.
   - *Fini quand* un fichier absent, abîmé, incomplet ou hors bornes rend le thème par défaut avec une ligne au journal,
     sans panique (tests).
   - **Fait.** Pas de mélange : une clé absente, inconnue ou hors bornes fait garder tout le thème par défaut, et le
     journal la nomme. Le thème se lit une fois au démarrage. Une clé
     s'ajoute avec la surface qui s'en sert.
4. **Mode photo** : `abysse --photo <dossier> [--fond <image>]`, sans verrou d'instance ni filet, sur WARP. Fond par
   défaut : `C:\Windows\Web\Wallpaper\Windows\img0.jpg`, lu sur place, jamais copié dans le dépôt. Flou simulé par Direct2D,
   heure et applications d'exemple fixes, échelles 100 % et 150 %.
   - *Fini quand* deux passages donnent des PNG identiques octet pour octet sur ce poste, et qu'un dossier impossible à
     écrire donne une erreur claire.
   - **Fait.** `src/maquette.rs` (dock et barre d'exemple) et `src/photo.rs`. Écran simulé 1920×1080, images
     `abysse-{clair,sombre}-{100,150}.png`, toujours avec le thème intégré, jamais avec `theme.toml`. L'image s'écrit à
     côté puis prend sa place : un échec ne laisse pas de PNG tronqué.
   - Le flou simulé a un écart type de 30 DIP, valeur supposée ; le thème le règle depuis le point 5. Le vrai flou
     de Windows, mesuré au point 6, est d'environ 20 DIP. Un changement de
     police ou des réglages de texte de Windows peut changer les octets.
5. **Quatre directions**, en clair et en sombre : 8 images de l'écran entier et leurs détails agrandis. Icônes
   d'applications livrées avec Windows ; un glyphe neutre remplace une icône introuvable. `regard` contrôle coupures,
   contraste et netteté avant l'envoi.
   - *Fini quand* l'auteur a reçu les images. **Arrêt : il choisit une direction ou un mélange.**
   - **Fait : mélange Goutte-Matrice.** Second jeu, en liquid glass. Une direction est un fichier
     `themes/{goutte,matrice,bulles,fume}.toml` ; le code est le même pour toutes, donc un mélange ne change que des
     valeurs. Les huit fichiers des deux tours restent jusqu'à l'accord de l'auteur, sans être dessinés. Images
     `<direction>-{clair,sombre}.png` à 100 %, et `-detail.png` : le même écran composé à 300 %.
   - `src/icones.rs` lit les icônes par le Shell (`shell:AppsFolder`), `src/chiffres.rs` porte l'heure en points.
   - Les icônes viennent de Windows : au tout premier passage, leurs pixels ont différé d'une unité sur 255 au plus ;
     les passages suivants sont identiques octet pour octet. Cause supposée : le cache d'icônes du Shell. Une mise à jour
     d'une application peut aussi changer l'image.
   - Survol, menus et autres états ne sont pas dessinés (points 6 et 7).
   - Relu par `rust-reviewer`, sans bloquant. Repris au point 6 : le plein des points et le décalage de l'ombre sont dans le
     thème. Le glyphe neutre reste dans le code : c'est un dessin, comme une icône. Au-delà de 256 px une icône serait
     agrandie, donc floue ; le thème choisi n'en demande que 108 à 300 %. Non vérifié :
     une icône qui changerait selon le mode clair ou sombre du poste, et la lecture du Shell depuis un fil MTA.
6. **Second tour** : la direction choisie affinée, deux ou trois variantes au plus.
   - *Fini quand* l'auteur valide. **Second arrêt.** Les valeurs vont dans `themes/defaut.toml` ; les autres directions
     restent jusqu'à son accord pour les supprimer.
   - **Fait : `melange`, dit Équilibré.** Mêmes formes, même code ; seules des valeurs changent : `melange` (équilibré),
     `melange-trame` (verre plus laiteux, grille plus visible, vers Nothing), `melange-couleur` (icônes en couleurs, grille
     discrète, vers macOS).
   - Essai de la déformation (`fonds -- deformation`, `examples/commun/effet.rs`) : refusée par Composition. `flou`,
     `refraction` et `dispersion` ne règlent donc que les images et le vrai verre, qui passe par la capture de l'écran.
   - Les thèmes non retenus restent jusqu'à l'accord de l'auteur.
7. **Mouvements** : `abysse --demonstration` montre dock et barre factices, jamais actifs, au-dessus du bureau :
   apparition, survol, lancement, ouverture, fermeture, enchaînés au clavier. Fermeture par `--quitter`, le raccourci de
   secours, ou seule après 60 s. Le survol à la souris est validé par l'auteur.
   - *Fini quand* l'auteur valide les durées, puis elles vont dans le thème.
   - **Fait** (`crates/rendu/src/demonstration.rs`). Ctrl+Alt+Maj+F10 joue le mouvement suivant : apparition,
     survol, lancement, ouverture, fermeture, fin du survol, disparition, puis de nouveau l'apparition. Ctrl+Alt+Maj+F11 ferme.
   - Durées validées par l'auteur, dans `[durees]` de `defaut.toml` : survol 120 ms, apparition 240,
     lancement 320, ouverture 240, fermeture 160.
   - Choix : un seul rebond par lancement, un clic ne fait rien, pas de vrai verre ni d'ombre. Animations coupées dans
     Windows : les changements sont immédiats et le rebond disparaît.
   - Essayé au clavier et par captures, build 26300, à 150 % : le premier plan ne change pas, 0 ms de processeur en 4 s
     au repos, fermetures par `--quitter`, par le raccourci et seule (`docs/mesures.md`).
   - Relu par `rust-reviewer`. Corrigé : fenêtres cachées une fois sorties de l'écran (elles prenaient encore les clics),
     zone de travail suivie, survol relu à chaque mouvement, icônes trop lentes remplacées après 5 s, arrêt prioritaire.
   - Connu : sélectionner du texte dans la console bloque la démonstration tant que la sélection dure.
   - Non vérifié : le changement d'écran, d'échelle ou de zone de travail pendant la démonstration,
     des icônes réellement lentes, une vraie perte de carte, les animations coupées dans les vrais réglages de Windows (seulement dans les tests).
8. **Clôture** : `tools/mesure-repos.ps1`, relecture `rust-reviewer`, corrections, état à jour ici.
   - **Fait.** Résultats dans `docs/mesures.md`.
   - Corrigé : plantage à la fermeture. Le fil qui charge les icônes fermait COM le dernier, et Windows déchargeait des DLL
     encore utilisées par nos abonnements. `garder_com` retient COM ; `crates/rendu/tests/appartement.rs` plante sans lui.
   - Corrigé : `--quitter` lancé pendant le démarrage pouvait se perdre ; il répète maintenant sa demande.

Les points 1 et 2 repassent en mode plan s'ils résistent à deux essais.

Toutes en liquid glass : fond peu flouté, déformé au bord, liseré de lumière en haut à gauche. Le rouge marque
l'application active, l'heure est en points.

| Direction | Idée |
|---|---|
| Goutte | Dock en gélule presque transparente, icônes en couleurs, barre coupée en deux îlots ; la plus macOS |
| Matrice | Grille de points gravée dans le verre, icônes d'une seule encre, barre pleine largeur ; la plus Nothing |
| Bulles | Pas de plateau : une bulle de verre par application, deux îlots en haut |
| Fumé | Verre noir en clair comme en sombre, une tuile par icône, icônes d'une seule encre |

Les chiffres en points sont dessinés par notre code : aucune police de Nothing ni image d'Apple n'est reprise.

### Pièges relevés dans Microsoft Learn

- Composition : la boucle de messages est obligatoire ; à la fin, `ShutdownQueueAsync`, puis pomper les messages.
- `BeginDraw` : un seul à la fois par périphérique graphique. Le contenu de départ est indéfini : tout effacer. Appliquer
  le décalage reçu, avec l'échelle dans la transformation (`SetDpi`, conseillé par la page, est écarté au point 2).
  Pas d'`EndDraw` si `BeginDraw` a échoué.
- Perte de carte : recréer le périphérique, `SetRenderingDevice`, puis redessiner toutes les surfaces.
- `DWMSBT_TRANSIENTWINDOW` demande le build 22621 ; son matériau devient uni quand la fenêtre est inactive.
- Icônes : `GetImage` hors du fil d'interface, puis `DeleteObject`. Alpha prémultiplié et accès par AUMID : à essayer.

### Vérification propre à la phase

- Tests sans écran : thème, chiffres, placement, recréation du GPU sur WARP, PNG écrit puis relu dans un dossier temporaire.
- Dès que `main.rs` change (DPI) : `./tools/essai-retour.ps1` sur la **fausse** barre avant le commit.
- À l'écran : transparence coupée, contraste élevé, clair, sombre et autre échelle sont **forcés dans l'exemple**. Seul
  l'auteur bascule les vrais réglages de Windows ; ce qui ne l'a pas été est noté non vérifié.

**Terminé quand** : l'auteur a validé une identité et `theme.toml` la contient.

## Phase 3 : le dock

1. **Fenêtres** : liste des applications ouvertes et regroupement par application (AUMID, sinon chemin de l'exécutable).
   Les fenêtres masquées par Windows et celles des autres bureaux virtuels sont filtrées.
   - **Fait** (`crates/systeme/src/fenetres.rs`), pas encore branché dans `abysse` : rien ne s'affiche. `Suivi::lire` rend
     les applications ; son signal se lève quand la liste a pu changer, sans minuterie. À essayer avec
     `cargo run -p abysse-systeme --example identite_fenetres -- 30`.
   - Règle : visible, non masquée, sans propriétaire ni style accessoire ; `WS_EX_APPWINDOW` force la place. Ordre
     d'arrivée, gardé quand une fenêtre se cache puis revient. Processus refusé par Windows : regroupé par numéro.
   - Corrigé après relecture par `rust-reviewer` et essai : fenêtre retirée de la barre par son programme (propriété
     non documentée `ITaskList_Deleted`, sans effet si absente), fenêtre au dessin suspendu qui disparaissait pour de bon,
     surfaces de Windows (`Windows.UI.Core.CoreWindow`) écartées.
   - Limite : un changement de style, de propriétaire ou d'AUMID, et un retrait de la barre, ne lèvent pas le signal ; ils
     sont vus à la lecture suivante. Si Windows refuse la liste, `lire` rend l'erreur et le signal reste baissé.
   - Durée d'une lecture dans `docs/mesures.md` : si le dock saccade à l'ouverture d'une fenêtre, garder les identités.
   - Non vérifié : fenêtre figée visible (`Ghost`), bascule de bureau au clavier, menu Démarrer, recherche et émojis ouverts.
2. **Affichage** : icônes nettes, point sous les applications ouvertes, applications épinglées, corbeille.
3. **Actions** : lancer, activer, réduire, choisir entre plusieurs fenêtres, menu du clic droit (épingler, fermer).
   Applications du Store comprises.
4. **Clavier** : un raccourci donne la main au dock, puis flèches, Entrée et Échap. Claude peut ainsi le tester sans souris.
5. **Animations** : survol, lancement, ouverture et fermeture, préréglage Souple. Respect du réglage Windows qui coupe
   les animations. Les mesures de Glass Dock sont dans `docs/references.md` ; tout s'écrit de zéro.
   - **Loupe et vague de verre** : l'icône visée grossit, ses voisines un peu, posées sur leur bas. Le bord haut du verre
     se soulève en cloche sous la souris et la suit ; le bas et la largeur du dock ne bougent pas.
   - **Menus en goutte** : le menu du clic droit sort du dock en colonne de verre collée au bord, s'élargit, puis le pont
     se rompt. Fermeture par le chemin inverse. Même forme pour les panneaux de la barre du haut (phase 5).
   - **Entrée en cascade** : le dock monte depuis le bas, puis les icônes arrivent l'une après l'autre.
   - Contour, ombre, déformation et filet suivent la même forme : verre, bosse et goutte sont un seul calcul de distance.
   - À vérifier d'abord : la fenêtre du dock devra être plus haute que le verre (bosse, goutte) sans prendre les clics
     au-dessus, et le coût du verre redessiné à chaque image pendant le survol.
   - Fini quand : chaque mouvement se voit à la démonstration, s'interrompt et repart sans saut, disparaît si Windows coupe
     les animations, et rien ne tourne une fois le mouvement fini.
6. **Place** : le dock réserve son espace et passe derrière une application en plein écran.
7. **Remplacement** : l'option « masquer la barre Windows » se branche ici, éteinte par défaut.
   À reprendre du socle (relecture du 2026-12-23), avant que le dock tourne en permanence :
   - passé au rendu logiciel, il y reste : retenter la carte sur `WM_DISPLAYCHANGE` ou `RegisterAdaptersChangedEvent` ;
   - un changement de résolution ou de zone de travail ne signale pas encore `changement` ;
   - les marges vides des fenêtres du dock et de la barre semblent prendre les clics (lu dans le code, à confirmer à la
     souris) : ajuster la fenêtre au dessin ou lui donner une région ;
   - le glisser-déposer et certains menus du Shell demandent un fil STA, que le fil d'interface n'est pas ;
   - `Atelier::fermer` compile avec une fenêtre ou une surface encore vivante : seul un commentaire l'interdit.
8. **Miniatures** des fenêtres au survol.

**Terminé quand** : une journée d'usage avec la barre Windows masquée se passe sans perte de fenêtre ni de barre.

## Phase 4 : la barre du haut

1. **Contenu** : application active à gauche ; réseau, son, batterie et heure à droite. Chaque élément se met à jour
   par événement, sans minuterie permanente (l'heure se réveille une fois par minute).
2. **Clics** : ouverture du panneau Windows correspondant. Les adresses rapides (`ms-actioncenter:`,
   `ms-availablenetworks:`) ne sont pas documentées : si l'essai échoue, la page des Paramètres s'ouvre à la place.
3. **Icônes de notification** : Windows n'offre aucune API publique pour lire celles des autres programmes. Un bouton de
   la barre fait donc réapparaître la barre Windows le temps d'y accéder.
4. **Réglages du verre** : une fenêtre à nous, ouverte depuis le menu du clic droit du dock ou de la barre.
   - **Préréglages** : Comme prévu (`defaut.toml`), Plus liquide, Plus givré, Plus discret. Leurs valeurs partent de la
     maquette et sont à valider par l'auteur. Au premier lancement : Plus liquide, vrai verre allumé. Son interrupteur est
     ici, avec sa consommation écrite à côté.
   - **Curseurs**, sous « Personnaliser » : flou, déformation au bord, largeur du bord, franges de couleur, couleurs
     ravivées, reflet, teinte. Bornes de `theme.rs`, jamais dépassables. Vrai verre éteint : seuls ceux qui agissent encore
     restent actifs.
   - **Aperçu en direct** sur le vrai dock et la vraie barre, sans redémarrer : aujourd'hui le thème n'est lu qu'au départ.
   - **Garder et revenir** : valeurs écrites dans `%LOCALAPPDATA%\Abysse\theme.toml`, de façon atomique ; retour au
     préréglage choisi en un geste ; enregistrer sa version sous un nom.
   - Tout se règle aussi au clavier. Fenêtre fermée, rien ne tourne.
   - À part : ramener la capture du vrai verre sous l'objectif de repos (voir « Reste ouvert » dans l'état actuel).
   - Fini quand : chaque préréglage et chaque curseur change le verre à l'écran, un fichier abîmé rend le thème par défaut,
     et le choix est encore là après un redémarrage d'Abysse.
5. **Réglages des mouvements** : dans la même fenêtre que le verre, avec les mêmes règles (aperçu en direct, écriture
   atomique, clavier, retour au préréglage, version enregistrée sous un nom).
   - **Préréglages** : Souple (au départ), Validé (les durées validées à la phase 2), Vif, Liquide. Valeurs de la maquette,
     à valider par l'auteur.
   - **Curseur principal, de rigide à souple** : il règle d'un seul geste durées, élan, vague et cascade.
   - **Curseurs**, sous « Personnaliser » : durées, taille de l'icône visée, largeur de la loupe, hauteur de la vague de
     verre, élan, sauts au lancement, cascade, menus en goutte ou simples. Bornes ajoutées à `theme.rs`.
   - Le réglage de Windows qui coupe les animations passe toujours avant ces choix.
   - Fini quand : chaque préréglage et chaque curseur se voit sur le vrai dock sans redémarrer, et le choix est encore là
     après un redémarrage d'Abysse.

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
- **Repos** : `tools/mesure-repos.ps1`, 40 secondes mesurées, une minute en tout, sans rien toucher. Objectif : aucune image dessinée et processeur
  sous 0,1 %. La mémoire est notée dans `docs/mesures.md`.
- **Pour l'auteur, à la souris** : survol, clic droit, glisser pour réordonner, miniatures. La liste précise est donnée à la
  fin de chaque phase.
