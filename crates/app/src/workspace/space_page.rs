//! Pagina „Disk space” (VCC fork): unde se duce spațiul unui folder sau al unui disc, în stilul
//! WinDirStat.
//!
//! Se deschide din meniul de clic dreapta („Disk space”) pe un folder, pe un disc sau pe fundalul
//! unui folder, într-un tab al ei, ca What's new. Ce face:
//!
//! - Scanează folderul pe un fir de fundal (`arke_core::space_map`), cu progres și buton de oprire.
//! - Desenează harta (`arke_core::treemap`): fiecare fișier e un dreptunghi cu aria proporțională
//!   cu mărimea, colorat după tip; folderele sunt ramele din jurul conținutului lor, tot mai
//!   închise cu cât sunt mai adânci.
//! - Mouse-ul peste hartă arată în linia de jos ce e acolo; clic selectează; dublu clic intră un
//!   nivel mai jos, în folderul de sub mouse; „Up” sau Backspace iese un nivel.
//! - În dreapta: ce e selectat (cu Show in folder și Move to Recycle Bin), legenda pe extensii (clic
//!   pe o extensie o evidențiază pe hartă) și cele mai mari fișiere.
//!
//! Ștergerea trece prin fluxul obișnuit al lui Arke (`Explorer::delete_dropped`: Coșul de
//! reciclare, întrebările lui, Undo), după o confirmare în pagină. Dreptunghiul dispare de pe
//! hartă doar după ce pagina vede că fișierul chiar nu mai e pe disc.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use arke_core::format::{format_count, format_size};
use arke_core::space_map::{self, ExtStat, Group, NO_PARENT, NodeId, Progress, ROOT, SpaceTree};
use arke_core::treemap::{self, Rect, Tile};
use gpui::{
    AnyElement, App, BorderStyle, Bounds, ClickEvent, Context, DispatchPhase, Div, Entity,
    EventEmitter, FocusHandle, Focusable, HitboxBehavior, Hsla, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, Stateful, Subscription, Window, canvas, div, point, prelude::*,
    px, size, svg,
};
use rust_i18n::t;

use super::Workspace;
use crate::assets::Icon;
use crate::components::{Button, ButtonVariant, Card};
use crate::theme;

/// Câte extensii arată legenda; restul sunt adunate pe un rând.
const LEGEND_ROWS: usize = 12;
/// Câte fișiere arată lista celor mai mari.
const LARGEST_ROWS: usize = 15;
/// Cât de des se redesenează progresul scanării.
const PROGRESS_TICK: Duration = Duration::from_millis(200);
/// Cât de des se verifică dacă ce a fost trimis la Coș a dispărut de pe disc.
const GONE_TICK: Duration = Duration::from_millis(500);
/// Cât se așteaptă cel mult după Coș (o întrebare lăsată deschisă, un folder foarte mare).
const GONE_WAIT: Duration = Duration::from_mins(30);
/// Marginea dintre un folder și conținutul lui, pe hartă.
const MAP_GAP: f32 = 1.0;
/// Latura minimă a unui dreptunghi desenat; ce e mai mic rămâne în culoarea folderului.
const MAP_MIN_SIDE: f32 = 3.0;

/// Unde a ajuns pagina.
enum State {
    /// Scanează: cât a numărat până acum, cum se oprește și de când.
    Scanning {
        progress: Arc<Progress>,
        cancel: Arc<AtomicBool>,
        started: Instant,
    },
    /// Scanarea a fost oprită cu Stop.
    Stopped,
    /// Folderul nu s-a putut citi deloc.
    Failed,
    /// Gata: arborele cu mărimi.
    Ready(SpaceTree),
}

/// Harta așezată, gata de desenat: dreptunghiurile și culoarea fiecăruia.
#[derive(Default)]
struct Drawn {
    tiles: Vec<Tile>,
    colors: Vec<Hsla>,
}

/// Ce arată panoul din dreapta pentru folderul desenat.
struct Stats {
    extensions: Vec<ExtStat>,
    largest: Vec<NodeId>,
    /// Câte fișiere sunt sub folderul desenat.
    files: u64,
}

pub(crate) struct SpacePage {
    /// Folderul scanat.
    root: PathBuf,
    state: State,
    /// Folderul desenat pe hartă (după dublu clic sau breadcrumb); la început rădăcina.
    zoom: NodeId,
    selected: Option<NodeId>,
    hovered: Option<NodeId>,
    /// Extensia evidențiată din legendă: restul fișierelor sunt estompate.
    highlight: Option<Box<str>>,
    /// Elementul care așteaptă a doua apăsare pe „Move to Recycle Bin”.
    confirm: Option<NodeId>,
    /// Trimise la Coș, cu calea lor, până se vede că au dispărut de pe disc.
    pending: Vec<(NodeId, PathBuf)>,
    /// Mărimea hărții la ultimul desen (lățime, înălțime); zero înainte de primul.
    map_size: (f32, f32),
    /// Harta așezată pentru `map_key`.
    map: Rc<Drawn>,
    /// Pentru ce a fost așezată `map`: zoom, lățime, înălțime, generație, tema întunecată.
    map_key: Option<(NodeId, u32, u32, u64, bool)>,
    /// Crește la fiecare schimbare a arborelui (o ștergere) și a evidențierii.
    generation: u64,
    /// Panoul din dreapta pentru (zoom, generație).
    stats: Option<(NodeId, u64, Rc<Stats>)>,
    focus: FocusHandle,
}

pub(crate) enum SpaceEvent {
    /// Închide pagina.
    Close,
    /// Mută calea în Coșul de reciclare, prin fluxul tabului de sub pagină.
    Recycle(PathBuf),
    /// Deschide folderul care conține calea, cu ea selectată, într-un tab nou.
    Reveal(PathBuf),
}

impl EventEmitter<SpaceEvent> for SpacePage {}

impl Focusable for SpacePage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SpacePage {
    fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            root,
            state: State::Stopped,
            zoom: ROOT,
            selected: None,
            hovered: None,
            highlight: None,
            confirm: None,
            pending: Vec::new(),
            map_size: (0.0, 0.0),
            map: Rc::default(),
            map_key: None,
            generation: 0,
            stats: None,
            focus: cx.focus_handle(),
        };
        page.start_scan(cx);
        page
    }

    /// Arborele, după scanare.
    fn tree(&self) -> Option<&SpaceTree> {
        match &self.state {
            State::Ready(tree) => Some(tree),
            _ => None,
        }
    }

    /// Pornește (sau repornește) scanarea, pe un fir de fundal. Progresul se redesenează de câteva
    /// ori pe secundă; dacă pagina se închide între timp, scanarea se oprește.
    fn start_scan(&mut self, cx: &mut Context<Self>) {
        if let State::Scanning { cancel, .. } = &self.state {
            cancel.store(true, Ordering::Relaxed);
        }
        let progress = Arc::new(Progress::default());
        let cancel = Arc::new(AtomicBool::new(false));
        self.state = State::Scanning {
            progress: Arc::clone(&progress),
            cancel: Arc::clone(&cancel),
            started: Instant::now(),
        };
        self.zoom = ROOT;
        self.selected = None;
        self.hovered = None;
        self.highlight = None;
        self.confirm = None;
        self.pending.clear();
        self.map = Rc::default();
        self.map_key = None;
        self.stats = None;
        self.generation += 1;

        let (tx, rx) = flume::bounded(1);
        let root = self.root.clone();
        let stop = Arc::clone(&cancel);
        crate::explorer::spawn_thread("space-scan", move || {
            let tree = space_map::scan(&arke_core::RealFs, &root, &stop, &progress);
            let _ = tx.send(tree);
        });
        cx.spawn(async move |this, cx| {
            loop {
                match rx.try_recv() {
                    Ok(tree) => {
                        let _ = this.update(cx, |page, cx| page.scanned(&cancel, tree, cx));
                        return;
                    }
                    Err(flume::TryRecvError::Disconnected) => return,
                    Err(flume::TryRecvError::Empty) => {}
                }
                cx.background_executor().timer(PROGRESS_TICK).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    // Pagina s-a închis: scanarea nu mai are cui să-i spună.
                    cancel.store(true, Ordering::Relaxed);
                    return;
                }
            }
        })
        .detach();
        cx.notify();
    }

    /// Rezultatul scanării `which`; unul vechi (după Rescan) e ignorat.
    fn scanned(
        &mut self,
        which: &Arc<AtomicBool>,
        tree: Option<SpaceTree>,
        cx: &mut Context<Self>,
    ) {
        let State::Scanning { cancel, .. } = &self.state else {
            return;
        };
        if !Arc::ptr_eq(cancel, which) {
            return;
        }
        let stopped = cancel.load(Ordering::Relaxed);
        self.state = match tree {
            Some(tree) => State::Ready(tree),
            None if stopped => State::Stopped,
            None => State::Failed,
        };
        self.generation += 1;
        cx.notify();
    }

    /// Oprește scanarea (butonul Stop).
    fn stop_scan(&mut self, cx: &mut Context<Self>) {
        if let State::Scanning { cancel, .. } = &self.state {
            cancel.store(true, Ordering::Relaxed);
        }
        cx.notify();
    }

    /// Așază din nou harta dacă s-a schimbat ceva de la ultima așezare.
    fn ensure_map(&mut self) {
        let (w, h) = self.map_size;
        let Some(tree) = self.tree() else {
            return;
        };
        let key = (
            self.zoom,
            w.to_bits(),
            h.to_bits(),
            self.generation,
            theme::is_dark(),
        );
        if self.map_key == Some(key) || w <= 0.0 || h <= 0.0 {
            return;
        }
        let tiles = treemap::layout(
            tree,
            self.zoom,
            Rect::new(0.0, 0.0, w, h),
            treemap::Options {
                gap: MAP_GAP,
                min_side: MAP_MIN_SIDE,
            },
        );
        let highlight = self.highlight.as_deref();
        let colors = tiles
            .iter()
            .map(|tile| tile_color(tree, tile, highlight))
            .collect();
        self.map = Rc::new(Drawn { tiles, colors });
        self.map_key = Some(key);
    }

    /// Legenda și cele mai mari fișiere pentru folderul desenat.
    fn stats(&mut self) -> Option<Rc<Stats>> {
        if let Some((zoom, generation, stats)) = &self.stats
            && *zoom == self.zoom
            && *generation == self.generation
        {
            return Some(Rc::clone(stats));
        }
        let tree = self.tree()?;
        let extensions = tree.extensions(self.zoom);
        let files = extensions.iter().map(|e| e.files).sum();
        let stats = Rc::new(Stats {
            largest: tree.largest_files(self.zoom, LARGEST_ROWS),
            extensions,
            files,
        });
        self.stats = Some((self.zoom, self.generation, Rc::clone(&stats)));
        Some(stats)
    }

    fn hover(&mut self, id: Option<NodeId>, cx: &mut Context<Self>) {
        if self.hovered != id {
            self.hovered = id;
            cx.notify();
        }
    }

    fn select(&mut self, id: Option<NodeId>, cx: &mut Context<Self>) {
        if self.selected != id {
            self.selected = id;
            self.confirm = None;
            cx.notify();
        }
    }

    /// Desenează folderul `id`.
    fn set_zoom(&mut self, id: NodeId, cx: &mut Context<Self>) {
        let Some(tree) = self.tree() else {
            return;
        };
        if !tree.node(id).is_some_and(space_map::Node::is_dir) || tree.is_gone(id) {
            return;
        }
        let keep = self.selected.filter(|s| tree.is_within(*s, id));
        self.zoom = id;
        self.selected = keep;
        self.hovered = None;
        self.confirm = None;
        cx.notify();
    }

    /// Dublu clic pe `id`: un nivel mai jos, în folderul de sub folderul desenat care îl conține.
    /// Pe un fișier aflat direct în folderul desenat, doar îl selectează.
    fn zoom_toward(&mut self, id: NodeId, cx: &mut Context<Self>) {
        let Some(tree) = self.tree() else {
            return;
        };
        let mut at = id;
        loop {
            let Some(node) = tree.node(at) else {
                return;
            };
            if node.parent == self.zoom {
                break;
            }
            if node.parent == NO_PARENT {
                return;
            }
            at = node.parent;
        }
        if tree.node(at).is_some_and(space_map::Node::is_dir) {
            self.set_zoom(at, cx);
        } else {
            self.select(Some(id), cx);
        }
    }

    /// Un nivel mai sus.
    fn zoom_out(&mut self, cx: &mut Context<Self>) {
        let parent = self
            .tree()
            .and_then(|tree| tree.node(self.zoom))
            .map(|node| node.parent);
        if let Some(parent) = parent
            && parent != NO_PARENT
        {
            self.set_zoom(parent, cx);
        }
    }

    /// Evidențiază extensia `ext` pe hartă, sau stinge evidențierea dacă era deja aleasă.
    fn toggle_highlight(&mut self, ext: &str, cx: &mut Context<Self>) {
        if self.highlight.as_deref() == Some(ext) {
            self.highlight = None;
        } else {
            self.highlight = Some(ext.into());
        }
        // Culorile hărții se refac.
        self.map_key = None;
        cx.notify();
    }

    /// Dacă `id` e trimis deja la Coș (el sau un folder de deasupra lui).
    fn is_pending(&self, id: NodeId) -> bool {
        self.tree().is_some_and(|tree| {
            self.pending
                .iter()
                .any(|(pending, _)| tree.is_within(id, *pending))
        })
    }

    /// Prima apăsare pe „Move to Recycle Bin”: pagina întreabă.
    fn ask_recycle(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.selected
            && id != ROOT
            && !self.is_pending(id)
        {
            self.confirm = Some(id);
            cx.notify();
        }
    }

    /// A doua apăsare: calea pleacă spre Coș prin tabul de sub pagină, iar pagina urmărește când
    /// dispare de pe disc.
    fn recycle(&mut self, id: NodeId, cx: &mut Context<Self>) {
        self.confirm = None;
        let Some(tree) = self.tree() else {
            return;
        };
        if id == ROOT || tree.is_gone(id) || self.is_pending(id) {
            return;
        }
        let path = tree.path(id);
        let first = self.pending.is_empty();
        self.pending.push((id, path.clone()));
        cx.emit(SpaceEvent::Recycle(path));
        if first {
            Self::watch_pending(cx);
        }
        cx.notify();
    }

    /// Verifică din când în când ce a fost trimis la Coș, până nu mai e nimic de urmărit. Discul
    /// e întrebat pe un fir de fundal, ca un disc de rețea lent să nu blocheze fereastra.
    fn watch_pending(cx: &mut Context<Self>) {
        let started = Instant::now();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(GONE_TICK).await;
                let Ok(pending) = this.update(cx, |page, _| page.pending.clone()) else {
                    return;
                };
                if pending.is_empty() {
                    return;
                }
                let gone: Vec<NodeId> = cx
                    .background_executor()
                    .spawn(async move {
                        pending
                            .into_iter()
                            .filter(|(_, path)| {
                                matches!(std::fs::symlink_metadata(path),
                                    Err(err) if err.kind() == std::io::ErrorKind::NotFound)
                            })
                            .map(|(id, _)| id)
                            .collect()
                    })
                    .await;
                let Ok(more) = this.update(cx, |page, cx| page.forget_gone(&gone, cx)) else {
                    return;
                };
                if !more {
                    return;
                }
                if started.elapsed() > GONE_WAIT {
                    let _ = this.update(cx, |page, cx| {
                        page.pending.clear();
                        cx.notify();
                    });
                    return;
                }
            }
        })
        .detach();
    }

    /// Scoate de pe hartă ce s-a văzut că nu mai e pe disc (`gone`). Întoarce dacă mai e ceva de
    /// urmărit.
    fn forget_gone(&mut self, gone: &[NodeId], cx: &mut Context<Self>) -> bool {
        if gone.is_empty() {
            return !self.pending.is_empty();
        }
        self.pending.retain(|(id, _)| !gone.contains(id));
        if let State::Ready(tree) = &mut self.state {
            for &id in gone {
                tree.remove(id);
            }
            if self.selected.is_some_and(|s| tree.is_gone(s)) {
                self.selected = None;
            }
            if tree.is_gone(self.zoom) {
                // Folderul desenat a plecat: rămâne cel mai apropiat de deasupra care mai e.
                let mut at = self.zoom;
                while tree.is_gone(at) {
                    match tree.node(at) {
                        Some(node) if node.parent != NO_PARENT => at = node.parent,
                        _ => {
                            at = ROOT;
                            break;
                        }
                    }
                }
                self.zoom = at;
            }
        }
        self.hovered = None;
        self.generation += 1;
        cx.notify();
        !self.pending.is_empty()
    }

    fn reveal(&mut self, id: NodeId, cx: &mut Context<Self>) {
        if let Some(tree) = self.tree()
            && !tree.is_gone(id)
        {
            cx.emit(SpaceEvent::Reveal(tree.path(id)));
        }
    }

    fn on_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) {
        let m = &e.keystroke.modifiers;
        if m.control || m.alt || m.platform {
            return;
        }
        match e.keystroke.key.as_str() {
            "escape" => {
                if self.confirm.take().is_some() {
                    cx.notify();
                } else if self.highlight.is_some() {
                    self.highlight = None;
                    self.map_key = None;
                    cx.notify();
                } else {
                    cx.emit(SpaceEvent::Close);
                }
            }
            "backspace" => self.zoom_out(cx),
            "enter" => {
                if let Some(id) = self.selected {
                    self.set_zoom(id, cx);
                }
            }
            "delete" => self.ask_recycle(cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

// ─── Culori ──────────────────────────────────────────────────────────────────────────────────

/// Nuanța (grade) și saturația fiecărei grupe: culori plate, ușor de deosebit.
const fn group_hue(group: Group) -> (f32, f32) {
    match group {
        Group::Cad => (174.0, 0.62),
        Group::Code => (262.0, 0.58),
        Group::Video => (2.0, 0.66),
        Group::Images => (142.0, 0.52),
        Group::Documents => (215.0, 0.68),
        Group::Audio => (36.0, 0.80),
        Group::Archives => (328.0, 0.60),
        Group::Other => (215.0, 0.14),
    }
}

/// Un număr stabil dintr-o extensie (FNV-1a), ca aceeași extensie să aibă mereu aceeași culoare.
fn ext_hash(ext: &str) -> u32 {
    ext.bytes().fold(0x811c_9dc5u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

/// Culoarea unei extensii: a grupei ei, puțin deplasată în nuanță și luminozitate după extensie,
/// ca două extensii din aceeași grupă să se deosebească pe hartă.
pub(crate) fn ext_color(ext: &str) -> Hsla {
    let (hue, sat) = group_hue(Group::of_extension(ext));
    let h = ext_hash(ext);
    let shift = |bits: u32| f32::from(u8::try_from(bits & 0xff).unwrap_or(0)) / 255.0 - 0.5;
    theme::data_color(hue + shift(h) * 16.0, sat, shift(h >> 8))
}

/// Culoarea unui dreptunghi: folderele după adâncime, fișierele după extensie; cu o extensie
/// evidențiată, celelalte fișiere sunt estompate.
/// Folderele: tot mai închise (sau mai deschise, pe tema întunecată) cu cât sunt mai adânci, ca
/// ramele să se vadă una în alta.
fn tile_color(tree: &SpaceTree, tile: &Tile, highlight: Option<&str>) -> Hsla {
    match tree.node(tile.node).and_then(space_map::Node::ext) {
        None => theme::nesting_wash(tile.depth),
        Some(ext) => {
            let color = ext_color(ext);
            match highlight {
                Some(chosen) if chosen != ext => Hsla { a: 0.18, ..color },
                _ => color,
            }
        }
    }
}

/// Un fișier e desenat cu jumătate de pixel mai mic pe fiecare latură, ca între două fișiere
/// vecine să rămână o linie subțire (altfel două fișiere de aceeași culoare s-ar contopi).
fn file_rect(rect: &Rect) -> Rect {
    if rect.w > 4.0 && rect.h > 4.0 {
        rect.inset(0.5)
    } else {
        *rect
    }
}

/// Dreptunghiul de pe hartă al nodului `id`, dacă e desenat.
fn rect_of(map: &Drawn, id: Option<NodeId>) -> Option<Rect> {
    let id = id?;
    map.tiles.iter().find(|t| t.node == id).map(|t| t.rect)
}

// ─── Desen ───────────────────────────────────────────────────────────────────────────────────

/// Mărimea și procentul din folderul desenat, ca „1.2 GB · 12%”.
fn size_share(bytes: u64, of: u64) -> String {
    if of == 0 {
        return format_size(bytes);
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "a percentage shown with one decimal"
    )]
    let share = bytes as f64 * 100.0 / of as f64;
    if share >= 10.0 {
        format!("{} · {share:.0}%", format_size(bytes))
    } else {
        format!("{} · {share:.1}%", format_size(bytes))
    }
}

/// Un număr pentru texte („12,345”).
fn count(n: u64) -> String {
    format_count(usize::try_from(n).unwrap_or(usize::MAX))
}

/// Pătrățelul de culoare din legendă și din lista de fișiere.
fn swatch(color: Hsla) -> Div {
    div()
        .flex_none()
        .size(theme::scaled_px(10.))
        .rounded(theme::r_4())
        .bg(color)
}

/// Interiorul unui card din panoul din dreapta (titlul și cutia le pune `Card`).
fn side_list() -> Div {
    div().flex().flex_col().gap(theme::s_8()).p(theme::s_8())
}

/// Un rând apăsabil din panoul din dreapta.
fn row(id: (&'static str, usize), chosen: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(theme::s_8())
        .px(theme::s_6())
        .py(theme::s_2())
        .rounded(theme::r_4())
        .cursor_pointer()
        .text_size(theme::fs_12())
        .when(chosen, |d| d.bg(theme::wash_strong()))
        .when(!chosen, |d| d.hover(|s| s.bg(theme::wash())))
}

impl SpacePage {
    /// Scanarea în curs: ce a numărat până acum și Stop.
    fn render_scanning(&self, cx: &mut Context<Self>) -> AnyElement {
        let State::Scanning {
            progress, started, ..
        } = &self.state
        else {
            return div().into_any_element();
        };
        let files = progress.files.load(Ordering::Relaxed);
        let folders = progress.folders.load(Ordering::Relaxed);
        let bytes = progress.bytes.load(Ordering::Relaxed);
        let line = t!(
            "space.progress",
            files = count(files),
            folders = count(folders),
            size = format_size(bytes),
            seconds = started.elapsed().as_secs()
        )
        .into_owned();
        let page = cx.entity().downgrade();
        let stop = Button::new("space-stop", t!("space.stop").into_owned())
            .variant(ButtonVariant::Standard)
            .on_click(move |_, _, cx| {
                let _ = page.update(cx, Self::stop_scan);
            });
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(theme::s_12())
            .child(
                svg()
                    .path(Icon::SpaceMap.path())
                    .size(theme::icon_empty())
                    .text_color(theme::text_subtle()),
            )
            .child(
                div()
                    .text_size(theme::fs_14())
                    .font_weight(theme::FW_STRONG)
                    .child(t!("space.scanning", path = self.root.display()).into_owned()),
            )
            .child(
                div()
                    .text_size(theme::fs_13())
                    .text_color(theme::text_muted())
                    .child(line),
            )
            .child(stop)
            .into_any_element()
    }

    /// Oprită sau eșuată: ce s-a întâmplat și „Scan again”.
    fn render_message(text: String, cx: &mut Context<Self>) -> AnyElement {
        let page = cx.entity().downgrade();
        let again = Button::new("space-again", t!("space.scan_again").into_owned())
            .variant(ButtonVariant::Primary)
            .on_click(move |_, _, cx| {
                let _ = page.update(cx, Self::start_scan);
            });
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(theme::s_12())
            .child(
                svg()
                    .path(Icon::SpaceMap.path())
                    .size(theme::icon_empty())
                    .text_color(theme::text_subtle()),
            )
            .child(
                div()
                    .text_size(theme::fs_13())
                    .text_color(theme::text_muted())
                    .child(text),
            )
            .child(again)
            .into_any_element()
    }

    /// Rândul de sus: breadcrumb-ul până la folderul desenat, Up, Rescan și totalurile.
    fn render_header(&self, tree: &SpaceTree, stats: &Stats, cx: &mut Context<Self>) -> Div {
        let chain = tree.ancestry(self.zoom);
        let last = chain.len().saturating_sub(1);
        let mut crumbs = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(theme::s_2());
        for (ix, &id) in chain.iter().enumerate() {
            let name = if id == ROOT {
                tree.root_path.display().to_string()
            } else {
                tree.node(id)
                    .map(|n| n.name.to_string())
                    .unwrap_or_default()
            };
            if ix > 0 {
                crumbs = crumbs.child(
                    svg()
                        .path(Icon::ChevronRight.path())
                        .size(theme::icon_sm())
                        .text_color(theme::text_subtle()),
                );
            }
            let here = ix == last;
            crumbs = crumbs.child(
                div()
                    .id(("space-crumb", ix))
                    .px(theme::s_6())
                    .py(theme::s_2())
                    .rounded(theme::r_4())
                    .text_size(theme::fs_13())
                    .when(here, |d| d.font_weight(theme::FW_STRONG))
                    .when(!here, |d| {
                        d.cursor_pointer()
                            .text_color(theme::text_muted())
                            .hover(|s| s.bg(theme::wash()))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.set_zoom(id, cx);
                            }))
                    })
                    .child(name),
            );
        }
        let total = tree.node(self.zoom).map_or(0, |n| n.bytes);
        let mut totals = t!(
            "space.totals",
            size = format_size(total),
            files = count(stats.files)
        )
        .into_owned();
        if self.zoom == ROOT {
            totals.push_str(" · ");
            totals.push_str(&t!("space.folders", folders = count(tree.folders)));
        }
        let up_page = cx.entity().downgrade();
        let rescan_page = cx.entity().downgrade();
        div()
            .flex()
            .items_center()
            .gap(theme::s_8())
            .child(crumbs)
            .child(
                div()
                    .flex_none()
                    .text_size(theme::fs_12())
                    .text_color(theme::text_muted())
                    .child(totals),
            )
            .child(
                Button::new("space-up", t!("space.up").into_owned())
                    .icon(Icon::ArrowUp)
                    .variant(ButtonVariant::Standard)
                    .disabled(self.zoom == ROOT)
                    .on_click(move |_, _, cx| {
                        let _ = up_page.update(cx, Self::zoom_out);
                    }),
            )
            .child(
                Button::new("space-rescan", t!("space.rescan").into_owned())
                    .icon(Icon::Refresh)
                    .variant(ButtonVariant::Standard)
                    .on_click(move |_, _, cx| {
                        let _ = rescan_page.update(cx, Self::start_scan);
                    }),
            )
    }

    /// Harta: un canvas care își măsoară mărimea, desenează dreptunghiurile și ascultă mouse-ul.
    fn render_map(&self, cx: &mut Context<Self>) -> AnyElement {
        let map = Rc::clone(&self.map);
        let selected = rect_of(&map, self.selected);
        let hovered = rect_of(&map, self.hovered);
        let drawn = self.map_size;
        let page = cx.entity().downgrade();
        let measure = page.clone();
        canvas(
            move |bounds, window, cx| {
                let now = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                if now != drawn {
                    // Mărimea s-a schimbat: harta se așază din nou la următorul desen.
                    cx.defer(move |cx| {
                        let _ = measure.update(cx, |page, cx| {
                            page.map_size = now;
                            cx.notify();
                        });
                    });
                }
                window.insert_hitbox(bounds, HitboxBehavior::Normal)
            },
            move |bounds, hitbox, window, _| {
                let (ox, oy) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
                let place = move |r: &Rect| {
                    Bounds::new(point(px(ox + r.x), px(oy + r.y)), size(px(r.w), px(r.h)))
                };
                for (tile, color) in map.tiles.iter().zip(&map.colors) {
                    let rect = if tile.is_dir {
                        tile.rect
                    } else {
                        file_rect(&tile.rect)
                    };
                    window.paint_quad(gpui::fill(place(&rect), *color));
                }
                if let Some(rect) = selected {
                    window.paint_quad(gpui::quad(
                        place(&rect),
                        px(0.),
                        theme::signal_wash(),
                        px(2.),
                        theme::signal(),
                        BorderStyle::Solid,
                    ));
                }
                if let Some(rect) = hovered {
                    window.paint_quad(gpui::quad(
                        place(&rect),
                        px(0.),
                        gpui::transparent_black(),
                        px(1.5),
                        theme::hover_outline(),
                        BorderStyle::Solid,
                    ));
                }
                let at = move |position: gpui::Point<gpui::Pixels>| {
                    let (x, y) = (f32::from(position.x) - ox, f32::from(position.y) - oy);
                    treemap::hit(&map.tiles, x, y).map(|t| t.node)
                };
                let (move_hit, move_page) = (hitbox.clone(), page.clone());
                let at_move = at.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    let id = if move_hit.is_hovered(window) {
                        at_move(e.position)
                    } else {
                        None
                    };
                    let _ = move_page.update(cx, |page, cx| page.hover(id, cx));
                });
                window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble
                        || e.button != MouseButton::Left
                        || !hitbox.is_hovered(window)
                    {
                        return;
                    }
                    let id = at(e.position);
                    let twice = e.click_count >= 2;
                    let _ = page.update(cx, |page, cx| {
                        window.focus(&page.focus, cx);
                        match id {
                            Some(id) if twice => page.zoom_toward(id, cx),
                            id => page.select(id, cx),
                        }
                    });
                });
            },
        )
        .size_full()
        .into_any_element()
    }

    /// Linia de sub hartă: ce e sub mouse (sau ce e selectat), cu mărimea.
    fn render_status(&self, tree: &SpaceTree) -> Div {
        let shown = self
            .hovered
            .or(self.selected)
            .filter(|id| !tree.is_gone(*id));
        let total = tree.node(self.zoom).map_or(0, |n| n.bytes);
        let text = shown.and_then(|id| {
            let node = tree.node(id)?;
            Some(format!(
                "{}   {}",
                tree.path(id).display(),
                size_share(node.bytes, total)
            ))
        });
        let hint = t!("space.hint").into_owned();
        div()
            .h(theme::h_row())
            .flex_none()
            .flex()
            .items_center()
            .px(theme::s_4())
            .text_size(theme::fs_12())
            .text_color(theme::text_muted())
            .child(div().truncate().child(text.unwrap_or(hint)))
    }

    /// Cardul cu ce e selectat: nume, mărime, cale și ce se poate face cu el.
    #[expect(
        clippy::too_many_lines,
        reason = "one card: its text, its buttons and the two steps of Move to Recycle Bin"
    )]
    fn render_selection(&self, tree: &SpaceTree, cx: &mut Context<Self>) -> Card {
        let title = t!("space.selection").into_owned();
        let selected = self.selected.filter(|id| !tree.is_gone(*id));
        let Some(id) = selected else {
            return Card::new().title(title).child(
                side_list().child(
                    div()
                        .text_size(theme::fs_12())
                        .text_color(theme::text_muted())
                        .child(t!("space.hint").into_owned()),
                ),
            );
        };
        let Some(node) = tree.node(id) else {
            return Card::new();
        };
        let total = tree.node(self.zoom).map_or(0, |n| n.bytes);
        let name = if id == ROOT {
            tree.root_path.display().to_string()
        } else {
            node.name.to_string()
        };
        let kind = if node.is_dir() {
            t!("space.folder").into_owned()
        } else {
            t!("space.file").into_owned()
        };
        let path = tree.path(id).display().to_string();
        let mut actions = div().flex().flex_wrap().gap(theme::s_8());
        let entity = cx.entity().downgrade();
        if node.is_dir() && id != self.zoom {
            let page = entity.clone();
            actions = actions.child(
                Button::new("space-open", t!("space.open").into_owned())
                    .variant(ButtonVariant::Standard)
                    .on_click(move |_, _, cx| {
                        let _ = page.update(cx, |page, cx| page.set_zoom(id, cx));
                    }),
            );
        }
        if id != ROOT {
            let page = entity.clone();
            actions = actions.child(
                Button::new("space-reveal", t!("space.reveal").into_owned())
                    .variant(ButtonVariant::Standard)
                    .on_click(move |_, _, cx| {
                        let _ = page.update(cx, |page, cx| page.reveal(id, cx));
                    }),
            );
        }
        let pending = self.is_pending(id);
        let body = if pending {
            div()
                .text_size(theme::fs_12())
                .text_color(theme::text_muted())
                .child(t!("space.recycling").into_owned())
        } else if self.confirm == Some(id) {
            let (yes, no) = (entity.clone(), entity);
            div()
                .flex()
                .flex_col()
                .gap(theme::s_8())
                .child(
                    div().text_size(theme::fs_12()).child(
                        t!(
                            "space.confirm",
                            name = name.as_str(),
                            size = format_size(node.bytes)
                        )
                        .into_owned(),
                    ),
                )
                .child(
                    div()
                        .flex()
                        .gap(theme::s_8())
                        .child(
                            Button::new("space-recycle-yes", t!("space.recycle").into_owned())
                                .variant(ButtonVariant::Danger)
                                .on_click(move |_, _, cx| {
                                    let _ = yes.update(cx, |page, cx| page.recycle(id, cx));
                                }),
                        )
                        .child(
                            Button::new("space-recycle-no", t!("space.cancel").into_owned())
                                .variant(ButtonVariant::Standard)
                                .on_click(move |_, _, cx| {
                                    let _ = no.update(cx, |page, cx| {
                                        page.confirm = None;
                                        cx.notify();
                                    });
                                }),
                        ),
                )
        } else if id == ROOT {
            div()
        } else {
            div().flex().child(
                Button::new("space-recycle", t!("space.recycle").into_owned())
                    .icon(Icon::Trash)
                    .variant(ButtonVariant::QuietDanger)
                    .on_click(move |_, _, cx| {
                        let _ = entity.update(cx, Self::ask_recycle);
                    }),
            )
        };
        Card::new().title(title).child(
            side_list()
                .child(
                    div()
                        .text_size(theme::fs_13())
                        .font_weight(theme::FW_STRONG)
                        .truncate()
                        .child(name),
                )
                .child(
                    div()
                        .text_size(theme::fs_12())
                        .text_color(theme::text_muted())
                        .child(format!("{kind} · {}", size_share(node.bytes, total))),
                )
                .child(
                    div()
                        .text_size(theme::fs_11())
                        .text_color(theme::text_subtle())
                        .truncate()
                        .child(path),
                )
                .child(actions)
                .child(body),
        )
    }

    /// Legenda: extensiile din folderul desenat, cea mai mare primul; clic evidențiază pe hartă.
    fn render_legend(&self, tree: &SpaceTree, stats: &Stats, cx: &mut Context<Self>) -> Card {
        let total = tree.node(self.zoom).map_or(0, |n| n.bytes);
        let mut legend = side_list();
        for (ix, stat) in stats.extensions.iter().take(LEGEND_ROWS).enumerate() {
            let ext = stat.ext.clone();
            let chosen = self.highlight.as_deref() == Some(&*stat.ext);
            let label = if stat.ext.is_empty() {
                t!("space.no_extension").into_owned()
            } else {
                format!(".{}", stat.ext)
            };
            legend = legend.child(
                row(("space-ext", ix), chosen)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.toggle_highlight(&ext, cx);
                    }))
                    .child(swatch(ext_color(&stat.ext)))
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .child(
                        div()
                            .flex_none()
                            .text_color(theme::text_muted())
                            .child(group_label(stat.group)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .min_w(theme::scaled_px(92.))
                            .flex()
                            .justify_end()
                            .child(size_share(stat.bytes, total)),
                    ),
            );
        }
        let rest = &stats.extensions[stats.extensions.len().min(LEGEND_ROWS)..];
        if !rest.is_empty() {
            let bytes: u64 = rest.iter().map(|e| e.bytes).sum();
            legend = legend.child(
                div()
                    .px(theme::s_6())
                    .text_size(theme::fs_12())
                    .text_color(theme::text_muted())
                    .child(
                        t!(
                            "space.other_types",
                            count = count(rest.len() as u64),
                            size = format_size(bytes)
                        )
                        .into_owned(),
                    ),
            );
        }
        if self.highlight.is_some() {
            legend = legend.child(
                div()
                    .px(theme::s_6())
                    .text_size(theme::fs_11())
                    .text_color(theme::text_subtle())
                    .child(t!("space.highlight_hint").into_owned()),
            );
        }
        Card::new()
            .title(t!("space.by_type").into_owned())
            .child(legend)
    }

    /// Cele mai mari fișiere din folderul desenat; clic le selectează.
    fn render_largest(&self, tree: &SpaceTree, stats: &Stats, cx: &mut Context<Self>) -> Card {
        let mut list = side_list();
        for (ix, &id) in stats.largest.iter().enumerate() {
            let Some(node) = tree.node(id) else { continue };
            if tree.is_gone(id) {
                continue;
            }
            let color = ext_color(node.ext().unwrap_or(""));
            list = list.child(
                row(("space-largest", ix), self.selected == Some(id))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.select(Some(id), cx);
                    }))
                    .child(swatch(color))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(node.name.to_string()),
                    )
                    .child(div().flex_none().child(format_size(node.bytes))),
            );
        }
        Card::new()
            .title(t!("space.largest").into_owned())
            .child(list)
    }

    /// Pagina după scanare: rândul de sus, harta cu linia ei și panoul din dreapta.
    fn render_ready(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.ensure_map();
        let Some(stats) = self.stats() else {
            return div().into_any_element();
        };
        let Some(tree) = self.tree() else {
            return div().into_any_element();
        };
        let header = self.render_header(tree, &stats, cx);
        let status_line = self.render_status(tree);
        let selection = self.render_selection(tree, cx);
        let legend = self.render_legend(tree, &stats, cx);
        let largest = self.render_largest(tree, &stats, cx);
        let note = (tree.unreadable > 0).then(|| {
            div()
                .text_size(theme::fs_11())
                .text_color(theme::text_subtle())
                .child(t!("space.unreadable", count = count(tree.unreadable)).into_owned())
        });
        let map = self.render_map(cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(theme::s_8())
            .p(theme::s_16())
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(theme::s_12())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .rounded(theme::r_8())
                                    .border_1()
                                    .border_color(theme::line())
                                    .overflow_hidden()
                                    .child(map),
                            )
                            .child(status_line),
                    )
                    .child(
                        div()
                            .id("space-side")
                            .w(theme::scaled_px(320.))
                            .flex_none()
                            .h_full()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap(theme::s_12())
                            .child(selection)
                            .child(legend)
                            .child(largest)
                            .children(note),
                    ),
            )
            .into_any_element()
    }
}

/// Numele unei grupe, în legendă.
fn group_label(group: Group) -> String {
    match group {
        Group::Cad => t!("space.group_cad"),
        Group::Code => t!("space.group_code"),
        Group::Video => t!("space.group_video"),
        Group::Images => t!("space.group_images"),
        Group::Documents => t!("space.group_documents"),
        Group::Audio => t!("space.group_audio"),
        Group::Archives => t!("space.group_archives"),
        Group::Other => t!("space.group_other"),
    }
    .into_owned()
}

impl Render for SpacePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match &self.state {
            State::Scanning { .. } => self.render_scanning(cx),
            State::Stopped => Self::render_message(t!("space.stopped").into_owned(), cx),
            State::Failed => Self::render_message(
                t!("space.failed", path = self.root.display()).into_owned(),
                cx,
            ),
            State::Ready(_) => self.render_ready(cx),
        };
        div()
            .id("space-page-view")
            .key_context("SpacePage")
            .track_focus(&self.focus)
            .size_full()
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| this.on_key(e, cx)))
            .child(body)
    }
}

// ─── Legătura cu fereastra ───────────────────────────────────────────────────────────────────

pub(super) struct SpaceView {
    view: Entity<SpacePage>,
    /// Tabul care deține pagina.
    pub(super) owner: super::pages::Owner,
    _events: Subscription,
}

impl Workspace {
    pub(super) fn space_open(&self) -> bool {
        self.pages
            .space
            .as_ref()
            .is_some_and(|p| self.shows(&p.owner))
    }

    /// Deschide pagina pentru `path`, într-un tab al ei; una deja deschisă scanează `path` în
    /// locul celui de dinainte.
    pub(crate) fn open_space(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let existing = self.pages.space.as_ref().map(|p| p.owner.clone());
        let view = cx.new(|cx| SpacePage::new(path, cx));
        let events = cx.subscribe_in(&view, window, Self::on_space_event);
        if !self.go_to_page(existing.as_ref(), window, cx) {
            self.open_page_tab(window, cx);
        }
        let owner = existing.unwrap_or_else(|| self.owner_here(true, cx));
        self.pages.space = Some(SpaceView {
            view,
            owner,
            _events: events,
        });
        if let Some(focus) = self.space_focus(cx) {
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    pub(super) fn space_focus(&self, cx: &App) -> Option<FocusHandle> {
        self.pages.space.as_ref().map(|p| p.view.focus_handle(cx))
    }

    pub(super) fn close_space(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(page) = self.pages.space.take() {
            self.dismiss_page(&page.owner, window, cx);
        }
    }

    fn on_space_event(
        &mut self,
        _: &Entity<SpacePage>,
        event: &SpaceEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SpaceEvent::Close => self.close_space(window, cx),
            SpaceEvent::Recycle(path) => self.space_recycle(path.clone(), window, cx),
            SpaceEvent::Reveal(path) => self.space_reveal(path, window, cx),
        }
    }

    /// Trimite `path` la Coș prin tabul de sub pagină: aceleași întrebări, notificări și Undo ca
    /// o ștergere din listă.
    fn space_recycle(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.pages.space.as_ref().map(|p| p.owner.view) else {
            return;
        };
        let explorer = self
            .tabs
            .iter()
            .flat_map(|t| t.panes.iter())
            .find(|p| p.view.entity_id() == owner)
            .map(|p| p.view.clone());
        if let Some(explorer) = explorer {
            explorer.update(cx, |e, cx| e.delete_dropped(vec![path], true, window, cx));
        }
    }

    /// Deschide folderul care conține `path`, cu el selectat, într-un tab nou lângă pagină.
    fn space_reveal(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.pages.space.as_ref().map(|p| p.owner.clone()) else {
            return;
        };
        let Some(tab_ix) = self.tab_of(&owner) else {
            return;
        };
        let (folder, select): (PathBuf, Vec<Arc<str>>) = match (path.parent(), path.file_name()) {
            (Some(parent), Some(name)) => (
                parent.to_path_buf(),
                vec![Arc::from(name.to_string_lossy().as_ref())],
            ),
            _ => (path.to_path_buf(), Vec::new()),
        };
        self.open_child_tab(tab_ix, folder.clone(), true, window, cx);
        if !select.is_empty() {
            self.active_view()
                .update(cx, |e, cx| e.select_in_folder(&folder, select, cx));
        }
    }

    /// Pagina se închide când tabul ei pleacă din folderul în care a fost deschisă.
    pub(super) fn space_follow_navigation(&mut self, cx: &App) {
        if self
            .pages
            .space
            .as_ref()
            .is_some_and(|page| !self.owner_alive(&page.owner, cx))
        {
            self.pages.space = None;
        }
    }

    pub(super) fn render_space_page(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let page = self.pages.space.as_ref().filter(|p| self.shows(&p.owner))?;
        let top_bar = div()
            .h(theme::h_bar())
            .flex_none()
            .flex()
            .items_center()
            .gap(theme::s_2())
            .pr(theme::s_8())
            .children(Self::page_lead(cx))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(theme::s_8())
                    .px(theme::s_8())
                    .child(
                        svg()
                            .path(Icon::SpaceMap.path())
                            .size(theme::icon())
                            .text_color(theme::text_muted()),
                    )
                    .child(
                        div()
                            .font_weight(theme::FW_STRONG)
                            .child(t!("space.title").into_owned()),
                    ),
            )
            .child(super::drag_area("space-drag", cx).flex_1().h_full())
            .children(Self::page_caption(window, cx));
        Some(
            div()
                .id("space-page")
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .flex_col()
                .child(top_bar)
                .children(self.tab_strip_under_bar(window, cx))
                .child(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .mr(theme::paper_gap())
                        .mb(theme::paper_gap())
                        .rounded(theme::r_paper())
                        .bg(theme::paper())
                        .shadow(theme::elev_2())
                        .overflow_hidden()
                        .child(page.view.clone()),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_are_stable_and_grouped() {
        // Aceeași extensie are mereu aceeași culoare, în nuanța grupei ei.
        assert_eq!(ext_color("catpart"), ext_color("catpart"));
        let cad = ext_color("catpart").h * 360.0;
        assert!((cad - 174.0).abs() <= 8.5, "{cad}");
        let doc = ext_color("pdf").h * 360.0;
        assert!((doc - 215.0).abs() <= 8.5, "{doc}");
        // Două extensii din aceeași grupă nu au exact aceeași culoare.
        assert_ne!(ext_color("catpart"), ext_color("stp"));
    }

    #[test]
    fn shares_are_readable() {
        assert!(size_share(50, 100).ends_with("· 50%"));
        assert!(size_share(1, 1000).ends_with("· 0.1%"));
        assert!(!size_share(5, 0).contains('%'));
    }
}
