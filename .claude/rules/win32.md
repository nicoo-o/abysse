---
paths:
  - "crates/**/*.rs"
---

# Rust et Win32

- Chaque bloc `unsafe` porte un `// SAFETY:` qui dit pourquoi l'appel est valide (clippy le refuse sinon).
- Un handle, un objet GDI, un crochet ou un abonnement vit dans un type dont le `Drop` le libère.
- Une WndProc ou un rappel Windows ne laisse jamais sortir une panique et ne garde aucun emprunt `RefCell` ni verrou
  pendant `SendMessage`, `DefWindowProc` ou un appel COM : Windows peut rappeler la fonction avant son retour.
- Le fil d'interface ne fait ni disque, ni réseau, ni attente sur un autre processus. Vers une fenêtre étrangère :
  `SendMessageTimeoutW` avec `SMTO_ABORTIFHUNG`, jamais `SendMessageW`.
- Au repos, rien ne tourne : pas de minuterie permanente ni de boucle d'images quand rien ne bouge.
- DPI par moniteur v2 : aucune taille en pixels physiques écrite en dur. Un déplacement d'écran recalcule tout.
- `D2DERR_RECREATE_TARGET` et `DXGI_ERROR_DEVICE_REMOVED` recréent les ressources au lieu d'échouer.
- N'activer que les features de la crate `windows` réellement utilisées.
