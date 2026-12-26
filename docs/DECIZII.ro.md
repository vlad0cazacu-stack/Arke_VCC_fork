# Jurnal de decizii: VFM, fork-ul VCC al lui Arke

Deciziile importante ale proiectului, cea mai nouă prima. Fiecare intrare spune ce am
ales, dintre ce variante și de ce, ca să nu reluăm discuția de la zero.

---

## D-007: Proiecte și notițe, comune între VFM și Obsidian (24 decembrie 2026)

**Status:** acceptată

**Context:** fișierele unui proiect stau în multe foldere, iar notițele despre ele stau în Obsidian,
unde task-urile sunt organizate pe o tablă Kanban. Lipsește legătura: din fișier să ajungi la notițe
și din notițe la fișier, cu urma de unde vine o informație („numărul ăsta e din proiectul 1”), nu din
memorie sau dintr-un chat cu un coleg.

**Decizia:**

- **Proiectul se naște în Obsidian.** Un card nou pe tabla Kanban (de exemplu „Proiect 1”) face,
  printr-un plugin mic al nostru, un folder cu același nume în vault, cu o notiță principală. Cardul
  devine link spre ea. Când cardul ajunge la „Done”, folderul rămâne pe loc, ca să poată fi linkuit
  din alte proiecte.
- **„Trimite la proiect” în VFM.** Din clic dreapta pe fișiere se deschide o fereastră în care bifezi
  proiectele și poți scrie un comentariu. În folderul proiectului apare câte o notiță pentru fiecare
  fișier: linkul spre fișier și comentariul.
- **Fișierele rămân unde sunt.** Un CATProduct își caută piesele după cale, deci fișierele CATIA nu se
  mută niciodată. Pentru fișierele care stau singure (PDF, poze, STEP), mutarea în folderul
  proiectului e o bifă, nebifată din start.
- **Aceleași notițe în ambele părți.** VFM arată notița în panoul de previzualizare, sub miniatură,
  câte un bloc pentru fiecare proiect: comentariul (care se poate edita acolo) și ce ai mai scris în
  Obsidian. În lista de fișiere, un semn mic arată care fișiere au notițe.
- **Scriere sigură.** VFM scrie doar în blocul lui din notiță, recitește fișierul înainte să scrie și
  păstrează o copie a notiței dinainte. Dacă textul s-a schimbat între timp în Obsidian, se păstrează
  amândouă variantele.
- **Linkuri rupte.** Când redenumirea sau mutarea se face din VFM, notițele se actualizează singure.
  Altfel, linkul apare cu roșu, cu trei variante: reconectare (VFM caută un fișier cu același nume și
  aceeași mărime, sau îl alegi tu), marcare ca lipsă, cu o notă, sau scoatere din proiect.
- **Export:** tot ce e legat de un proiect, copiat într-un singur folder, împreună cu notițele.

Cum se folosește: [PROIECTE.ro.md](PROIECTE.ro.md).

### De ce

- Notițele sunt fișiere markdown simple. VFM le citește și le scrie direct, fără rețea și fără să
  depindă de Obsidian: dacă renunțăm la el, notițele rămân.
- Un singur text, într-un singur loc, nu poate să difere între cele două programe.
- Vor fi zeci de fișiere pe proiect, nu sute: VFM recitește notițele când se schimbă ceva în vault,
  fără o bază de date separată.

### Variante respinse

- **Mutarea tuturor fișierelor în vault:** ar rupe ansamblurile CATIA.
- **Alegerea notiței la fiecare trimitere, printr-un plugin Obsidian** (ideea de dinainte): cere ca
  Obsidian să fie pornit și nu aduce notițele înapoi în VFM.

### De ținut minte

- Din Windchill nu se linkuiește fișierul din workspace, pentru că workspace-ul se șterge periodic; în
  notiță se scrie numărul piesei.
- Vault-ul cu notițe de la muncă nu se sincronizează în niciun cloud.
- Un ansamblu CATIA nu spune, într-un fel pe care să-l putem citi, ce piese are (verificat pe 8
  ansambluri). Exportul conține deci doar fișierele trimise la proiect și avertizează la ansambluri.
- Fișierele CAD legate între ele (piese, ansambluri, desene) nu au bifa de mutare deloc; STEP, PDF și
  pozele o au.
- Un comentariu e un singur rând; textele lungi se scriu în Obsidian, în aceeași notiță.
- Exportul face un folder. Pentru zip e comanda obișnuită din VFM.
- 26 decembrie, după prima încercare în Obsidian: notița proiectului arată fișierele trimise și
  comentariile lor. Lista e desenată de plugin, din notițele fișierelor, nu copiată în notiță: o copie
  ar rămâne în urmă la prima schimbare făcută în Obsidian. Notițele noi nu mai au titlu cu numele lor,
  pentru că Obsidian îl arată deja.

---

## D-006: Programul se numește VFM (Vlad File Manager) (22 decembrie 2026)

**Status:** acceptată

**Context:** la muncă, programul trebuie să arate ca o unealtă a echipei, nu ca un produs străin, și
să nu se încurce cu un Arke original instalat pe același calculator.

**Decizia:**

- **Numele vizibil:** VFM, peste tot unde îl vede omul: titlul ferestrei, meniurile, About, iconița
  din tray, mesajele, în toate cele 11 limbi. Executabilul e `vfm.exe`, iar informațiile lui de
  versiune spun „VFM - Vlad File Manager”, cu firma „Vlad”.
- **Identitate separată în Windows**, ca VFM și un Arke original să poată sta pe același calculator:
  - folderele de date: `%APPDATA%\VFM` și `%LOCALAPPDATA%\VFM`; jurnalul: `vfm.log`;
  - copia rezidentă: țeava `\\.\pipe\vfm...`, deci un Arke vechi care rulează nu mai preia
    pornirea lui VFM;
  - ID-ul din bara de activități: `Vlad.VFM`; clasele de fereastră: `VfmWindow` și altele;
  - clasa COM care deschide foldere: `{FD6DED2B-B31A-4485-9A46-94C6EF6480CA}`, cu marcajul
    „Open folders in VFM” în registry;
  - installerul: alt AppId (`{2A6A501C-1FBB-4B03-A54E-23885BB79CFE}`), folderul `VFM`;
  - serviciul de căutare: `VfmIndex`, `%ProgramFiles%\VFM\vfm-indexd.exe`;
  - parolele salvate: `VFM:...` în Credential Manager;
  - scurtăturile: `VFM.lnk`.
- **Iconiță nouă:** un folder albastru-oțel cu o piesă (un cub izometric) în față. Desenată de noi,
  nu seamănă cu aripa lui Arke. Fișierele sursă își păstrează numele (`arke.svg`,
  `arke-small.svg`), ca uneltele care le citesc (`genicon`, build-ul) să rămână neschimbate.
- **Atribuirea:** About spune că VFM e o versiune modificată a lui Arke, sub AGPL-3.0, cu link la
  Arke. Linkul „Source code” duce la fork-ul nostru (licența cere ca sursa versiunii modificate să
  fie oferită). Butonul „Star on GitHub” și rândul cu steluța din What's new au fost scoase.
- **Ce nu s-a schimbat:** numele interne din cod (crate-urile `arke-*`, variabilele `ARKE_*`,
  numele din jurnal), formatul exportului de setări și uneltele de release ale lui Arke (Linux,
  winget, actualizări). Nu le vede nimeni, iar așa rămâne ușor să aducem modificări din Arke.

### De ce

- Numele și iconița proprii fac programul ușor de recunoscut ca unealta echipei, inclusiv pentru IT
  (în Task Manager, în Settings > Apps, la semnătura exe-ului).
- Identitatea separată evită ciocnirile: același nume de țeavă sau aceeași clasă COM ar face ca
  două programe diferite să-și preia unul altuia ferestrele și folderele.
- Licența AGPL permite redenumirea, cu condiția ca versiunea modificată să spună că e modificată și
  să-și ofere sursa. Repository-ul lui Arke nu are reguli despre folosirea numelui.

### Consecințe

- Setările din testele cu buildurile numite „Arke” nu trec în VFM: VFM pornește ca la prima
  instalare. Un Arke vechi care rulează nu mai încurcă pornirea lui VFM.
- Testele care descriu identitatea (numele exe-ului, folderele, ID-urile) au fost actualizate.
  Unele rulează doar pe Windows; build-ul de pe GitHub le rulează într-un job separat.

---

## D-005: Pagina „Disk space”, în stilul WinDirStat (18 decembrie 2026)

**Status:** acceptată

**Context:** dorința: să vezi ce ocupă spațiul într-un folder sau pe un disc, ca în WinDirStat,
direct în Arke.

**Decizia** (alegerile tale, apoi ale mele):

- O pagină separată, într-un tab al ei, deschisă din meniul de clic dreapta pe un folder, pe un disc
  sau pe fundalul folderului afișat.
- Prima versiune: harta cu zoom, legenda pe extensii, cele mai mari fișiere și ștergerea din hartă.
  Stil modern, plat.
- Harta folosește algoritmul „squarified” (dreptunghiuri aproape pătrate), cu folderele ca rame.
- Fișierele CAD (CATIA, STEP, IGES, STL, SolidWorks și altele) au grupa și culoarea lor în legendă.
- Ștergerea merge doar în Coșul de reciclare, cu o confirmare în pagină, prin fluxul obișnuit al lui
  Arke (cu Undo). Harta se schimbă doar după ce fișierul chiar a dispărut de pe disc.

### De ce

- O pagină separată are loc pentru hartă și pentru panoul din dreapta, fără să încarce lista de
  fișiere.
- Ștergerea prin fluxul lui Arke păstrează aceleași întrebări și același Undo ca peste tot.
- Nu adaugă nicio bibliotecă și nu folosește rețeaua.

### Consecințe

- Mărimile sunt cele logice ale fișierelor: un fișier OneDrive „doar online” e numărat cu mărimea
  lui întreagă, deși nu ocupă loc pe disc.
- Scanarea unui disc întreg ține arborele în memorie: pentru câteva milioane de fișiere, câteva
  sute de MB, cât ține pagina deschisă.
- Textele sunt deocamdată doar în engleză.

## D-004: Imaginile STEP cu step2glb, din fork-ul nostru (18 decembrie 2026)

**Status:** acceptată

**Context:** fișierele STEP nu conțin o poză și trebuie desenate din suprafețele lor exacte, care
trebuie mai întâi transformate în triunghiuri. Am testat trei biblioteci pe 12 fișiere (8 GrabCAD,
4 din proiectul Proteza), cu Open CASCADE ca referință:

| | step2glb | Foxtrot | occt-wasm |
|---|---|---|---|
| Fișiere desenate | 12 din 12 (cu 2 corecturi) | 7 din 12, 3 cu defecte | 0 (nu citește STEP în afara browserului) |
| Arie față de OCCT | ±2% | 60–119% | – |
| Biblioteci aduse | 2, Rust | 49, două cu probleme de securitate cunoscute | wasmtime, +29 MB, pornire 20 s |

**Decizia:** step2glb (MIT, Rust), din fork-ul `vlad0cazacu-stack/step2glb__`, fără partea
opțională în C++. În fork am corectat două lucruri, cu teste:

- ansamblurile exportate din CATIA (subtipul `PRODUCT_DEFINITION_WITH_ASSOCIATED_DOCUMENTS`)
  ieșeau fără geometrie;
- partea interioară a unui tor degenerat (lagărul SKF) se desena ca un tor întreg, de zece ori
  prea mare.

### De ce

- Singura variantă care a desenat corect toate fișierele.
- E scrisă în Rust, cu două biblioteci mici, fără cod de rețea.
- Desenul trece prin același desenator ca piesele CATIA.

### Consecințe

- Proiectul original se declară „proof of concept”, scris cu ajutorul AI. De aceea: panica e
  prinsă, fișierele peste 64 MB și modelele peste 4 milioane de triunghiuri nu se desenează, iar
  o imagine mult mai mare decât punctele din fișier e refuzată (verificarea de bun-simț).
- Corecturile sunt în fork-ul nostru; dacă le trimitem în proiectul original rămâne de hotărât.

### Următorii pași

- Mai multe fișiere STEP de test, mai ales exporturi CATIA din proiectele noastre.
- Vizualizatorul interactiv (D-001, varianta 3) poate folosi aceleași triunghiuri.

## D-003: Ansamblurile CATIA arată poza salvată de CATIA (18 decembrie 2026)

**Status:** acceptată

**Context:** preview-ul mergea doar pe `.CATPart`. Un `.CATProduct` nu conține geometrie, ci
trimiteri la fișierele pieselor și pozițiile lor. Pe ansamblurile de test (proiectul Proteza,
V5R28) parser-ul găsește doar o parte din instanțe și nu poate citi niciuna dintre poziții
(„undecodable placement”), deci nu putem compune ansamblul din piese.

**Decizia:** un ansamblu arată poza pe care CATIA o salvează în fiecare document la salvare
(intrarea `CATPreview`, un JPEG de 130 × 110). Aceeași poză e rezerva pieselor a căror plasă nu
poate fi citită.

### De ce

- E exact ce a văzut cine a salvat fișierul, fără să ghicim pozițiile pieselor.
- Merge pe toate cele 50 de ansambluri de test, inclusiv cel de 7 MB, în câteva milisecunde.
- Nu adaugă nicio bibliotecă.

### Consecințe

- Poza e mică (130 × 110) și are fundalul albastru din CATIA. Ca thumbnail arată bine; în
  panoul de preview, întinsă pe lățimea lui, poate ieși puțin neclară.
- Poza arată ansamblul cum era la ultima salvare din CATIA, nu cum sunt piesele acum pe disc.
- Un ansamblu salvat fără poză (opțiune în CATIA) rămâne cu iconița lui.

### Următorii pași

- Desenarea ansamblului din piese, când parser-ul citește pozițiile (de cercetat în fork-ul
  `catpart-parser`, cu ansamblurile Proteza ca teste locale, neurcate).
- STEP: separat, are nevoie de o bibliotecă care să transforme suprafețele în triunghiuri.

## D-002: Fără rețea, în cod și în sistem (18 decembrie 2026)

**Status:** acceptată

**Context:** după audit, Arke nu iese singur în rețea, dar orice bibliotecă din proces ar putea
deschide o conexiune direct prin sistemul de operare. Dorința: o protecție în plus, pentru orice
bibliotecă, față de rețeaua externă și cea internă.

**Decizia: ambele straturi.**

1. **În cod:** un robinet unic de rețea, închis la compilare în build-urile VCC, și o pază
   în build care oprește compilarea la orice cod de rețea neaprobat. Detalii în
   [AUDIT.ro.md](AUDIT.ro.md), secțiunea 3c.
2. **În sistem:** o regulă de firewall pe Windows și un sandbox fără rețea pe Linux,
   prin scripturi în `tools/vcc/`.

**De ce ambele:** codul nu poate garanta singur nimic despre bibliotecile din același proces.
Sistemul de operare poate, dar regula de firewall depinde de calculator (pe laptopul de la
serviciu decide IT-ul). Cele două straturi se completează.

**Consecințe:**

- SFTP, WebDAV și update-urile nu merg în build-ul VCC: arată eroarea „network access is
  turned off in this build”.
- Share-urile de rețea Windows merg în continuare: SMB-ul îl face Windows, nu Arke.
- Linkurile deschise din Arke (de exemplu dintr-un Markdown) pornesc browserul, care e alt
  program. Nu le blocăm, pentru că le deschizi tu explicit.
- O bibliotecă nouă sau actualizată care aduce cod de rețea oprește build-ul până o verificăm.
- Testele lui Arke care au nevoie de rețea (SFTP, WebDAV, testul de port) trec doar cu
  `ARKE_VCC_NETWORK=on`.

---

## D-001: Reprezentarea pieselor CATIA (18 decembrie 2026)

**Status:** acceptată

### Context

Parser-ul `catpart-parser` (fork: `vlad0cazacu-stack/catpart-parser`) citește fișierele
CATPart fără CATIA și scoate o plasă de triunghiuri: tesselarea salvată de CATIA, nu
geometria exactă. Evaluarea e în [CATIA-FAZA1.ro.md](CATIA-FAZA1.ro.md). Trebuia ales cum
afișăm aceste piese în Arke.

**Valabil pentru toate variantele:** se afișează aceeași plasă. Măsurătorile sunt exacte pe
fețe plane și la vârfuri și aproximative pe suprafețe curbe, oricare ar fi varianta de
afișare.

### Variante analizate

| # | Variantă | Pentru | Contra |
| --- | --- | --- | --- |
| 1 | Imagine statică în panoul de preview (rasterizator propriu în Rust, z-buffer) | Integrată în Arke; poate fi și thumbnail; mică; fără placă video, deci merge și în VM; prototipul există | Fără rotire, fără măsurători |
| 2 | Buton „Deschide în Blender/FreeCAD” | Efort aproape zero; în Blender există deja addon-ul de măsurare | Program extern instalat; pornire lentă; iese din fluxul lui Arke |
| 3 | Vizualizator propriu în Rust (wgpu, proces separat) | Control total; un singur limbaj; fără biblioteci mari; DirectX, Vulkan sau Metal | Cel mai mult de muncă: navigare, selecție, muchii, cote, secțiuni de la zero |
| 4 | Vizualizatorul OCCT (proces separat, C++ sau Python) | Navigare, selecție, cote și secțiuni gata făcute; deschide și STEP, cu măsurători exacte | Bibliotecă mare în C++, cu OpenGL; nu intră în fereastra lui Arke; aproape fără legături în Rust; risc în VM fără placă video |
| 5 | Pagină three.js în browser (locală) | Ușor de făcut; parser-ul are deja un vizualizator web | Depinde de browser; măsurătorile de la zero; nu aduce nimic peste 3 sau 4 |

### Decizia

- **Acum: varianta 1.** Imagine 3D statică a piesei în panoul de preview, desenată de un
  rasterizator propriu cu z-buffer. Aceeași imagine poate deveni thumbnail în listă.
- **Ulterior: varianta 3.** Vizualizator 3D interactiv propriu în Rust (wgpu), într-un
  proces separat, pe care se va construi measure tool-ul. Arhitectura lui urmează
  addon-ul de măsurare din Blender: dispecer după selecție, suprapuneri desenate pe GPU,
  măsurători adunate una peste alta.
- **Neselectate:** variantele 2, 4 și 5.

### De ce

- Varianta 1 aduce valoare imediat, cu risc mic, fără dependențe noi și fără placă video.
- Varianta 3 păstrează proiectul într-un singur limbaj, fără o bibliotecă C++ de milioane de
  linii, și merge pe aceleași backend-uri grafice ca Arke (DirectX și Vulkan), inclusiv unde
  OpenGL e slab.

### Consecințe

- Rasterizatorul din varianta 1 (proiecție, z-buffer, umbrire) poate fi refolosit de
  varianta 3 pentru thumbnail-uri și pentru testele vizualizatorului.
- Navigarea, selecția (cu snap la vârf, muchie sau față), muchiile și cotele trebuie scrise
  de noi în varianta 3.
- Gruparea triunghiurilor pe fețele CATIA rămâne fundația pentru selecție și măsurători.
  Încă nu e făcută.
- OCCT rămâne o opțiune separată pentru fișierele STEP (citire și măsurători exacte), dacă
  vom avea nevoie. Nu face parte din această decizie.

### Următorii pași

1. Piese complicate pentru teste (GrabCAD, ideal perechi CATPart și STEP), testate local
   și neurcate pe GitHub.
2. Faza 2: metadatele CATIA în panoul de preview.
3. Faza 3: imaginea statică (varianta 1) în panoul de preview.
4. Mai târziu: varianta 3.
