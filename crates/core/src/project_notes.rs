//! Proiecte și notițe comune cu Obsidian (VCC fork, D-007).
//!
//! Un **vault** e un folder cu notițe markdown. Un **proiect** e un folder din vault care are o
//! notiță cu `vfm: proiect` în antet (o face pluginul Obsidian, când apare un card pe tabla
//! Kanban). Un fișier trimis la proiect primește acolo o **notiță** a lui, cu `vfm: fisier` în
//! antet: linkul spre fișier, comentariile și ce mai scrie omul în Obsidian. Fișierul rămâne unde e.
//!
//! Notițele sunt singurul loc în care stau datele: VFM nu are o bază de date a lui. Trei părți:
//!
//! 1. [`format`]: textul unei notițe. Citește antetul, comentariile și restul, și schimbă doar
//!    bucățile lui VFM, fără să atingă altceva. Lucrează numai pe text, deci e ușor de testat.
//! 2. [`vault`]: citește vault-ul și răspunde la „ce notițe are fișierul ăsta?”, „ce fișiere are
//!    proiectul ăsta?” și „mai există fișierul?”.
//! 3. [`actions`]: tot ce scrie pe disc. Trimiterea la proiect, comentariile, linkurile rupte și
//!    exportul. Înainte de orice schimbare recitește notița și îi păstrează o copie.
//!
//! Totul rulează pe fire de fundal: nimic de aici nu se cheamă de pe firul ferestrei.

pub mod actions;
pub mod format;
pub mod vault;

pub use actions::{Edited, ExportReport, SendReport};
pub use vault::{Cache, FileNote, LinkState, Project, Vault};
