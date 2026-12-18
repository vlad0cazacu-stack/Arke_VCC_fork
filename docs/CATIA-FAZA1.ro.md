# Faza 1: evaluarea parser-ului CATIA

**Data:** 17 decembrie 2026
**Parser:** `catpart-parser`, commit `e8abc7a`, portul Rust (`port/`), compilat nativ pe Linux
**Eșantion:** 211 fișiere publice (191 `.CATPart` și 20 `.CATProduct`), alese aleator din
corpusul public al proiectului. Nu conține niciun fișier de la Veoneer.

## Verdict

**Trecem de punctul de decizie.** Parser-ul e rapid, mic și dă geometrie recognoscibilă
pentru marea majoritate a pieselor din eșantion.

**Actualizare, 18 decembrie:** am testat separat și 24 de fișiere salvate în versiuni
recente, de la V5R25 la V5R32 (2015–2022). Parser-ul le citește la fel de bine, iar la
două piese cu dimensiunile cunoscute geometria iese exact (secțiunea 4). Riscul rămas e
mai mic: fișierele recente testate sunt piese simple, nu ansambluri industriale mari.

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

În eșantionul inițial nu a nimerit niciun fișier R25+. Versiunea „nerecunoscută” nu ascunde
fișiere noi: am verificat-o și înseamnă fișiere foarte vechi (V5R7–R10, din jurul anului
2001), care nu au markerul de versiune folosit de parser.

### 4.1 Testul pe versiuni recente (18 decembrie)

**Cum am găsit fișierele:** am căutat pe GitHub repository-uri publice actualizate după
2019, care nu sunt deja în corpusul parser-ului (908 rezultate). Am reușit să listez
conținutul a 75 dintre ele, pentru că listarea prin proxy a fost foarte lentă. Zece aveau
fișiere CATIA. Am descărcat câte cel mult 12 fișiere din fiecare și le-am adăugat pe cele 6
fișiere R25+ din corpus.

| | Piese | Cu geometrie |
| --- | --- | --- |
| **V5R25–V5R32** (2015–2022) | **22** | **20** |
| V5R24 sau mai vechi (aceleași repository-uri) | 53 | 52 |

Pe versiuni:

| Versiune | Fișiere |
| --- | --- |
| V5R25 | 1 piesă |
| V5R26 | 2 piese, 1 ansamblu |
| V5R28 | 5 piese, 1 ansamblu |
| V5R30 | 9 piese |
| V5R32 | 5 piese |

Fișierele vin din 6 repository-uri diferite. Metadatele s-au citit la toate cele 24, iar
cea mai lentă piesă a avut nevoie de 37 ms.

Cele 2 piese fără geometrie:

- `Parameters.CATPart` (R28) conține doar parametri, fără solid, deci rezultatul e corect;
- `CATIA_Template_Triangle.CATPart` (R30) e o suprafață plană triunghiulară. Rezultatul e
  neclar: suprafețele asemănătoare din același repo (dreptunghi, patrulater) au ieșit
  corect, cu câte 2 triunghiuri.

![Cele 20 de piese recente cu geometrie](img/catia-recente-plansa.png)

### 4.2 Verificare cu dimensiuni cunoscute

Repository-ul [PyCATIA_Automation_Tutorial](https://github.com/SheydaKarimabadi/PyCATIA_Automation_Tutorial)
conține, pe lângă fișierele CATIA, scripturile care le-au generat și capturi de ecran din
CATIA. Asta ne dă dimensiunile reale cu care putem compara.

| Piesă (V5R32) | Dimensiuni din script | Cutia de încadrare citită de parser |
| --- | --- | --- |
| Suport | 100 × 40 × 10 mm, 2 găuri Ø8 | **100 × 40 × 10 mm**, 2 găuri vizibile |
| Cilindru | Ø50 × 100 mm | **50 × 50 × 100 mm** |

Desenele noastre (stânga: suportul, dreapta: colierul din tablă) arată la fel ca în
capturile de ecran din CATIA din acel repository:

![Suport](img/catia-recente-suport-zbuffer.png) ![Colier](img/catia-recente-colier-zbuffer.png)

Aceste imagini sunt făcute cu un prototip cu z-buffer (`tools/catia-eval/zbuffer.py`), care
elimină artefactele din planșa de mai sus. Randarea unei piese durează sub 0,25 s, chiar în
Python, deci în Rust va fi neglijabilă.

### 4.3 Ce rămâne neacoperit

- Piesele recente testate sunt simple (șabloane, tutoriale, o carcasă). Nu am avut
  ansambluri industriale mari, cu sute de componente, salvate în versiuni recente.
- Nu am găsit fișiere publice din V5-6R2023 sau mai noi (R33+).
- **Nu** folosim fișiere de la serviciu pentru teste.

## 5. Ce urmează

- **Faza 2, metadate în Arke:** citire sigură, 100% pe eșantion. Afișăm versiunea CATIA,
  tipul (piesă sau ansamblu) și numele documentului, când există.
- **Faza 3, imagine 3D:** rasterizator cu z-buffer în Rust. Pentru piesele fără geometrie
  afișăm doar metadatele.
- **Contribuție posibilă la proiectul original:** cele 24 de fișiere recente (doar adresele
  lor publice, cum face și corpusul) ar crește de la 6 la 24 numărul de fișiere R25+ din corpusul lor.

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
