# Harta proiectului Arke

Un ghid în română pentru cine vrea să înțeleagă cum e construit Arke, fără să citească
626.000 de linii. Detaliile complete sunt în `docs/architecture.md`, în engleză.

## 1. Imaginea de ansamblu

Arke e împărțit în **10 crate-uri**, adică biblioteci Rust separate. Seamănă cu un
ansamblu CATIA împărțit în sub-ansamble: fiecare are rolul lui, iar dependențele merg
**într-o singură direcție**, de sus în jos. Compilatorul impune regula: un crate nu poate
folosi ce e deasupra lui.

```
                       ┌──────────────┐
                       │   arke-app   │  aplicația: ferestre, tab-uri, setări (284k linii)
                       └──────┬───────┘
        ┌──────────────┬──────┴───────┬──────────────┐
        ▼              ▼              ▼              ▼
  ┌──────────┐  ┌─────────────┐  ┌────────────┐  ┌────────────┐
  │ arke-ui  │  │arke-platform│  │arke-indexd │  │ arke-video │
  │ butoane, │  │ discuția cu │  │ serviciul  │  │  (video,   │
  │ teme     │  │ Windows     │  │ de căutare │  │   Linux)   │
  └────┬─────┘  └──────┬──────┘  └─────┬──────┘  └────────────┘
       │               ▼               │
       │        ┌─────────────┐        │
       │        │ arke-remote │        │
       │        │ SFTP/WebDAV │        │
       │        └──────┬──────┘        │
       └───────────────┼───────────────┘
                       ▼
                ┌─────────────┐
                │  arke-core  │  modelul de date: foldere, sortare, index, arhive (60k)
                └──────┬──────┘
                       ▼
                ┌──────────────┐
                │ arke-formats │  citirea formatelor de fișiere: Office, Markdown, EXIF (9k)
                └──────────────┘
```

## 2. Fiecare crate, pe scurt

| Crate | Folder | Linii | Ce face | Analogie |
| --- | --- | --- | --- | --- |
| `arke-formats` | `crates/formats` | 9k | Citește formate de fișiere: Word/Excel/PowerPoint, Markdown, EXIF din poze, thumbnail-uri din PSD/AI | Bibliotecă de citire, ca un import STEP |
| `arke-notes` | `crates/notes` | 1k | Formatul changelog-ului | Arhiva de modificări |
| `arke-core` | `crates/core` | 60k | Inima logică: lista de fișiere dintr-un folder, sortare, filtre, indexul de căutare, arhive zip/7z | Modelul de date, fără nicio interfață |
| `arke-remote` | `crates/remote` | 7k | SFTP și WebDAV, prezentate ca niște foldere obișnuite | Adaptor de rețea |
| `arke-ui` | `crates/ui` | 16k | Sistemul de design: butoane, culori, iconițe, animații | Biblioteca de componente standard |
| `arke-platform` | `crates/platform` | 80k | Tot ce vorbește cu sistemul de operare: copiere, Recycle Bin, meniul contextual, registry | Interfața cu „mașina” (Windows sau Linux) |
| `arke-indexd` | `crates/indexd` | 9k | Serviciul opțional care ține indexul de căutare la zi | Un proces separat, ca un licence server |
| `arke-video` și `arke-video-host` | `crates/video*` | 3k | Redarea video în preview, doar pe Linux | — |
| `arke-app` | `crates/app` | 284k | Aplicația propriu-zisă: tot ce vezi pe ecran și legătura între toate de mai sus | Ansamblul final |

## 3. Cum circulă datele când deschizi un folder

```
 Tu dai click pe un folder
        │
        ▼
 explorer.rs (firul UI)  ──cere──▶  DirService (fir de fundal)
        ▲                              │ citește discul prin trait-ul `Fs`
        │                              ▼
        │                        arke-core / fs.rs
        │                              │
        └────── canal flume ◀──────────┘  rezultatele vin înapoi pe bucăți
                (handle_event)
```

**Regula de aur a proiectului:** firul care desenează interfața **nu atinge niciodată
discul**. Orice citire se face pe un fir separat, iar rezultatele vin înapoi printr-un
„canal” (`flume`). De aceea aplicația nu îngheață când un share de rețea nu răspunde.
Regula e verificată automat: în build-urile de debug, o citire de pe firul UI oprește
aplicația (`crates/core/src/fs.rs`).

## 4. Unde găsești ce

### Interfața (`crates/app/src`)

| Ce cauți | Unde |
| --- | --- |
| Pornirea aplicației, argumentele din linia de comandă | `main.rs` (doar 9 linii) → `lib.rs` |
| Fereastra: bara laterală, tab-urile | `workspace.rs`, `workspace/` |
| Un tab: toolbar, lista de fișiere, bara de stare | `explorer.rs`, `explorer/` |
| **Panoul de preview și Quick Look** | `explorer/preview.rs`, `explorer/preview/` |
| Meniul contextual (click dreapta) | `explorer/menu/` |
| Setările (salvate în `%APPDATA%\Arke\settings.json`) | `settings.rs`, `workspace/settings_panel/` |
| Thumbnail-uri și iconițe | `media.rs` |
| Căutarea globală | `global_search.rs` |
| Update-uri (oprite în build-ul nostru) | `update.rs`, `update_quiet.rs` |
| Dezinstalarea | `uninstall.rs` |
| Textele din interfață, în toate limbile | `crates/app/locales/` |

### Logica (`crates/core/src`)

| Ce cauți | Unde |
| --- | --- |
| Starea unui folder și modificările lui | `model.rs` |
| Accesul la disc (și varianta falsă pentru teste) | `fs.rs` |
| Sortare și filtre | `sort.rs`, `filter.rs` |
| Indexul de căutare | `index.rs`, `index/` |
| Arhive | `archive.rs`, `archive/` |
| Tipuri de fișiere (după extensie) | `filetype.rs` |
| Decodarea thumbnail-urilor | `thumbs.rs` |

## 5. Preview-ul CATIA (făcut) și unde ar intra STEP

**CATPart, implementat în VCC (18 decembrie 2026).** O piesă `.CATPart` primește o imagine 3D,
atât în panoul de preview, cât și ca thumbnail în lista de fișiere. Drumul prin cod:

1. `crates/core/src/filetype.rs`: extensia `catpart` e un `DesignFile::Catia`, ca PSD-ul
   sau AI-ul. Piesele mai mari de 128 MB (`MAX_CATIA_SOURCE`) își păstrează iconița.
2. `crates/core/src/thumbs.rs`, `design_thumbnail`: citește fișierul întreg și cere imaginea.
3. `crates/formats/src/catia.rs`: parser-ul scoate triunghiurile, iar un rasterizator cu
   z-buffer desenează piesa izometric, pe fundal transparent. Modulul e comentat pe larg în
   română, pas cu pas.
4. Panoul de preview (`preview/load.rs`) și lista (`media.rs`) folosesc același drum ca
   PSD-ul, fără alte modificări.

**CATProduct, implementat în VCC (18 decembrie 2026).** Un ansamblu nu conține geometrie, doar
trimiteri la fișierele pieselor și pozițiile lor. Arată poza mică (130 × 110 pixeli, cu fundalul
albastru din CATIA) pe care CATIA o salvează în fiecare document, aceeași ca în File > Open din
CATIA: `DesignFile::CatiaProduct` în `filetype.rs`, `embedded_preview` în
`crates/formats/src/catia.rs`. Aceeași poză e și rezerva unei piese a cărei plasă de triunghiuri
nu poate fi citită. Desenarea ansamblului din piesele lui așteaptă ca parser-ul să citească
pozițiile pieselor (vezi [DECIZII.ro.md](DECIZII.ro.md), D-003).

**STEP, implementat în VCC (18 decembrie 2026).** Un fișier `.stp` sau `.step` primește o imagine
3D, ca o piesă CATIA, cu piesele ansamblului la locul lor și cu culorile din fișier:

1. `crates/core/src/filetype.rs`: extensiile `stp` și `step` sunt un `DesignFile::Step`.
   Fișierele mai mari de 64 MB (`MAX_STEP_SOURCE`) își păstrează iconița.
2. `crates/formats/src/step.rs`: biblioteca `step2glb` citește fișierul și transformă suprafețele
   în triunghiuri, apoi desenatorul din `catia.rs` face imaginea. Modulul e comentat în română.
3. Timpi pe fișierele de test: 0,01–2,4 s pentru miniatură (256 px), 0,2–3,9 s pentru imaginea
   mare din panoul de preview (1600 px), cel mai lent fiind un ansamblu de 17 MB.

### Ce urmează (planul inițial pentru preview)

Preview-ul alege ce afișează după tipul fișierului, în funcția `load()` din
`crates/app/src/explorer/preview/load.rs` (linia 566). Un tip nou de fișier înseamnă:

1. **Recunoașterea extensiei** (`.stp`, `.step`, `.CATPart`, `.CATProduct`) în
   `crates/core/src/filetype.rs`.
2. **Un cititor** în `crates/formats/src/`, de exemplu `step.rs`, după modelul lui
   `design.rs`, care scoate thumbnail-ul din fișierele PSD fără Photoshop.
3. **Afișarea** în `load()` și în panoul de preview.

Ce putem afișa realist:

- **STEP** e un fișier text. Header-ul conține numele produsului, sistemul CAD care l-a
  exportat, data și schema (AP203/AP214/AP242). Asta e ușor de afișat. Un preview 3D
  adevărat ar fi un proiect separat, mult mai mare.
- **CATPart și CATProduct** sunt fișiere binare proprietare. Verificat: aproape toate conțin
  o poză de previzualizare de 130 × 110 (357 din 371 de fișiere de test), folosită acum la
  ansambluri.
- **Bonus deja existent:** pentru tipurile la care Windows are un „thumbnail provider”
  înregistrat, Arke îl folosește (`media.rs`). Pe un calculator cu CATIA instalat, s-ar
  putea ca fișierele CATIA să aibă deja thumbnail-uri. De verificat.

## 5b. Pagina „Disk space” (VCC, 18 decembrie 2026)

Unde se duce spațiul unui folder sau al unui disc, în stilul WinDirStat: o hartă în care fiecare
fișier e un dreptunghi cu aria proporțională cu mărimea. Se deschide din meniul de clic dreapta
(„Disk space”), pe un folder, pe un disc sau pe fundalul folderului afișat, într-un tab al ei.

Drumul prin cod:

1. **Meniul:** `crates/app/src/explorer/menu/build.rs` adaugă intrarea, `menu.rs` comanda
   `MenuCommand::DiskSpace`, iar `menu/commands.rs` trimite `ExplorerEvent::DiskSpace` ferestrei
   (`workspace/events.rs`), care deschide pagina (`Workspace::open_space`).
2. **Scanarea:** `crates/core/src/space_map.rs`, pe un fir de fundal, cu progres și Stop. Construiește
   arborele cu mărimi, legenda pe extensii (cu o grupă separată pentru fișierele CAD) și cele mai
   mari fișiere. Linkurile și junction-urile nu sunt urmate, iar folderele care nu se pot citi sunt
   numărate și arătate sub legendă.
3. **Așezarea hărții:** `crates/core/src/treemap.rs`, algoritmul „squarified”: dreptunghiuri cât
   mai apropiate de pătrat, folderele ca rame în jurul conținutului lor.
4. **Pagina:** `crates/app/src/workspace/space_page.rs`: harta (mouse peste ea arată calea, clic
   selectează, dublu clic intră în folder, Backspace sau Up iese), breadcrumb, Rescan, panoul din
   dreapta (selecția, legenda cu evidențiere la clic, cele mai mari fișiere).
5. **Ștergerea:** doar în Coșul de reciclare, după o confirmare în pagină, prin fluxul obișnuit al lui
   Arke (`Explorer::delete_dropped`: întrebările lui și Undo). Dreptunghiul dispare de pe hartă
   doar după ce pagina vede, pe un fir de fundal, că fișierul chiar nu mai e pe disc.
6. **Textele:** `crates/app/locales/space.yml`, în toate cele 11 limbi.

## 5c. Numele programului: VFM (VCC, 22 decembrie 2026)

Programul se numește VFM (Vlad File Manager); decizia e D-006. Numele interne din cod au rămas
`arke` (crate-urile `arke-*`, `arke_core::...`): nu le vede nimeni, iar așa e ușor de adus
modificări din Arke. Unde stă identitatea lui VFM:

| Ce | Unde |
|---|---|
| Numele exe-ului (`vfm.exe`) | `crates/app/Cargo.toml` (`[[bin]]`), `crates/app/build.rs`, `.github/workflows/build-vcc.yml` |
| Informațiile de versiune ale exe-ului | `crates/app/arke.rc` |
| Folderele de date și jurnalul | `crates/platform/src/paths.rs` (`APP_DIR`, `vfm.log`) |
| Țeava copiei rezidente | `crates/app/src/platform/windows/pipe.rs` |
| ID-ul din bara de activități | `crates/platform/src/windows/app_id.rs` (`INSTALLED`) |
| Clasa COM și marcajul din registry | `crates/core/src/folder_handler.rs` (`ARKE_CLSID`), `folder_handler/machine.rs`, `crates/app/src/platform/windows/folder_com.rs` |
| Dezinstalarea și celelalte copii | `crates/app/src/uninstall.rs` |
| Serviciul de căutare | `crates/indexd/src/proto.rs`, `crates/indexd/src/install.rs` |
| Parolele salvate | `crates/remote/src/creds.rs` (`TARGET_PREFIX`) |
| Titlul ferestrei, tray, About | `workspace/pages.rs`, `platform/src/windows/tray.rs`, `settings_panel/about.rs` |
| Textele, în 11 limbi | `crates/app/locales/*.yml` |
| Iconița | `crates/app/assets/brand/arke.svg` și `arke-small.svg`; `cargo run -p genicon` refăce `.ico`, PNG-urile și imaginile installerului |
| Installerul | `installer/arke.iss` |

## 5d. Proiecte și notițe, comune cu Obsidian (VCC, 25 decembrie 2026)

„Trimite la proiect” și notițele de sub miniatură; decizia e D-007, iar ghidul de folosire e
[PROIECTE.ro.md](PROIECTE.ro.md). Datele stau numai în notițele markdown din vault: VFM nu are o bază
de date a lui.

| Ce | Unde |
|---|---|
| Textul unei notițe: antet, blocuri, comentarii | `crates/core/src/project_notes/format.rs` |
| Citirea vault-ului, starea linkurilor | `crates/core/src/project_notes/vault.rs` |
| Tot ce scrie pe disc: trimitere, comentarii, reconectare, export | `crates/core/src/project_notes/actions.rs` |
| Notițele ținute la zi în aplicație (recitire, urmărirea vault-ului) | `crates/app/src/project_notes.rs` |
| Fereastra „Send to project” | `crates/app/src/project_send.rs` |
| Panoul de sub miniatură | `crates/app/src/project_panel.rs` |
| Semnul din lista de fișiere | `crates/app/src/explorer/view/decor.rs`, `list.rs` |
| Linkurile care urmează redenumirile și mutările din VFM | `crates/app/src/follow_rename.rs`, `explorer/ops.rs` |
| Textele, în 11 limbi | `crates/app/locales/projects.yml` |
| Pluginul Obsidian (JavaScript, fără compilare) | `obsidian/vfm-proiecte/` |
| Testele | în fiecare fișier din `project_notes/`, `crates/app/src/tests/project_notes.rs`, `obsidian/test/` |

Drumul unui comentariu scris în VFM: panoul cere scrierea de la `NotesStore`, care o face pe un fir de
fundal prin `actions`. Acolo notița e recitită, i se păstrează o copie în `.vfm/copii`, se schimbă doar
blocul comentariilor și fișierul e înlocuit dintr-o mișcare. Apoi vault-ul e recitit și panoul se
redesenează. O schimbare făcută în Obsidian ajunge la fel, prin urmărirea folderului.

Forma notițelor e fixată în `obsidian/test/proiect-nou.md` (cea principală) și `fisier-trimis.md` (a
unui fișier), pe care le citesc și testele pluginului, și cele din Rust: dacă o parte se schimbă fără
cealaltă, pică un test.

Lista fișierelor din notița proiectului nu e scrisă nicăieri: pluginul o desenează în locul blocului
`vfm-fisiere`, din notițele fișierelor. Doar la export o scrie VFM ca text (`format::with_list`).

## 6. Cuvinte de știut

| Termen | Ce înseamnă |
| --- | --- |
| **crate** | o bibliotecă Rust, cu un `Cargo.toml` propriu |
| **GPUI** | framework-ul de interfață al editorului Zed; desenează totul pe placa video |
| **trait** | o „interfață” în Rust: un set de funcții pe care mai multe tipuri le pot implementa (de exemplu `Fs`: discul real sau unul fals pentru teste) |
| **fir de fundal (thread)** | un al doilea „muncitor” care lucrează în paralel cu interfața |
| **`unsafe`** | cod Rust care apelează direct funcții Windows; proiectul cere un comentariu `// SAFETY:` la fiecare bloc de acest fel |
| **`#[cfg(windows)]`** | cod compilat doar pentru Windows |
| **MFT / USN journal** | tabela de fișiere NTFS și jurnalul ei de modificări; de aici citește indexul |
