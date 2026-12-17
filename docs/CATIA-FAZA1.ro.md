# Faza 1: evaluarea parser-ului CATIA

**Data:** 17 decembrie 2026
**Parser:** `catpart-parser`, commit `e8abc7a`, portul Rust (`port/`), compilat nativ pe Linux
**Eșantion:** 211 fișiere publice (191 `.CATPart` și 20 `.CATProduct`), alese aleator din
corpusul public al proiectului. Nu conține niciun fișier de la Veoneer.

## Verdict

**Trecem de punctul de decizie.** Parser-ul e rapid, mic și dă geometrie recognoscibilă
pentru marea majoritate a pieselor din eșantion. Rămâne un singur risc important: versiunile
recente de CATIA sunt aproape absente din corpusul de test (vezi secțiunea 4).

![12 piese din eșantion, desenate din plasele exportate](img/catia-faza1-plansa.png)

*12 piese din eșantion, de la cea mai simplă (48 de triunghiuri) la cea mai complexă
(59.814), desenate izometric de prototipul de randare. Sub fiecare piesă: numărul de
triunghiuri și timpul de citire.*

## 1. Rezultate

| Ce am măsurat | Rezultat |
| --- | --- |
| Metadate citite (`inspect`) | **211 / 211 (100%)** |
| Versiunea CATIA recunoscută | 198 / 211 (94%) |
| Numele documentului găsit | 121 / 211 (57%) |
| Piese cu geometrie (cel puțin un triunghi) | **177 / 191 (92,7%)** |
| Piese fără geometrie | 14: 5 cu eroare clară, 9 cu plasă goală |

## 2. Viteză și dimensiune

| | Mediană | Maxim |
| --- | --- | --- |
| Metadate | 1,4 ms | 36 ms |
| Geometrie | 3,5 ms | 560 ms (piesa cu 59.814 triunghiuri) |

- Cel mai mare fișier din eșantion (28 MB) a fost citit în 0,13 s.
- Timpii includ și pornirea programului, deci citirea propriu-zisă e și mai rapidă.
- Tot eșantionul de 211 fișiere, cu metadate și geometrie pentru fiecare, a durat 3,4 s.
- Executabilul are 1,7 MB, iar biblioteca depinde doar de `serde`, `serde_json` și
  `wasm-bindgen`. Se compilează în 27 s. Pentru Arke e o dependență foarte ușoară.

**Concluzie:** e destul de rapid ca să genereze thumbnail-uri în timp ce derulezi lista,
nu doar în panoul de preview.

## 3. Calitatea geometriei

- Plasa vine din tesselarea pe care CATIA o salvează în fișier, adică ce vezi pe ecran în
  CATIA. Nu e geometria exactă (B-rep).
- Piesele sunt clar recognoscibile: găuri, buzunare, teșituri (vezi planșa).
- Suprafețele curbe sunt fațetate grosier la unele piese, de exemplu cilindrul din rândul 2.
  E rezoluția salvată de CATIA, nu o eroare a parser-ului.
- Dungile de pe piesa din dreapta jos vin din prototipul meu de randare, care desenează
  triunghiurile în ordine, de la cel mai îndepărtat la cel mai apropiat. Rasterizatorul
  din Faza 3 va folosi un z-buffer, care elimină problema.
- **Nu e potrivită pentru măsurători precise.** Pentru recunoaștere vizuală e foarte bună.

## 4. Riscul principal: versiunile recente de CATIA

Din cele 1.824 de fișiere ale corpusului public:

| Versiune | Fișiere |
| --- | --- |
| V5R24 sau mai veche (până în ~2014) | 1.474 |
| V5R25 sau mai nouă (V5-6R2015+) | **6** |
| Nerecunoscută | 344 |

În eșantionul nostru nu a nimerit niciun fișier R25+. **Nu știm cum se descurcă parser-ul
cu fișierele salvate în versiunile folosite azi în industrie.** Și la fișierele cu versiune
nerecunoscută, doar 6 din 12 piese au dat geometrie.

Cum închidem riscul, în ordinea preferinței:

1. Căutăm pe GitHub fișiere publice salvate în versiuni R25+ și le testăm.
2. Contribuim acele fișiere (doar lista lor, ca restul corpusului) la proiectul original.
   Ar fi o îmbunătățire reală pentru toată lumea.
3. **Nu** folosim fișiere de la serviciu pentru teste.

## 5. Ce urmează

- **Faza 2, metadate în Arke:** citire sigură, 100% pe eșantion. Afișăm versiunea CATIA,
  tipul (piesă sau ansamblu) și numele documentului, când există.
- **Faza 3, imagine 3D:** rasterizator cu z-buffer în Rust. Pentru piesele fără geometrie
  afișăm doar metadatele.
- **În paralel:** căutăm fișiere publice R25+ (secțiunea 4).

## Cum se reproduce

```
# 1. parser-ul (din fork-ul vlad0cazacu-stack/catpart-parser)
cd catpart-parser/port && cargo build --release --bin fidelity-cli

# 2. eșantionul: tools/catia-eval/esantion.tsv (sha256, adresă publică, nume local)
#    se descarcă și se verifică sha256 (9 fișiere schimbate între timp pe GitHub au fost excluse)

# 3. măsurători și planșă
python3 tools/catia-eval/run_eval.py      # scrie rezultatele
python3 tools/catia-eval/render_sheet.py  # desenează planșa
```

Rezultatele complete, fișier cu fișier, sunt în `tools/catia-eval/rezultate.json`.
