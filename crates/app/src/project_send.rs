//! Fereastra „Trimite la proiect” (VCC fork, D-007): în ce proiecte ajung fișierele alese și cu ce
//! comentariu.
//!
//! Fișierele rămân unde sunt; în folderul proiectului apare câte o notiță pentru fiecare. Doar
//! fișierele care stau singure (nu piese și ansambluri CAD) se pot și muta în proiect, cu o bifă.
//! Mutarea e una obișnuită, cu Undo: o pornește panoul de fișiere după ce notițele sunt scrise, iar
//! linkul urmează fișierul (`NotesStore::follow_moves`).
//!
//! Până nu e ales un vault, fereastra cere unul: propune vault-urile pe care le știe Obsidian sau
//! deschide selectorul de foldere.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use arke_core::project_notes::actions::{self, SendReport};
use arke_core::project_notes::{Project, vault::FILES_DIR};
use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyBinding,
    SharedString, Subscription, Window, actions, div, prelude::*,
};
use rust_i18n::t;

use crate::a11y::A11yExt as _;
use crate::net_dialog::{field, label};
use crate::project_notes::NotesStore;
use crate::settings::SettingsStore;
use crate::shell::Shell;
use crate::text_input::{InputEvent, TextInput};
use crate::theme;

actions!(project_send, [SendCancel]);

const CONTEXT: &str = "ProjectSend";
/// Peste atâtea proiecte, lista are un câmp de căutare.
const FILTER_FROM: usize = 8;
/// Cât crește câmpul comentariului.
const COMMENT_LINES: usize = 5;

pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", SendCancel, Some(CONTEXT))]);
}

/// Cum s-a închis fereastra.
#[derive(Clone, Debug)]
pub(crate) enum SendEvent {
    /// Notițele sunt scrise.
    Sent(Sent),
    /// Renunțat.
    Closed,
}

/// Ce s-a trimis.
#[derive(Clone, Debug)]
pub(crate) struct Sent {
    /// Mesajul pentru panoul de fișiere.
    pub(crate) text: String,
    /// Folderul primului proiect, pentru „Arată proiectul”.
    pub(crate) project: PathBuf,
    /// Fișierele de mutat și folderul în care se mută, dacă s-a cerut.
    pub(crate) moving: Option<(Vec<PathBuf>, PathBuf)>,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "stări separate ale ferestrei, nu o mașină de stări"
)]
pub(crate) struct SendDialog {
    files: Vec<PathBuf>,
    shell: Arc<dyn Shell>,
    focus: FocusHandle,
    comment: Entity<TextInput>,
    filter: Entity<TextInput>,
    /// Folderele proiectelor bifate.
    picked: Vec<PathBuf>,
    /// Fișierele se mută și ele în proiect.
    move_in: bool,
    /// Vault-urile lui Obsidian, propuse până nu e ales unul.
    known: Vec<PathBuf>,
    /// Se scriu notițele.
    sending: bool,
    error: Option<SharedString>,
    /// Selectorul de foldere s-a închis fără nimic ales.
    none_chosen: bool,
    /// Închisă, dispare încet până o lasă fereastra mare.
    leaving: bool,
    _follow: Vec<Subscription>,
}

impl EventEmitter<SendEvent> for SendDialog {}

impl Focusable for SendDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SendDialog {
    pub(crate) fn new(
        files: Vec<PathBuf>,
        shell: Arc<dyn Shell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let comment = cx.new(|cx| {
            let mut input = TextInput::new(t!("projects.comment_hint").into_owned(), cx);
            input.set_wrap_left(COMMENT_LINES, cx);
            input
        });
        let filter = cx.new(|cx| TextInput::new(t!("projects.filter").into_owned(), cx));
        let mut follow = crate::redraw::follow(crate::redraw::Stores::NOTES, cx);
        follow.push(cx.subscribe_in(&comment, window, Self::on_input));
        follow.push(cx.subscribe_in(&filter, window, Self::on_input));
        let notes = NotesStore::global(cx);
        follow.push(cx.observe_in(&notes, window, |this, _, window, cx| {
            this.keep_keyboard(window, cx);
        }));
        // Proiectele de data trecută: de obicei se trimit mai multe fișiere, pe rând, la același.
        let picked = notes.read(cx).last_sent.clone();
        // Ce s-a scris în Obsidian cât fereastra VFM era în față.
        notes.update(cx, NotesStore::refresh);
        if notes.read(cx).root().is_none() {
            Self::find_vaults(cx);
        }
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut this = Self {
            files,
            shell,
            focus,
            comment,
            filter,
            picked,
            move_in: false,
            known: Vec::new(),
            sending: false,
            error: None,
            none_chosen: false,
            leaving: false,
            _follow: follow,
        };
        this.keep_keyboard(window, cx);
        this
    }

    /// Dacă are proiecte de arătat (deci și câmpul comentariului).
    fn has_projects(notes: &NotesStore) -> bool {
        notes.root().is_some() && notes.trouble().is_none() && !notes.vault().projects.is_empty()
    }

    /// Tastatura stă în câmpul comentariului cât e pe ecran, altfel pe fereastră: câmpurile apar
    /// după ce vault-ul e citit și dispar dacă nu mai poate fi citit.
    fn keep_keyboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let notes = NotesStore::global(cx);
        let fields = Self::has_projects(notes.read(cx));
        let at = |handle: FocusHandle| handle.is_focused(window);
        if fields && at(self.focus.clone()) {
            window.focus(&self.comment.focus_handle(cx), cx);
        } else if !fields && !at(self.focus.clone()) {
            window.focus(&self.focus, cx);
        }
    }

    /// Citește lista de vault-uri a lui Obsidian.
    fn find_vaults(cx: &Context<Self>) {
        let known = crate::project_notes::on_thread("notes-vaults", || {
            crate::project_notes::known_vaults()
        });
        cx.spawn(async move |this, cx| {
            let known = known.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                this.known = known;
                cx.notify();
            });
        })
        .detach();
    }

    fn on_input(
        &mut self,
        _: &Entity<TextInput>,
        event: &InputEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Confirm => self.send(cx),
            InputEvent::Cancel => self.cancel(cx),
            InputEvent::Changed => cx.notify(),
        }
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        // În timpul scrierii nu mai e la ce renunța.
        if self.leaving || self.sending {
            return;
        }
        self.leaving = true;
        cx.emit(SendEvent::Closed);
    }

    /// Alege vault-ul: rămâne în setări.
    fn choose_vault(&mut self, vault: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.none_chosen = false;
        SettingsStore::global(cx).update(cx, |store, cx| {
            store.update(|settings| settings.notes_vault = Some(vault), cx);
        });
        // Butonul apăsat dispare; câmpul comentariului ia tastatura după ce vault-ul e citit.
        window.focus(&self.focus, cx);
        self.keep_keyboard(window, cx);
        cx.notify();
    }

    /// Selectorul de foldere al sistemului, în procesul lui.
    fn browse_vault(&self, window: &Window, cx: &mut Context<Self>) {
        let request = crate::shell::PickRequest {
            title: t!("projects.vault_pick_title").into_owned(),
            filter_name: String::new(),
            patterns: String::new(),
            folder: NotesStore::global(cx)
                .read(cx)
                .root()
                .map(Path::to_path_buf),
            folders: true,
        };
        let shell = Arc::clone(&self.shell);
        let owner = crate::explorer::Explorer::owner_from(window);
        let (tx, rx) = flume::bounded(1);
        crate::explorer::spawn_thread("pick-vault", move || {
            let _ = tx.send(shell.pick_file(&request, owner));
        });
        cx.spawn_in(window, async move |this, cx| match rx.recv_async().await {
            Ok(Ok(Some(path))) => {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.choose_vault(path, window, cx);
                });
            }
            Ok(Err(err)) => {
                log::warn!("folder dialog failed: {err}");
                let _ = this.update(cx, |this, cx| {
                    this.error = Some(err.to_string().into());
                    cx.notify();
                });
            }
            Ok(Ok(None)) => {
                let _ = this.update(cx, |this, cx| {
                    this.none_chosen = true;
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    /// Proiectele bifate care mai sunt în vault, în ordinea din listă.
    fn targets(&self, cx: &mut Context<Self>) -> Vec<Project> {
        let notes = NotesStore::global(cx);
        let vault = Arc::clone(notes.read(cx).vault());
        vault
            .projects
            .iter()
            .filter(|p| self.picked.contains(&p.dir))
            .cloned()
            .collect()
    }

    /// Dacă fișierele se pot muta în vault: niciunul nu e o piesă sau un ansamblu CAD și niciunul nu
    /// e deja acolo.
    fn can_move(&self, root: Option<&Path>) -> bool {
        self.files.iter().all(|file| {
            actions::can_move(file)
                && root.is_none_or(|root| !arke_core::path::is_within(file, root))
        })
    }

    fn toggle(&mut self, dir: &Path, want: bool, cx: &mut Context<Self>) {
        self.picked.retain(|p| p != dir);
        if want {
            self.picked.push(dir.to_path_buf());
        }
        self.error = None;
        cx.notify();
    }

    /// Scrie notițele, apoi închide fereastra. Dacă un fișier nu s-a putut trimite, rămâne deschisă
    /// și spune care.
    fn send(&mut self, cx: &mut Context<Self>) {
        if self.sending || self.leaving {
            return;
        }
        let targets = self.targets(cx);
        let Some(first) = targets.first() else {
            self.error = Some(t!("projects.pick_one").into_owned().into());
            cx.notify();
            return;
        };
        let notes = NotesStore::global(cx);
        let root = notes.read(cx).root().map(Path::to_path_buf);
        let project = first.dir.clone();
        let moving = (self.move_in && targets.len() == 1 && self.can_move(root.as_deref()))
            .then(|| (self.files.clone(), project.join(FILES_DIR)));
        let names: Vec<String> = targets.iter().map(|p| p.name.clone()).collect();
        let dirs: Vec<PathBuf> = targets.into_iter().map(|p| p.dir).collect();
        let files = self.files.clone();
        let comment = self.comment.read(cx).committed_text();
        let make = moving.as_ref().map(|(_, dir)| dir.clone());
        self.sending = true;
        self.error = None;
        cx.notify();
        let sent = notes.update(cx, |notes, cx| {
            notes.last_sent.clone_from(&dirs);
            notes.write(
                move |vault| {
                    if let Some(dir) = make {
                        std::fs::create_dir_all(dir)?;
                    }
                    let mut all = SendReport::default();
                    for dir in &dirs {
                        let project = vault
                            .projects
                            .iter()
                            .position(|p| p.dir == *dir)
                            .ok_or_else(|| io::Error::other(t!("projects.gone").into_owned()))?;
                        let report = actions::send(vault, project, &files, &comment);
                        all.created += report.created;
                        all.already += report.already;
                        all.failed.extend(report.failed);
                    }
                    Ok(all)
                },
                cx,
            )
        });
        cx.spawn(async move |this, cx| {
            let sent = sent.await;
            let _ = this.update(cx, |this, cx| {
                this.sending = false;
                match sent {
                    Ok(report) if report.failed.is_empty() => {
                        let text = sent_text(&this.files, &names, &report);
                        cx.emit(SendEvent::Sent(Sent {
                            text,
                            project,
                            moving,
                        }));
                    }
                    Ok(report) => {
                        // Cele reușite nu se mai trimit încă o dată.
                        this.files = report.failed.iter().map(|(f, _)| f.clone()).collect();
                        this.files.dedup();
                        let why = report.failed.first().map(|(file, why)| {
                            t!("projects.failed", name = name_of(file), why = why).into_owned()
                        });
                        this.error = why.map(SharedString::from);
                    }
                    Err(e) => this.error = Some(e.to_string().into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Lista proiectelor, cu bife.
    fn project_list(&self, projects: &[Project], cx: &Context<Self>) -> AnyElement {
        use crate::components::Checkbox;
        let wanted = self.filter.read(cx).committed_text().trim().to_lowercase();
        let this = cx.entity().downgrade();
        let rows = projects
            .iter()
            .enumerate()
            .filter(|(_, p)| wanted.is_empty() || p.name.to_lowercase().contains(&wanted))
            .map(|(ix, project)| {
                let (this, dir) = (this.clone(), project.dir.clone());
                Checkbox::new(
                    ("project", ix),
                    project.name.clone(),
                    self.picked.contains(&project.dir),
                )
                .key_stop()
                .on_toggle(move |want, _, cx| {
                    let _ = this.update(cx, |this, cx| this.toggle(&dir, want, cx));
                })
            });
        div()
            .id("project-list")
            .max_h(theme::scaled_px(220.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(theme::s_6())
            .children(rows)
            .into_any_element()
    }

    /// Vault-ul ales și linkul care îl schimbă.
    fn vault_line(root: &Path, cx: &Context<Self>) -> impl IntoElement + use<> {
        use crate::components::Link;
        theme::type_caption(div())
            .flex()
            .items_center()
            .gap(theme::s_8())
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(t!("projects.vault_line", path = root.display()).into_owned()),
            )
            .child(
                Link::new("vault-change", t!("projects.vault_change").into_owned())
                    .key_stop()
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.browse_vault(window, cx);
                    })),
            )
    }

    /// Cât timp nu e ales un vault: cele știute de Obsidian, cu un clic.
    fn vault_choices(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        use crate::components::Button;
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(theme::s_8())
            .child(
                div()
                    .text_color(theme::text_muted())
                    .child(t!("projects.no_vault").into_owned()),
            )
            .when(!self.known.is_empty(), |d| {
                d.child(label(t!("projects.known_vaults").into_owned()))
            })
            .children(self.known.iter().enumerate().map(|(ix, vault)| {
                let vault = vault.clone();
                Button::new(("known-vault", ix), vault.display().to_string())
                    .key_stop()
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.choose_vault(vault.clone(), window, cx);
                    }))
            }))
    }
}

impl crate::explorer::Explorer {
    /// Fișierele au ajuns la proiect: mesajul, cu un buton care duce acolo, și mutarea lor, dacă a
    /// fost cerută.
    pub(crate) fn sent_to_project(&mut self, sent: Sent, cx: &mut Context<Self>) {
        self.notice.text = Some(sent.text.clone());
        let (view, project) = (cx.entity().downgrade(), sent.project);
        self.notice.actions = vec![crate::explorer::NoticeAction {
            text: sent.text,
            label: t!("projects.show_project").into_owned().into(),
            run: std::rc::Rc::new(move |cx: &mut App| {
                let project = project.clone();
                // Panoul s-a închis între timp: nu mai are unde merge.
                let _ = view.update(cx, |v, cx| {
                    v.navigate(project, arke_core::NavKind::New, cx);
                });
            }),
        }];
        if let Some((files, dest)) = sent.moving {
            self.run_transfer(files, dest, true, cx);
        }
        cx.notify();
    }
}

/// Numele unui fișier.
pub(crate) fn name_of(file: &Path) -> String {
    arke_core::path::leaf_name(file).unwrap_or_else(|| file.display().to_string())
}

/// „Suport.CATPart trimis la Proiect 1.”
fn sent_text(files: &[PathBuf], projects: &[String], report: &SendReport) -> String {
    let projects = projects.join(", ");
    match files {
        // Era deja acolo: s-a adăugat doar comentariul.
        [file] if report.created == 0 => t!(
            "projects.already",
            name = name_of(file),
            projects = projects
        )
        .into_owned(),
        [file] => t!("projects.sent", name = name_of(file), projects = projects).into_owned(),
        files => tn!("projects.sent_many", files.len(), projects = projects).into_owned(),
    }
}

impl Render for SendDialog {
    #[expect(
        clippy::too_many_lines,
        reason = "the dialog top to bottom: with a vault, without one, and its buttons"
    )]
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::components::{Button, Checkbox, Dialog, DialogButtons, DialogWidth, error_line};
        crate::redraw::drawing(cx.entity_id());
        let notes = NotesStore::global(cx);
        let notes = notes.read(cx);
        let root = notes.root().map(Path::to_path_buf);
        let vault = Arc::clone(notes.vault());
        let (read, trouble) = (notes.is_read(), notes.trouble().cloned());
        let targets = vault
            .projects
            .iter()
            .filter(|p| self.picked.contains(&p.dir))
            .count();
        let title = match self.files.as_slice() {
            [file] => t!("projects.title", name = name_of(file)).into_owned(),
            files => tn!("projects.title_many", files.len()).into_owned(),
        };
        let has_projects = Self::has_projects(notes);
        let empty = root.is_some() && read && trouble.is_none() && vault.projects.is_empty();
        let this = cx.entity().downgrade();
        let comment_focused = self.comment.focus_handle(cx).is_focused(window);
        let error = self.error.clone().or_else(|| {
            trouble.map(|why| {
                t!("projects.vault_unreadable", why = why)
                    .into_owned()
                    .into()
            })
        });
        let ok = if root.is_some() {
            Button::new("project-send-ok", t!("projects.send").into_owned())
                .disabled(self.sending || !has_projects)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.send(cx)))
        } else {
            Button::new("vault-browse", t!("projects.vault_browse").into_owned()).on_click(
                cx.listener(|this, _: &ClickEvent, window, cx| this.browse_vault(window, cx)),
            )
        };
        Dialog::new("project-send", title)
            .width(DialogWidth::Form)
            .leaving(self.leaving.then(|| "project-send-leave".into()))
            .key_context(CONTEXT)
            .focus_scope(&self.focus)
            .on_action(cx.listener(|this, _: &SendCancel, _, cx| this.cancel(cx)))
            .when(root.is_none(), |d| d.child(self.vault_choices(cx)))
            .when(has_projects, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(theme::s_6())
                        .child(label(t!("projects.to").into_owned()))
                        .when(vault.projects.len() > FILTER_FROM, |d| {
                            d.child(field(&self.filter, window, cx))
                        })
                        .child(self.project_list(&vault.projects, cx)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(theme::s_4())
                        .child(label(t!("projects.comment").into_owned()))
                        .child(comment_field(&self.comment, comment_focused)),
                )
                .when(crate::a11y::active(), |d| {
                    d.child(crate::a11y::end_label_scope())
                })
                // Mutarea e într-un singur proiect. Altfel bifa rămâne pe loc, stinsă: dacă ar dispărea,
                // fereastra s-ar muta sub mouse între două bifări.
                .when(self.can_move(root.as_deref()), |d| {
                    d.child(
                        Checkbox::new(
                            "project-move",
                            t!("projects.move_in").into_owned(),
                            self.move_in && targets == 1,
                        )
                        .disabled(targets != 1)
                        .key_stop()
                        .on_toggle(move |want, _, cx| {
                            let _ = this.update(cx, |this, cx| {
                                this.move_in = want;
                                cx.notify();
                            });
                        }),
                    )
                })
            })
            .when(empty, |d| {
                d.child(
                    div()
                        .text_color(theme::text_muted())
                        .child(t!("projects.none").into_owned()),
                )
            })
            .children(root.as_deref().map(|root| Self::vault_line(root, cx)))
            .when(self.none_chosen, |d| {
                let text = t!("projects.none_chosen").into_owned();
                d.child(
                    theme::type_caption(div())
                        .id("vault-none-chosen")
                        .a11y_live(gpui::Role::Status, text.clone())
                        .child(text),
                )
            })
            .children(error.map(|error| {
                error_line(error.clone())
                    .id("project-send-error")
                    .a11y_live(gpui::Role::Alert, error)
            }))
            .buttons(DialogButtons::new(
                Button::new("project-send-cancel", t!("confirm.cancel").into_owned())
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.cancel(cx))),
                ok,
            ))
    }
}

/// Câmpul unui comentariu: crește cât textul.
pub(crate) fn comment_field(input: &Entity<TextInput>, focused: bool) -> gpui::Div {
    crate::components::field_frame(focused)
        .h_auto()
        .min_h(theme::h_ctl())
        .py(theme::s_4())
        .child(input.clone())
}
