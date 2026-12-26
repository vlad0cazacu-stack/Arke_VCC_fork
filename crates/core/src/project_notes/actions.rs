//! Tot ce scrie VFM în vault: trimiterea la proiect, comentariile, linkurile rupte și exportul.
//!
//! Reguli, aceleași peste tot:
//!
//! - o notiță e **recitită** chiar înainte de scriere, iar dacă se schimbă între timp (e deschisă în
//!   Obsidian), se ia de la capăt cu textul nou ([`change_note`]);
//! - versiunea dinainte e **păstrată** în `.vfm/copii` ([`keep_copy`]);
//! - notița nouă o înlocuiește pe cea veche dintr-o dată, deci nu rămâne niciodată pe jumătate;
//! - fișierele omului nu sunt nici mutate, nici șterse de aici. Mutarea în proiect e o mutare
//!   obișnuită a lui VFM, cu Undo, iar linkul o urmează ([`follow_moves`]).

use std::collections::{HashSet, VecDeque};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use super::format::{self, Target};
use super::vault::{FILES_DIR, FileNote, OWN_DIR, Project, Vault, inside, stamp};

/// Câte copii vechi se păstrează pentru fiecare notiță.
const COPIES: usize = 20;
/// De câte ori se reia o scriere dacă notița tot se schimbă.
const TRIES: usize = 5;
/// Cât caută VFM un fișier dispărut.
const SEARCH_TIME: Duration = Duration::from_secs(8);
const SEARCH_ITEMS: usize = 60_000;
/// Câte fișiere propune.
const SEARCH_RESULTS: usize = 6;

/// O singură scriere în vault odată, din tot programul.
static WRITING: Mutex<()> = Mutex::new(());

/// Data de azi, cum e scrisă în notițe.
fn today() -> String {
    jiff::Zoned::now().strftime("%Y-%m-%d").to_string()
}

/// Un nume pentru copii, în ordinea timpului.
fn now_name() -> String {
    jiff::Zoned::now().strftime("%Y-%m-%d %H%M%S").to_string()
}

fn other(text: impl Into<String>) -> io::Error {
    io::Error::other(text.into())
}

/// Proiectul, așa cum îl leagă notițele lui.
fn linked<'a>(project: &'a Project, note_inside: &'a Path) -> format::Project<'a> {
    format::Project {
        name: &project.name,
        note: note_inside,
    }
}

/// Calea notiței principale față de vault.
fn main_note(root: &Path, project: &Project) -> PathBuf {
    inside(root, &project.note).unwrap_or_else(|| project.note.clone())
}

/// Execută `work` cu ținta unui link: relativă, dacă fișierul e în vault.
fn with_target_of<T>(root: &Path, file: &Path, work: impl FnOnce(Target<'_>) -> T) -> T {
    match inside(root, file) {
        Some(rel) => work(Target::Inside(&rel)),
        None => work(Target::Outside(file)),
    }
}

/// Folderul din `.vfm` pentru o notiță: același drum ca în vault, deci fără nume care se ciocnesc.
fn own_dir(root: &Path, kind: &str, note: &Path) -> PathBuf {
    let rel = inside(root, note)
        .unwrap_or_else(|| note.file_name().map(PathBuf::from).unwrap_or_default());
    root.join(OWN_DIR).join(kind).join(rel.with_extension(""))
}

/// Numele din `dir`, cu litere mici, cum le cere [`crate::path::unique_name`]: pe Windows, două nume
/// care diferă doar prin litere mari sunt același.
fn names_in(dir: &Path) -> io::Result<HashSet<String>> {
    Ok(std::fs::read_dir(dir)?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_lowercase())
        .collect())
}

/// Un nume liber `<acum>.md` în `dir`.
fn free_copy(dir: &Path) -> io::Result<PathBuf> {
    let names = names_in(dir)?;
    let name = crate::path::unique_file_name(&now_name(), "md", |name| names.contains(name));
    Ok(dir.join(name))
}

/// Păstrează textul de acum al notiței în `.vfm/copii`, și doar ultimele [`COPIES`].
fn keep_copy(root: &Path, note: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = own_dir(root, "copii", note);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(free_copy(&dir)?, bytes)?;
    let mut kept: Vec<PathBuf> = std::fs::read_dir(&dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .collect();
    kept.sort();
    let extra = kept.len().saturating_sub(COPIES);
    for old in kept.iter().take(extra) {
        // O copie veche care nu se poate șterge nu oprește scrierea.
        if let Err(e) = std::fs::remove_file(old) {
            log::debug!("project notes: an old copy stays: {e}");
        }
    }
    Ok(())
}

/// Schimbă o notiță: `edit` primește textul de pe disc și întoarce textul nou, sau `None` dacă nu
/// e nimic de schimbat. Dacă notița se schimbă în timp ce lucrăm, `edit` e chemat din nou.
fn change_note(
    root: &Path,
    note: &Path,
    mut edit: impl FnMut(&str) -> Option<String>,
) -> io::Result<()> {
    crate::fs::debug_assert_not_ui_thread("project_notes::change_note", note);
    let _writing = WRITING.lock();
    let own = root.join(OWN_DIR);
    for _ in 0..TRIES {
        let before = std::fs::metadata(note)?;
        let bytes = std::fs::read(note)?;
        // Un fișier care nu e UTF-8 ar ieși stricat: nu e atins.
        let text = std::str::from_utf8(&bytes)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let Some(new) = edit(text).filter(|new| new != text) else {
            return Ok(());
        };
        keep_copy(root, note, &bytes)?;
        let tmp = own.join(format!("scriere-{}.tmp", std::process::id()));
        write_flushed(&tmp, new.as_bytes(), &before)?;
        let unchanged = std::fs::metadata(note).is_ok_and(|now| stamp(&now) == stamp(&before));
        if unchanged {
            return std::fs::rename(&tmp, note).inspect_err(|_| {
                // Rămâne notița veche; fișierul temporar nu mai folosește.
                let _ = std::fs::remove_file(&tmp);
            });
        }
        std::fs::remove_file(&tmp)?;
    }
    Err(io::Error::new(
        io::ErrorKind::ResourceBusy,
        "the note keeps changing",
    ))
}

/// Scrie `bytes` în `tmp`, până pe disc. Pe Windows îi dă și data creării notiței vechi, după care
/// Obsidian poate ordona notițele.
fn write_flushed(tmp: &Path, bytes: &[u8], before: &std::fs::Metadata) -> io::Result<()> {
    use std::io::Write as _;
    let mut file = std::fs::File::create(tmp)?;
    file.write_all(bytes)?;
    #[cfg(windows)]
    if let Ok(created) = before.created() {
        use std::os::windows::fs::FileTimesExt as _;
        file.set_times(std::fs::FileTimes::new().set_created(created))?;
    }
    #[cfg(not(windows))]
    let _ = before;
    file.sync_all()
}

/// Ce s-a întâmplat la trimiterea la un proiect.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SendReport {
    /// Fișiere care au primit o notiță nouă.
    pub created: usize,
    /// Fișiere care erau deja în proiect: comentariul s-a adăugat la notița lor.
    pub already: usize,
    /// Fișiere care nu s-au putut trimite, și de ce.
    pub failed: Vec<(PathBuf, String)>,
}

/// Trimite fișierele la un proiect: câte o notiță în folderul lui, cu linkul și comentariul. Un
/// fișier care e deja acolo primește doar comentariul.
pub fn send(vault: &Vault, project: usize, files: &[PathBuf], comment: &str) -> SendReport {
    let mut report = SendReport::default();
    let Some(to) = vault.projects.get(project) else {
        let gone = "the project is gone".to_owned();
        report.failed = files.iter().map(|f| (f.clone(), gone.clone())).collect();
        return report;
    };
    for file in files {
        let known = vault.for_file(file).find(|n| n.project == project);
        let sent = match known {
            Some(known) => add_comment(&vault.root, &known.note, comment).map(|()| false),
            None => send_new(&vault.root, to, file, comment).map(|_| true),
        };
        match sent {
            Ok(true) => report.created += 1,
            Ok(false) => report.already += 1,
            Err(e) => report.failed.push((file.clone(), e.to_string())),
        }
    }
    report
}

/// Face notița unui fișier în proiect.
fn send_new(root: &Path, project: &Project, file: &Path, comment: &str) -> io::Result<PathBuf> {
    let meta = std::fs::metadata(file)?;
    let name = crate::path::leaf_name(file).ok_or_else(|| other("no file name"))?;
    let main = main_note(root, project);
    let text = with_target_of(root, file, |target| {
        format::file_note(
            target,
            Some(meta.len()),
            &today(),
            &linked(project, &main),
            comment,
        )
    });
    let _writing = WRITING.lock();
    let stem = note_stem(&name);
    // `create_new`: o notiță existentă nu e scrisă peste, nici dacă a apărut chiar acum; atunci se
    // încearcă încă o dată, cu numele de acum din folder.
    for _ in 0..TRIES {
        let names = names_in(&project.dir)?;
        let name = crate::path::unique_file_name(&stem, "md", |name| names.contains(name));
        let note = project.dir.join(name);
        match std::fs::File::create_new(&note) {
            Ok(mut file) => {
                use std::io::Write as _;
                file.write_all(text.as_bytes())?;
                file.sync_all()?;
                return Ok(note);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(other("no free name for the note"))
}

/// Numele notiței unui fișier: al fișierului, fără semnele care strică linkurile Obsidian.
fn note_stem(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if matches!(
                c,
                '[' | ']' | '#' | '^' | '|' | '<' | '>' | ':' | '"' | '/' | '\\' | '?' | '*'
            ) || c.is_control()
            {
                '-'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim().trim_start_matches('.');
    if clean.is_empty() {
        "fisier".to_owned()
    } else {
        clean.to_owned()
    }
}

/// Adaugă un comentariu la o notiță.
pub fn add_comment(root: &Path, note: &Path, comment: &str) -> io::Result<()> {
    change_note(root, note, |text| Some(format::with_comment(text, comment)))
}

/// Cum s-a terminat schimbarea unui comentariu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edited {
    /// Comentariul a fost schimbat (sau șters).
    Changed,
    /// Comentariul nu mai era cum îl știa VFM (schimbat în Obsidian între timp): textul nou a fost
    /// adăugat lângă el, deci nu s-a pierdut niciunul.
    KeptBoth,
}

/// Schimbă comentariul `old`, al `near`-lea din notiță, în `new`; gol îl șterge.
pub fn edit_comment(
    root: &Path,
    note: &Path,
    near: usize,
    old: &str,
    new: &str,
) -> io::Result<Edited> {
    let mut end = Edited::Changed;
    change_note(root, note, |text| {
        let edited = format::with_edited_comment(text, near, old, new);
        end = if edited.is_some() {
            Edited::Changed
        } else {
            Edited::KeptBoth
        };
        Some(edited.unwrap_or_else(|| format::with_comment(text, new)))
    })?;
    Ok(end)
}

/// Leagă notița de `file`, unde e fișierul acum.
pub fn relink(vault: &Vault, note: &FileNote, file: &Path) -> io::Result<()> {
    let project = vault
        .project_of(note)
        .ok_or_else(|| other("the project is gone"))?;
    let size = std::fs::metadata(file)?.len();
    let main = main_note(&vault.root, project);
    with_target_of(&vault.root, file, |target| {
        change_note(&vault.root, &note.note, |text| {
            Some(format::with_target(
                text,
                target,
                Some(size),
                &linked(project, &main),
            ))
        })
    })
}

/// Omul a găsit fișierul unei notițe: o leagă de `file`, la fel ca pe notițele lui din celelalte
/// proiecte, dacă fișierul chiar a plecat de la vechiul loc. Eroarea e a notiței cerute.
pub fn reconnect(vault: &Vault, note: &FileNote, file: &Path) -> io::Result<()> {
    relink(vault, note, file)?;
    if !note.file.exists() {
        // Notița de mai sus e legată deja: pentru ea nu se mai schimbă nimic.
        follow_moves(vault, &[(note.file.clone(), file.to_path_buf())]);
    }
    Ok(())
}

/// Marchează fișierul ca lipsă, cu o explicație: notița rămâne, ca să se știe ce a fost.
pub fn mark_missing(vault: &Vault, note: &FileNote, remark: &str) -> io::Result<()> {
    let project = vault
        .project_of(note)
        .ok_or_else(|| other("the project is gone"))?;
    let main = main_note(&vault.root, project);
    with_target_of(&vault.root, &note.file, |target| {
        change_note(&vault.root, &note.note, |text| {
            Some(format::with_missing(
                text,
                target,
                remark,
                &today(),
                &linked(project, &main),
            ))
        })
    })
}

/// Scoate un fișier din proiect: notița lui pleacă în `.vfm/scoase`, de unde se poate lua înapoi.
/// Fișierul nu e atins.
pub fn take_out(root: &Path, note: &Path) -> io::Result<()> {
    crate::fs::debug_assert_not_ui_thread("project_notes::take_out", note);
    let _writing = WRITING.lock();
    let dir = own_dir(root, "scoase", note);
    std::fs::create_dir_all(&dir)?;
    std::fs::rename(note, free_copy(&dir)?)
}

/// VFM a mutat sau a redenumit aceste fișiere sau foldere (calea veche, calea nouă): linkurile
/// spre ele, sau spre ceva din ele, le urmează. Întoarce câte notițe au fost schimbate.
pub fn follow_moves(vault: &Vault, moved: &[(PathBuf, PathBuf)]) -> usize {
    let mut followed = 0;
    for note in &vault.notes {
        let now = moved.iter().find_map(|(from, to)| {
            if crate::path::same(&note.file, from) {
                return Some(to.clone());
            }
            inside(from, &note.file).map(|rest| to.join(rest))
        });
        // Doar dacă fișierul chiar e acolo: o mutare oprită la jumătate lasă linkul cum era.
        let Some(now) = now.filter(|now| now.is_file()) else {
            continue;
        };
        match relink(vault, note, &now) {
            Ok(()) => followed += 1,
            Err(e) => log::warn!("project notes: a link didn't follow a moved file: {e}"),
        }
    }
    followed
}

/// De ce e propus un fișier în locul unuia dispărut.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Likeness {
    /// Același nume și aceeași mărime.
    NameAndSize,
    /// Același nume, altă mărime: probabil a fost modificat de atunci.
    Name,
    /// Aceeași mărime și același tip, alt nume: probabil a fost redenumit.
    Size,
}

/// Caută unde a ajuns un fișier dispărut: întâi în folderul în care era (sau în cel mai apropiat
/// care mai există), apoi într-un folder mai sus. Cele mai probabile primele.
pub fn find_moved(note: &FileNote, cancel: &AtomicBool) -> Vec<(PathBuf, Likeness)> {
    crate::fs::debug_assert_not_ui_thread("project_notes::find_moved", &note.file);
    let name = note.name().to_lowercase();
    let ext = extension(&note.file);
    let Some(near) = note.file.ancestors().skip(1).find(|a| a.is_dir()) else {
        return Vec::new();
    };
    let started = Instant::now();
    let mut found: Vec<(PathBuf, Likeness)> = Vec::new();
    let mut items = 0;
    let mut waiting: VecDeque<PathBuf> = [Some(near), near.parent()]
        .into_iter()
        .flatten()
        .map(Path::to_path_buf)
        .collect();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    while let Some(dir) = waiting.pop_front() {
        let stop = cancel.load(Ordering::Relaxed)
            || items > SEARCH_ITEMS
            || started.elapsed() > SEARCH_TIME;
        if stop {
            break;
        }
        if !seen.insert(dir.clone()) {
            continue;
        }
        let Ok(listing) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in listing.flatten() {
            items += 1;
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                waiting.push_back(entry.path());
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            let path = entry.path();
            let same_name = entry.file_name().to_string_lossy().to_lowercase() == name;
            if !same_name && extension(&path) != ext {
                continue;
            }
            let same_size = note
                .size
                .is_some_and(|size| entry.metadata().is_ok_and(|m| m.len() == size));
            let like = match (same_name, same_size) {
                (true, true) => Likeness::NameAndSize,
                (true, false) => Likeness::Name,
                (false, true) => Likeness::Size,
                (false, false) => continue,
            };
            found.push((path, like));
        }
    }
    // Sortare stabilă: la asemănare egală, cel găsit mai aproape rămâne primul.
    found.sort_by_key(|(_, like)| *like);
    found.truncate(SEARCH_RESULTS);
    found
}

/// Extensia, cu litere mici.
fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Extensiile fișierelor pe care alte fișiere le caută după cale (piese și ansambluri CAD): mutate
/// în vault, ar rupe ansamblurile.
const REFERENCED: &[&str] = &[
    "catpart",
    "catproduct",
    "catdrawing",
    "catprocess",
    "catanalysis",
    "catshape",
    "catalog",
    "catmaterial",
    "cgr",
    "model",
    "session",
    "sldprt",
    "sldasm",
    "slddrw",
    "ipt",
    "iam",
    "idw",
    "prt",
    "asm",
    "drw",
];

/// Extensiile ansamblurilor: la export, piesele lor trebuie trimise și ele la proiect.
const ASSEMBLIES: &[&str] = &["catproduct", "catprocess", "sldasm", "iam", "asm"];

/// Dacă un fișier poate fi mutat în vault fără să rupă altceva.
pub fn can_move(file: &Path) -> bool {
    !REFERENCED.contains(&extension(file).as_str())
}

/// Ce a ieșit dintr-un export.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExportReport {
    /// Folderul făcut.
    pub folder: PathBuf,
    /// Câte fișiere legate au fost copiate.
    pub files: usize,
    /// Fișierele legate care nu s-au găsit sau nu s-au putut copia.
    pub left_out: Vec<String>,
    /// Ansamblurile din export: piesele lor sunt acolo doar dacă au fost trimise și ele.
    pub assemblies: Vec<String>,
    /// Oprit înainte de sfârșit.
    pub cancelled: bool,
}

/// Copiază un proiect într-un folder nou din `dest`: notițele și ce mai e în folderul lui, plus
/// fișierele legate, în [`FILES_DIR`]. În copie, linkurile duc la fișierele copiate, iar locul de
/// unde vin rămâne scris în antet. Originalele nu sunt atinse.
pub fn export(
    vault: &Vault,
    project: usize,
    dest: &Path,
    cancel: &AtomicBool,
) -> io::Result<ExportReport> {
    crate::fs::debug_assert_not_ui_thread("project_notes::export", dest);
    let from = vault
        .projects
        .get(project)
        .ok_or_else(|| other("the project is gone"))?;
    if crate::path::is_within(dest, &from.dir) {
        return Err(other("the export can't go inside the project itself"));
    }
    let names = names_in(dest)?;
    let name = crate::path::unique_name(&from.name, |name| names.contains(name));
    let folder = dest.join(name);
    std::fs::create_dir(&folder)?;
    let mut report = ExportReport {
        folder: folder.clone(),
        ..ExportReport::default()
    };
    copy_tree(&from.dir, &folder, cancel)?;
    let main = inside(&from.dir, &from.note).unwrap_or_default();
    let mut listed = Vec::new();
    for note in vault.of_project(project) {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            break;
        }
        let name = note.name();
        // Un fișier mutat deja în folderul proiectului s-a copiat odată cu el.
        let copied = match inside(&from.dir, &note.file) {
            Some(rel) if folder.join(&rel).is_file() => Ok(rel),
            _ => copy_linked(&note.file, &folder),
        };
        listed.push(format::Listed {
            name: name.clone(),
            copy: copied.as_ref().ok().cloned(),
            comments: note.comments.clone(),
        });
        let rel = match copied {
            Ok(rel) => rel,
            Err(e) => {
                log::info!("project notes: a linked file isn't in the export: {e}");
                report.left_out.push(name);
                continue;
            }
        };
        report.files += 1;
        if ASSEMBLIES.contains(&extension(&note.file).as_str()) {
            report.assemblies.push(name);
        }
        let Some(copy) = inside(&from.dir, &note.note).map(|rel| folder.join(rel)) else {
            continue;
        };
        let text = std::fs::read_to_string(&copy)?;
        let project = format::Project {
            name: &from.name,
            note: &main,
        };
        let text = format::with_target(&text, Target::Inside(&rel), None, &project);
        std::fs::write(&copy, format::with_origin(&text, &note.file))?;
    }
    // Lista fișierelor o desenează pluginul Obsidian; în copie e text, ca s-o vadă oricine.
    let copy = folder.join(&main);
    if copy.is_file() {
        let text = std::fs::read_to_string(&copy)?;
        std::fs::write(&copy, format::with_list(&text, &listed))?;
    }
    report.cancelled |= cancel.load(Ordering::Relaxed);
    Ok(report)
}

/// Copiază un fișier legat în folderul de fișiere al exportului; întoarce calea lui de acolo.
fn copy_linked(file: &Path, folder: &Path) -> io::Result<PathBuf> {
    if !std::fs::metadata(file)?.is_file() {
        return Err(other("not a file"));
    }
    let dir = folder.join(FILES_DIR);
    std::fs::create_dir_all(&dir)?;
    let names = names_in(&dir)?;
    let taken = |name: &str| names.contains(name);
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let name = match file.extension() {
        Some(ext) => crate::path::unique_file_name(&stem, &ext.to_string_lossy(), taken),
        None => crate::path::unique_name(&stem, taken),
    };
    std::fs::copy(file, dir.join(&name))?;
    Ok(Path::new(FILES_DIR).join(name))
}

/// Copiază tot ce e într-un folder, fără linkuri și fără folderele cu punct.
fn copy_tree(from: &Path, to: &Path, cancel: &AtomicBool) -> io::Result<()> {
    let mut waiting = vec![(from.to_path_buf(), to.to_path_buf())];
    while let Some((from, to)) = waiting.pop() {
        for entry in std::fs::read_dir(&from)? {
            if cancel.load(Ordering::Relaxed) {
                return Ok(());
            }
            let entry = entry?;
            let kind = entry.file_type()?;
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            let target = to.join(&name);
            if kind.is_dir() {
                std::fs::create_dir(&target)?;
                waiting.push((entry.path(), target));
            } else if kind.is_file() {
                std::fs::copy(entry.path(), target)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::vault::tests::{read, vault_with};
    use super::*;

    /// Un vault cu proiectul „P” și un folder de lucru cu un fișier.
    fn setup() -> (tempfile::TempDir, tempfile::TempDir, PathBuf) {
        let vault = vault_with(&["P", "Q"]);
        let work = tempfile::tempdir().expect("folder temporar");
        let file = work.path().join("Suport.CATPart");
        std::fs::write(&file, "piesa").expect("scris");
        (vault, work, file)
    }

    fn sent(root: &Path, file: &Path, comment: &str) -> Vault {
        let report = send(&read(root), 0, &[file.to_path_buf()], comment);
        assert!(report.failed.is_empty(), "{report:?}");
        read(root)
    }

    #[test]
    fn sending_makes_one_note_per_project_and_file() {
        let (dir, _work, file) = setup();
        let root = dir.path();
        let files = [file.clone()];
        let first = send(&read(root), 0, &files, "raza");
        assert_eq!((first.created, first.already), (1, 0));
        let again = send(&read(root), 0, &files, "grosimea");
        assert_eq!((again.created, again.already), (0, 1));
        let other = send(&read(root), 1, &files, "");
        assert_eq!((other.created, other.already), (1, 0));
        let vault = read(root);
        let notes: Vec<_> = vault.for_file(&file).collect();
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0].comments, ["raza", "grosimea"]);
        assert_eq!(notes[0].size, Some(5));
        assert!(notes[1].comments.is_empty());
        assert_eq!(std::fs::read(&file).expect("e tot acolo"), b"piesa");
        assert!(root.join("Proiecte/P/Suport.CATPart.md").is_file());
    }

    #[test]
    fn two_files_with_one_name_get_two_notes() {
        let (dir, work, file) = setup();
        let sub = work.path().join("v2");
        std::fs::create_dir(&sub).expect("făcut");
        let second = sub.join("Suport.CATPart");
        std::fs::write(&second, "alta").expect("scris");
        let gone = work.path().join("nu există.pdf");
        let files = [file.clone(), second.clone(), gone.clone()];
        let report = send(&read(dir.path()), 0, &files, "");
        assert_eq!(report.created, 2);
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].0, gone);
        let vault = read(dir.path());
        assert_eq!(vault.for_file(&file).count(), 1);
        assert_eq!(vault.for_file(&second).count(), 1);
    }

    #[test]
    fn editing_keeps_a_copy_of_the_note() {
        let (dir, _work, file) = setup();
        let root = dir.path();
        let vault = sent(root, &file, "unu");
        let note = vault.notes[0].note.clone();
        let before = std::fs::read(&note).expect("citit");
        assert_eq!(
            edit_comment(root, &note, 0, "unu", "unu bun").expect("scris"),
            Edited::Changed
        );
        assert_eq!(read(root).notes[0].comments, ["unu bun"]);
        let copies: Vec<_> = std::fs::read_dir(root.join(".vfm/copii/Proiecte/P/Suport.CATPart"))
            .expect("are copii")
            .flatten()
            .collect();
        assert_eq!(copies.len(), 1);
        assert_eq!(std::fs::read(copies[0].path()).expect("citit"), before);
        // Nimic de schimbat: nici scriere, nici copie.
        add_comment(root, &note, "  ").expect("nimic");
        assert_eq!(
            std::fs::read_dir(copies[0].path().parent().expect("folder"))
                .expect("citit")
                .count(),
            1
        );
    }

    #[test]
    fn only_the_latest_copies_stay() {
        let (dir, _work, file) = setup();
        let root = dir.path();
        let note = sent(root, &file, "").notes[0].note.clone();
        for n in 0..COPIES + 5 {
            add_comment(root, &note, &format!("c{n}")).expect("scris");
        }
        let count = std::fs::read_dir(root.join(".vfm/copii/Proiecte/P/Suport.CATPart"))
            .expect("are copii")
            .count();
        assert_eq!(count, COPIES);
        assert_eq!(read(root).notes[0].comments.len(), COPIES + 5);
    }

    #[test]
    fn a_comment_changed_in_obsidian_meanwhile_isnt_lost() {
        let (dir, _work, file) = setup();
        let root = dir.path();
        let note = sent(root, &file, "unu").notes[0].note.clone();
        let text = std::fs::read_to_string(&note).expect("citit");
        std::fs::write(&note, text.replace("- unu", "- unu din Obsidian")).expect("scris");
        assert_eq!(
            edit_comment(root, &note, 0, "unu", "unu din VFM").expect("scris"),
            Edited::KeptBoth
        );
        assert_eq!(
            read(root).notes[0].comments,
            ["unu din Obsidian", "unu din VFM"]
        );
    }

    #[test]
    fn a_note_that_changes_while_it_is_written_is_read_again() {
        let (dir, _work, file) = setup();
        let root = dir.path();
        let note = sent(root, &file, "unu").notes[0].note.clone();
        let mut first = true;
        change_note(root, &note, |text| {
            if std::mem::take(&mut first) {
                // Obsidian salvează chiar acum.
                std::fs::write(&note, format!("{text}scris în Obsidian\n")).expect("scris");
            }
            Some(format::with_comment(text, "doi"))
        })
        .expect("scris");
        let vault = read(root);
        assert_eq!(vault.notes[0].comments, ["unu", "doi"]);
        assert_eq!(vault.notes[0].more, "scris în Obsidian");
    }

    #[test]
    fn a_note_that_isnt_text_isnt_touched() {
        let (dir, _work, _file) = setup();
        let note = dir.path().join("Proiecte/P/x.md");
        std::fs::write(&note, [0xff, 0xfe, 0x00]).expect("scris");
        assert!(add_comment(dir.path(), &note, "ceva").is_err());
        assert_eq!(std::fs::read(&note).expect("citit"), [0xff, 0xfe, 0x00]);
    }

    #[test]
    fn links_follow_files_and_folders_vfm_moves() {
        let (dir, work, file) = setup();
        let root = dir.path();
        let vault = sent(root, &file, "unu");
        // Un folder redenumit, cu fișierul în el.
        let old = work.path().to_path_buf();
        let new = old.with_file_name(format!(
            "{}-nou",
            old.file_name().expect("nume").to_string_lossy()
        ));
        std::fs::rename(&old, &new).expect("redenumit");
        assert_eq!(follow_moves(&vault, &[(old, new.clone())]), 1);
        let vault = read(root);
        let now = new.join("Suport.CATPart");
        assert_eq!(vault.notes[0].file, now);
        // Mutat în vault: calea devine relativă, deci vault-ul se poate muta cu tot cu el.
        let inside = root.join("Proiecte/P").join(FILES_DIR);
        std::fs::create_dir(&inside).expect("făcut");
        std::fs::rename(&now, inside.join("Suport.CATPart")).expect("mutat");
        follow_moves(&vault, &[(now, inside.join("Suport.CATPart"))]);
        let vault = read(root);
        assert_eq!(vault.notes[0].file, inside.join("Suport.CATPart"));
        assert_eq!(vault.notes[0].comments, ["unu"]);
        let text = std::fs::read_to_string(&vault.notes[0].note).expect("citit");
        assert!(text.contains("cale: 'Proiecte/P/Fisiere/Suport.CATPart'"));
        // O mutare care n-a ajuns nicăieri nu schimbă nimic.
        let nowhere = [(vault.notes[0].file.clone(), work.path().join("nicăieri"))];
        assert_eq!(follow_moves(&vault, &nowhere), 0);
        std::fs::remove_dir_all(&new).expect("curățat");
    }

    #[test]
    fn a_missing_file_can_be_found_marked_or_taken_out() {
        let (dir, temp, _) = setup();
        let root = dir.path();
        // Un folder mai jos: căutarea urcă un folder, iar acela trebuie să fie doar al testului.
        let work = temp.path().join("lucru");
        std::fs::create_dir(&work).expect("făcut");
        let file = work.join("Suport.CATPart");
        std::fs::write(&file, "piesa").expect("scris");
        std::fs::remove_file(temp.path().join("Suport.CATPart")).expect("șters");
        let vault = sent(root, &file, "unu");
        let sub = work.join("arhivă");
        std::fs::create_dir(&sub).expect("făcut");
        let moved = sub.join("Suport.CATPart");
        std::fs::rename(&file, &moved).expect("mutat din afara lui VFM");
        std::fs::write(sub.join("Altul.CATPart"), "12345").expect("aceeași mărime");
        std::fs::write(sub.join("Alt.txt"), "12345").expect("alt tip");
        std::fs::write(work.join("suport.catpart"), "altă mărime").expect("scris");
        let never = AtomicBool::new(false);
        let found = find_moved(&vault.notes[0], &never);
        let like: Vec<Likeness> = found.iter().map(|(_, like)| *like).collect();
        assert_eq!(
            like,
            [Likeness::NameAndSize, Likeness::Name, Likeness::Size]
        );
        assert_eq!(found[0].0, moved);
        assert!(find_moved(&vault.notes[0], &AtomicBool::new(true)).is_empty());

        mark_missing(&vault, &vault.notes[0], "șters intenționat").expect("scris");
        let marked = read(root);
        assert!(marked.notes[0].missing);
        assert_eq!(marked.notes[0].file, file, "se știe unde era");
        relink(&marked, &marked.notes[0], &moved).expect("scris");
        let linked = read(root);
        assert!(!linked.notes[0].missing);
        assert_eq!(linked.notes[0].file, moved);
        assert!(
            relink(&linked, &linked.notes[0], &work.join("nicăieri.CATPart")).is_err(),
            "nu e acolo"
        );

        take_out(root, &linked.notes[0].note).expect("scoasă");
        assert!(!read(root).has_notes());
        assert!(moved.is_file(), "fișierul rămâne");
        assert_eq!(
            std::fs::read_dir(root.join(".vfm/scoase/Proiecte/P/Suport.CATPart"))
                .expect("notița e păstrată")
                .count(),
            1
        );
    }

    #[test]
    fn a_found_file_is_found_for_every_project() {
        let (dir, work, file) = setup();
        let root = dir.path();
        let both = send(&read(root), 0, std::slice::from_ref(&file), "unu");
        assert!(both.failed.is_empty(), "{both:?}");
        let both = send(&read(root), 1, std::slice::from_ref(&file), "doi");
        assert!(both.failed.is_empty(), "{both:?}");
        let vault = read(root);
        // Cât fișierul e la locul lui, se schimbă doar notița cerută.
        let copy = work.path().join("Copie.CATPart");
        std::fs::copy(&file, &copy).expect("copiat");
        reconnect(&vault, &vault.notes[0], &copy).expect("legat");
        let files = |root: &Path| read(root).notes.into_iter().map(|n| n.file);
        assert!(files(root).eq([copy, file.clone()]));
        reconnect(&read(root), &read(root).notes[0], &file).expect("legat la loc");

        let moved = work.path().join("Suport nou.CATPart");
        std::fs::rename(&file, &moved).expect("mutat din afara lui VFM");
        let vault = read(root);
        reconnect(&vault, &vault.notes[1], &moved).expect("legat");
        assert!(files(root).eq([moved.clone(), moved]));
        let comments: Vec<_> = read(root).notes.into_iter().map(|n| n.comments).collect();
        assert_eq!(comments, [["unu"], ["doi"]]);
    }

    #[test]
    fn an_export_has_everything_and_links_to_its_own_copies() {
        let (dir, work, file) = setup();
        let root = dir.path();
        let product = work.path().join("Ansamblu.CATProduct");
        std::fs::write(&product, "ansamblu").expect("scris");
        let gone = work.path().join("dispărut.pdf");
        std::fs::write(&gone, "x").expect("scris");
        let inside_dir = root.join("Proiecte/P").join(FILES_DIR);
        std::fs::create_dir(&inside_dir).expect("făcut");
        // Același nume ca fișierul din afară: copiile nu se calcă.
        let inner = inside_dir.join("Suport.CATPart");
        std::fs::write(&inner, "cel din vault").expect("scris");
        let files = [file.clone(), product, gone.clone(), inner];
        let report = send(&read(root), 0, &files, "notă");
        assert_eq!(report.created, 4, "{report:?}");
        std::fs::remove_file(&gone).expect("șters");
        let main = root.join("Proiecte/P/P.md");
        let mut project = std::fs::read_to_string(&main).expect("citit");
        project.push_str("```vfm-fisiere\n```\ntextul meu\n");
        std::fs::write(&main, &project).expect("scris");
        let dest = tempfile::tempdir().expect("folder temporar");
        let never = AtomicBool::new(false);
        let report = export(&read(root), 0, dest.path(), &never).expect("exportat");
        assert_eq!(report.folder, dest.path().join("P"));
        assert_eq!(report.files, 3);
        assert_eq!(report.left_out, ["dispărut.pdf"]);
        assert_eq!(report.assemblies, ["Ansamblu.CATProduct"]);
        assert!(!report.cancelled);
        assert!(file.is_file(), "originalul rămâne");
        // Exportul e la rândul lui un vault în care toate linkurile duc undeva în el.
        let copy = scan_export(dest.path());
        let mut contents: Vec<String> = copy
            .notes
            .iter()
            .filter(|n| n.file.is_file())
            .map(|n| {
                assert!(crate::path::is_within(&n.file, dest.path()), "{n:?}");
                std::fs::read_to_string(&n.file).expect("citit")
            })
            .collect();
        contents.sort();
        assert_eq!(contents, ["ansamblu", "cel din vault", "piesa"]);
        let text = std::fs::read_to_string(dest.path().join("P/Suport.CATPart.md")).expect("citit");
        assert!(text.contains("cale_originala:"));
        // Notița proiectului din copie are lista scrisă; cea din vault rămâne cum era.
        let list = std::fs::read_to_string(dest.path().join("P/P.md")).expect("citit");
        for line in [
            "- [Ansamblu.CATProduct](Fisiere/Ansamblu.CATProduct)\n  - notă\n",
            "- dispărut.pdf (nu e în export)\n  - notă\n",
            "textul meu\n",
        ] {
            assert!(list.contains(line), "{list}");
        }
        assert!(!list.contains("vfm-fisiere"));
        assert_eq!(std::fs::read_to_string(&main).expect("citit"), project);
        // Al doilea export nu scrie peste primul.
        let second = export(&read(root), 0, dest.path(), &never).expect("exportat");
        assert_eq!(second.folder, dest.path().join("P (2)"));
        assert!(export(&read(root), 0, &root.join("Proiecte/P"), &never).is_err());
    }

    /// Exportul, deschis ca vault: folderul proiectului e rădăcina linkurilor.
    fn scan_export(dest: &Path) -> Vault {
        let mut vault = read(dest);
        for note in &mut vault.notes {
            if let Some(rel) = inside(dest, &note.file).filter(|_| !note.file.is_file()) {
                note.file = dest.join("P").join(rel);
            }
        }
        vault
    }

    #[test]
    fn cad_files_stay_where_they_are() {
        for name in ["a.CATPart", "b.CATProduct", "c.catdrawing", "d.SLDASM"] {
            assert!(!can_move(Path::new(name)), "{name}");
        }
        for name in ["a.pdf", "b.stp", "c.png", "fără extensie"] {
            assert!(can_move(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn note_names_work_as_obsidian_links() {
        assert_eq!(note_stem("Suport [v2] #3.pdf"), "Suport -v2- -3.pdf");
        assert_eq!(note_stem(".gitignore"), "gitignore");
        assert_eq!(note_stem("..."), "fisier");
    }
}
