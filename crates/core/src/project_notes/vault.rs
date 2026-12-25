//! Citirea vault-ului: proiectele, notițele fișierelor și starea linkurilor.
//!
//! Vault-ul e recitit întreg când se schimbă ceva în el. Un vault are cel mult câteva mii de
//! notițe, iar [`Cache`] ține minte ce scria în cele neschimbate (aceeași dată și mărime), deci a
//! doua citire doar listează folderele.

use std::collections::HashMap;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use super::format::{self, Kind};

/// Folderul lui VFM din vault, cu copiile notițelor. Obsidian nu arată folderele cu punct.
pub const OWN_DIR: &str = ".vfm";
/// Folderul din proiect în care ajung fișierele mutate în vault.
pub const FILES_DIR: &str = "Fisiere";
/// Peste atât, un `.md` nu e o notiță scrisă de om: nu e citit.
const MAX_NOTE: u64 = 4 << 20;
/// Limită de siguranță, dacă cineva alege drept vault un disc întreg.
const MAX_ITEMS: usize = 200_000;
/// Cât de adânc sunt căutate notițele în vault.
const MAX_DEPTH: usize = 16;

/// Un proiect din vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    /// Numele: al folderului.
    pub name: String,
    /// Folderul proiectului.
    pub dir: PathBuf,
    /// Notița lui principală.
    pub note: PathBuf,
}

/// Notița unui fișier trimis la un proiect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileNote {
    /// Notița.
    pub note: PathBuf,
    /// Proiectul: locul lui în [`Vault::projects`].
    pub project: usize,
    /// Fișierul spre care duce.
    pub file: PathBuf,
    /// Mărimea lui când a fost legat ultima dată.
    pub size: Option<u64>,
    /// Omul a spus că fișierul nu mai există.
    pub missing: bool,
    /// Comentariile, de sus în jos.
    pub comments: Vec<String>,
    /// Ce mai scrie în notiță, în afara comentariilor.
    pub more: String,
}

impl FileNote {
    /// Numele fișierului.
    pub fn name(&self) -> String {
        crate::path::leaf_name(&self.file).unwrap_or_else(|| self.file.display().to_string())
    }

    /// Primul rând de text din notiță, pentru semnul din lista de fișiere.
    pub fn first_line(&self) -> Option<&str> {
        self.comments
            .first()
            .map(String::as_str)
            .or_else(|| self.more.lines().find(|l| !l.trim().is_empty()))
    }
}

/// Ce s-a găsit la capătul unui link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkState {
    /// Fișierul e acolo.
    Found,
    /// Fișierul nu mai e, deși discul lui e: linkul e rupt.
    Broken,
    /// Discul sau serverul nu răspunde acum: nu se știe.
    Unreachable,
}

/// Un vault, cum era când a fost citit.
#[derive(Clone, Debug, Default)]
pub struct Vault {
    /// Folderul lui.
    pub root: PathBuf,
    /// Proiectele, după nume.
    pub projects: Vec<Project>,
    /// Notițele fișierelor, după numele fișierului.
    pub notes: Vec<FileNote>,
    /// Fișier ([`crate::path::key`]) → notițele lui.
    by_file: HashMap<String, Vec<usize>>,
}

impl Vault {
    /// Notițele unui fișier, câte una pentru fiecare proiect în care e.
    pub fn for_file(&self, file: &Path) -> impl Iterator<Item = &FileNote> {
        self.by_file
            .get(&crate::path::key(file))
            .into_iter()
            .flatten()
            .filter_map(|ix| self.notes.get(*ix))
    }

    /// Dacă vreun fișier are notițe (altfel lista de fișiere nu are ce întreba).
    pub fn has_notes(&self) -> bool {
        !self.notes.is_empty()
    }

    /// Notița de fișier de la calea `note`.
    pub fn note_at(&self, note: &Path) -> Option<&FileNote> {
        self.notes.iter().find(|n| crate::path::same(&n.note, note))
    }

    /// Proiectul al cărui folder sau a cărui notiță principală e `path`.
    pub fn project_at(&self, path: &Path) -> Option<usize> {
        let key = crate::path::key(path);
        self.projects
            .iter()
            .position(|p| crate::path::key(&p.dir) == key || crate::path::key(&p.note) == key)
    }

    /// Notițele fișierelor unui proiect.
    pub fn of_project(&self, project: usize) -> impl Iterator<Item = &FileNote> {
        self.notes.iter().filter(move |n| n.project == project)
    }

    /// Proiectul unei notițe.
    pub fn project_of(&self, note: &FileNote) -> Option<&Project> {
        self.projects.get(note.project)
    }

    /// Calea față de rădăcina vault-ului, dacă `path` e în el.
    pub fn inside(&self, path: &Path) -> Option<PathBuf> {
        inside(&self.root, path)
    }
}

/// Calea lui `path` față de `root`, dacă e în el.
pub(super) fn inside(root: &Path, path: &Path) -> Option<PathBuf> {
    if !crate::path::is_within(path, root) {
        return None;
    }
    let skip = root.components().count();
    let rest: PathBuf = path.components().skip(skip).collect();
    (!rest.as_os_str().is_empty()).then_some(rest)
}

/// Ce s-a citit dintr-o notiță a lui VFM.
#[derive(Debug)]
enum Read {
    Project,
    File {
        path: String,
        size: Option<u64>,
        missing: bool,
        comments: Vec<String>,
        more: String,
    },
}

/// Data și mărimea unui fișier: aceleași, același conținut.
pub(super) type Stamp = (Option<SystemTime>, u64);

/// Ce scria în fiecare notiță la ultima citire. `None`: o notiță obișnuită, a omului.
#[derive(Debug, Default)]
pub struct Cache(HashMap<PathBuf, (Stamp, Option<Arc<Read>>)>);

/// Data și mărimea, din ce spune sistemul de fișiere.
pub(super) fn stamp(meta: &std::fs::Metadata) -> Stamp {
    (meta.modified().ok(), meta.len())
}

/// Citește vault-ul de la `root`. Doar pe fire de fundal.
pub fn scan(root: &Path, cache: &mut Cache) -> io::Result<Vault> {
    crate::fs::debug_assert_not_ui_thread("project_notes::scan", root);
    let mut found: Vec<(PathBuf, Arc<Read>)> = Vec::new();
    let mut seen = Cache::default();
    // Rădăcina trebuie să se poată lista; un subfolder care nu se poate e sărit.
    let mut waiting = vec![(root.to_path_buf(), std::fs::read_dir(root)?, 0)];
    let mut items = 0;
    while let Some((_, listing, depth)) = waiting.pop() {
        for entry in listing.flatten() {
            items += 1;
            if items > MAX_ITEMS {
                log::warn!("project notes: the vault has more than {MAX_ITEMS} items; stopped");
                break;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            // Folderele cu punct (`.obsidian`, `.vfm`, `.trash`) nu au notițe.
            if name.starts_with('.') {
                continue;
            }
            // Fără linkuri: `file_type` nu le urmează.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() && depth < MAX_DEPTH {
                if let Ok(listing) = std::fs::read_dir(&path) {
                    waiting.push((path, listing, depth + 1));
                }
            } else if kind.is_file() && is_note(&name) {
                let read = read_note(&path, &entry, cache, &mut seen);
                if let Some(read) = read {
                    found.push((path, read));
                }
            }
        }
        if items > MAX_ITEMS {
            break;
        }
    }
    *cache = seen;
    Ok(assemble(root, found))
}

/// Dacă un nume e al unei notițe markdown.
fn is_note(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
}

/// Citește o notiță, sau o ia din `cache` dacă nu s-a schimbat.
fn read_note(
    path: &Path,
    entry: &std::fs::DirEntry,
    cache: &Cache,
    seen: &mut Cache,
) -> Option<Arc<Read>> {
    let now = stamp(&entry.metadata().ok()?);
    let read = match cache.0.get(path) {
        Some((then, read)) if *then == now && now.0.is_some() => read.clone(),
        _ if now.1 > MAX_NOTE => None,
        _ => {
            let bytes = std::fs::read(path).ok()?;
            let text = String::from_utf8_lossy(&bytes);
            parse(&text, path).map(Arc::new)
        }
    };
    seen.0.insert(path.to_path_buf(), (now, read.clone()));
    read
}

/// Ce spune o notiță a lui VFM.
fn parse(text: &str, note: &Path) -> Option<Read> {
    match format::kind(text)? {
        Kind::Project => Some(Read::Project),
        Kind::File => {
            let path = format::field(text, format::PATH_KEY)?;
            let name = path
                .rsplit(['/', '\\'])
                .next()
                .filter(|n| !n.is_empty())
                .map_or_else(
                    || {
                        note.file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned()
                    },
                    str::to_owned,
                );
            Some(Read::File {
                size: format::field(text, format::SIZE_KEY).and_then(|s| s.parse().ok()),
                missing: format::field(text, format::STATE_KEY).as_deref() == Some(format::MISSING),
                comments: format::comments(text),
                more: format::more(text, &name),
                path,
            })
        }
    }
}

/// Leagă ce s-a citit: fiecare notiță de fișier de cel mai apropiat folder de proiect de deasupra.
fn assemble(root: &Path, found: Vec<(PathBuf, Arc<Read>)>) -> Vault {
    let mut projects: Vec<Project> = Vec::new();
    for (note, _) in found.iter().filter(|(_, r)| matches!(**r, Read::Project)) {
        let Some(dir) = note.parent().filter(|dir| *dir != root) else {
            continue;
        };
        let name = dir
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        // Două notițe principale în același folder: cea cu numele folderului.
        let named = note
            .file_stem()
            .is_some_and(|s| s.to_string_lossy() == name);
        match projects.iter_mut().find(|p| p.dir == dir) {
            Some(known) if named => known.note.clone_from(note),
            Some(_) => {}
            None => projects.push(Project {
                name,
                dir: dir.to_path_buf(),
                note: note.clone(),
            }),
        }
    }
    projects.sort_by_cached_key(|p| (p.name.to_lowercase(), p.dir.clone()));
    let by_dir: HashMap<&Path, usize> = projects
        .iter()
        .enumerate()
        .map(|(ix, p)| (p.dir.as_path(), ix))
        .collect();
    let mut notes: Vec<FileNote> = found
        .iter()
        .filter_map(|(note, read)| {
            let Read::File {
                path,
                size,
                missing,
                comments,
                more,
            } = &**read
            else {
                return None;
            };
            let project = note.ancestors().skip(1).find_map(|a| by_dir.get(a))?;
            Some(FileNote {
                file: resolve(root, &projects.get(*project)?.dir, path),
                note: note.clone(),
                project: *project,
                size: *size,
                missing: *missing,
                comments: comments.clone(),
                more: more.clone(),
            })
        })
        .collect();
    notes.sort_by_cached_key(|n| (n.name().to_lowercase(), n.note.clone()));
    let mut by_file: HashMap<String, Vec<usize>> = HashMap::new();
    for (ix, note) in notes.iter().enumerate() {
        by_file
            .entry(crate::path::key(&note.file))
            .or_default()
            .push(ix);
    }
    Vault {
        root: root.to_path_buf(),
        projects,
        notes,
        by_file,
    }
}

/// Fișierul la care duce `written`, calea din antet: întreagă, sau față de vault.
fn resolve(root: &Path, project: &Path, written: &str) -> PathBuf {
    let path = Path::new(written);
    if path.is_absolute() || path.has_root() || starts_with_drive(written) {
        return path.to_path_buf();
    }
    // Fără `..`: o notiță nu poate trimite în afara vault-ului printr-o cale relativă.
    let path: PathBuf = written
        .split(['/', '\\'])
        .collect::<PathBuf>()
        .components()
        .filter(|c| matches!(c, Component::Normal(_)))
        .collect();
    let there = root.join(&path);
    if there.exists() {
        return there;
    }
    // Folderul proiectului a fost redenumit în Obsidian: fișierele mutate în el sunt tot acolo.
    path.file_name()
        .map(|name| project.join(FILES_DIR).join(name))
        .filter(|moved| moved.exists())
        .unwrap_or(there)
}

/// `C:\…`: o cale întreagă de Windows, citită poate pe alt sistem.
fn starts_with_drive(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// Dacă fișierul unui link mai e. Poate aștepta după un server: doar pe fire de fundal.
pub fn link_state(file: &Path) -> LinkState {
    crate::fs::debug_assert_not_ui_thread("project_notes::link_state", file);
    match std::fs::symlink_metadata(file) {
        Ok(_) => LinkState::Found,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            // Un disc scos sau o literă de rețea nelegată nu înseamnă că fișierul a dispărut.
            let root: PathBuf = file
                .components()
                .take_while(|c| matches!(c, Component::Prefix(_) | Component::RootDir))
                .collect();
            if root.as_os_str().is_empty() || !root.exists() {
                LinkState::Unreachable
            } else {
                LinkState::Broken
            }
        }
        Err(_) => LinkState::Unreachable,
    }
}

/// Vault-urile pe care le știe Obsidian, din fișierul lui de setări; cel deschis ultima dată
/// primul. Gol dacă Obsidian nu e instalat.
pub fn known_vaults(obsidian_json: &Path) -> Vec<PathBuf> {
    let Ok(text) = std::fs::read(obsidian_json) else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    let mut vaults: Vec<(u64, PathBuf)> = json
        .get("vaults")
        .and_then(serde_json::Value::as_object)
        .into_iter()
        .flat_map(|vaults| vaults.values())
        .filter_map(|vault| {
            let path = PathBuf::from(vault.get("path")?.as_str()?);
            let opened = vault
                .get("ts")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            path.is_dir().then_some((opened, path))
        })
        .collect();
    vaults.sort_by(|a, b| b.cmp(a));
    vaults.into_iter().map(|(_, path)| path).collect()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// Un vault de probă cu proiectele date.
    pub(in crate::project_notes) fn vault_with(projects: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("folder temporar");
        for name in projects {
            let project = dir.path().join("Proiecte").join(name);
            std::fs::create_dir_all(&project).expect("folderul proiectului");
            std::fs::write(
                project.join(format!("{name}.md")),
                format!("---\nvfm: proiect\n---\n\n# {name}\n"),
            )
            .expect("notița proiectului");
        }
        dir
    }

    pub(in crate::project_notes) fn read(root: &Path) -> Vault {
        scan(root, &mut Cache::default()).expect("vault-ul se citește")
    }

    #[test]
    fn projects_are_the_folders_with_a_project_note() {
        let dir = vault_with(&["proiect 2", "Proiect 1"]);
        std::fs::write(dir.path().join("obișnuită.md"), "# nimic\n").expect("scris");
        std::fs::create_dir(dir.path().join("Alt folder")).expect("făcut");
        std::fs::create_dir(dir.path().join(".obsidian")).expect("făcut");
        std::fs::write(
            dir.path().join(".obsidian/ascuns.md"),
            "---\nvfm: proiect\n---\n",
        )
        .expect("scris");
        // În rădăcină, tot vault-ul ar deveni proiect.
        std::fs::write(dir.path().join("sus.md"), "---\nvfm: proiect\n---\n").expect("scris");
        let vault = read(dir.path());
        let names: Vec<&str> = vault.projects.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Proiect 1", "proiect 2"]);
        assert_eq!(
            vault.project_at(&dir.path().join("Proiecte/Proiect 1")),
            Some(0)
        );
        assert!(!vault.has_notes());
    }

    /// Notița pe care o scrie pluginul Obsidian (obsidian/vfm-proiecte/main.js), aceeași ca în testele
    /// lui: dacă o parte își schimbă forma, pică testul celeilalte.
    #[test]
    fn a_project_made_by_the_obsidian_plugin_is_seen() {
        let dir = vault_with(&[]);
        let project = dir.path().join("Proiecte/Proiect 1");
        std::fs::create_dir_all(&project).expect("făcut");
        let note = include_str!("../../../../obsidian/test/proiect-nou.md");
        std::fs::write(project.join("Proiect 1.md"), note).expect("scris");
        let vault = read(dir.path());
        assert_eq!(vault.projects.len(), 1);
        assert_eq!(vault.projects[0].name, "Proiect 1");
    }

    #[test]
    fn a_note_in_a_subfolder_belongs_to_the_project_above() {
        let dir = vault_with(&["P"]);
        let sub = dir.path().join("Proiecte/P/piese");
        std::fs::create_dir(&sub).expect("făcut");
        let text = "---\nvfm: fisier\ncale: '/lucru/a.CATPart'\nmarime: 5\n---\n\nde văzut\n";
        std::fs::write(sub.join("a.CATPart.md"), text).expect("scris");
        // Fără proiect deasupra: nu are unde să apară.
        std::fs::write(dir.path().join("orfan.md"), text).expect("scris");
        let vault = read(dir.path());
        let notes: Vec<_> = vault.for_file(Path::new("/lucru/a.CATPart")).collect();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].size, Some(5));
        assert_eq!(notes[0].more, "de văzut");
        assert_eq!(notes[0].first_line(), Some("de văzut"));
        assert_eq!(
            vault.project_of(notes[0]).map(|p| p.name.as_str()),
            Some("P")
        );
    }

    #[test]
    fn a_changed_note_is_read_again_and_a_deleted_one_goes() {
        let dir = vault_with(&["P"]);
        let note = dir.path().join("Proiecte/P/a.md");
        std::fs::write(&note, "---\nvfm: fisier\ncale: '/a'\n---\nunu\n").expect("scris");
        let mut cache = Cache::default();
        let more = |cache: &mut Cache| {
            let vault = scan(dir.path(), cache).expect("citit");
            vault
                .notes
                .iter()
                .map(|n| n.more.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(more(&mut cache), ["unu"]);
        assert_eq!(more(&mut cache), ["unu"], "din cache");
        std::fs::write(&note, "---\nvfm: fisier\ncale: '/a'\n---\nunu și doi\n").expect("scris");
        assert_eq!(more(&mut cache), ["unu și doi"]);
        std::fs::remove_file(&note).expect("șters");
        assert!(more(&mut cache).is_empty());
        assert_eq!(cache.0.len(), 1, "rămâne doar notița proiectului");
    }

    #[test]
    fn a_relative_path_stays_in_the_vault() {
        let dir = vault_with(&["P"]);
        let project = dir.path().join("Proiecte/P");
        let at = |written| resolve(dir.path(), &project, written);
        assert_eq!(at("x/y.pdf"), dir.path().join("x/y.pdf"));
        assert_eq!(at("../../etc/x"), dir.path().join("etc/x"));
        assert_eq!(at("/lucru/y.pdf"), Path::new("/lucru/y.pdf"));
        assert_eq!(at(r"C:\lucru\y.pdf"), Path::new(r"C:\lucru\y.pdf"));
        // Proiectul a fost redenumit: fișierul mutat în el e găsit.
        std::fs::create_dir(project.join(FILES_DIR)).expect("făcut");
        std::fs::write(project.join(FILES_DIR).join("y.pdf"), "x").expect("scris");
        assert_eq!(
            at("Proiecte/Nume vechi/Fisiere/y.pdf"),
            project.join(FILES_DIR).join("y.pdf")
        );
    }

    #[test]
    fn a_link_is_broken_only_when_its_drive_is_there() {
        let dir = tempfile::tempdir().expect("folder temporar");
        let file = dir.path().join("a.txt");
        assert_eq!(link_state(&file), LinkState::Broken);
        std::fs::write(&file, "x").expect("scris");
        assert_eq!(link_state(&file), LinkState::Found);
        assert_eq!(link_state(Path::new("relativ/x")), LinkState::Unreachable);
    }

    #[test]
    fn obsidian_says_which_vaults_it_has() {
        let dir = tempfile::tempdir().expect("folder temporar");
        for name in ["a", "b"] {
            std::fs::create_dir(dir.path().join(name)).expect("făcut");
        }
        let json = serde_json::json!({"vaults": {
            "1": {"path": dir.path().join("a"), "ts": 5},
            "2": {"path": dir.path().join("b"), "ts": 9, "open": true},
            "3": {"path": dir.path().join("dispărut"), "ts": 99},
        }});
        let file = dir.path().join("obsidian.json");
        std::fs::write(&file, json.to_string()).expect("scris");
        assert_eq!(
            known_vaults(&file),
            [dir.path().join("b"), dir.path().join("a")]
        );
        assert!(known_vaults(&dir.path().join("lipsă.json")).is_empty());
        std::fs::write(&file, "{stricat").expect("scris");
        assert!(known_vaults(&file).is_empty());
    }
}
