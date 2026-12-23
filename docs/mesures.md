# Mesures

Résultats obtenus sur le poste de l'auteur (Windows 11, build 26300), avec la commande qui les rejoue. Ni titre de
fenêtre ni titre de morceau n'est affiché ni recopié ici.

## 2026-12-23 : inconnues sans effet visible

Trois lectures seules, lancées sans droit administrateur ni paquet MSIX.

| Question | Réponse | Commande |
|---|---|---|
| L'identité (AUMID) des fenêtres des autres programmes est-elle lisible ? | Oui, 3 fenêtres sur 3 | `cargo run -p abysse-systeme --example identite_fenetres` |
| La musique en cours est-elle lisible sans MSIX ? | Oui, 1 session | `cargo run -p abysse-systeme --example musique` |
| La luminosité est-elle lisible sans administrateur ? | Oui, par deux voies, même valeur | `cargo run -p abysse-systeme --example luminosite` |

- **Identité** : il faut deux lectures. Deux fenêtres la portent elles-mêmes (`SHGetPropertyStoreForWindow`) ; pour la
  troisième, un programme en paquet, cette lecture est vide et l'identité vient du processus
  (`GetApplicationUserModelId`). L'Explorateur, une application UWP et des programmes sans identité ont été vus en
  phase 3 : voir « applications ouvertes » plus bas.
- **Musique** : l'état est lu, le titre aussi, mais l'artiste et la pochette étaient absents de cette session de
  navigateur. L'affichage devra s'en passer. La capacité `globalMediaControl` citée par la documentation n'a pas été
  nécessaire.
- **Luminosité** : le périphérique `\\.\LCD` répond en 45 µs, WMI (`WmiMonitorBrightness`) en 50 ms. La lecture par le
  périphérique est documentée comme retirée depuis Vista : la garder en premier choix demande WMI en repli.
  L'écriture est mesurée plus bas.

## 2026-12-23 : retour de la barre, sur une fausse barre

`./tools/essai-retour.ps1` : 12 cas réussis sur 12 en 25 s (six cas, pour une origine sans puis avec masquage
automatique). Les processus sont les vrais ; seule la barre est une fenêtre d'essai.

## 2026-12-23 : retour de la vraie barre, build 26300

`./tools/essai-retour.ps1 -Vraie`, panneau Terminal : 6 cas réussis sur 6 en 9 s, une barre, origine 1. Après l'essai,
une lecture faite sans le code d'Abysse donne le style étendu `0x88` : ni `WS_EX_LAYERED` ni `WS_EX_TRANSPARENT`. Aucun
processus ni fichier d'état ne reste. Chaque masquage a duré environ une seconde ou moins.

## 2026-12-23 : tenue du masquage de la vraie barre, build 26300

`./tools/mesure-tenue.ps1 -Secondes 60`, panneau Terminal, origine 1. Style étendu, alpha et position sont lus sans le
code d'Abysse : 527 relevés en 60 s, 0 écart. La barre est ensuite rendue (`vue=Visible etat=1 fichier=non`).

- Témoin avant masquage : Win+T fait remonter la barre, visible, et le point en son centre lui appartient.
- Pendant le masquage, Win+T à 15, 30 et 45 s : elle remonte aussi, mais reste transparente. Les trois captures sont
  identiques et montrent la fenêtre du dessous ; le point au centre appartient à cette fenêtre (`WindowFromPoint`).
- Non essayé : un programme en plein écran, une durée plus longue. La souris a son essai plus bas.

## 2026-12-23 : retour de la vraie barre sans masquage automatique, build 26300

`./tools/essai-origine.ps1 -Vraie`, panneau Terminal : le masquage automatique est coupé (état 0), les six cas de
`essai-retour.ps1` sont rejoués, puis le réglage est remis. 6 cas réussis sur 6 en 13 s, chacun rendu à
`vue=Visible etat=0`. Réglage lu `etat=1` avant et après. Ensuite, sans le code d'Abysse : style étendu 0x88, fenêtre
visible, aucun processus Abysse ni veilleur.

Avant cela, sur la fausse barre (`./tools/essai-origine.ps1`, 31 s) : le réglage revient quand le script va au bout et
quand il est tué, barre masquée. Non essayé : le script et son veilleur tués ensemble. La barre resterait toujours
affichée, donc utilisable, et le lancement suivant avec `-Vraie` remettrait le réglage.

## 2026-12-23 : espace réservé après une mort brutale, build 26300

`./tools/mesure-espace.ps1`, panneau Terminal, barre en masquage automatique. Une fenêtre à nous réserve 40 px en haut
de l'écran (`ABM_NEW`, `ABM_SETPOS`), sans Abysse et sans toucher à la barre. Zone de travail lue toutes les 50 ms.

- Fermeture propre, avec `ABM_REMOVE` : zone d'origine revenue 134 ms après la fin du programme.
- Programme tué sans `ABM_REMOVE`, trois fois : **Windows rend l'espace tout seul**, en 231, 257 et 193 ms. Une nouvelle
  réserve, posée puis retirée, ne fait pas revenir l'ancienne.
- Zone finale identique à l'origine (0,0,2560,1600). Le garde n'a donc rien à rendre pour l'espace réservé d'un Abysse
  mort.
- Non essayé : un programme figé mais vivant (sa réserve devrait rester), un autre bord, plusieurs écrans, un
  redémarrage d'Explorer. Les retours de secours du script n'ont pas servi, donc leur effet n'est pas prouvé.

## 2026-12-23 : écriture de la luminosité, build 26300

`cargo run -p abysse-systeme --example luminosite -- --ecrire`, sans droit administrateur, sur secteur. L'essai réécrit
par WMI (`WmiSetBrightness`) la valeur déjà en place, 70 %, et aucune autre.

- Deux essais, appel passé sans erreur en 13 et 6 ms. Relu à 70 % par le périphérique et par WMI, puis, au premier
  essai, par PowerShell tout de suite et 3 s après.
- Réglages d'affichage du mode d'alimentation (`powercfg /query SCHEME_CURRENT SUB_VIDEO`) identiques avant et après.
- **Portée** : `WmiSetBrightness` ne rend aucun résultat ici (ni sortie déclarée, ni objet), donc le seul signal est
  l'absence d'erreur. Le code devra relire après écriture.
- Selon la documentation, la valeur écrite tient jusqu'au prochain changement du mode d'alimentation (secteur ou
  batterie, démarrage, reprise). Non essayé.
- Le périphérique annonce la source « batterie » (2) alors que le PC est sur secteur : ne pas s'en servir pour choisir
  entre ses deux valeurs, WMI donne la valeur active.

## 2026-12-23 : autre luminosité, puis retour, build 26300

`cargo run -p abysse-systeme --example luminosite -- --baisser` : 10 points de moins pendant 2 s, puis l'origine. Lancé
une fois, de 70 à 60 %, sur secteur et sans droit administrateur.

- Aller et retour annoncés par les deux voies en 5 et 6 ms. Un relevé PowerShell à part (108 lectures) voit 70, 60, puis
  70 environ 2 s plus tard, sans palier intermédiaire. Réglages d'affichage du mode d'alimentation inchangés.
- Retour assuré par un second processus, `--filet`, essayé avant la baisse, à 70 % : entrée fermée sans « rendu », il
  réécrit l'origine, même si sa sortie est fermée aussi ; avec « rendu », il ne touche à rien.
- L'auteur a vu l'écran s'assombrir : la valeur annoncée par Windows change bien l'écran.
- Non essayé : l'essai tué pendant la baisse, l'essai et le filet tués ensemble (la luminosité resterait basse, les
  touches du clavier la remontent), un passage secteur ou batterie pendant la baisse.
- Après relecture, le filet réessaie maintenant pendant 60 s, et l'origine s'affiche avant la baisse. Ces nouveaux essais
  n'ont pas été vus à l'œuvre : `--baisser` n'a pas été relancé depuis. Reste un cas : si WMI se bloque pendant le
  retour, l'essai et le filet attendent sans fin.

## 2026-12-23 : souris au bord de l'écran, barre masquée, build 26300

`abysse --masquer-barre`, lancé et observé par l'auteur, origine 1. Consigne : une fenêtre agrandie, la souris poussée au
bord bas, puis un clic à la place du bouton Démarrer et d'une icône.

- L'auteur confirme que la barre est restée invisible et n'a pas réagi au clic. Aucun relevé automatique.
- Masquée 33 s d'après le journal, puis rendue par `abysse-garde --rendre` pendant qu'Abysse tournait encore : Abysse
  s'est arrêté, et l'état relu est `vue=Visible etat=1 fichier=non`.

## 2026-12-23 : Explorer redémarré, barre masquée, build 26300

`tools/essai-explorer.ps1 -Redemarrer`, une seule fois, origine 1. Le script arrête l'Explorer qui possède la barre.

- Windows a relancé Explorer seul : une nouvelle barre existe après 1,4 s.
- Abysse l'a masquée à nouveau 3,9 s après l'arrêt. Elle a donc été visible par moments pendant environ 2,4 s.
- Elle est restée masquée 10 s, puis a été rendue : `vue=Visible etat=1 fichier=non`, plus aucun processus d'Abysse.
- Le journal ne montre aucun refus : le délai ne vient pas de la pause de 3 s entre deux essais. Cause non mesurée : soit
  `TaskbarCreated` arrive tard, soit Explorer répond lentement pendant son démarrage.

## 2026-12-23 : flou derrière une fenêtre jamais active, build 26300

`cargo run -p abysse-rendu --example fonds -- flou` : une mire et trois fenêtres jamais actives devant elle, fermées seules au bout
de 5 s. Écran à 150 %, thème sombre, effets de transparence actifs. « Saut » : plus grand écart entre deux pixels
voisins des bandes noires et blanches. « Écart » : différence de couleur entre le rouge de gauche et le vert de droite.

| Fond | Saut | Écart | Constat |
|---|---|---|---|
| Témoin, mire nue | 255 | 510 | |
| `CreateHostBackdropBrush` et `DWMWA_USE_HOSTBACKDROPBRUSH` | 1 | 508 | **flou**, couleurs presque intactes, aucune teinte |
| `DWMSBT_TRANSIENTWINDOW` | 0 | 0 | gris uni (211, 211, 211) |
| `TryCreateBlurredWallpaperBackdropBrush` | 1 | 1 | papier peint flouté, rien de la mire |

- Quatre lancements : la première brosse donne chaque fois les mêmes valeurs.
- La fenêtre active n'était aucune des nôtres au moment de la capture. La capture, regardée, confirme les nombres : les
  bandes deviennent un gris lisse, le rouge et le vert se fondent à leur limite.
- Le flou va jusqu'au bord de la fenêtre et ne déborde pas. Il n'a ni teinte, ni grain, ni coins arrondis : au thème de
  les ajouter. Son rayon n'est pas réglable par cette brosse.
- Le gris de `DWMSBT_TRANSIENTWINDOW` s'accorde avec la documentation, qui annonce un fond uni pour une fenêtre inactive.
  La cause n'a pas été isolée : une fenêtre sans cadre pourrait aussi suffire.
- Non essayé : transparence coupée, économie d'énergie, contraste élevé, contenu qui bouge derrière, second écran, coût
  en processeur et en carte graphique, un autre build de Windows.

## 2026-12-23 : déformation du fond, build 26300

`cargo run -p abysse-rendu --example fonds -- deformation` : la même mire, et trois effets de Composition posés sur
`CreateHostBackdropBrush`. Deux lancements, à 150 %, effets de transparence actifs, mêmes réponses.

| Effet sur le fond flouté | Réponse de Windows |
|---|---|
| Décalage de 40 DIP (transformation affine) | refusé, 0x80070057 : « Backdrop brushes cannot be transformed. » |
| Agrandissement de 1,5 (transformation affine) | refusé, même message |
| Carte de déplacement | refusé, 0x80070057 : « Unsupported effect type. » |

- Témoin, au second lancement : le même décalage sur une simple couleur est accepté. Le refus vient donc du fond, pas de
  notre description de l'effet. La carte de déplacement, elle, est refusée même sur une couleur.
- Conséquence : par Composition seule, le verre à l'écran n'a ni fond déformé au bord, ni loupe, ni couleurs séparées.
  Cela ne vaut que pour Composition : la capture de l'écran y arrive, voir la section suivante. La liste des effets admis
  ne contient pas la carte de déplacement :
  <https://learn.microsoft.com/windows/apps/develop/composition/composition-effects>.
- Le mode `flou` rejoué le même jour donne les mêmes constats. L'écart type du flou de Windows, lu sur cette capture
  entre le rouge et le vert, est d'environ 20 DIP. Il ne se règle pas ; le thème choisi en demande 7.
- Non essayé : la saturation par un effet de Composition, un autre build de Windows.

## 2026-12-23 : vrai verre par capture de l'écran, build 26300

`cargo run --release -p abysse-rendu --example capture` : `Windows.Graphics.Capture` lit l'écran sans notre fenêtre, puis
Direct2D floute, sature, déforme et sépare les couleurs, avec les valeurs du thème. Verre de 680 × 160 DIP devant une mire à
nous, à 150 %, sur un écran de 2560 × 1600.

| Mesure | Résultat |
|---|---|
| Fond déformé à 6 DIP du bord | oui, écart de 85 sur 255 avec le verre plat ; 160 avec `flou=1.5` |
| Fond au centre et à partir de 24 DIP du bord | inchangé, écart 0 |
| Verres dessinés au repos | 0, sur quatre repos de 9 s |
| Verres dessinés quand la mire glisse | 49 à 56 par seconde pour 62 demandés |
| Retard du verre sur la mire, qui avance de 2 DIP par trame | le plus souvent 1 trame (11 relevés sur 18), de 0 à 2 |
| Processeur, en part d'un cœur | 0 à 10 % au repos selon les lancements, 20 à 24 % en mouvement |
| Carte graphique (3D) | 0 % au repos ; en mouvement, 1 à 2 % pour l'essai et autant pour `dwm` |
| Mémoire privée de l'essai | 81 à 85 Mo, mire et socle compris |

- Exclusion : `IDisplayGraphicsCaptureSession.SetWindowExclusionList` retire notre fenêtre de notre seule capture ; une
  capture GDI montre bien le verre. L'interface est
  [documentée](https://learn.microsoft.com/uwp/api/windows.graphics.capture.idisplaygraphicscapturesession.setwindowexclusionlist?view=winrt-28000),
  mais marquée expérimentale dans le SDK 26100 : la demander, et garder un repli.
- Repli : `WDA_EXCLUDEFROMCAPTURE` marche aussi, mais le verre disparaît alors de toutes les captures et des partages
  d'écran. Sans exclusion, le verre se filme lui-même et se redessine sans fin. Les options `affinite` et `aucune` qui l'ont
  montré ont disparu avec le premier essai.
- La bordure jaune de Windows autour de l'écran capturé s'enlève (`IsBorderRequired`, accepté).
- **Piège** : la fenêtre exclue compte quand même dans les zones changées. Chaque dessin du verre rappelle donc le
  suivant : 47 à 60 dessins par seconde au repos. Il faut comparer le morceau d'écran au précédent, et ne dessiner que s'il
  a changé.
- **Au repos, rien n'est dessiné, mais l'essai se réveille encore** : environ 30 images par seconde arrivent dès que quelque
  chose bouge ailleurs sur l'écran. Origine probable, un programme animé ouvert à côté ; pas isolée.
- Le retard est lu sur des captures de l'écran, au DIP près, à quatre moments différents de la trame de 16 ms. Un premier
  essai lisait toujours au même moment et donnait un retard trop favorable (0 le plus souvent).
- Le processeur en mouvement comprend l'animation de la mire et la lecture des relevés : le verre seul coûte moins.
- La réfraction du thème (44) dépasse la bande courbée (26) : presque sans flou, un trait proche du bord se voit deux fois.
  Le flou de 7 le cache.
- Non essayé : bureau entièrement immobile, vidéo ou jeu derrière le verre, plein écran, contenu protégé, HDR, second écran,
  changement d'écran, perte de carte pendant la capture, batterie, plusieurs verres, durée longue.

### Intégré au socle

`capture` passe maintenant par `Oeil` et `Fond`, et `socle -- verre` demande le même verre.

| Mesure | Résultat |
|---|---|
| `capture duree=9` | réussi : écart de 85 à 6 DIP du bord, 0 au centre, 0 après le mouvement |
| Verres dessinés | 0 sur deux repos de 9 s ; 50 par seconde en mouvement |
| Processeur, en part d'un cœur | 5,7 et 2,4 % au repos (422 et 275 réveils), 18,7 % en mouvement |
| `socle -- verre`, deux fois, et `verre clair echelle=100` | vrai verre, 0 pixel changé par la recréation, 0 image au repos |
| `verre uni`, `verre economie`, `verre contraste` | couleur unie, aucun verre |
| `verre logiciel`, et sans option | flou de Windows |
| Build pris pour inconnu (liste changée le temps de l'essai) | verre affiché par `WDA_EXCLUDEFROMCAPTURE`, absent des captures |

- **Piège** : Windows oublie en silence d'exclure une fenêtre cachée au moment où la capture s'ouvre. Le verre se voyait
  alors lui-même (153 652 pixels changés). `Oeil::ouvrir` refuse donc une fenêtre cachée ; la cacher et la remontrer
  ensuite ne casse rien.
- Avec le repli, les deux essais s'arrêtent en le disant : leurs captures ne voient pas le verre, seul l'œil peut juger.
- Relevé par relecture, pas par un essai : cacher la fenêtre n'arrête pas la capture, il faut lâcher l'`Oeil` ; la lecture
  du morceau d'écran attend la carte graphique, donc un jeu qui la sature pourrait ralentir l'interface ; une capture que
  Windows arrêterait seul laisserait un verre figé.

## 2026-12-23 : socle de rendu, build 26300

`cargo run -p abysse-rendu --example socle` : une fenêtre du socle devant une mire, capturée, puis capturée de nouveau
après une recréation forcée des périphériques (signal de `Gpu::perte`, même chemin qu'une vraie perte). Huit passages,
tous réussis : normal, `clair`, `sombre uni`, `contraste`, `economie`, `echelle=100`, `echelle=175`, `logiciel` (WARP).

| Mesure | Résultat |
|---|---|
| Traits d'un pixel, écart au noir et blanc | 0 sur 255 à 100 et 150 %, 1 à 175 % |
| Pixels changés par la recréation, hors du témoin | 0 |
| Images dessinées par la recréation | 2, une par surface |
| Images dessinées pendant 2 s au repos | 0 |

- **Piège** : avec `SetDpi`, Direct2D cale le texte sur les DIP et non sur les pixels. Composition place la surface
  ailleurs après une recréation, et le même texte devenait plus ou moins net (3168 pixels changés). L'échelle passe donc
  par la transformation, à 96 DPI. Un test sans écran le garde : `le_texte_ne_depend_pas_de_la_place_de_la_surface`.
- `Guetteur::attendre` relançait son délai à chaque message reçu : 1,14 s mesurées pour 100 ms demandées sous un message
  toutes les 10 ms. Il compte maintenant jusqu'à une échéance fixe ; `essai-retour.ps1` repasse sur la fausse barre (12 sur
  12). La vraie barre n'a pas été rejouée depuis.
- Les états sont forcés dans l'exemple, à 150 % réels : aucun vrai réglage de Windows n'a été basculé.
- Non vérifié : une vraie perte de carte (`dxcap -forcetdr` touche tout le poste), un vrai changement d'échelle ou
  d'écran, un vrai passage en contraste élevé, transparence coupée ou économie d'énergie.

## 2026-12-23 : démonstration des mouvements, build 26300

`abysse --demonstration` en release, à 150 %, zone de travail de 2560 × 1600, mouvements joués par Ctrl+Alt+Maj+F10.

| Mesure | Résultat |
|---|---|
| Processeur sur 4 s au repos, après la disparition | 0 ms |
| Mémoire | 75 Mo |
| Fenêtre au premier plan | inchangée |
| Fenêtres après la disparition, puis après l'apparition | cachées, puis visibles |
| Apparition demandée avant la fin de la disparition | fenêtres visibles |
| Fermeture par `--quitter`, par Ctrl+Alt+Maj+F11 | code 0 en 34 ms, 95 ms |
| Fermeture seule | code 0 après 60,2 s |

- Lancement : l'icône monte de 24 pixels vers 110 ms et revient vers 331 ms. Fin du survol : l'essentiel du trajet est
  fait en 80 ms sur 120, la courbe part vite. Relevés faits sur des captures répétées.

## 2026-12-23 : Abysse au repos, build 26300

`tools/mesure-repos.ps1`, release, dock et barre de démonstration affichés, 40 s.

| Mesure | Résultat |
|---|---|
| Processeur, cinq passages, en cycles | 0,068 à 0,072 % d'un cœur, pour un objectif de 0,1 % |
| Fil d'interface | 0 réveil, 0 cycle |
| Mémoire privée | 73 à 74 Mo |
| Fermeture par `--quitter` | code 0 à chaque passage |
- Le fil le plus actif, environ 70 réveils par seconde, appartient au pilote graphique NVIDIA (`nvwgf2umx.dll`), pas à
  notre code. Un seul fil fait environ 95 % des cycles, sans doute celui-là. Les autres ne se réveillent presque pas.
- **Piège** : le temps processeur de Windows avance par pas de 15,6 ms. Sur 40 s, le même programme donnait 0,039, 0,078
  ou 0,117 %, donc parfois un échec. Le script compte maintenant en cycles, avec un fil occupé comme étalon.
- Quand la souris passe sur le dock, le fil d'interface se réveille : le script le voit et demande de refaire la mesure.
- **Piège** : `CoUninitialize` sur le dernier fil qui tient COM décharge les DLL des objets WinRT encore vivants. Le
  plantage (0xC0000005 dans `Windows.UI.dll`) n'arrivait qu'à la fermeture, et pas à chaque fois. Épingler ces DLL n'a pas
  suffi ; `CoIncrementMTAUsage`, appelé une fois, oui.

## Reste à mesurer, sans bloquer la suite

- un programme en plein écran et un masquage de plusieurs heures : à voir à l'usage, avec le dock ;
- l'espace réservé par un Abysse figé : à la phase 3, qui réserve le premier espace ;
- le délai de 2,4 s ci-dessus : à réduire quand le dock et la barre d'Abysse seront là.

## 2026-12-23 : applications ouvertes (phase 3, point 1)

`cargo run -p abysse-systeme --example identite_fenetres -- 30`, build 26300, fenêtres d'essai hors de l'écran.

| Essai | Résultat |
|---|---|
| Explorateur, Calculatrice (UWP) ouverts puis fermés | apparaissent puis disparaissent ; la Calculatrice par son AUMID, l'Explorateur par son exécutable |
| Trois fenêtres d'un même programme | une application, 1, 2, 3, puis 2 et 1 fenêtres |
| Fenêtre déplacée sur l'autre bureau virtuel, puis ramenée | masquée par le Shell (`DWMWA_CLOAKED` = 2), sort de la liste, puis revient |
| Programme tué | sa fenêtre sort de la liste |
| Fenêtre retirée de la barre (`ITaskbarList::DeleteTab`), puis remise | sort à la lecture suivante, puis revient |
| Fenêtre au dessin suspendu (`WM_SETREDRAW`) | reste dans la liste ; elle disparaissait avant la correction |
| Programme figé, fenêtre hors de l'écran | lecture en 1,48 ms, aucune attente ; aucune fenêtre `Ghost` observée |

- Durée d'une lecture en release : 13 à 16 ms la première fois, puis 1,5 à 3 ms après une fermeture et 4 à 8 ms juste
  après une ouverture (10 relectures). Une série précédente, plus calme, donnait 1,1 à 1,8 ms : l'écart n'est pas expliqué.
- Non vérifié : fenêtre figée visible, bascule de bureau au clavier (Ctrl+Win+flèches), menu Démarrer, recherche et
  panneau des émojis ouverts pendant le suivi.

## Limites connues

- Abysse et le garde tués ensemble : la barre reste invisible jusqu'au prochain lancement d'Abysse, à
  `abysse-garde --rendre` ou au redémarrage d'Explorer.
- Une barre secondaire apparue après le branchement d'un écran n'est pas masquée. Avec deux barres secondaires ou plus,
  leur ordre d'empilement peut changer.
- Abysse figé au milieu d'un masquage : le garde montre la barre tout de suite, mais ne confirme le retour qu'à la fin
  d'Abysse. Il réessaie toutes les 15 s d'ici là.
- Un garde qui réessaie encore garde sa place : un nouveau `--masquer-barre` peut être refusé, et `--quitter` peut
  répondre qu'Abysse ne répond pas.
- Abysse lancé en administrateur : la recréation de la barre par Explorer pourrait ne pas être signalée. Non essayé.
