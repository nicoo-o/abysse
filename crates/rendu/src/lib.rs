//! Rendu d'Abysse : Direct2D dans des surfaces de Composition, une fenêtre par surface de Windows.
//!
//! Un seul fil d'interface tient tout. Il dort dans `Guetteur::attendre` et ne redessine que sur un signal :
//!
//! - `Gpu::perte` : `Atelier::recreer`, puis redessiner **toutes** les surfaces ;
//! - le « changement » passé à `Fenetre` et à `Veilleur`, ou `Veilleur::registre` : relire l'échelle et l'apparence,
//!   puis replacer et redessiner ce qui en dépend.
//!
//! Tailles et positions des surfaces : pixels physiques. Dessin : DIP. Toute valeur visuelle vient de `theme`.

pub mod apparence;
pub mod atelier;
mod chiffres;
pub mod fenetre;
pub mod fond;
pub mod gpu;
mod icones;
pub mod maquette;
pub mod photo;
pub mod surface;
pub mod theme;
mod verre;
