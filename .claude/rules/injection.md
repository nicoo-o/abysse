---
paths:
  - "crates/*crochet*/**"
  - "crates/*hook*/**"
  - "crates/*injection*/**"
---

# Code chargé dans un autre programme

Une faute ici plante le programme d'un autre, souvent Explorer.

- `panic = "abort"` vaut pour tout l'espace de travail et `catch_unwind` n'y rattrape rien : ce code ne doit contenir
  aucun chemin qui panique (indexation, `unwrap`, débordement, allocation refusée).
- `DllMain` se limite à garder le module et à refuser les hôtes interdits : ni COM, ni `LoadLibrary`, ni attente, ni
  création de fil suivie d'une attente (verrou du chargeur).
- La DLL refuse de se charger dans un jeu, un anti-triche, un antivirus, un navigateur ou un processus élevé.
- Le minimum dans la DLL, le reste dans notre exécutable, par message ou mémoire partagée.
- Si notre exécutable meurt, la DLL rend l'état d'origine et devient inerte.
- Ordre d'essai : processus hôte de test du projet, puis Bloc-notes, puis Explorer avec l'accord de l'auteur.
- Une DLL 64 bits n'atteint pas les programmes 32 bits : le dire dans la fonction, ou livrer la variante
  `i686-pc-windows-msvc`.
