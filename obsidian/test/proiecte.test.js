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
const { splitCard, folderName, cards, linkCards, newCards, snapshot, projectNote, today } = VfmProjects.text;

const board = (...lines) =>
  `---\n\nkanban-plugin: board\n\n---\n\n## De făcut\n\n${lines.join("\n")}\n\n## Done\n\n**Complete**\n- [x] Gata demult\n\n\n***\n\n## Archive\n\n- [x] Arhivat\n\n%% kanban:settings\n\`\`\`\n{"kanban-plugin":"board"}\n\`\`\`\n%%`;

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
  assert.equal(text("Proiecte/Proiect 1/Proiect 1.md"), projectNote("Proiect 1", today()));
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
  assert.equal(text("Proiecte/suport/suport.md"), `---\nvfm: proiect\n---\n${mine}`);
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
  assert.equal(projectNote("Proiect 1", "2026-12-24"), known);
});
