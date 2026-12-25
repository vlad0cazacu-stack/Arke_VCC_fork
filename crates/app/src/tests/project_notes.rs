//! Trimiterea la proiect și notițele din panoul de previzualizare (VCC fork, D-007), pe un vault
//! adevărat, într-un folder temporar.

use super::screen::{self, Screen};
use super::*;
use crate::project_notes::NotesStore;
use arke_core::project_notes::{Vault, vault};

/// Un vault cu proiectele date și un folder de lucru cu fișiere.
struct Bench {
    vault: tempfile::TempDir,
    work: tempfile::TempDir,
    fs: Arc<FakeFs>,
    shell: Arc<FakeShell>,
}

impl Bench {
    fn new(projects: &[&str], files: &[&str]) -> Self {
        let vault = tempfile::tempdir().expect("folder temporar");
        for name in projects {
            let dir = vault.path().join("Proiecte").join(name);
            std::fs::create_dir_all(&dir).expect("făcut");
            std::fs::write(dir.join(format!("{name}.md")), "---\nvfm: proiect\n---\n")
                .expect("scris");
        }
        let work = tempfile::tempdir().expect("folder temporar");
        for name in files {
            std::fs::write(work.path().join(name), name).expect("scris");
        }
        let fs = FakeFs::new();
        fs.insert_dir(
            work.path(),
            files.iter().map(|n| file(n, n.len() as u64)).collect(),
        );
        Self {
            vault,
            work,
            fs,
            shell: Arc::default(),
        }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.work.path().join(name)
    }

    /// Fereastra pe folderul de lucru, cu panoul de previzualizare deschis și vault-ul ales.
    fn open<'a>(
        &self,
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<Workspace>,
        Entity<Explorer>,
        &'a mut VisualTestContext,
    ) {
        let dir = self.work.path().to_string_lossy().into_owned();
        let (ws, cx) =
            setup_workspace_with(cx, Arc::clone(&self.fs), Arc::clone(&self.shell), &dir);
        let view = ws.update(cx, |ws, _| ws.active_view().clone());
        wait_until(cx, &view, "load", loaded(&dir));
        cx.simulate_resize(gpui::size(gpui::px(1500.), gpui::px(1000.)));
        let root = self.vault.path().to_path_buf();
        cx.update(|_, cx| {
            crate::settings::SettingsStore::global(cx).update(cx, |s, cx| {
                s.update(
                    |st| {
                        st.preview_pane = true;
                        st.notes_vault = Some(root);
                    },
                    cx,
                );
            });
        });
        screen::connect(cx);
        wait_notes(
            cx,
            "vault-ul citit",
            super::super::project_notes::NotesStore::is_read,
        );
        (ws, view, cx)
    }

    /// O notiță trimisă deja la proiectul `project`.
    fn sent(&self, project: usize, name: &str, comment: &str) {
        let file = self.file(name);
        // Trimiterea nu se face pe firul ferestrei.
        let (vault, comment) = (self.on_disk(), comment.to_owned());
        std::thread::spawn(move || {
            arke_core::project_notes::actions::send(&vault, project, &[file], &comment)
        })
        .join()
        .expect("trimis");
    }

    /// Ce scrie acum pe disc, citit pe alt fir decât al ferestrei.
    fn on_disk(&self) -> Vault {
        let root = self.vault.path().to_path_buf();
        std::thread::spawn(move || vault::scan(&root, &mut vault::Cache::default()))
            .join()
            .expect("citit")
            .expect("citit")
    }
}

/// Așteaptă ca vault-ul, așa cum îl știe aplicația, să fie cum spune `done`.
fn wait_notes(cx: &mut VisualTestContext, what: &str, done: impl Fn(&NotesStore) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        cx.run_until_parked();
        if cx.update(|_, cx| NotesStore::global_ref(cx).is_some_and(&done)) {
            // Și desenat.
            cx.run_until_parked();
            return;
        }
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Așteaptă ca pe ecran să apară (sau să dispară) ceva cu numele `name`.
fn wait_shown(cx: &mut VisualTestContext, name: &str, shown: bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if Screen::read(cx).find(name).is_some() == shown {
            return;
        }
        if Instant::now() >= deadline {
            // Spune ce era pe ecran.
            Screen::read(cx).named(name);
            panic!("{name:?} e încă pe ecran");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn select(view: &Entity<Explorer>, cx: &mut VisualTestContext, name: &str) {
    view.update(cx, |v, cx| v.select_arrived(vec![Arc::from(name)], cx));
    cx.run_until_parked();
}

fn comments(vault: &Vault, file: &Path) -> Vec<Vec<String>> {
    vault.for_file(file).map(|n| n.comments.clone()).collect()
}

#[gpui::test]
fn a_file_is_sent_from_its_menu(cx: &mut TestAppContext) {
    let bench = Bench::new(&["Proiect 1", "Proiect 2"], &["Suport.CATPart", "z.pdf"]);
    let (_ws, view, cx) = bench.open(cx);
    right_click(&view, cx, Some(0));
    let labels = menu_labels(&view, cx).expect("meniul e deschis");
    assert!(
        labels.iter().any(|l| *l == t!("projects.menu")),
        "{labels:?}"
    );
    run_command(&view, cx, MenuCommand::SendToProject);
    // Fără proiect bifat, spune ce lipsește și nu scrie nimic.
    cx.simulate_input("Verifică raza");
    cx.simulate_keystrokes("enter");
    wait_shown(cx, &t!("projects.pick_one"), true);
    screen::click(cx, "Proiect 2");
    cx.run_until_parked();
    assert_eq!(
        Screen::read(cx).find(&t!("projects.move_in")).map(|_| ()),
        None,
        "o piesă CATIA nu se mută"
    );
    screen::click(cx, &t!("projects.send"));
    wait_notes(cx, "trimis", |notes| notes.vault().has_notes());
    let file = bench.file("Suport.CATPart");
    let vault = bench.on_disk();
    assert_eq!(comments(&vault, &file), [["Verifică raza"]]);
    assert_eq!(vault.projects[vault.notes[0].project].name, "Proiect 2");
    let notice = view.update(cx, |v, _| v.notice.text.clone());
    assert_eq!(
        notice.as_deref(),
        Some(&*t!(
            "projects.sent",
            name = "Suport.CATPart",
            projects = "Proiect 2"
        ))
    );
    assert!(file.is_file(), "fișierul rămâne unde e");
    // Data viitoare, același proiect e deja bifat.
    right_click(&view, cx, Some(0));
    run_command(&view, cx, MenuCommand::SendToProject);
    let screen = Screen::read(cx);
    let checked = |name: &str| {
        screen
            .with_role("CheckBox")
            .find(|n| n.label() == name)
            .and_then(|n| n.toggled())
            .map(str::to_owned)
    };
    assert_eq!(checked("Proiect 2").as_deref(), Some("True"));
    assert_eq!(checked("Proiect 1").as_deref(), Some("False"));
}

#[gpui::test]
fn folders_are_not_sent(cx: &mut TestAppContext) {
    let bench = Bench::new(&["P"], &["a.pdf"]);
    bench
        .fs
        .insert_dir(bench.work.path(), vec![dir("sub"), file("a.pdf", 5)]);
    bench.fs.insert_dir(bench.file("sub"), vec![]);
    let (_ws, view, cx) = bench.open(cx);
    right_click(&view, cx, Some(0));
    let labels = menu_labels(&view, cx).expect("meniul e deschis");
    assert!(!labels.iter().any(|l| *l == t!("projects.menu")));
}

#[gpui::test]
fn without_a_vault_the_dialog_asks_for_one(cx: &mut TestAppContext) {
    let bench = Bench::new(&["P"], &["a.pdf"]);
    bench
        .shell
        .picks
        .lock()
        .push(Some(bench.vault.path().to_path_buf()));
    let (_ws, view, cx) = bench.open(cx);
    cx.update(|_, cx| {
        crate::settings::SettingsStore::global(cx).update(cx, |s, cx| {
            s.update(|st| st.notes_vault = None, cx);
        });
    });
    right_click(&view, cx, Some(0));
    run_command(&view, cx, MenuCommand::SendToProject);
    wait_shown(cx, &t!("projects.vault_browse"), true);
    screen::click(cx, &t!("projects.vault_browse"));
    wait_shown(cx, "P", true);
    assert!(bench.shell.pick_requests.lock()[0].folders);
    assert_eq!(
        settings(cx).notes_vault.as_deref(),
        Some(bench.vault.path())
    );
    // Esc renunță: nimic scris.
    cx.simulate_keystrokes("escape");
    wait_shown(cx, &t!("projects.send"), false);
    assert!(!bench.on_disk().has_notes());
}

#[gpui::test]
fn the_preview_shows_and_changes_the_notes(cx: &mut TestAppContext) {
    let bench = Bench::new(&["P", "Q"], &["a.pdf", "b.pdf"]);
    bench.sent(0, "a.pdf", "de la început");
    bench.sent(1, "a.pdf", "");
    let (_ws, view, cx) = bench.open(cx);
    select(&view, cx, "b.pdf");
    assert!(cx.debug_bounds("notes-panel").is_none(), "fără notițe");
    select(&view, cx, "a.pdf");
    assert!(cx.debug_bounds("notes-panel").is_some());
    assert!(cx.debug_bounds("note-block-1").is_some(), "două proiecte");
    // Un clic pe comentariu îl deschide; Enter îl salvează în notiță.
    click_drawn(cx, "note-comment-0-0");
    cx.simulate_input(", apoi schimbat");
    cx.simulate_keystrokes("enter");
    let file = bench.file("a.pdf");
    wait_notes(cx, "schimbat", |notes| {
        comments(notes.vault(), &file)[0] == ["de la început, apoi schimbat"]
    });
    assert_eq!(
        comments(&bench.on_disk(), &file)[0],
        ["de la început, apoi schimbat"]
    );
    // Un comentariu început și lăsat pentru alt fișier e salvat, nu pierdut.
    screen::click(cx, &t!("projects.add_comment"));
    cx.run_until_parked();
    cx.simulate_input("neterminat");
    select(&view, cx, "b.pdf");
    wait_notes(cx, "salvat la plecare", |notes| {
        comments(notes.vault(), &file)
            .iter()
            .flatten()
            .any(|c| c == "neterminat")
    });
}

#[gpui::test]
fn what_obsidian_writes_shows_in_the_preview(cx: &mut TestAppContext) {
    let bench = Bench::new(&["P"], &["a.pdf"]);
    bench.sent(0, "a.pdf", "unu");
    let (_ws, view, cx) = bench.open(cx);
    select(&view, cx, "a.pdf");
    assert!(cx.debug_bounds("note-more-0").is_none());
    let note = bench.vault.path().join("Proiecte/P/a.pdf.md");
    let text = std::fs::read_to_string(&note).expect("citit");
    std::fs::write(&note, text + "scris în Obsidian\n").expect("scris");
    cx.update(|_, cx| NotesStore::global(cx).update(cx, NotesStore::refresh));
    wait_notes(cx, "recitit", |notes| {
        notes.vault().notes[0].more == "scris în Obsidian"
    });
    assert!(cx.debug_bounds("note-more-0").is_some());
}

/// Văzut pe ecran: textul lung din Obsidian se desena peste detaliile fișierului.
#[gpui::test]
fn long_notes_scroll_instead_of_covering_the_details(cx: &mut TestAppContext) {
    let bench = Bench::new(&["P", "Q"], &["a.pdf"]);
    bench.sent(0, "a.pdf", "unu");
    bench.sent(1, "a.pdf", "doi");
    let note = bench.vault.path().join("Proiecte/P/a.pdf.md");
    let text = std::fs::read_to_string(&note).expect("citit");
    std::fs::write(&note, text + &"încă un rând\n".repeat(60)).expect("scris");
    let (_ws, view, cx) = bench.open(cx);
    for height in [1000., 620.] {
        cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(height)));
        select(&view, cx, "a.pdf");
        let notes = cx.debug_bounds("notes-panel").expect("notițele se văd");
        let info = cx
            .debug_bounds("pane-info-toggle")
            .expect("detaliile se văd");
        assert!(
            notes.bottom() <= info.top(),
            "{height}: {notes:?} / {info:?}"
        );
        assert!(notes.size.height > gpui::px(60.), "{height}: {notes:?}");
    }
}

/// Văzut pe ecran: bifa de mutare apărea la primul proiect bifat, iar fereastra se muta sub mouse.
#[gpui::test]
fn ticking_a_project_doesnt_move_the_dialog(cx: &mut TestAppContext) {
    let bench = Bench::new(&["P", "Q"], &["a.pdf"]);
    let (_ws, view, cx) = bench.open(cx);
    right_click(&view, cx, Some(0));
    run_command(&view, cx, MenuCommand::SendToProject);
    let place = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.debug_bounds("project-1").expect("al doilea proiect")
    };
    let before = place(cx);
    screen::click(cx, "P");
    assert_eq!(place(cx), before);
    screen::click(cx, "Q");
    assert_eq!(place(cx), before);
}

#[gpui::test]
fn files_with_notes_are_marked_in_the_list(cx: &mut TestAppContext) {
    let bench = Bench::new(&["P"], &["a.pdf", "b.pdf"]);
    bench.sent(0, "a.pdf", "raza");
    let (_ws, _view, cx) = bench.open(cx);
    crate::explorer::drawn::take();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let drawn = crate::explorer::drawn::take();
    assert!(drawn["a.pdf"].contains("note"), "{drawn:?}");
    assert!(!drawn["b.pdf"].contains("note"), "{drawn:?}");
    let tip = cx.update(|_, cx| {
        NotesStore::global_ref(cx).and_then(|notes| notes.mark(&bench.file("a.pdf")))
    });
    assert_eq!(tip.as_deref(), Some("P: raza"));
}

/// Un folder de proiect deschis ca listă, cu el însuși selectat în folderul de deasupra.
fn select_project(bench: &Bench, view: &Entity<Explorer>, cx: &mut VisualTestContext) {
    let projects = bench.vault.path().join("Proiecte");
    bench.fs.insert_dir(&projects, vec![dir("P")]);
    bench
        .fs
        .insert_dir(projects.join("P"), vec![file("P.md", 5)]);
    view.update(cx, |v, cx| {
        v.navigate(projects.clone(), arke_core::NavKind::New, cx);
    });
    wait_until(cx, view, "proiectele", loaded(&projects.to_string_lossy()));
    select(view, cx, "P");
}

#[gpui::test]
fn a_broken_link_is_found_again_from_the_project(cx: &mut TestAppContext) {
    let bench = Bench::new(&["P"], &["a.pdf", "b.pdf"]);
    bench.sent(0, "a.pdf", "unu");
    bench.sent(0, "b.pdf", "");
    let sub = bench.file("mutat");
    std::fs::create_dir(&sub).expect("făcut");
    std::fs::rename(bench.file("a.pdf"), sub.join("a.pdf")).expect("mutat din afară");
    let (_ws, view, cx) = bench.open(cx);
    select_project(&bench, &view, cx);
    let file = bench.file("a.pdf");
    wait_notes(cx, "link rupt", |notes| {
        notes.link(&file) == arke_core::project_notes::LinkState::Broken
    });
    assert!(cx.debug_bounds("note-broken-0").is_some());
    assert!(cx.debug_bounds("note-broken-1").is_none());
    screen::click(cx, &t!("projects.find"));
    let found = sub.join("a.pdf").display().to_string();
    wait_shown(cx, &found, true);
    screen::click(cx, &found);
    let moved = sub.join("a.pdf");
    wait_notes(cx, "reconectat", |notes| {
        comments(notes.vault(), &moved) == [["unu"]]
    });
    wait_shown(cx, &t!("projects.find"), false);
}

#[gpui::test]
fn a_missing_file_is_marked_or_taken_out(cx: &mut TestAppContext) {
    let bench = Bench::new(&["P"], &["a.pdf"]);
    bench.sent(0, "a.pdf", "unu");
    std::fs::remove_file(bench.file("a.pdf")).expect("șters");
    let (_ws, view, cx) = bench.open(cx);
    select_project(&bench, &view, cx);
    wait_shown(cx, &t!("projects.mark_missing"), true);
    screen::click(cx, &t!("projects.mark_missing"));
    cx.run_until_parked();
    cx.simulate_input("șters intenționat");
    cx.simulate_keystrokes("enter");
    wait_notes(cx, "marcat", |notes| notes.vault().notes[0].missing);
    wait_shown(cx, &t!("projects.mark_missing"), false);
    let last = bench.on_disk().notes[0].comments.last().cloned();
    assert!(last.is_some_and(|c| c.ends_with("șters intenționat")));
    // Scoaterea cere confirmare.
    screen::click(cx, &t!("projects.remove"));
    cx.run_until_parked();
    assert!(bench.on_disk().has_notes());
    screen::click(cx, &t!("projects.remove"));
    wait_notes(cx, "scos", |notes| !notes.vault().has_notes());
    assert!(bench.vault.path().join(".vfm/scoase").is_dir());
}

#[gpui::test]
fn a_project_is_exported(cx: &mut TestAppContext) {
    let bench = Bench::new(&["P"], &["a.pdf"]);
    bench.sent(0, "a.pdf", "unu");
    let dest = tempfile::tempdir().expect("folder temporar");
    bench
        .shell
        .picks
        .lock()
        .push(Some(dest.path().to_path_buf()));
    let (_ws, view, cx) = bench.open(cx);
    select_project(&bench, &view, cx);
    screen::click(cx, &t!("projects.export"));
    wait_shown(cx, &t!("projects.export_show"), true);
    assert_eq!(
        std::fs::read_to_string(dest.path().join("P/Fisiere/a.pdf")).expect("copiat"),
        "a.pdf"
    );
}

#[gpui::test]
fn links_follow_what_vfm_renames(cx: &mut TestAppContext) {
    let bench = Bench::new(&["P"], &["a.pdf"]);
    bench.sent(0, "a.pdf", "unu");
    let (_ws, _view, cx) = bench.open(cx);
    let (old, new) = (bench.file("a.pdf"), bench.file("nou.pdf"));
    std::fs::rename(&old, &new).expect("redenumit");
    let pair = [(old, new.clone())];
    cx.update(|_, cx| crate::workspace::follow_own_renames(&pair, cx));
    wait_notes(cx, "linkul a urmat", |notes| {
        comments(notes.vault(), &new) == [["unu"]]
    });
}

#[gpui::test]
fn a_file_moves_into_the_project_when_asked(cx: &mut TestAppContext) {
    let bench = Bench::new(&["P"], &["a.pdf"]);
    let (_ws, view, cx) = bench.open(cx);
    right_click(&view, cx, Some(0));
    run_command(&view, cx, MenuCommand::SendToProject);
    screen::click(cx, "P");
    wait_shown(cx, &t!("projects.move_in"), true);
    screen::click(cx, &t!("projects.move_in"));
    cx.run_until_parked();
    screen::click(cx, &t!("projects.send"));
    wait_shell_in(cx, "mutarea e cerută", || {
        !bench.shell.ops.lock().is_empty()
    });
    let dest = bench.vault.path().join("Proiecte/P/Fisiere");
    assert!(dest.is_dir());
    let ops = bench.shell.ops.lock().clone();
    assert_eq!(
        ops,
        [crate::shell::FileOp::Move {
            sources: vec![bench.file("a.pdf")],
            dest
        }]
    );
}
