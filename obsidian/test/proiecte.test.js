// Testele pluginului. Rulare, din rădăcina proiectului: node --test obsidian/test/proiecte.test.js
"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const Module = require("node:module");

// `require("obsidian")` din plugin primește Obsidianul de probă.
const fake = require("./fals-obsidian.js");
const load = Module._load;
Module._load = (name, ...rest) => (name === "obsidian" ? fake : load(name, ...rest));
globalThis.window = globalThis;
const VfmProjects = require("../vfm-proiecte/main.js");
const { splitCard, folderName, cards, linkCards, newCards, snapshot, projectNote, withList, fileEntry, today } = VfmProjects.text;

const board = (...lines) =>
  `---\n\nkanban-plugin: board\n\n---\n\n## De făcut\n\n${lines.join("\n")}\n\n## Done\n\n**Complete**\n- [x] Gata demult\n\n\n***\n\n## Archive\n\n- [x] Arhivat\n\n%% kanban:settings\n\`\`\`\n{"kanban-plugin":"board"}\n\`\`\`\n%%`;

const LIST_BLOCK = "## Fișiere\n\n```vfm-fisiere\n```\n";

/** Notița unui fișier, exact cum o scrie VFM: o fac testele din Rust, din același text. */
const FILE_NOTE = fs.readFileSync(path.join(__dirname, "fisier-trimis.md"), "utf8");

/** Pluginul pornit pe un vault; `tick` așteaptă să prelucreze ce s-a schimbat. */
async function start(files, stored) {
  const app = fake.makeApp(files);
  app.workspace.app = app;
  const plugin = new VfmProjects(app, stored);
  await plugin.onload();
  await plugin.queue;
  const tick = async (t) => {
    t.mock.timers.tick(1000);
    // Fiecare pas al cozii poate adăuga altul.
    for (let last; last !== plugin.queue; ) { last = plugin.queue; await last; }
  };
  return { app, plugin, tick, text: (p) => app.vault.texts.get(p) };
}
const timers = (t) => t.mock.timers.enable({ apis: ["setTimeout"] });

test("titlul se oprește la dată, etichetă sau rând nou, iar restul rămâne", () => {
  assert.deepEqual(splitCard("Proiect 1"), { title: "Proiect 1", rest: "" });
  assert.deepEqual(splitCard("Proiect 1 @{2026-12-24} #cad"), { title: "Proiect 1", rest: " @{2026-12-24} #cad" });
  assert.deepEqual(splitCard("Proiect 1<br>detalii"), { title: "Proiect 1", rest: "<br>detalii" });
  assert.deepEqual(splitCard("Proiect 1 @[[2026-12-24]]"), { title: "Proiect 1", rest: " @[[2026-12-24]]" });
  assert.deepEqual(splitCard("Piesa C# v2"), { title: "Piesa C# v2", rest: "" });
  assert.equal(splitCard("#urgent").title, "");
});

test("numele folderului merge și în Windows, și în Obsidian", () => {
  assert.equal(folderName("Suport **nou** / v2: [test] #1?"), "Suport nou - v2- -test- -1-");
  assert.equal(folderName("Raport final..."), "Raport final");
  assert.equal(folderName("NUL"), "NUL-");
  assert.equal(folderName("Piesă cu șuruburi"), "Piesă cu șuruburi");
  assert.equal(folderName("???"), "---");
});

test("cardurile sunt rândurile de prim nivel, fără arhivă și setări", () => {
  const text = board("- [ ] Unu", "\t- [ ] sub-punct", "- [ ] [[Notiță|Doi]]");
  assert.deepEqual(
    cards(text).map((c) => [c.title, c.linked, c.done]),
    [["Unu", false, false], ["[[Notiță|Doi]]", true, false], ["Gata demult", false, true]],
  );
});

test("linkul înlocuiește doar titlul cardului", () => {
  const text = board("- [ ] Unu @{2026-12-24}\r", "- [ ] Doi");
  const after = linkCards(text, new Map([["Unu", "[[P/Unu/Unu|Unu]]"]]));
  assert.equal(after, text.replace("- [ ] Unu @", "- [ ] [[P/Unu/Unu|Unu]] @"));
});

test("un card redenumit nu e un card nou", () => {
  const before = snapshot(cards(board("- [ ] Unu", "- [ ] Doi")));
  assert.deepEqual(newCards(cards(board("- [ ] Unu", "- [ ] Doi corectat")), before), []);
  const now = cards(board("- [ ] Unu", "- [ ] Trei", "- [ ] Doi"));
  assert.deepEqual(newCards(now, before).map((c) => c.title), ["Trei"]);
});

test("un card nou devine folder, notiță și link; cele vechi rămân cum erau", async (t) => {
  timers(t);
  const { app, tick, text } = await start({ "Tabla.md": board("- [ ] Vechi"), "Altceva.md": "# Notiță\n- [ ] nu e card\n" });
  app.vault.write("Tabla.md", board("- [ ] Vechi", "- [ ] Proiect 1 #cad"));
  await tick(t);
  assert.equal(text("Tabla.md"), board("- [ ] Vechi", "- [ ] [[Proiecte/Proiect 1/Proiect 1|Proiect 1]] #cad"));
  assert.equal(text("Proiecte/Proiect 1/Proiect 1.md"), projectNote(today()));
  assert.equal(fake.notices.at(-1), "Proiect nou: Proiect 1");
  // Scrierea tablei de către plugin e și ea o schimbare: nu mai face nimic.
  const settled = text("Tabla.md");
  await tick(t);
  assert.equal(text("Tabla.md"), settled);
  assert.equal(app.vault.getMarkdownFiles().length, 3);
  // Dus la „Done”: folderul rămâne.
  app.vault.write("Tabla.md", settled.replace("- [ ] [[Pro", "- [x] [[Pro"));
  await tick(t);
  assert.ok(text("Proiecte/Proiect 1/Proiect 1.md"));
  app.vault.write("Altceva.md", "# Notiță\n- [ ] nu e card\n- [ ] nici ăsta\n");
  await tick(t);
  assert.equal(app.vault.getMarkdownFiles().length, 3);
});

test("cardurile apărute cât Obsidian era închis nu se pierd după repornire", async (t) => {
  timers(t);
  const first = await start({ "Tabla.md": board("- [ ] Vechi") });
  const again = await start({ "Tabla.md": board("- [ ] Vechi", "- [ ] Nou") }, first.plugin.stored);
  // La pornire nu face nimic singur; la prima schimbare a tablei prinde și cardul acela.
  assert.equal(again.text("Tabla.md"), board("- [ ] Vechi", "- [ ] Nou"));
  again.app.vault.write("Tabla.md", board("- [ ] Vechi", "- [ ] Nou", "- [ ] Mai nou"));
  await again.tick(t);
  assert.match(again.text("Tabla.md"), /\[\[Proiecte\/Nou\/Nou\|Nou\]\]/);
  assert.match(again.text("Tabla.md"), /\[\[Proiecte\/Mai nou\/Mai nou\|Mai nou\]\]/);
});

test("un card adăugat cât se scrie linkul altuia nu se pierde și devine și el proiect", async (t) => {
  timers(t);
  const { app, tick, text } = await start({ "Tabla.md": board() });
  // Tabla e deschisă în Kanban, cu un al doilea card încă nesalvat pe disc.
  const file = app.vault.getAbstractFileByPath("Tabla.md");
  let unsaved = null;
  const save = async () => {
    if (unsaved !== null) app.vault.write("Tabla.md", unsaved);
    unsaved = null;
  };
  app.workspace.leaves.push({ view: { file, save } }, { view: {} });
  app.vault.write("Tabla.md", board("- [ ] Unu"));
  unsaved = board("- [ ] Unu", "- [ ] Doi");
  await tick(t);
  await tick(t);
  assert.match(text("Tabla.md"), /\[\[Proiecte\/Unu\/Unu\|Unu\]\]/);
  assert.match(text("Tabla.md"), /\[\[Proiecte\/Doi\/Doi\|Doi\]\]/);
});

test("un link peste care Kanban a salvat tabla veche e pus la loc", async (t) => {
  timers(t);
  const { app, tick, text } = await start({ "Tabla.md": board() });
  app.vault.write("Tabla.md", board("- [ ] Unu"));
  await tick(t);
  const linked = text("Tabla.md");
  app.vault.write("Tabla.md", board("- [ ] Unu"));
  await tick(t);
  assert.equal(text("Tabla.md"), linked);
});

test("un proiect cu același nume e refolosit, iar textul lui rămâne", async (t) => {
  timers(t);
  const mine = "# Suport\nnotițele mele\n";
  const { app, tick, text } = await start({ "Tabla.md": board() });
  await app.vault.createFolder("Proiecte/suport");
  app.vault.write("Proiecte/suport/suport.md", mine);
  await tick(t);
  app.vault.write("Tabla.md", board("- [ ] Suport"));
  await tick(t);
  assert.equal(text("Proiecte/suport/suport.md"), `---\nvfm: proiect\n---\n\n${LIST_BLOCK}\n${mine}`);
  assert.match(text("Tabla.md"), /\[\[Proiecte\/suport\/suport\|Suport\]\]/);
});

test("comanda face proiecte din toate cardurile nelegate și neterminate", async (t) => {
  timers(t);
  const { app, plugin, tick, text } = await start({ "Tabla.md": board("- [ ] Unu", "- [ ] Doi") });
  app.active = app.vault.getAbstractFileByPath("Tabla.md");
  const [command] = plugin.commands;
  assert.equal(command.checkCallback(true), true);
  command.checkCallback(false);
  await tick(t);
  assert.ok(text("Proiecte/Unu/Unu.md") && text("Proiecte/Doi/Doi.md"));
  assert.equal(text("Proiecte/Gata demult/Gata demult.md"), undefined);
});

test("o tablă oprită din setări e lăsată în pace", async (t) => {
  timers(t);
  const { app, plugin, tick, text } = await start({ "Tabla.md": board() });
  plugin.data.boards["Tabla.md"].on = false;
  app.vault.write("Tabla.md", board("- [ ] Unu"));
  await tick(t);
  assert.equal(text("Tabla.md"), board("- [ ] Unu"));
});

test("notița proiectului e cea pe care o știe VFM", () => {
  // Același fișier e citit și de testele din Rust (crates/core/src/project_notes/vault.rs).
  const known = fs.readFileSync(path.join(__dirname, "proiect-nou.md"), "utf8");
  assert.equal(projectNote("2026-12-24"), known);
});

test("notița unui fișier se citește cum a scris-o VFM", () => {
  const entry = fileEntry(FILE_NOTE, "altfel");
  assert.deepEqual(entry, {
    name: "Suport.CATPart",
    link: "[Deschide fișierul](file:///lucru/piese%20mari/Suport.CATPart)",
    missing: false,
    comments: ["Verifică raza la colț"],
  });
  const missing = FILE_NOTE.replace("---\n\n", "stare: lipsa\n---\n\n");
  assert.equal(fileEntry(missing, "").missing, true);
  assert.equal(fileEntry(missing, "").link, null);
  // Scrise în Obsidian: alte liniuțe, rânduri fără liniuță, marcajul de sfârșit șters.
  const more = FILE_NOTE.replace("- Verifică raza la colț\n", "- unu\n  * doi\n\ntrei\n");
  assert.deepEqual(fileEntry(more, "").comments, ["unu", "doi", "trei"]);
  const open = FILE_NOTE.replace(/%% vfm:sfarsit %%\n\n## Notițe/, "\nal meu\n\n## Notițe");
  assert.deepEqual(fileEntry(open, "").comments, ["Verifică raza la colț"]);
  assert.equal(fileEntry(FILE_NOTE.replace(/^cale.*$/m, "stricat"), "Suport.CATPart").name, "Suport.CATPart");
});

test("lista ajunge și în proiectele mai vechi, o singură dată, fără să le atingă textul", async () => {
  const head = "---\nvfm: proiect\ncreat: 2026-12-24\n---\n";
  const files = {
    "Proiecte/P/P.md": `${head}\n# P\n\n`,
    "Proiecte/Q/Q.md": `${head}\n# Q\n\ntextul meu\n`,
    "Proiecte/P/Suport.CATPart.md": FILE_NOTE,
    "Altceva.md": "# Altceva\n",
  };
  const { plugin, text } = await start(files);
  assert.equal(text("Proiecte/P/P.md"), projectNote("2026-12-24"), "neatinsă: ca una nouă");
  assert.equal(text("Proiecte/Q/Q.md"), `${head}\n${LIST_BLOCK}\n# Q\n\ntextul meu\n`);
  assert.equal(text("Proiecte/P/Suport.CATPart.md"), FILE_NOTE);
  assert.equal(text("Altceva.md"), files["Altceva.md"]);
  // Omul a scos lista: rămâne scoasă.
  const again = await start(files, plugin.stored);
  assert.equal(again.text("Proiecte/P/P.md"), files["Proiecte/P/P.md"]);
  // Rândurile cu sfârșit de Windows rămân așa.
  const windows = withList(files["Proiecte/Q/Q.md"].replaceAll("\n", "\r\n"), "Q");
  assert.equal(windows.replaceAll("\r\n", "").includes("\n"), false);
  assert.equal(withList(windows, "Q"), windows);
});

test("notița proiectului arată fișierele și comentariile, și ține pasul cu ele", async (t) => {
  timers(t);
  const project = "---\nvfm: proiect\n---\n";
  const { app, plugin } = await start({
    "Proiecte/P/P.md": project,
    "Proiecte/P/Suport.CATPart.md": FILE_NOTE,
    "Proiecte/P/obișnuită.md": "nimic de arătat",
    "Proiecte/P/Altul/Altul.md": project,
    "Proiecte/P/Altul/b.pdf.md": FILE_NOTE.replaceAll("Suport.CATPart", "b.pdf"),
    "Proiecte/P2/c.pdf.md": FILE_NOTE.replaceAll("Suport.CATPart", "c.pdf"),
  });
  const el = new fake.El();
  const view = new fake.Component();
  plugin.blocks["vfm-fisiere"]("", el, { sourcePath: "Proiecte/P/P.md", addChild: (c) => view.addChild(c) });
  const settle = async () => {
    t.mock.timers.tick(1000);
    for (let i = 0; i < 50; i++) await null;
  };
  await settle();
  const suport =
    "**[[Proiecte/P/Suport.CATPart|Suport.CATPart]]** · [Deschide fișierul](file:///lucru/piese%20mari/Suport.CATPart)\n\n- Verifică raza la colț";
  assert.equal(el.shown, suport);
  // Comentariu schimbat în VFM și încă un fișier trimis.
  app.vault.write("Proiecte/P/Suport.CATPart.md", FILE_NOTE.replace("la colț", "la colț: R2"));
  app.vault.write("Proiecte/P/a.pdf.md", FILE_NOTE.replaceAll("Suport.CATPart", "a.pdf").replace("- Verifică raza la colț\n", ""));
  await settle();
  assert.equal(
    el.shown,
    `**[[Proiecte/P/a.pdf|a.pdf]]** · [Deschide fișierul](file:///lucru/piese%20mari/a.pdf)\n\n\n${suport}: R2`,
  );
  // Un clic pe nume deschide notița fișierului; cu Ctrl, în alt tab.
  const link = { getAttribute: () => "Proiecte/P/a.pdf" };
  const click = { target: { closest: () => link }, ctrlKey: true, preventDefault() {}, stopPropagation() {} };
  view.children[0].clicks[0](click);
  assert.deepEqual(app.workspace.opened, [["Proiecte/P/a.pdf", "Proiecte/P/P.md", true]]);
  app.vault.remove("Proiecte/P/a.pdf.md");
  app.vault.remove("Proiecte/P/Suport.CATPart.md");
  await settle();
  assert.match(el.shown, /^Niciun fișier încă/);
  // Notița închisă: lista nu mai ascultă.
  view.removeChild(view.children[0]);
  app.vault.write("Proiecte/P/Suport.CATPart.md", FILE_NOTE);
  await settle();
  assert.match(el.shown, /^Niciun fișier încă/);
});
