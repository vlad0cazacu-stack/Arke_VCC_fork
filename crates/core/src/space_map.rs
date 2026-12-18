//! Harta spațiului pe disc (VCC fork): tot ce e sub un folder, ca un arbore cu mărimi.
//!
//! Pagina „Disk space” (stil WinDirStat) are nevoie de fiecare fișier, nu doar de totaluri: îl
//! desenează ca un dreptunghi cu aria proporțională cu mărimea lui. Modulul acesta:
//!
//! 1. **Scanează** folderul pe un fir de fundal ([`scan`]): listează fiecare folder prin `Fs`
//!    (aceeași cale ca restul lui Arke), adaugă fișierele și subfolderele în arbore și publică
//!    progresul ([`Progress`]) ca pagina să-l arate în timp ce lucrează. Se poate opri oricând
//!    ([`AtomicBool`] `cancel`). Linkurile și junction-urile nu sunt urmate (fără dubluri, fără
//!    bucle), ca la calculul obișnuit al mărimilor.
//! 2. **Ține arborele compact** ([`SpaceTree`]): toate nodurile într-un singur vector, legate prin
//!    indici, nu prin pointeri. Un folder știe ce conține, iar fiecare nod își știe părintele,
//!    deci drumul până la rădăcină.
//! 3. **Răspunde** la întrebările paginii: statistici pe extensii ([`SpaceTree::extensions`]),
//!    cele mai mari fișiere ([`SpaceTree::largest_files`]), calea unui nod ([`SpaceTree::path`]) și
//!    scoaterea unui nod după ce a fost mutat în Recycle Bin ([`SpaceTree::remove`]).
//!
//! Culorile din hartă vin din grupa fiecărei extensii ([`Group`]): categoriile pe care Arke le
//! folosește deja în fereastra Properties, plus una pentru fișierele CAD.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::dirsize::Category;
use crate::entry::EntryKind;
use crate::fs::Fs;

/// Indicele unui nod în [`SpaceTree`].
pub type NodeId = u32;

/// Fără părinte: rădăcina.
pub const NO_PARENT: NodeId = NodeId::MAX;

/// Un fișier sau un folder din hartă.
#[derive(Clone, Debug)]
pub struct Node {
    /// Numele, așa cum e listat (pentru rădăcină: calea întreagă).
    pub name: Box<str>,
    /// Mărimea în octeți; la un folder, suma a tot ce e sub el.
    pub bytes: u64,
    /// Folderul în care e; [`NO_PARENT`] pentru rădăcină.
    pub parent: NodeId,
    /// Fișier sau folder.
    pub kind: NodeKind,
}

/// Ce fel de nod e.
#[derive(Clone, Debug)]
pub enum NodeKind {
    /// Un fișier, cu extensia lui (litere mici, fără punct; goală dacă nu are).
    File {
        /// Extensia, pentru culoare și statistici.
        ext: Box<str>,
    },
    /// Un folder.
    Dir {
        /// Ce conține, cel mai mare primul (ordinea în care îl desenează harta).
        children: Vec<NodeId>,
        /// Ceva din el n-a putut fi citit: mărimea e mai mică decât în realitate.
        partial: bool,
    },
}

impl Node {
    /// Dacă e un folder.
    pub const fn is_dir(&self) -> bool {
        matches!(self.kind, NodeKind::Dir { .. })
    }

    /// Extensia, la un fișier.
    pub fn ext(&self) -> Option<&str> {
        match &self.kind {
            NodeKind::File { ext } => Some(ext),
            NodeKind::Dir { .. } => None,
        }
    }

    /// Ce conține, la un folder (gol la un fișier).
    pub fn children(&self) -> &[NodeId] {
        match &self.kind {
            NodeKind::Dir { children, .. } => children,
            NodeKind::File { .. } => &[],
        }
    }
}

/// Grupa de culoare a unui fișier: categoriile din Properties, plus CAD.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Group {
    /// Fișiere CAD: CATIA, STEP, IGES, STL, Parasolid, SolidWorks, Inventor, AutoCAD...
    Cad,
    /// Cod sursă, proiecte și ce rezultă din build.
    Code,
    /// Video.
    Video,
    /// Imagini.
    Images,
    /// Documente, foi de calcul, prezentări, text.
    Documents,
    /// Audio.
    Audio,
    /// Arhive și imagini de disc.
    Archives,
    /// Restul.
    Other,
}

impl Group {
    /// Toate grupele, în ordinea în care le arată legenda.
    pub const ALL: [Self; 8] = [
        Self::Cad,
        Self::Code,
        Self::Video,
        Self::Images,
        Self::Documents,
        Self::Audio,
        Self::Archives,
        Self::Other,
    ];

    /// Grupa unei extensii (litere mici, fără punct).
    pub fn of_extension(ext: &str) -> Self {
        if CAD_EXTENSIONS.contains(&ext) {
            return Self::Cad;
        }
        match Category::of_extension(ext) {
            Category::Code => Self::Code,
            Category::Video => Self::Video,
            Category::Images => Self::Images,
            Category::Documents => Self::Documents,
            Category::Audio => Self::Audio,
            Category::Archives => Self::Archives,
            Category::Other => Self::Other,
        }
    }
}

/// Extensiile fișierelor CAD (grupa [`Group::Cad`]).
pub const CAD_EXTENSIONS: &[&str] = &[
    // CATIA V5
    "catpart",
    "catproduct",
    "catdrawing",
    "cgr",
    "catanalysis",
    "catprocess",
    "catmaterial",
    // formate neutre
    "stp",
    "step",
    "igs",
    "iges",
    "stl",
    "jt",
    "3dxml",
    "x_t",
    "x_b",
    "sat",
    "sab",
    "3mf",
    // SolidWorks, Inventor, Creo/NX, Fusion, FreeCAD
    "sldprt",
    "sldasm",
    "slddrw",
    "ipt",
    "iam",
    "idw",
    "prt",
    "asm",
    "drw",
    "f3d",
    "fcstd",
    // AutoCAD
    "dwg",
    "dxf",
];

/// Progresul unei scanări, citit de pagină cât timp scanarea merge.
#[derive(Debug, Default)]
pub struct Progress {
    /// Fișiere găsite până acum.
    pub files: AtomicU64,
    /// Foldere listate până acum.
    pub folders: AtomicU64,
    /// Octeți găsiți până acum.
    pub bytes: AtomicU64,
}

/// Tot ce e sub un folder, ca arbore.
#[derive(Clone, Debug)]
pub struct SpaceTree {
    /// Calea folderului scanat.
    pub root_path: PathBuf,
    /// Nodurile; rădăcina e primul. Un nod apare mereu după părintele lui.
    pub nodes: Vec<Node>,
    /// Câte fișiere conține (fără cele scoase cu [`SpaceTree::remove`]).
    pub files: u64,
    /// Câte foldere conține, fără rădăcină.
    pub folders: u64,
    /// Câte foldere n-au putut fi citite (fără drept de acces): mărimea lor nu e numărată.
    pub unreadable: u64,
}

/// Rădăcina oricărui arbore.
pub const ROOT: NodeId = 0;

/// Scanează tot ce e sub `root`. Fir de fundal. `None` dacă a fost oprită (`cancel`) sau dacă
/// `root` nu se poate lista deloc.
pub fn scan(
    fs: &dyn Fs,
    root: &Path,
    cancel: &AtomicBool,
    progress: &Progress,
) -> Option<SpaceTree> {
    let mut nodes = vec![Node {
        name: root.to_string_lossy().into(),
        bytes: 0,
        parent: NO_PARENT,
        kind: NodeKind::Dir {
            children: Vec::new(),
            partial: false,
        },
    }];
    let (mut files, mut folders, mut unreadable) = (0u64, 0u64, 0u64);
    // Folderele de listat: (calea, nodul lor). O stivă, nu recursivitate: arborii foarte adânci
    // nu pot umple stiva firului.
    let mut todo: Vec<(PathBuf, NodeId)> = vec![(root.to_path_buf(), ROOT)];
    let mut first = true;
    while let Some((dir, id)) = todo.pop() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let entries = match fs.read_dir(&dir) {
            Ok(entries) => entries,
            Err(_) if first => return None,
            Err(_) => {
                // Un folder fără acces: rămâne gol, iar cel de deasupra e marcat incomplet.
                unreadable += 1;
                if let Some(parent) = nodes.get(id as usize).map(|n| n.parent)
                    && parent != NO_PARENT
                {
                    set_partial(&mut nodes, parent);
                }
                set_partial(&mut nodes, id);
                continue;
            }
        };
        first = false;
        let mut kids = Vec::new();
        for entry in entries {
            let Ok(entry) = entry else {
                set_partial(&mut nodes, id);
                continue;
            };
            let child = nodes.len() as NodeId;
            match entry.kind {
                EntryKind::File => {
                    files += 1;
                    progress.files.fetch_add(1, Ordering::Relaxed);
                    progress.bytes.fetch_add(entry.size, Ordering::Relaxed);
                    nodes.push(Node {
                        name: (*entry.name).into(),
                        bytes: entry.size,
                        parent: id,
                        kind: NodeKind::File {
                            ext: entry.extension().into(),
                        },
                    });
                }
                EntryKind::Dir => {
                    folders += 1;
                    todo.push((dir.join(&*entry.name), child));
                    nodes.push(Node {
                        name: (*entry.name).into(),
                        bytes: 0,
                        parent: id,
                        kind: NodeKind::Dir {
                            children: Vec::new(),
                            partial: false,
                        },
                    });
                }
                // Linkurile nu sunt urmate: n-ar adăuga decât dubluri.
                EntryKind::Link { .. } => continue,
            }
            kids.push(child);
        }
        progress.folders.fetch_add(1, Ordering::Relaxed);
        if let NodeKind::Dir { children, .. } = &mut nodes[id as usize].kind {
            *children = kids;
        }
    }
    let mut tree = SpaceTree {
        root_path: root.to_path_buf(),
        nodes,
        files,
        folders,
        unreadable,
    };
    tree.sum_and_sort();
    Some(tree)
}

/// Marchează folderul `id` ca incomplet.
fn set_partial(nodes: &mut [Node], id: NodeId) {
    if let NodeKind::Dir { partial, .. } = &mut nodes[id as usize].kind {
        *partial = true;
    }
}

impl SpaceTree {
    /// Adună mărimile de jos în sus și sortează conținutul fiecărui folder, cel mai mare primul.
    /// Un nod apare mereu după părintele lui, deci parcurgerea de la coadă la cap adună fiecare
    /// nod în părinte după ce nodul și-a primit tot ce e sub el.
    fn sum_and_sort(&mut self) {
        for i in (1..self.nodes.len()).rev() {
            let (bytes, parent) = (self.nodes[i].bytes, self.nodes[i].parent);
            if parent != NO_PARENT {
                self.nodes[parent as usize].bytes += bytes;
            }
        }
        let sizes: Vec<u64> = self.nodes.iter().map(|n| n.bytes).collect();
        for node in &mut self.nodes {
            if let NodeKind::Dir { children, .. } = &mut node.kind {
                children.sort_by(|a, b| sizes[*b as usize].cmp(&sizes[*a as usize]));
            }
        }
    }

    /// Nodul `id`.
    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id as usize)
    }

    /// Mărimea totală.
    pub fn total(&self) -> u64 {
        self.nodes.first().map_or(0, |n| n.bytes)
    }

    /// Calea completă a nodului `id`.
    pub fn path(&self, id: NodeId) -> PathBuf {
        let mut names = Vec::new();
        let mut at = id;
        while at != ROOT && at != NO_PARENT {
            let Some(node) = self.node(at) else { break };
            names.push(&*node.name);
            at = node.parent;
        }
        let mut path = self.root_path.clone();
        for name in names.iter().rev() {
            path.push(name);
        }
        path
    }

    /// Lanțul de la rădăcină până la `id` (inclusiv amândouă), pentru „breadcrumb”.
    pub fn ancestry(&self, id: NodeId) -> Vec<NodeId> {
        let mut chain = vec![id];
        let mut at = id;
        while let Some(node) = self.node(at) {
            if node.parent == NO_PARENT {
                break;
            }
            at = node.parent;
            chain.push(at);
        }
        chain.reverse();
        chain
    }

    /// Dacă `id` e `ancestor` sau ceva de sub el.
    pub fn is_within(&self, id: NodeId, ancestor: NodeId) -> bool {
        let mut at = id;
        loop {
            if at == ancestor {
                return true;
            }
            match self.node(at) {
                Some(node) if node.parent != NO_PARENT => at = node.parent,
                _ => return false,
            }
        }
    }

    /// Statistici pe extensii sub nodul `under`: octeți și număr de fișiere, cea mai mare primul.
    pub fn extensions(&self, under: NodeId) -> Vec<ExtStat> {
        let mut by_ext: HashMap<&str, (u64, u64)> = HashMap::new();
        self.each_file(under, |node| {
            if let Some(ext) = node.ext() {
                let slot = by_ext.entry(ext).or_default();
                slot.0 += node.bytes;
                slot.1 += 1;
            }
        });
        let mut stats: Vec<ExtStat> = by_ext
            .into_iter()
            .map(|(ext, (bytes, files))| ExtStat {
                ext: ext.into(),
                group: Group::of_extension(ext),
                bytes,
                files,
            })
            .collect();
        stats.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.ext.cmp(&b.ext)));
        stats
    }

    /// Cele mai mari `n` fișiere sub nodul `under`, cel mai mare primul.
    pub fn largest_files(&self, under: NodeId, n: usize) -> Vec<NodeId> {
        let mut all: Vec<NodeId> = Vec::new();
        self.each_file_id(under, |id| all.push(id));
        all.sort_by(|a, b| {
            self.nodes[*b as usize]
                .bytes
                .cmp(&self.nodes[*a as usize].bytes)
        });
        all.truncate(n);
        all
    }

    /// Scoate nodul `id` din arbore (mutat în Recycle Bin sau șters): mărimea lui se scade din
    /// fiecare folder de deasupra, iar nodul nu mai apare în conținutul părintelui. Rădăcina nu
    /// se scoate. Întoarce dacă a scos ceva.
    pub fn remove(&mut self, id: NodeId) -> bool {
        let Some(node) = self.node(id) else {
            return false;
        };
        if id == ROOT || node.parent == NO_PARENT || self.is_gone(id) {
            return false;
        }
        let (bytes, parent) = (node.bytes, node.parent);
        let (mut files, mut folders) = (0u64, 0u64);
        self.each_node(id, |n| {
            if n.is_dir() {
                folders += 1;
            } else {
                files += 1;
            }
        });
        self.files = self.files.saturating_sub(files);
        self.folders = self.folders.saturating_sub(folders);
        if let NodeKind::Dir { children, .. } = &mut self.nodes[parent as usize].kind {
            children.retain(|c| *c != id);
        }
        let mut at = parent;
        while at != NO_PARENT {
            let up = &mut self.nodes[at as usize];
            up.bytes = up.bytes.saturating_sub(bytes);
            at = up.parent;
        }
        // Marcat ca scos: nu mai e legat de nimic, iar o a doua scoatere nu mai scade nimic.
        self.nodes[id as usize].bytes = u64::MAX;
        true
    }

    /// Dacă nodul `id` a fost scos cu [`SpaceTree::remove`].
    pub fn is_removed(&self, id: NodeId) -> bool {
        self.node(id).is_none_or(|n| n.bytes == u64::MAX)
    }

    /// Dacă nodul `id` sau unul dintre folderele de deasupra lui a fost scos: nu mai e pe hartă.
    pub fn is_gone(&self, id: NodeId) -> bool {
        let mut at = id;
        loop {
            let Some(node) = self.node(at) else {
                return true;
            };
            if node.bytes == u64::MAX {
                return true;
            }
            if node.parent == NO_PARENT {
                return false;
            }
            at = node.parent;
        }
    }

    /// Fiecare nod sub `under`, el inclus.
    fn each_node<'a>(&'a self, under: NodeId, mut f: impl FnMut(&'a Node)) {
        let mut stack = vec![under];
        while let Some(id) = stack.pop() {
            let Some(node) = self.node(id) else { continue };
            f(node);
            stack.extend_from_slice(node.children());
        }
    }

    /// Fiecare fișier sub `under`.
    fn each_file<'a>(&'a self, under: NodeId, mut f: impl FnMut(&'a Node)) {
        self.each_node(under, |node| {
            if !node.is_dir() {
                f(node);
            }
        });
    }

    /// Fiecare fișier sub `under`, ca indice.
    fn each_file_id(&self, under: NodeId, mut f: impl FnMut(NodeId)) {
        let mut stack = vec![under];
        while let Some(id) = stack.pop() {
            let Some(node) = self.node(id) else { continue };
            if node.is_dir() {
                stack.extend_from_slice(node.children());
            } else {
                f(id);
            }
        }
    }
}

/// O extensie, cu cât ocupă.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtStat {
    /// Extensia (goală: fișiere fără extensie).
    pub ext: Box<str>,
    /// Grupa ei de culoare.
    pub group: Group,
    /// Octeți.
    pub bytes: u64,
    /// Fișiere.
    pub files: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un arbore făcut de mână: rădăcina cu un folder `a` (două fișiere) și un fișier `c.stp`.
    fn tree() -> SpaceTree {
        let dir = |name: &str, parent| Node {
            name: name.into(),
            bytes: 0,
            parent,
            kind: NodeKind::Dir {
                children: Vec::new(),
                partial: false,
            },
        };
        let file = |name: &str, ext: &str, bytes, parent| Node {
            name: name.into(),
            bytes,
            parent,
            kind: NodeKind::File { ext: ext.into() },
        };
        let mut t = SpaceTree {
            root_path: PathBuf::from("/data"),
            nodes: vec![
                dir("/data", NO_PARENT),
                dir("a", 0),
                file("c.stp", "stp", 500, 0),
                file("x.mp4", "mp4", 1000, 1),
                file("y.txt", "txt", 10, 1),
            ],
            files: 3,
            folders: 1,
            unreadable: 0,
        };
        if let NodeKind::Dir { children, .. } = &mut t.nodes[0].kind {
            *children = vec![2, 1];
        }
        if let NodeKind::Dir { children, .. } = &mut t.nodes[1].kind {
            *children = vec![4, 3];
        }
        t.sum_and_sort();
        t
    }

    #[test]
    fn sizes_add_up_and_children_are_biggest_first() {
        let t = tree();
        assert_eq!(t.total(), 1510);
        assert_eq!(t.nodes[1].bytes, 1010);
        assert_eq!(t.nodes[0].children(), &[1, 2]);
        assert_eq!(t.nodes[1].children(), &[3, 4]);
    }

    #[test]
    fn paths_and_ancestry() {
        let t = tree();
        assert_eq!(t.path(3), PathBuf::from("/data/a/x.mp4"));
        assert_eq!(t.path(ROOT), PathBuf::from("/data"));
        assert_eq!(t.ancestry(3), vec![0, 1, 3]);
        assert!(t.is_within(3, 1));
        assert!(!t.is_within(2, 1));
    }

    #[test]
    fn extension_stats_and_largest_files() {
        let t = tree();
        let ext = t.extensions(ROOT);
        assert_eq!(ext[0].ext.as_ref(), "mp4");
        assert_eq!(ext[0].group, Group::Video);
        assert_eq!(ext[1].group, Group::Cad, "STEP files count as CAD");
        assert_eq!(t.largest_files(ROOT, 2), vec![3, 2]);
        assert_eq!(t.largest_files(1, 5), vec![3, 4]);
    }

    #[test]
    fn removing_subtracts_up_the_chain_once() {
        let mut t = tree();
        assert!(t.remove(3));
        assert_eq!(t.nodes[1].bytes, 10);
        assert_eq!(t.total(), 510);
        assert_eq!(t.files, 2);
        assert!(t.is_removed(3));
        assert!(!t.remove(3), "a second removal changes nothing");
        assert_eq!(t.total(), 510);
        assert!(!t.remove(ROOT));
        assert!(t.remove(1));
        assert_eq!(t.total(), 500);
        assert_eq!(t.folders, 0);
        // Ce era în folderul scos nu se mai poate scoate o dată (nu se scade de două ori).
        assert!(t.is_gone(4));
        assert!(!t.remove(4));
        assert_eq!(t.total(), 500);
    }

    #[test]
    fn cad_and_other_groups() {
        assert_eq!(Group::of_extension("catpart"), Group::Cad);
        assert_eq!(Group::of_extension("dwg"), Group::Cad);
        assert_eq!(Group::of_extension("png"), Group::Images);
        assert_eq!(Group::of_extension("zip"), Group::Archives);
        assert_eq!(Group::of_extension(""), Group::Other);
    }

    #[test]
    fn scans_a_real_folder_without_following_links() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("sub/deeper")).unwrap();
        std::fs::write(dir.path().join("a.bin"), vec![0u8; 300]).unwrap();
        std::fs::write(dir.path().join("sub/b.txt"), vec![0u8; 20]).unwrap();
        std::fs::write(dir.path().join("sub/deeper/c.CATPart"), vec![0u8; 700]).unwrap();
        let fs = crate::RealFs;
        let progress = Progress::default();
        let t = scan(&fs, dir.path(), &AtomicBool::new(false), &progress).unwrap();
        assert_eq!(t.total(), 1020);
        assert_eq!((t.files, t.folders), (3, 2));
        assert_eq!(progress.files.load(Ordering::Relaxed), 3);
        let biggest = t.largest_files(ROOT, 1)[0];
        assert!(t.path(biggest).ends_with("sub/deeper/c.CATPart"));
        assert_eq!(t.node(biggest).and_then(Node::ext), Some("catpart"));
        // Oprită: nimic.
        assert!(scan(&fs, dir.path(), &AtomicBool::new(true), &progress).is_none());
        // Un folder care nu există: nimic.
        assert!(
            scan(
                &fs,
                &dir.path().join("nope"),
                &AtomicBool::new(false),
                &progress
            )
            .is_none()
        );
    }
}
