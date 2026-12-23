# Abysse

Personnalisation de Windows 11 en profondeur (barre, dock, fenêtres, menus, dialogues), en Rust natif. « Abysse »
est un nom de travail. L'état, les décisions et la suite sont dans `PLAN.md` : le lire en début de session.

## Commandes

- Tout vérifier (format, clippy, tests) : `./tools/verifier.ps1`. Il n'affiche que les échecs et un bilan.
- Lancer : `cargo run -p abysse`. Un seul test : `cargo test -p abysse-systeme <nom>`.
- La chaîne est MSVC, fixée par `rust-toolchain.toml` (la chaîne par défaut du poste est GNU) : ne pas la changer,
  les DLL chargées dans Explorer en dépendent.

## Où va le code

- `crates/abysse` : l'exécutable, réduit à l'assemblage.
- `crates/systeme` : appels Windows partagés, seul endroit pour un `unsafe` utile à plusieurs crates.
- `crates/garde` : second exécutable, qui rend l'état d'origine si Abysse meurt. Le moins de code possible.
- `crates/rendu` : Direct2D, Composition, thème et mode photo. Aucune valeur visuelle hors du thème.
- Nouvelle crate : une par surface de Windows, dans `crates/`, nommée `abysse-<surface>`. Pas de crate « utils ».

## Sécurité du poste

L'auteur travaille sur ce PC pendant qu'on développe. Une erreur ici peut lui retirer sa barre des tâches.

- Toute modification de Windows se défait seule : l'état d'origine est enregistré avant, puis rendu à la fermeture,
  après un plantage et par un raccourci de secours. Écrire et tester le retour avant l'effet.
- Aucun droit administrateur, service, pilote ni fichier système modifié. Un besoin contraire se décide avec l'auteur.
- Demander avant : charger une DLL dans un programme qui n'est pas le nôtre, redémarrer `explorer.exe`, écrire dans
  le registre hors de `HKCU\Software\Abysse`, activer le démarrage automatique.
- Une fonction non documentée vérifie le build de Windows et se désactive proprement s'il est inconnu.
- Toute nouvelle option est éteinte par défaut.

## Sources d'inspiration

- Abysse s'écrit de zéro : aucun code repris, même sous licence libre. **Muelle** (MIT) : idées et pièges seulement.
- **WacOS** (tous droits réservés) : idées seulement. Ne copier, traduire ni adapter aucun code, shader, image ou
  réglage. **glass-dock** : source non publiée, inspiration visuelle.
- Détail et adresses : `docs/references.md`.

## Modèles et tokens

Le réglage du projet est `opusplan`, effort `medium` : Opus 5.6 en mode plan, Sonnet 5.6 pour tout le reste.

| Travail | Où le faire |
|---|---|
| Architecture, crochets, API non documentée, bogue encore là après deux essais | mode plan (`EnterPlanMode`), donc Opus |
| Coder un point du plan, corriger, tester, documenter | session principale, donc Sonnet |
| Trouver un symbole, un fichier, un appelant, ici ou dans un projet de référence | sous-agent `reperage` (Haiku) |
| Choisir une API Windows, lire sa documentation | sous-agent `win-api` (Sonnet) |
| Relire `unsafe`, COM, WndProc, crochets, Direct2D avant de clore | sous-agent `rust-reviewer` (Opus) |
| Regarder trois images ou plus | sous-agent `regard` (Sonnet) |

- Prendre la ligne qui convient sans demander. Une recherche qui tient en un Grep se fait sur place.
- Changer de modèle relit tout le contexte au prix fort : un plan validé s'écrit dans `PLAN.md`, puis on propose
  `/clear` avant de coder.
- Effort `high` seulement en mode plan sur un sujet risqué ; `low` pour une tâche mécanique.

## Façon de travailler

- Faire le plus petit changement qui répond entièrement à la demande ; signaler le reste sans le faire.
- Agir quand la demande est claire. Poser une question seulement si la réponse change le résultat, ou pour la liste
  « Demander avant ».
- Vérifier une signature ou un comportement Win32 dans Microsoft Learn plutôt que de mémoire.
- Le rapport final cite chaque fichier changé, chaque commande avec son résultat, et ce qui a échoué, a été supposé
  ou n'a pas été testé.
