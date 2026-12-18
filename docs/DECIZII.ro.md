# Jurnal de decizii: fork-ul VCC al lui Arke

Deciziile importante ale proiectului, cea mai nouă prima. Fiecare intrare spune ce am
ales, dintre ce variante și de ce, ca să nu reluăm discuția de la zero.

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
