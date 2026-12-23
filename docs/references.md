# Projets de référence

Lus le 22 et le 23 décembre 2026.

| Projet | Licence | Ce qu'on peut en prendre |
|---|---|---|
| [Muelle](https://github.com/crafter-station/Muelle) `a0e6a9c` | MIT | idées et pièges seulement (choix de l'auteur : tout de zéro) |
| [WacOS](https://github.com/renzyxreal/WacOS) `9faf475` | source visible, tous droits réservés | idées seulement |
| [glass-dock](https://github.com/Nixouuu/glass-dock) `51fe421` | source non publiée | idées visuelles et parcours d'usage |

## Ce qu'ils apportent

- **Muelle** (environ 140 000 lignes de Rust) : séparation en crates (`config`, `core`, `hook`, `search`, `shell`,
  `weather`), processus gardien qui rend la barre des tâches après un plantage, DLL `muelle-hook` (`WH_CBT`),
  `Test-TaskbarRestore.ps1`, `measure.ps1`.
- **WacOS** (environ 324 000 lignes de Rust) : jusqu'où va une personnalisation profonde. DLL de barre de titre dans
  les autres programmes, remplacement des dialogues Ouvrir/Enregistrer, raccourci de secours qui ramène Explorer,
  installation par utilisateur sans service ni pilote. Ses pièges sont décrits dans `docs/problemas-conhecidos.md`,
  `docs/janelas-windows-mac.md`, `docs/estudo-bandeja.md` et `docs/defender-falso-positivo.md` de son dépôt.
- **Leur verre**, relu le 23 décembre (Muelle `b12a60d`) : glass-dock capture l'écran et les fenêtres derrière lui
  (`SECURITY.md`, l. 31), source non publiée. WacOS capture aussi, fenêtre par fenêtre, puis déforme sur la carte. Muelle ne
  déforme rien : flou de Windows, teinte et reflets au bord qui imitent un verre courbé (`apps/dock/src/gfx/backdrop.rs`,
  `apps/dock/src/scene.rs`, `CHANGELOG.md` l. 2371).
- **glass-dock** : loupe, verre liquide, centre de contrôle, menu d'applications, premier lancement.

## Glass Dock, mesuré à l'écran le 23 décembre

Application lancée par l'auteur, qui a fait les gestes ; mesures sur l'enregistrement de l'écran (échelle 150 %). H est
la hauteur du dock : 90 pixels, soit 60 à l'échelle 100 %. On garde les idées et les rythmes, rien d'autre.

- **Vague de verre** : sous la souris, le bord haut se soulève en cloche douce, d'environ H/3 de haut et 2,9 H de large.
  Montée et retombée en 130 ms environ, sans dépassement. Bas, largeur et îlot voisin immobiles.
- **Loupe** : icône visée grossie de 1,2 à 1,4 fois, une voisine de chaque côté de 1,1 à 1,2, posées sur leur bas.
- **Goutte** (calendrier, centre de contrôle) : le bord gonfle, devient une colonne aux pieds évasés, s'élargit, puis le
  pont se rompt et le panneau flotte à 0,2 ou 0,3 H. Le contenu apparaît vers la moitié. Ouverture en 250 à 350 ms,
  fermeture en 230 ms environ par le chemin inverse.
- **Entrée** : le dock monte d'un bloc et ralentit, environ 250 ms visibles ; sortie accélérée, 250 à 280 ms. La cascade
  d'icônes annoncée par leur README n'a pas été vue : celle d'Abysse est à nous.
- **Style** : panneaux presque opaques, rayons imbriqués, une seule gouttière, couleur réservée à l'état. Points faibles :
  application active non signalée, contrastes faibles.
- Non vu : leur menu du clic droit.

## Pièges retenus

Lus dans leur code et leur documentation, pas encore reproduits ici.

- Barre Windows : `ShowWindow(SW_HIDE)` ne tient pas sous Windows 11, Explorer la réaffiche. Masquage automatique et
  transparence tiennent, à réappliquer après un redémarrage d'Explorer (message `TaskbarCreated`).
- Explorer reste lancé en arrière-plan : sans lui, les bureaux virtuels sont perdus.
- Le flou de `SetWindowCompositionAttribute` est dessiné par-dessus le contenu ; l'acrylique ajoute un voile.
- Une fenêtre Chromium entièrement couverte cesse de se dessiner : sa miniature devient noire.
- Dialogues : l'original reste vivant hors écran, reconnu par les identifiants de ses contrôles et non par son titre.
  Le nôtre lui répond avec `SendMessageTimeout` ; sans réponse, l'original revient.
- Capture pour le verre (WacOS) : limiter le rythme et le nombre de tampons, ignorer les images hors du verre, fermer la
  capture sur un fil à part (blocage mutuel avec D3D), réessayer si elle reste muette après le démarrage du PC.
- DLL : un nom de fichier fixe et un bloc VERSIONINFO. Une copie au nom aléatoire a été signalée par Defender.

Pour les relire, cloner hors du dépôt (dossier temporaire) avec `git clone --depth 1 <adresse>`.
