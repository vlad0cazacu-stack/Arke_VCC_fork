# Jurnal de decizii: fork-ul VCC al lui Arke

Deciziile importante ale proiectului, cea mai nouă prima. Fiecare intrare spune ce am
ales, dintre ce variante și de ce, ca să nu reluăm discuția de la zero.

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
