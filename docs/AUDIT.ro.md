# Audit de încredere: Arke (fork VCC)

**Data:** 17 decembrie 2026
**Cod verificat:** commit `668e68e` (identic cu originalul Koimsurai/Arke la acea dată)
**Întrebarea:** trimite aplicația date undeva fără să știi? Ce schimbă în sistem?

## Pe scurt

**Nu am găsit nimic care să trimită date pe ascuns.** Nu există telemetrie, analytics,
raportare automată de crash-uri sau vreo conexiune făcută fără un motiv vizibil pentru tine.

Singura conexiune pe care aplicația o face din proprie inițiativă este **verificarea de
update-uri pe GitHub**. Ea există **doar** dacă la compilare se setează variabila
`ARKE_RELEASES_REPO`. Build-ul nostru (`.github/workflows/build-vcc.yml`) n-o setează, deci
**în executabilul nostru verificarea de update-uri nu există deloc**.

Cum am lucrat: am căutat în tot codul (963 de fișiere Rust, ~626.000 de linii) fiecare loc
care deschide o conexiune, pornește un program, scrie în registry sau instalează ceva, apoi
am citit codul din jurul fiecăruia. Nu am citit fiecare linie din proiect. Pentru fiecare
concluzie dau fișierul și linia, ca să poți verifica singur.

---

## 1. Rețea: tot ce iese din calculator

### 1.1 Verificarea de update-uri (singura automată): OPRITĂ în build-ul nostru

- `crates/app/build.rs`, liniile 305–309: citește `ARKE_RELEASES_REPO`; dacă lipsește, rămâne gol.
- `crates/app/src/build_info.rs`, linia 8: valoarea e „înghețată” în executabil la compilare.
- `crates/app/src/update.rs`, liniile 276–283: `check()` se oprește imediat dacă valoarea e
  goală, fără nicio cerere în rețea.
- `crates/app/src/update_quiet.rs`, liniile 98 și 904: verificarea automată (cam o dată pe
  oră în build-urile oficiale) rulează doar dacă există un repo de release-uri.
- `crates/app/src/whats_new.rs`, linia 198: descărcarea notelor de versiune traduse are loc
  doar după ce s-a găsit un update, ceea ce la noi nu se întâmplă niciodată.

În build-urile oficiale, ce pleacă spre GitHub e doar `User-Agent: Arke/<versiune>`
(`crates/app/src/platform/http.rs`, linia 9) plus adresa ta IP, ca la orice pagină web.
Update-urile descărcate sunt verificate cu semnătura autorului înainte de instalare
(`update.rs`, linia 617).

### 1.2 Conexiuni pornite de tine

| Ce | Când | Unde în cod |
| --- | --- | --- |
| Test pe portul 445 (SMB) | Când deschizi un share de rețea, ca să afli repede dacă serverul e căzut | `crates/core/src/net.rs`, liniile 1–8 și 307 |
| SFTP | Doar dacă adaugi tu o locație SFTP. Cheia serverului e confirmată de tine la prima conectare. | `crates/remote/src/sftp.rs`, liniile 75 și 137 |
| WebDAV | Doar dacă adaugi tu o locație WebDAV | `crates/remote/src/dav.rs`, `crates/remote/src/http.rs` |
| Deschidere link-uri | Când dai click pe un link într-un Markdown, se deschide browserul tău | `crates/app/src/explorer/markdown_view.rs`, linia 468 |

### 1.3 Ce NU face

- **Raportarea de bug-uri** doar copiază textul raportului în clipboard; nu trimite nimic
  (`crates/app/src/workspace/report_page.rs`, linia 753).
- **Preview-ul Markdown** nu încarcă imagini de pe internet, doar fișiere locale din
  același folder (`crates/app/src/explorer/preview/load.rs`, liniile 409–418). Asta contează:
  imaginile de pe internet sunt o metodă clasică de a afla cine a deschis un fișier.
- **Preview-ul SVG** refuză fișierele care trimit spre resurse externe (`load.rs`, linia 211).
- **Jurnalul de crash-uri** se scrie local, în `%LOCALAPPDATA%\Arke`, și nu pleacă nicăieri.

### 1.4 Biblioteci care pot folosi rețeaua

Din cele 936 de biblioteci din `Cargo.lock`, doar acestea pot face conexiuni: `russh` și
`tokio` (pentru SFTP), `ureq` și `rustls` (pentru HTTP, doar pe Linux). Pe Windows,
HTTP-ul trece prin WinHTTP, componenta Windows. Nu există biblioteci de telemetrie
(Sentry, OpenTelemetry, PostHog etc.).

---

## 2. Ce schimbă în sistem

Autorul descrie totul în `docs/system-changes.md`; am verificat că afirmațiile de acolo
se potrivesc cu codul.

### 2.1 Registry: doar dacă activezi „Open folders in Arke”

- Toate scrierile în registry trec printr-un singur fișier,
  `crates/platform/src/windows/registry.rs`. Acesta are o „a doua încuietoare” (liniile
  34–45): refuză orice cheie din afara `Software\Classes`, deci nu poate atinge alte zone
  din registry, nici din greșeală.
- În afara acestui fișier nu există nicio altă scriere în registry.
- Nu folosește cheile `Run` pentru pornire automată, nu creează Scheduled Tasks și nu
  modifică firewall-ul sau Defender-ul. Opțiunea de pornire automată e un shortcut în
  folderul Startup, la vedere.
- Ce era înainte se salvează în `%APPDATA%\Arke\folder-handler-backup.json` și se pune
  înapoi la dezactivare sau cu `arke --restore-explorer`.

### 2.2 Serviciul de indexare: doar dacă îl instalezi tu

Opțiunea e Settings › Search › Live updates și cere drepturi de administrator. Serviciul
rulează ca SYSTEM și citește doar tabela de fișiere NTFS (nume, mărimi, date), nu și
conținutul fișierelor.

Comunicarea cu aplicația e bine protejată (`crates/indexd/src/server.rs`):

- liniile 134–150: canalul de comunicare (named pipe) e accesibil doar contului SYSTEM și
  utilizatorilor permiși explicit;
- linia 169: `PIPE_REJECT_REMOTE_CLIENTS` blochează conexiunile din rețea.

**Recomandare:** pe laptopul de la serviciu, nu instala serviciul. Căutarea merge și fără
el, doar mai lent la prima indexare.

### 2.3 Hook-ul de tastatură: doar cu „Win+E deschide Arke”

`crates/platform/src/windows/e_hook.rs`, linia 760: un hook de tastatură
(`WH_KEYBOARD_LL`) care se instalează **doar** dacă activezi atât „Open folders in Arke”,
cât și „Win+E and the File Explorer icon open Arke too”. Codul reacționează doar la tasta E apăsată cu tasta Windows
(liniile 218–250) și nu înregistrează ce scrii. În jurnal ajung doar momentele și
durata, nu tastele.

**Recomandare:** nu activa opțiunea pe laptopul de la serviciu. Antivirusurile de firmă
privesc cu suspiciune orice hook de tastatură, chiar și unul nevinovat ca acesta.

### 2.4 Programe pe care le pornește

- Toate apelurile la `cmd` pe care le-am găsit sunt în teste, cu o singură excepție: la
  dezinstalare, `cmd.exe` șterge executabilul după ce Arke se închide
  (`crates/app/src/uninstall.rs`, liniile 417–440). E metoda standard pe Windows, pentru
  că un program nu se poate șterge singur cât rulează.
- Restul sunt lucruri cerute de tine (deschide un fișier cu programul lui, „Open in
  Terminal”, Disk Cleanup) sau copii ale lui Arke însuși, care rulează separat ca să
  izoleze extensiile shell ale altor programe (`shell_host.rs`, `thumb_host.rs`).
- PowerShell e pornit doar de „Open in Terminal”. Asta e verificat chiar de testele
  proiectului (`crates/app/src/tests/source_checks.rs`).

---

## 3. Lanțul de compilare

- Scripturile de build nu descarcă nimic de pe internet. Singurele programe pe care le
  pornesc sunt `git` (ca să afle commit-ul) și `fxc.exe`, compilatorul de shadere DirectX
  din Windows SDK.
- `.cargo/config.toml` ignoră versiunile de biblioteci publicate în ultimele 7 zile. E o
  protecție bună: o versiune compromisă are timp să fie descoperită și retrasă.
- Versiunea Rust e fixată (`rust-toolchain.toml`, 1.100.0), iar dependențele sunt blocate
  în `Cargo.lock`. Build-ul nostru folosește `--locked`, deci compilează exact ce a fost
  verificat.

---

## 3b. Dependența nouă: parser-ul CATIA (VCC, 18 decembrie 2026)

Pentru imaginile pieselor CATIA, Arke folosește acum crate-ul `port` din fork-ul
`vlad0cazacu-stack/catpart-parser` (Apache-2.0), fixat pe commit-ul `7281c94` în
`Cargo.toml`. Verificat:

- **Nu folosește rețeaua, nu pornește procese și nu citește variabile de mediu.** Nu are
  `std::net`, `std::process` sau `std::env::var` în cod.
- **Nu scrie fișiere** pe calea folosită de Arke (`export_data`). Singura scriere din crate e
  în funcția pentru linia de comandă (`build_export`), pe care Arke nu o apelează.
- **Nu conține cod `unsafe`**, deci un fișier stricat nu poate corupe memoria. O eventuală
  panică e prinsă în `crates/formats/src/catia.rs`, iar piesa își păstrează iconița.
- Aduce o singură bibliotecă externă nouă, `serde-wasm-bindgen` 0.6.5. Celelalte
  (`serde`, `serde_json`, `wasm-bindgen`, `js-sys`) erau deja în `Cargo.lock`.
- `deny.toml` permite explicit doar acest repository Git, iar build-ul folosește `--locked`.

## 3b-2. Dependența nouă: cititorul STEP (VCC, 18 decembrie 2026)

Pentru imaginile fișierelor STEP, Arke folosește crate-ul `step2glb-core` din fork-ul
`vlad0cazacu-stack/step2glb__` (MIT; originalul e `vegarringdal/step2glb`), fixat pe un commit în
`Cargo.toml`, fără partea opțională în C++ (`default-features = false`). Verificat:

- **Nu folosește rețeaua și nu pornește procese.** Nu are `std::net` sau `std::process`.
- **Nu deschide fișiere** pe drumul folosit de Arke: Arke îi dă conținutul deja citit
  (`StepFile::parse`). Funcția care deschide singură un fișier (`StepFile::open`) nu e apelată.
- **Cod `unsafe`:** doar trei conversii de tablouri de numere în octeți, folosite la scrierea
  fișierelor GLB, pe care Arke nu o face. Citirea prin `memmap2` (tot `unsafe`) e în partea
  opțională, oprită.
- Aduce două biblioteci mici, ambele în Rust: `md5` și `tess2-rust` (copia „fail-soft” din
  același fork, prin `[patch.crates-io]`). `tess2-rust` citește variabila de mediu `TESS_TRACE`,
  doar ca să afișeze mesaje de depanare.
- Toate trei sunt pe lista strictă a pazei de rețea (`tools/vcc/net_guard.py`): orice apel de
  rețea apărut în ele oprește compilarea.
- O eventuală panică e prinsă în `crates/formats/src/step.rs`, iar fișierul își păstrează iconița.

## 3c. Fără rețea: două straturi de protecție (VCC, 18 decembrie 2026)

**Stratul 1, în cod:**

- **Un robinet unic,** `network_allowed()`, în `crates/core/src/net.rs`. Îl întreabă toate
  cele șase locuri care pot deschide conexiuni:

  | Loc | Ce deschide |
  | --- | --- |
  | `crates/core/src/net.rs` | testul pe portul 445 al share-urilor |
  | `crates/platform/src/windows/net.rs` | căutarea numelor de servere |
  | `crates/platform/src/windows/http.rs` | descărcări HTTP (Windows) |
  | `crates/platform/src/linux/http.rs` | clientul HTTP (Linux) |
  | `crates/remote/src/http.rs` | WebDAV |
  | `crates/remote/src/sftp.rs` | SFTP |

- **Robinetul e închis la compilare.** Se deschide doar cu `ARKE_VCC_NETWORK=on`, iar
  build-ul nostru setează explicit `off`.
- **Share-urile de rețea merg în continuare.** Fără testul pe portul 445, Arke așteaptă
  răspunsul Windows, care face singur conexiunea SMB.
- **Paza din build** (`tools/vcc/net_guard.py`, rulată înainte de fiecare build) oprește
  build-ul dacă:
  1. apare un apel de rețea în codul lui Arke în afara celor șase locuri, sau unul dintre ele
     nu mai întreabă robinetul;
  2. parser-ul CATIA conține orice apel de rețea;
  3. o bibliotecă livrată conține apeluri de rețea și nu e pe lista verificată (fiecare are
     motivul scris lângă). Se verifică ce intră efectiv în program (`cargo tree` pentru
     arke.exe și serviciul de indexare): pe Windows sunt 450 de biblioteci.
- **Testat:** paza prinde un apel nou în `catia.rs`, un loc care nu mai întreabă robinetul și o
  bibliotecă scoasă de pe listă.
- **Limita:** paza citește textul sursă. Nu prinde un apel ascuns, de exemplu o funcție de
  sistem încărcată după nume la rulare. Pentru asta există stratul 2.

**Stratul 2, în sistemul de operare (garanția completă):**

- **Windows:** `tools/vcc/firewall-windows.ps1 -ExePath ...\arke.exe`, rulat ca administrator.
  Blochează orice conexiune a lui `arke.exe`, inclusiv a bibliotecilor și componentelor Windows
  din procesele lui. Share-urile merg în continuare: SMB-ul îl face procesul System. Regula se
  scoate cu `-Remove`.
- **Linux:** `tools/vcc/arke-fara-retea.sh` pornește Arke într-o rețea izolată, prin
  bubblewrap, fără drepturi de root.

## 4. Ce nu acoperă acest audit

- Nu am citit fiecare din cele 626.000 de linii. Am verificat toate locurile care pot
  ieși din aplicație: rețea, registry, procese, servicii și hook-uri.
- Nu am auditat cele 936 de biblioteci externe în sine, ci doar care dintre ele pot folosi
  rețeaua.
- Când tragem modificări noi din proiectul original, auditul trebuie reluat pe ce s-a
  schimbat.

## 5. Recomandări de utilizare

1. Folosește build-ul nostru. Fără `ARKE_RELEASES_REPO`, aplicația nu iese singură în
   rețea.
2. Testează întâi într-o mașină virtuală.
3. Pe laptopul de la serviciu, lasă oprite „Open folders in Arke”, opțiunea pentru Win+E și
   serviciul de indexare.
