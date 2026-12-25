//! Notițele din panoul de previzualizare (VCC fork, D-007), sub miniatură.
//!
//! Ce arată depinde de ce e selectat:
//!
//! - un **fișier** trimis la proiecte: câte un bloc pentru fiecare proiect, cu comentariile (care se
//!   schimbă aici, cu un clic) și cu ce mai scrie în notiță, din Obsidian;
//! - **notița** unui fișier (`.md`-ul din vault): același bloc;
//! - **folderul unui proiect** (sau notița lui principală): toate fișierele lui, cele dispărute cu
//!   roșu, și exportul.
//!
//! Un fișier dispărut nu se mai poate selecta în listă, deci linkurile rupte se repară din folderul
//! proiectului: căutare (sau alegere cu mâna), marcare ca lipsă, sau scoatere din proiect.
//!
//! Textul scris aici ajunge în notiță, iar notița e aceeași pe care o arată Obsidian.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use arke_core::project_notes::actions::{self, Likeness};
use arke_core::project_notes::{Edited, ExportReport, FileNote, LinkState, Vault};
use gpui::{
    AnyElement, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable as _,
    MouseButton, ScrollHandle, SharedString, Subscription, Window, div, prelude::*, svg,
};
use rust_i18n::t;

use crate::a11y::A11yExt as _;
use crate::assets::Icon;
use crate::components::{Button, IconButton, IconButtonSize, Link, error_line};
use crate::project_notes::NotesStore;
use crate::project_send::{comment_field, name_of};
use crate::scrollbar::ScrollbarDrag;
use crate::shell::Shell;
use crate::text_input::{InputEvent, TextInput};
use crate::theme;
use crate::workspace::TooltipBelowExt as _;

/// Cât crește câmpul în care se scrie un comentariu.
const INPUT_LINES: usize = 6;

/// Ce cere panoul de la panoul de fișiere.
#[derive(Clone, Debug)]
pub(crate) enum PanelEvent {
    /// Arată fișierul sau folderul acesta în listă.
    Reveal(PathBuf),
    /// Câmpul sau butonul care avea tastatura dispare: tastatura se întoarce în listă.
    KeyboardBack,
}

/// Ce se face acum într-o notiță; câte un singur lucru odată.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Doing {
    #[default]
    Nothing,
    /// Se scrie un comentariu nou.
    Adding(PathBuf),
    /// Se schimbă al `near`-lea comentariu, care era `old`.
    Editing {
        note: PathBuf,
        near: usize,
        old: String,
    },
    /// Se caută unde a ajuns fișierul; `None`: încă se caută.
    Finding {
        note: PathBuf,
        found: Option<Vec<(PathBuf, Likeness)>>,
    },
    /// Se scrie de ce lipsește fișierul.
    Marking(PathBuf),
    /// Se cere confirmarea scoaterii din proiect.
    Removing(PathBuf),
}

impl Doing {
    /// Notița în care se lucrează.
    fn note(&self) -> Option<&Path> {
        match self {
            Self::Nothing => None,
            Self::Adding(note)
            | Self::Marking(note)
            | Self::Removing(note)
            | Self::Editing { note, .. }
            | Self::Finding { note, .. } => Some(note),
        }
    }
}

/// Ce arată panoul pentru elementul selectat.
enum Shown {
    /// Notițele unui fișier, cu numele proiectului ca titlu.
    Notes(Vec<FileNote>),
    /// Un proiect: numele lui și fișierele.
    Project {
        ix: usize,
        name: String,
        notes: Vec<FileNote>,
    },
}

/// Rezultatul ultimei acțiuni.
#[derive(Clone, Debug)]
enum Said {
    Done(SharedString),
    /// Exportul: mesajul și folderul lui.
    Exported(SharedString, PathBuf),
    Failed(SharedString),
}

pub(crate) struct NotesPanel {
    shell: Arc<dyn Shell>,
    /// Tot panoul: spune dacă tastatura e undeva în el.
    focus: FocusHandle,
    /// Elementul selectat.
    path: Option<PathBuf>,
    doing: Doing,
    input: Entity<TextInput>,
    /// Se scrie, se caută sau se exportă.
    busy: bool,
    said: Option<Said>,
    /// Oprește căutarea sau exportul în curs.
    cancel: Arc<AtomicBool>,
    scroll: (ScrollHandle, ScrollbarDrag),
    _follow: Vec<Subscription>,
}

impl EventEmitter<PanelEvent> for NotesPanel {}

impl NotesPanel {
    pub(crate) fn new(shell: Arc<dyn Shell>, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            let mut input = TextInput::new(t!("projects.comment_hint").into_owned(), cx);
            input.set_wrap_left(INPUT_LINES, cx);
            input
        });
        let mut follow = crate::redraw::follow(crate::redraw::Stores::NOTES, cx);
        follow.push(cx.subscribe(&input, Self::on_input));
        Self {
            shell,
            focus: cx.focus_handle(),
            path: None,
            doing: Doing::Nothing,
            input,
            busy: false,
            said: None,
            cancel: Arc::default(),
            scroll: Default::default(),
            _follow: follow,
        }
    }

    /// Elementul selectat s-a schimbat. Un comentariu început nu se pierde: e salvat.
    pub(crate) fn show(&mut self, path: Option<&Path>, cx: &mut Context<Self>) {
        if self.path.as_deref() == path {
            return;
        }
        if matches!(self.doing, Doing::Adding(_) | Doing::Editing { .. }) {
            self.save(cx);
        }
        self.path = path.map(Path::to_path_buf);
        self.doing = Doing::Nothing;
        self.said = None;
        self.cancel.store(true, Ordering::Relaxed);
        self.scroll.0.set_offset(gpui::Point::default());
        cx.notify();
    }

    /// Elementul ale cărui notițe le arată.
    pub(crate) fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Dacă tastatura e în câmpul sau pe un buton de aici.
    pub(crate) fn has_keyboard(&self, window: &Window, cx: &gpui::App) -> bool {
        self.focus.contains_focused(window, cx)
    }

    /// Dacă are ceva de arătat; altfel nu ocupă loc în panou.
    pub(crate) fn has_something(&self, cx: &gpui::App) -> bool {
        self.shown(cx).is_some()
    }

    fn shown(&self, cx: &gpui::App) -> Option<Shown> {
        let path = self.path.as_deref()?;
        let vault = NotesStore::global_ref(cx)?.vault();
        if let Some(ix) = vault.project_at(path) {
            return Some(Shown::Project {
                ix,
                name: vault.projects.get(ix)?.name.clone(),
                notes: vault.of_project(ix).cloned().collect(),
            });
        }
        let notes: Vec<FileNote> = match vault.note_at(path) {
            Some(note) => vec![note.clone()],
            None => vault.for_file(path).cloned().collect(),
        };
        (!notes.is_empty()).then_some(Shown::Notes(notes))
    }

    fn on_input(&mut self, _: Entity<TextInput>, event: &InputEvent, cx: &mut Context<Self>) {
        match event {
            InputEvent::Confirm => self.save(cx),
            InputEvent::Cancel => self.stop(cx),
            InputEvent::Changed => {}
        }
    }

    /// Renunță la ce se face acum.
    fn stop(&mut self, cx: &mut Context<Self>) {
        self.doing = Doing::Nothing;
        self.cancel.store(true, Ordering::Relaxed);
        cx.emit(PanelEvent::KeyboardBack);
        cx.notify();
    }

    /// Începe `doing`, cu `text` în câmp și tastatura în el dacă se scrie ceva.
    fn start(&mut self, doing: Doing, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let writes = matches!(
            doing,
            Doing::Adding(_) | Doing::Editing { .. } | Doing::Marking(_)
        );
        let hint = if matches!(doing, Doing::Marking(_)) {
            t!("projects.missing_hint")
        } else {
            t!("projects.comment_hint")
        };
        self.input.update(cx, |input, cx| {
            input.set_placeholder(hint.into_owned(), cx);
            input.set_text(text.to_owned(), cx);
        });
        // Altfel tastatura rămâne în panou, unde apar butoanele de răspuns.
        let to = if writes {
            self.input.focus_handle(cx)
        } else {
            self.focus.clone()
        };
        window.focus(&to, cx);
        self.doing = doing;
        self.said = None;
        cx.notify();
    }

    /// Scrie în vault pe un fir de fundal; la sfârșit, `done` spune ce să arate panoul.
    fn write<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(&Vault) -> std::io::Result<T> + Send + 'static,
        done: impl FnOnce(T) -> Option<Said> + 'static,
        cx: &mut Context<Self>,
    ) {
        self.busy = true;
        let notes = NotesStore::global(cx);
        let writing = notes.update(cx, |notes, cx| notes.write(work, cx));
        cx.spawn(async move |this, cx| {
            let result = writing.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                this.said = match result {
                    Ok(value) => done(value),
                    Err(e) => {
                        log::warn!("project notes: {e}");
                        let why = t!("projects.not_written", why = e).into_owned();
                        Some(Said::Failed(why.into()))
                    }
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Salvează ce s-a scris în câmp.
    fn save(&mut self, cx: &mut Context<Self>) {
        let text = self.input.read(cx).committed_text();
        cx.emit(PanelEvent::KeyboardBack);
        match std::mem::take(&mut self.doing) {
            Doing::Adding(note) if !text.trim().is_empty() => {
                self.write(
                    move |vault| actions::add_comment(&vault.root, &note, &text),
                    |()| None,
                    cx,
                );
            }
            Doing::Editing { note, near, old } if text.trim() != old => {
                self.write(
                    move |vault| actions::edit_comment(&vault.root, &note, near, &old, &text),
                    |edited| {
                        (edited == Edited::KeptBoth)
                            .then(|| Said::Done(t!("projects.kept_both").into_owned().into()))
                    },
                    cx,
                );
            }
            Doing::Marking(note) => {
                self.with_note(
                    note,
                    move |vault, note| actions::mark_missing(vault, note, &text),
                    cx,
                );
            }
            _ => cx.notify(),
        }
    }

    /// [`Self::write`] pentru o notiță, citită din nou din vault.
    fn with_note(
        &mut self,
        note: PathBuf,
        work: impl FnOnce(&Vault, &FileNote) -> std::io::Result<()> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.write(
            move |vault| {
                let note = vault
                    .note_at(&note)
                    .ok_or_else(|| std::io::Error::other(t!("projects.note_gone").into_owned()))?;
                work(vault, note)
            },
            |()| None,
            cx,
        );
    }

    /// Caută unde a ajuns fișierul unei notițe.
    fn find(&mut self, note: FileNote, window: &mut Window, cx: &mut Context<Self>) {
        let at = note.note.clone();
        self.start(
            Doing::Finding {
                note: at.clone(),
                found: None,
            },
            "",
            window,
            cx,
        );
        self.cancel = Arc::default();
        let cancel = Arc::clone(&self.cancel);
        let search = crate::project_notes::on_thread("notes-find", move || {
            actions::find_moved(&note, &cancel)
        });
        cx.spawn(async move |this, cx| {
            let found = search.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                // Între timp s-a trecut la altceva: rezultatul nu mai interesează.
                if let Doing::Finding { note, found: slot } = &mut this.doing
                    && *note == at
                {
                    *slot = Some(found);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Leagă notița de fișierul ales, și în celelalte proiecte în care e trimis.
    fn relink(&mut self, note: PathBuf, file: PathBuf, cx: &mut Context<Self>) {
        self.doing = Doing::Nothing;
        cx.emit(PanelEvent::KeyboardBack);
        self.with_note(
            note,
            move |vault, note| actions::reconnect(vault, note, &file),
            cx,
        );
    }

    /// Deschide selectorul sistemului; ce s-a ales ajunge la `then`.
    fn pick(
        &self,
        request: crate::shell::PickRequest,
        then: impl FnOnce(&mut Self, PathBuf, &mut Context<Self>) + 'static,
        window: &Window,
        cx: &Context<Self>,
    ) {
        let shell = Arc::clone(&self.shell);
        let owner = crate::explorer::Explorer::owner_from(window);
        let (tx, rx) = flume::bounded(1);
        crate::explorer::spawn_thread("pick-for-project", move || {
            let _ = tx.send(shell.pick_file(&request, owner));
        });
        cx.spawn(async move |this, cx| match rx.recv_async().await {
            Ok(Ok(Some(path))) => {
                let _ = this.update(cx, |this, cx| then(this, path, cx));
            }
            Ok(Err(err)) => {
                log::warn!("file dialog failed: {err}");
                let _ = this.update(cx, |this, cx| {
                    this.said = Some(Said::Failed(err.to_string().into()));
                    cx.notify();
                });
            }
            _ => {}
        })
        .detach();
    }

    /// Alege cu mâna fișierul unei notițe.
    fn pick_file(&self, note: &FileNote, window: &Window, cx: &Context<Self>) {
        let request = crate::shell::PickRequest {
            title: t!("projects.find_title", name = note.name()).into_owned(),
            filter_name: t!("projects.all_files").into_owned(),
            patterns: "*.*".to_owned(),
            folder: note.file.parent().map(Path::to_path_buf),
            folders: false,
        };
        let note = note.note.clone();
        self.pick(
            request,
            move |this, file, cx| this.relink(note, file, cx),
            window,
            cx,
        );
    }

    /// Exportă proiectul într-un folder ales.
    fn export(&self, project: PathBuf, window: &Window, cx: &Context<Self>) {
        let request = crate::shell::PickRequest {
            title: t!("projects.export_title").into_owned(),
            filter_name: String::new(),
            patterns: String::new(),
            folder: None,
            folders: true,
        };
        self.pick(
            request,
            move |this, dest, cx| {
                this.cancel = Arc::default();
                let cancel = Arc::clone(&this.cancel);
                this.said = None;
                this.write(
                    move |vault| {
                        let ix = vault.project_at(&project).ok_or_else(|| {
                            std::io::Error::other(t!("projects.gone").into_owned())
                        })?;
                        actions::export(vault, ix, &dest, &cancel)
                    },
                    |report| Some(exported(report)),
                    cx,
                );
            },
            window,
            cx,
        );
    }

    /// Câmpul în care se scrie, cu butoanele lui.
    fn editor(&self, ok: String, window: &Window, cx: &Context<Self>) -> AnyElement {
        let focused = self.input.focus_handle(cx).is_focused(window);
        div()
            .flex()
            .flex_col()
            .gap(theme::s_6())
            // Apăsarea rămâne în câmp: panoul de sub el ar duce tastatura în listă.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(comment_field(&self.input, focused))
            .child(self.answers(
                ok,
                cx.listener(|this, _: &ClickEvent, _, cx| this.save(cx)),
                cx,
            ))
            .into_any_element()
    }

    /// Butonul care duce lucrul la capăt, și „Renunță”.
    fn answers(
        &self,
        ok: String,
        run: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
        cx: &Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .gap(theme::s_6())
            .child(
                Button::new("note-ok", ok)
                    .key_stop()
                    .disabled(self.busy)
                    .on_click(run),
            )
            .child(
                Button::new("note-cancel", t!("confirm.cancel").into_owned())
                    .key_stop()
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.stop(cx))),
            )
            .into_any_element()
    }

    /// Un comentariu: un clic pe el (sau pe creion) îl deschide pentru schimbat.
    fn comment(
        &self,
        id: usize,
        note: &FileNote,
        near: usize,
        text: &str,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let edits = matches!(
            &self.doing,
            Doing::Editing { note: at, near: n, .. } if *at == note.note && *n == near
        );
        if edits {
            return self.editor(t!("projects.save").into_owned(), window, cx);
        }
        let begin = {
            let (note, old) = (note.note.clone(), text.to_owned());
            Rc::new(
                cx.listener(move |this: &mut Self, _: &ClickEvent, window, cx| {
                    let doing = Doing::Editing {
                        note: note.clone(),
                        near,
                        old: old.clone(),
                    };
                    this.start(doing, &old, window, cx);
                }),
            )
        };
        let from_pen = Rc::clone(&begin);
        div()
            .id(("note-comment", id * 1000 + near))
            .debug_selector(move || format!("note-comment-{id}-{near}"))
            .flex()
            .items_start()
            .gap(theme::s_4())
            .rounded(theme::r_row())
            .hover(|s| s.bg(theme::wash()))
            .on_click(move |event, window, cx| begin(event, window, cx))
            .child(div().flex_1().min_w_0().child(text.to_owned()))
            .child(
                IconButton::new(
                    ("note-edit", id * 1000 + near),
                    Icon::Rename,
                    t!("projects.edit").into_owned(),
                )
                .size(IconButtonSize::Small)
                .quiet()
                .key_stop()
                .on_click(move |event, window, cx| from_pen(event, window, cx)),
            )
            .into_any_element()
    }

    /// Ce se poate face cu un fișier care nu mai e la locul lui.
    fn repair(
        &self,
        id: usize,
        note: &FileNote,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        if self.doing == Doing::Marking(note.note.clone()) {
            return self.editor(t!("projects.mark_missing").into_owned(), window, cx);
        }
        if let Doing::Finding { note: at, found } = &self.doing
            && *at == note.note
        {
            return self.candidates(note, found.as_deref(), cx);
        }
        let (find, mark) = (note.clone(), note.note.clone());
        div()
            .flex()
            .flex_wrap()
            .gap(theme::s_6())
            .child(
                Button::new(("note-find", id), t!("projects.find").into_owned())
                    .key_stop()
                    .disabled(self.busy)
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.find(find.clone(), window, cx);
                    })),
            )
            .when(!note.missing, |d| {
                d.child(
                    Button::new(
                        ("note-missing", id),
                        t!("projects.mark_missing").into_owned(),
                    )
                    .key_stop()
                    .disabled(self.busy)
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.start(Doing::Marking(mark.clone()), "", window, cx);
                        },
                    )),
                )
            })
            .into_any_element()
    }

    /// Fișierele care ar putea fi cel dispărut; un clic îl leagă.
    fn candidates(
        &self,
        note: &FileNote,
        found: Option<&[(PathBuf, Likeness)]>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let Some(found) = found else {
            return div()
                .flex()
                .items_center()
                .gap(theme::s_8())
                .child(t!("projects.searching").into_owned())
                .child(
                    Link::new("note-find-stop", t!("confirm.cancel").into_owned())
                        .key_stop()
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.stop(cx))),
                )
                .into_any_element();
        };
        let by_hand = note.clone();
        let rows = found.iter().enumerate().map(|(ix, (path, like))| {
            let why = match like {
                Likeness::NameAndSize => t!("projects.like_name_size"),
                Likeness::Name => t!("projects.like_name"),
                Likeness::Size => t!("projects.like_size"),
            };
            let (at, file) = (note.note.clone(), path.clone());
            div()
                .flex()
                .flex_col()
                .child(
                    Link::new(("note-found", ix), path.display().to_string())
                        .key_stop()
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.relink(at.clone(), file.clone(), cx);
                        })),
                )
                .child(
                    div()
                        .text_color(theme::text_subtle())
                        .child(why.into_owned()),
                )
        });
        div()
            .flex()
            .flex_col()
            .gap(theme::s_6())
            .child(if found.is_empty() {
                t!("projects.not_found").into_owned()
            } else {
                t!("projects.which").into_owned()
            })
            .children(rows)
            .child(self.answers(
                t!("projects.find_by_hand").into_owned(),
                cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.pick_file(&by_hand, window, cx);
                }),
                cx,
            ))
            .into_any_element()
    }

    /// Linkurile de sub o notiță: comentariu nou, Obsidian, scoaterea din proiect.
    fn note_links(
        &self,
        id: usize,
        note: &FileNote,
        project: &str,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let at = note.note.clone();
        if self.doing == Doing::Adding(at.clone()) {
            return self.editor(t!("projects.save").into_owned(), window, cx);
        }
        if self.doing == Doing::Removing(at.clone()) {
            return div()
                .flex()
                .flex_col()
                .gap(theme::s_6())
                .child(
                    t!("projects.remove_ask", name = note.name(), project = project).into_owned(),
                )
                .child(self.answers(
                    t!("projects.remove").into_owned(),
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.doing = Doing::Nothing;
                        cx.emit(PanelEvent::KeyboardBack);
                        this.with_note(
                            at.clone(),
                            |vault, note| actions::take_out(&vault.root, &note.note),
                            cx,
                        );
                    }),
                    cx,
                ))
                .into_any_element();
        }
        let (add, open) = (at.clone(), at.clone());
        let button = |name: &'static str, icon, label: &str| {
            IconButton::new((name, id), icon, label.to_owned())
                .size(IconButtonSize::Small)
                .quiet()
                .key_stop()
        };
        let (opens, removes) = (
            t!("projects.open_note").into_owned(),
            t!("projects.remove").into_owned(),
        );
        // Un singur rând, și în panoul îngust: două butoane mici lângă link.
        div()
            .flex()
            .items_center()
            .gap(theme::s_4())
            .child(
                div().flex_1().min_w_0().child(
                    Link::new(("note-add", id), t!("projects.add_comment").into_owned())
                        .key_stop()
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.start(Doing::Adding(add.clone()), "", window, cx);
                        })),
                ),
            )
            .child(
                button("note-open", Icon::External, &opens)
                    .on_click(move |_, _, cx| crate::project_notes::open_in_obsidian(&open, cx))
                    .into_div()
                    .tooltip_below(opens),
            )
            .child(
                button("note-remove", Icon::Close, &removes)
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.start(Doing::Removing(at.clone()), "", window, cx);
                    }))
                    .into_div()
                    .tooltip_below(removes),
            )
            .into_any_element()
    }

    /// O notiță: titlul, starea linkului, comentariile, restul textului și ce se poate face cu ea.
    /// `brief`: într-un proiect, cu numele fișierului ca titlu.
    fn note_block(
        &self,
        id: usize,
        note: &FileNote,
        brief: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let (project, project_dir, link) = {
            let notes = NotesStore::global_ref(cx);
            let project = notes.and_then(|n| n.vault().project_of(note));
            (
                project.map_or_else(String::new, |p| p.name.clone()),
                project.map(|p| p.dir.clone()),
                notes.map_or(LinkState::Found, |n| n.link(&note.file)),
            )
        };
        let (title, goes) = if brief {
            let there = link == LinkState::Found;
            (note.name(), there.then(|| note.file.clone()))
        } else {
            (project.clone(), project_dir)
        };
        let title = match goes {
            Some(to) => Link::new(("note-title", id), title)
                .key_stop()
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cx.emit(PanelEvent::Reveal(to.clone()));
                }))
                .into_any_element(),
            None => div().child(title).into_any_element(),
        };
        let gone = link == LinkState::Broken;
        // Fără roșu pentru un fișier despre care omul a spus deja că lipsește.
        let state = match link {
            LinkState::Broken if note.missing => Some(subtle(t!("projects.missing").into_owned())),
            LinkState::Broken => Some(
                error_line(t!("projects.broken", path = note.file.display()).into_owned())
                    .debug_selector(move || format!("note-broken-{id}"))
                    .into_any_element(),
            ),
            LinkState::Unreachable => Some(subtle(t!("projects.unreachable").into_owned())),
            LinkState::Found => None,
        };
        // Un comentariu deschis pentru schimbat rămâne deschis și dacă textul s-a schimbat între
        // timp în Obsidian: la salvare se păstrează amândouă.
        let comments: Vec<AnyElement> = note
            .comments
            .iter()
            .enumerate()
            .map(|(near, text)| self.comment(id, note, near, text, window, cx))
            .collect();
        div()
            .debug_selector(move || format!("note-block-{id}"))
            .flex()
            .flex_col()
            .gap(theme::s_6())
            .child(div().font_weight(theme::FW_STRONG).min_w_0().child(title))
            .children(state)
            .when(gone, |d| d.child(self.repair(id, note, window, cx)))
            .children(comments)
            // Înaintea textului din Obsidian, care poate fi lung: altfel ar trebui căutate sub el.
            .child(self.note_links(id, note, &project, window, cx))
            .when(!note.more.is_empty(), |d| {
                d.child(
                    div()
                        .debug_selector(move || format!("note-more-{id}"))
                        .flex()
                        .flex_col()
                        .text_color(theme::text_muted())
                        .children(note.more.lines().map(|line| {
                            // Un rând gol își păstrează înălțimea.
                            let text = if line.is_empty() { "\u{a0}" } else { line };
                            div().child(text.to_owned())
                        })),
                )
            })
            .into_any_element()
    }

    /// Titlul panoului: „Notițe”, sau proiectul cu numărul fișierelor și exportul.
    fn heading(&self, shown: &Shown, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (text, export) = match shown {
            Shown::Notes(_) => (t!("projects.notes").into_owned(), None),
            Shown::Project { ix, notes, .. } => {
                let dir = NotesStore::global_ref(cx)
                    .and_then(|n| n.vault().projects.get(*ix))
                    .map(|p| p.dir.clone());
                (
                    tn!("projects.linked_files", notes.len()).into_owned(),
                    dir.filter(|_| !notes.is_empty()),
                )
            }
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(theme::s_6())
            .text_color(theme::text_subtle())
            .child(
                svg()
                    .path(Icon::Note.path())
                    .size(theme::icon_sm())
                    .text_color(theme::text_subtle()),
            )
            .child(div().flex_1().min_w_0().child(text))
            .children(export.map(|dir| {
                Button::new("project-export", t!("projects.export").into_owned())
                    .key_stop()
                    .disabled(self.busy)
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.export(dir.clone(), window, cx);
                    }))
            }))
    }

    /// Ce a ieșit din ultima acțiune.
    fn said(&self, cx: &Context<Self>) -> Option<AnyElement> {
        Some(match self.said.clone()? {
            Said::Done(text) => div()
                .id("note-said")
                .a11y_live(gpui::Role::Status, text.clone())
                .child(text)
                .into_any_element(),
            Said::Exported(text, folder) => div()
                .id("note-said")
                .a11y_live(gpui::Role::Status, text.clone())
                .flex()
                .flex_col()
                .gap(theme::s_4())
                .child(text)
                .child(
                    Link::new("export-show", t!("projects.export_show").into_owned())
                        .key_stop()
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            cx.emit(PanelEvent::Reveal(folder.clone()));
                        })),
                )
                .into_any_element(),
            Said::Failed(text) => error_line(text.clone())
                .id("note-said")
                .a11y_live(gpui::Role::Alert, text)
                .into_any_element(),
        })
    }
}

/// Un rând discret.
fn subtle(text: String) -> AnyElement {
    div()
        .text_color(theme::text_subtle())
        .child(text)
        .into_any_element()
}

/// Mesajul de după export: câte fișiere, ce lipsește și ce ansambluri au nevoie de piesele lor.
fn exported(report: ExportReport) -> Said {
    let mut lines = vec![if report.cancelled {
        t!("projects.export_stopped").into_owned()
    } else {
        tn!(
            "projects.exported",
            report.files,
            folder = name_of(&report.folder)
        )
        .into_owned()
    }];
    if !report.left_out.is_empty() {
        lines.push(
            t!(
                "projects.export_left_out",
                names = report.left_out.join(", ")
            )
            .into_owned(),
        );
    }
    if !report.assemblies.is_empty() {
        lines.push(
            t!(
                "projects.export_assemblies",
                names = report.assemblies.join(", ")
            )
            .into_owned(),
        );
    }
    Said::Exported(lines.join("\n").into(), report.folder)
}

impl Render for NotesPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::redraw::drawing(cx.entity_id());
        let Some(shown) = self.shown(cx) else {
            return div().into_any_element();
        };
        // Notița în care se lucra a fost ștearsă din afară.
        let (notes, brief) = match &shown {
            Shown::Notes(notes) => (notes, false),
            Shown::Project { notes, .. } => (notes, true),
        };
        if let Some(at) = self.doing.note()
            && !notes.iter().any(|n| n.note == at)
        {
            self.doing = Doing::Nothing;
        }
        let blocks: Vec<AnyElement> = notes
            .iter()
            .enumerate()
            .map(|(id, note)| self.note_block(id, note, brief, window, cx))
            .collect();
        let label = match &shown {
            Shown::Notes(_) => t!("projects.notes").into_owned(),
            Shown::Project { name, .. } => name.clone(),
        };
        div()
            .id("notes-panel")
            .track_focus(&self.focus)
            .debug_selector(|| "notes-panel".to_owned())
            .a11y(gpui::Role::Region, label)
            .flex()
            .flex_col()
            .gap(theme::s_8())
            .min_h_0()
            .text_size(theme::fs_12())
            .child(self.heading(&shown, cx))
            .children(self.said(cx))
            .child(
                crate::scrollbar::nested(
                div()
                    .id("notes-scroll")
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll.0)
                    .max_h(theme::scaled_px(if brief { 420. } else { 300. }))
                    .flex()
                    .flex_col()
                    .gap(theme::s_12())
                    .children(blocks),
                &self.scroll.0,
                Rc::clone(&self.scroll.1),
                )
                // Într-o fereastră scundă se micșorează și derulează, în loc să acopere detaliile.
                .flex()
                .flex_col()
                .min_h_0(),
            )
            .into_any_element()
    }
}
