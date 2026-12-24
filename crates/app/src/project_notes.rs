//! Notițele din vault, pentru toate ferestrele (VCC fork, D-007).
//!
//! [`NotesStore`] ține vault-ul citit ultima dată și îl recitește când se schimbă ceva: din VFM, din
//! Obsidian (îl urmărește pe disc) sau când fereastra VFM revine în față. Cititul și scrisul se
//! fac pe fire de fundal, prin `arke_core::project_notes`; aici e doar starea pe care o desenează
//! ferestrele: panoul de previzualizare (`project_panel.rs`), lista de fișiere (semnul de lângă
//! nume) și fereastra „Trimite la proiect” (`project_send.rs`).

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use arke_core::fs::{Fs, WatchEvent};
use arke_core::project_notes::vault::link_state;
use arke_core::project_notes::{Cache, LinkState, Vault, actions, vault};
use gpui::{App, AppContext as _, Context, Entity, Global, SharedString, Subscription, Task};
use parking_lot::Mutex;

use crate::settings::SettingsStore;

/// Cât se așteaptă după o schimbare din vault înainte de recitire: Obsidian salvează des, iar un
/// fișier se scrie în câțiva pași.
const SETTLE: Duration = Duration::from_millis(300);

/// Vault-ul ales și ce e în el.
pub(crate) struct NotesStore {
    /// Prin el e urmărit vault-ul; `None` în teste.
    fs: Option<Arc<dyn Fs>>,
    /// Folderul ales în setări.
    root: Option<PathBuf>,
    vault: Arc<Vault>,
    /// Fișierele legate care nu s-au găsit la ultima verificare ([`arke_core::path::key`]).
    lost: HashMap<String, LinkState>,
    /// Folderele în care stă măcar un fișier cu notițe: lista altui folder nu are ce întreba.
    folders: HashSet<String>,
    /// De ce nu s-a putut citi vault-ul.
    trouble: Option<SharedString>,
    /// A fost citit măcar o dată de când a fost ales.
    read: bool,
    cache: Arc<Mutex<Cache>>,
    /// Citirea în curs; `again`: s-a mai schimbat ceva între timp.
    reading: Option<Task<()>>,
    again: bool,
    checking: Option<Task<()>>,
    watching: Option<Task<()>>,
    /// Proiectele la care s-a trimis ultima dată, bifate din nou data viitoare.
    pub(crate) last_sent: Vec<PathBuf>,
    _settings: Subscription,
}

struct GlobalNotes(Entity<NotesStore>);

impl Global for GlobalNotes {}

impl NotesStore {
    /// Pornește cu vault-ul din setări și îi urmează schimbarea.
    pub(crate) fn init(fs: Option<Arc<dyn Fs>>, cx: &mut App) -> Entity<Self> {
        let settings = SettingsStore::global(cx);
        let store = cx.new(|cx| Self {
            fs,
            root: None,
            vault: Arc::default(),
            lost: HashMap::new(),
            folders: HashSet::new(),
            trouble: None,
            read: false,
            cache: Arc::default(),
            reading: None,
            again: false,
            checking: None,
            watching: None,
            last_sent: Vec::new(),
            _settings: cx.observe(&settings, |this: &mut Self, settings, cx| {
                let root = settings.read(cx).settings.notes_vault.clone();
                this.set_root(root, cx);
            }),
        });
        cx.set_global(GlobalNotes(store.clone()));
        let root = settings.read(cx).settings.notes_vault.clone();
        store.update(cx, |store, cx| store.set_root(root, cx));
        store
    }

    /// Cel al aplicației; fără urmărirea discului dacă nu l-a pornit nimeni (teste).
    pub(crate) fn global(cx: &mut App) -> Entity<Self> {
        match cx.try_global::<GlobalNotes>() {
            Some(notes) => notes.0.clone(),
            None => Self::init(None, cx),
        }
    }

    /// Cel al aplicației, dacă există, doar de citit.
    pub(crate) fn global_ref(cx: &App) -> Option<&Self> {
        cx.try_global::<GlobalNotes>().map(|notes| notes.0.read(cx))
    }

    /// Vault-ul ales.
    pub(crate) fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    /// Ce era în vault la ultima citire.
    pub(crate) fn vault(&self) -> &Arc<Vault> {
        &self.vault
    }

    /// De ce nu s-a putut citi vault-ul, dacă nu s-a putut.
    pub(crate) fn trouble(&self) -> Option<&SharedString> {
        self.trouble.as_ref()
    }

    /// Vault-ul ales a fost citit.
    pub(crate) const fn is_read(&self) -> bool {
        self.read
    }

    /// Starea unui link, după ultima verificare: găsit, până nu se știe altceva.
    pub(crate) fn link(&self, file: &Path) -> LinkState {
        self.lost
            .get(&arke_core::path::key(file))
            .copied()
            .unwrap_or(LinkState::Found)
    }

    /// Dacă în `dir` e vreun fișier cu notițe.
    pub(crate) fn marks_in(&self, dir: &Path) -> bool {
        !self.folders.is_empty() && self.folders.contains(&arke_core::path::key(dir))
    }

    /// Dacă vreun fișier are notițe.
    pub(crate) fn marks_any(&self) -> bool {
        !self.folders.is_empty()
    }

    /// Ce spune semnul din lista de fișiere: proiectele și primul rând din notițe. `None` pentru
    /// un fișier fără notițe.
    pub(crate) fn mark(&self, file: &Path) -> Option<SharedString> {
        let lines: Vec<String> = self
            .vault
            .for_file(file)
            .filter_map(|note| {
                let project = &self.vault.project_of(note)?.name;
                Some(note.first_line().map_or_else(
                    || project.clone(),
                    |line| format!("{project}: {}", shortened(line)),
                ))
            })
            .collect();
        (!lines.is_empty()).then(|| lines.join("\n").into())
    }

    /// Alt vault (sau niciunul): cel vechi e uitat, cel nou e citit și urmărit.
    fn set_root(&mut self, root: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.root == root {
            return;
        }
        self.root = root;
        self.vault = Arc::default();
        self.lost.clear();
        self.folders.clear();
        self.trouble = None;
        self.read = false;
        self.cache = Arc::default();
        self.reading = None;
        self.again = false;
        self.checking = None;
        self.watching = None;
        self.watch(cx);
        self.refresh(cx);
        cx.notify();
    }

    /// Recitește vault-ul. În timpul unei citiri, încă una după ea.
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        if self.reading.is_some() {
            self.again = true;
            return;
        }
        let cache = Arc::clone(&self.cache);
        let read = cx
            .background_executor()
            .spawn(async move { vault::scan(&root, &mut cache.lock()) });
        self.reading = Some(cx.spawn(async move |this, cx| {
            let read = read.await;
            // Vault-ul închis între timp (fereastra a plecat): nimic de arătat.
            let _ = this.update(cx, |this, cx| {
                this.reading = None;
                this.show(read, cx);
                if std::mem::take(&mut this.again) {
                    this.refresh(cx);
                }
            });
        }));
    }

    /// Pune în loc ce s-a citit; ferestrele se redesenează doar dacă s-a schimbat ceva.
    fn show(&mut self, read: io::Result<Vault>, cx: &mut Context<Self>) {
        let first = !std::mem::replace(&mut self.read, true);
        let trouble = match read {
            Ok(vault) => {
                let same = vault.projects == self.vault.projects && vault.notes == self.vault.notes;
                if !same || first {
                    self.folders = vault
                        .notes
                        .iter()
                        .filter_map(|n| n.file.parent())
                        .map(arke_core::path::key)
                        .collect();
                    self.vault = Arc::new(vault);
                    cx.notify();
                }
                self.check_links(cx);
                None
            }
            Err(e) => {
                log::warn!("project notes: the vault can't be read: {e}");
                Some(SharedString::from(e.to_string()))
            }
        };
        if self.trouble != trouble || first {
            self.trouble = trouble;
            cx.notify();
        }
    }

    /// Verifică dacă fișierele legate mai sunt la locul lor. Separat de citire: un server care nu
    /// răspunde poate dura, iar notițele se văd între timp.
    fn check_links(&mut self, cx: &mut Context<Self>) {
        let vault = Arc::clone(&self.vault);
        let check = cx
            .background_executor()
            .spawn(async move { lost_links(&vault) });
        self.checking = Some(cx.spawn(async move |this, cx| {
            let lost = check.await;
            let _ = this.update(cx, |this, cx| {
                if this.lost != lost {
                    this.lost = lost;
                    cx.notify();
                }
            });
        }));
    }

    /// Urmărește vault-ul pe disc, ca ce se scrie în Obsidian să apară singur în VFM.
    fn watch(&mut self, cx: &Context<Self>) {
        let (Some(fs), Some(root)) = (self.fs.clone(), self.root.clone()) else {
            return;
        };
        self.watching = Some(cx.spawn(async move |this, cx| {
            let (tx, rx) = flume::bounded::<()>(1);
            let watch = cx
                .background_executor()
                .spawn(async move {
                    let inside = root.clone();
                    fs.watch_tree(
                        &root,
                        Box::new(move |event| {
                            if concerns_notes(&inside, &event) {
                                // Plin: o recitire e deja cerută.
                                let _ = tx.try_send(());
                            }
                        }),
                    )
                })
                .await;
            // Ținut cât ține urmărirea; fără el, rămâne recitirea la revenirea în fereastră.
            let _watch = match watch {
                Ok(watch) => watch,
                Err(e) => {
                    log::warn!("project notes: the vault can't be watched: {e}");
                    return;
                }
            };
            while rx.recv_async().await.is_ok() {
                cx.background_executor().timer(SETTLE).await;
                let _ = rx.try_recv();
                if this.update(cx, Self::refresh).is_err() {
                    return;
                }
            }
        }));
    }

    /// Scrie ceva în vault: `work` primește vault-ul citit chiar atunci. La sfârșit, ce s-a scris se
    /// vede în ferestre.
    pub(crate) fn write<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Vault) -> io::Result<T> + Send + 'static,
        cx: &Context<Self>,
    ) -> Task<io::Result<T>> {
        let Some(root) = self.root.clone() else {
            return Task::ready(Err(io::Error::other("no vault")));
        };
        let cache = Arc::clone(&self.cache);
        let done = cx.background_executor().spawn(async move {
            let vault = vault::scan(&root, &mut cache.lock())?;
            work(&vault)
        });
        cx.spawn(async move |this, cx| {
            let done = done.await;
            let _ = this.update(cx, Self::refresh);
            done
        })
    }

    /// VFM a mutat sau a redenumit aceste fișiere (calea veche, calea nouă): linkurile le urmează.
    pub(crate) fn follow_moves(moved: Vec<(PathBuf, PathBuf)>, cx: &mut App) {
        let Some(store) = cx.try_global::<GlobalNotes>().map(|notes| notes.0.clone()) else {
            return;
        };
        store.update(cx, |store, cx| {
            if moved.is_empty() || store.root.is_none() {
                return;
            }
            let followed = store.write(move |vault| Ok(actions::follow_moves(vault, &moved)), cx);
            cx.spawn(async move |_, _| {
                if let Err(e) = followed.await {
                    log::warn!("project notes: links didn't follow a move: {e}");
                }
            })
            .detach();
        });
    }
}

/// Un rând lung din notiță, scurtat pentru indiciul de lângă fișier.
fn shortened(line: &str) -> String {
    const MOST: usize = 120;
    let mut chars = line.trim().chars();
    let start: String = chars.by_ref().take(MOST).collect();
    if chars.next().is_some() {
        format!("{start}…")
    } else {
        start
    }
}

/// Fișierele legate care nu sunt la locul lor. Un disc sau un server care nu răspunde e întrebat o
/// singură dată, nu pentru fiecare fișier de pe el.
fn lost_links(vault: &Vault) -> HashMap<String, LinkState> {
    let mut silent: HashSet<PathBuf> = HashSet::new();
    let mut lost = HashMap::new();
    for note in &vault.notes {
        let key = arke_core::path::key(&note.file);
        if lost.contains_key(&key) {
            continue;
        }
        let root: PathBuf = note.file.components().take(2).collect();
        let state = if silent.contains(&root) {
            LinkState::Unreachable
        } else {
            link_state(&note.file)
        };
        if state == LinkState::Unreachable {
            silent.insert(root);
        }
        if state != LinkState::Found {
            lost.insert(key, state);
        }
    }
    lost
}

/// Dacă o schimbare din vault privește notițele: nu ce scrie Obsidian în `.obsidian` (la fiecare
/// clic) sau VFM în `.vfm`.
fn concerns_notes(root: &Path, event: &WatchEvent) -> bool {
    let WatchEvent::Changed(paths) = event else {
        return true;
    };
    paths.iter().any(|path| {
        let below = path.strip_prefix(root).unwrap_or(path);
        !below
            .components()
            .any(|part| part.as_os_str().to_string_lossy().starts_with('.'))
    })
}

/// Fișierul în care Obsidian își ține lista de vault-uri.
fn obsidian_list() -> Option<PathBuf> {
    Some(
        crate::paths::roaming_root()?
            .join("obsidian")
            .join("obsidian.json"),
    )
}

/// Vault-urile pe care le știe Obsidian pe calculatorul acesta. Pe un fir de fundal.
pub(crate) fn known_vaults() -> Vec<PathBuf> {
    obsidian_list().map_or_else(Vec::new, |list| vault::known_vaults(&list))
}

/// Deschide o notiță în Obsidian.
pub(crate) fn open_in_obsidian(note: &Path, cx: &mut App) {
    use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
    let path = note.to_string_lossy();
    let url = format!(
        "obsidian://open?path={}",
        utf8_percent_encode(&path, NON_ALPHANUMERIC)
    );
    crate::workspace::update_page::open_url(&url, cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changes_of_notes_count() {
        let root = Path::new("/vault");
        let changed = |path: &str| WatchEvent::Changed(vec![PathBuf::from(path)]);
        assert!(concerns_notes(root, &changed("/vault/Proiecte/P/a.md")));
        assert!(!concerns_notes(
            root,
            &changed("/vault/.obsidian/workspace.json")
        ));
        assert!(!concerns_notes(root, &changed("/vault/.vfm/copii/a.md")));
        assert!(concerns_notes(root, &WatchEvent::Rescan));
        // Un vault care stă el însuși sub un folder cu punct.
        let hidden = Path::new("/home/me/.notes");
        assert!(concerns_notes(hidden, &changed("/home/me/.notes/a.md")));
    }

    #[test]
    fn long_lines_are_shortened() {
        assert_eq!(shortened(" scurt "), "scurt");
        let long = "ă".repeat(300);
        assert_eq!(shortened(&long).chars().count(), 121);
    }
}
