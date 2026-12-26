# Proiecte și notițe: VFM și Obsidian împreună

Cum legi fișierele unui proiect de notițele din Obsidian. Decizia, cu motivele ei, e
[D-007](DECIZII.ro.md). Textele din VFM sunt în engleză; aici apar între ghilimele, ca pe ecran.

## Instalarea (o singură dată)

**Pluginul din Obsidian**

1. Copiază folderul `vfm-proiecte` (din `obsidian/` sau din arhiva `vfm-proiecte.zip`) în
   `<vault>\.obsidian\plugins\`. Dacă folderul `plugins` nu există, fă-l tu.
2. În Obsidian: Settings › Community plugins › Reload plugins, apoi pornește „VFM Proiecte”.
3. Pluginul Kanban trebuie să fie deja instalat; al nostru lucrează cu tablele lui.

În setările pluginului alegi folderul în care se fac proiectele (din start: `Proiecte`) și poți opri
o tablă care nu are legătură cu proiectele.

**VFM**

1. Pornește panoul de previzualizare („Preview pane”): acolo apar notițele.
2. Clic dreapta pe un fișier › „Send to project…”. Prima dată, VFM întreabă unde e vault-ul și le
   propune pe cele știute de Obsidian. Se poate schimba oricând, din aceeași fereastră („Change…”).

## Folosirea

**Un proiect nou.** Adaugi un card pe tablă, de exemplu „Proiect 1”. După o clipă apare folderul
`Proiecte/Proiect 1`, cu notița lui principală, iar cardul devine link spre ea. Cardurile care erau pe
tablă înainte de instalare rămân cum sunt; pentru ele există comanda „Fă proiecte din toate cardurile
de pe tabla deschisă” (Ctrl+P în Obsidian). Un card dus la „Done” sau șters își lasă folderul pe loc.

**Trimiterea unui fișier.** Clic dreapta › „Send to project…”, bifezi unul sau mai multe proiecte,
scrii un comentariu dacă vrei, apoi „Send”. Fișierul rămâne unde e. În folderul proiectului apare o
notiță cu linkul spre el și cu comentariul.

„Also move into the project's folder” mută și fișierul, în `Fisiere`, din folderul proiectului. Bifa
apare doar pentru fișiere care stau singure (PDF, poze, STEP) și merge când e bifat un singur
proiect. Piesele, ansamblurile și desenele CAD
nu se mută niciodată: un ansamblu și-ar pierde piesele.

**Comentariile.** Selectezi fișierul în VFM și le vezi sub miniatură, câte un bloc pentru fiecare
proiect. Un clic pe un comentariu îl schimbă. Același text e și în Obsidian, sub „Comentarii”, iar ce
scrii acolo sub „Notițe” se vede în VFM. Butonul cu săgeată de lângă „Add a comment” deschide notița
în Obsidian. În lista de fișiere, un semn mic arată care fișiere au
notițe; cu mouse-ul pe el, le citești fără să selectezi fișierul.

**Notița proiectului, în Obsidian.** Sub „Fișiere” apar toate fișierele trimise la proiect, cu
comentariile lor. Numele duce la notița fișierului, unde schimbi comentariile, iar „Deschide fișierul”
îl deschide direct. Lista se reface singură când trimiți ceva sau schimbi un comentariu, din oricare
parte. O desenează pluginul, în locul blocului acestuia:

````markdown
```vfm-fisiere
```
````

Dacă nu vrei lista, șterge blocul; dacă o vrei înapoi, scrie-l la loc, oriunde în notiță.

**Tot proiectul.** Selectezi folderul proiectului în VFM: panoul arată toate fișierele lui, oriunde ar
fi ele pe disc.

**Linkurile rupte.** Dacă redenumești sau muți un fișier din VFM, notițele se actualizează singure (și
la Undo). Dacă o faci din altă parte, fișierul apare cu roșu în panoul proiectului, cu trei variante:

- „Find it”: VFM caută în apropiere un fișier cu același nume și aceeași mărime, sau îl alegi tu.
  Linkul se repară deodată în toate proiectele în care e trimis fișierul;
- „Mark as missing”: rămâne în proiect, cu o notă despre ce s-a întâmplat;
- butonul × („Remove from project”): notița e păstrată în `.vfm\scoase`, în vault.

Un fișier de pe un server sau de pe un stick deconectat nu e socotit rupt: apare ca indisponibil.

**Exportul.** „Export…”, din panoul proiectului, face un folder cu notițele și cu copii ale tuturor
fișierelor legate. În copie, linkurile duc la fișierele copiate, iar lista din
notița proiectului e scrisă ca text, ca s-o vadă și cine nu are pluginul. Originalele nu sunt atinse.

## De ținut minte

- **Ansamblurile la export:** VFM nu poate citi din CATProduct lista pieselor. Exportul conține doar
  ce ai trimis la proiect și te anunță ce ansambluri are.
- **Windchill:** nu trimite fișiere din workspace, pentru că se șterge periodic. Scrie numărul piesei
  într-un comentariu sau în notița proiectului.
- **Un comentariu e un singur rând.** Textele lungi se scriu în Obsidian, sub „Notițe”.
- **Exportul face un folder, nu un zip.** Pentru zip: clic dreapta pe el › „Compress to…”.
- **Confidențialitate:** VFM și pluginul nu folosesc rețeaua. Notițele stau doar în vault; dacă
  vault-ul e sincronizat undeva, ajung și ele acolo.

## Dacă ceva nu merge

- **Un text s-a pierdut:** înainte de fiecare schimbare, VFM pune o copie a notiței în `.vfm\copii`, în
  vault (ultimele 20 de fiecare notiță).
- **Un proiect nu apare în VFM:** notița lui principală trebuie să aibă în antet `vfm: proiect`. Un
  folder mai vechi devine proiect dacă adaugi rândul acela.
- **Un card nou nu devine proiect:** verifică în setările pluginului dacă tabla e pornită. Un card care
  are deja un link în titlu e lăsat în pace.

## Cum arată o notiță

```markdown
---
vfm: fisier
cale: 'D:\Proiecte\suport.step'
marime: 48213
---
```

VFM scrie doar în antet și în blocurile lui, cele dintre `%% vfm:... %%` și `%% vfm:sfarsit %%`. Restul
notiței e al tău.
