/*
 * VFM Proiecte: pluginul Obsidian care face proiecte din cardurile Kanban (D-007).
 *
 * Când apare un card nou pe o tablă Kanban, de exemplu „Proiect 1”, pluginul:
 *   1. face folderul „Proiecte/Proiect 1”, cu notița principală „Proiect 1.md”;
 *   2. transformă cardul într-un link spre notiță.
 * VFM (Vlad File Manager) vede folderul în fereastra „Send to project” și pune acolo notițele
 * fișierelor trimise.
 *
 * Ce nu face:
 *   - nu atinge cardurile care erau pe tablă înainte de instalare (pentru ele e comanda „Fă
 *     proiecte din toate cardurile de pe tabla deschisă”);
 *   - nu șterge, nu mută și nu redenumește foldere: un card dus la „Done” sau șters își lasă
 *     folderul pe loc;
 *   - nu folosește rețeaua.
 *
 * Fișierul e JavaScript simplu, fără pas de compilare: ce scrie aici e exact ce rulează.
 * Prima parte lucrează doar cu text (are teste în obsidian/test), a doua vorbește cu Obsidian.
 */
"use strict";

const { Notice, Plugin, PluginSettingTab, Setting, TFile, normalizePath } = require("obsidian");

// ───────────────────────── Partea care lucrează doar cu text ─────────────────────────

/** Dacă notița e o tablă Kanban: pluginul Kanban scrie asta în antet. */
function isBoard(text) {
  const front = /^\uFEFF?---\r?\n([\s\S]*?)\r?\n---/.exec(text);
  return front !== null && /^kanban-plugin\s*:/m.test(front[1]);
}

/**
 * Titlul unui card: începutul primului rând, până la dată (`@{…}`, `@[[…]]`), etichetă (`#…`),
 * rând nou (`<br>`) sau identificator de bloc (`^…`). Restul rămâne pe card, după link.
 */
function splitCard(text) {
  const end = text.search(/@@?(\{|\[\[)|(^|\s)#[^\s#]|<br\s*\/?>|\s\^[\w-]+\s*$/i);
  const title = (end < 0 ? text : text.slice(0, end)).trimEnd();
  return { title: title.trim(), rest: text.slice(title.length) };
}

/** Numele de folder pentru un titlu: fără formatare și fără semnele interzise de Windows sau Obsidian. */
function folderName(title) {
  const name = title
    .replace(/[*_~=`]{1,3}/g, "")
    .replace(/[\\/:*?"<>|#^[\]\u0000-\u001f]/g, "-")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, 100)
    .replace(/^\.+/, "")
    .replace(/[. ]+$/, "");
  // Nume rezervate de Windows (CON, NUL, COM1…).
  return /^(con|prn|aux|nul|com\d|lpt\d)(\.|$)/i.test(name) ? `${name}-` : name;
}

/** Dacă pe card e deja un link: al nostru sau unul pus de om. */
function hasLink(title) {
  return /\[\[|\]\(|https?:\/\//i.test(title);
}

/**
 * Cardurile de pe tablă, de sus în jos: rândul, titlul, dacă are deja link și dacă e terminat.
 * Se oprește la arhivă și la setările pe care pluginul Kanban le ține la sfârșitul fișierului.
 */
function cards(text) {
  const found = [];
  const lines = text.split("\n");
  for (let at = 0; at < lines.length; at++) {
    const line = lines[at].replace(/\r$/, "");
    if (/^\s*%%\s*kanban:settings/.test(line) || /^\*\*\*\s*$/.test(line)) break;
    // Doar rândurile de prim nivel sunt carduri; cele cu spații în față sunt textul unui card.
    const card = /^([-*+] \[(.)\] )(.*)$/.exec(line);
    if (card === null) continue;
    const { title } = splitCard(card[3]);
    if (title === "") continue;
    found.push({ line: at, title, linked: hasLink(title), done: card[2] !== " " });
  }
  return found;
}

/** Tabla cu fiecare card din `links` (titlu → link) transformat în link; restul e neatins. */
function linkCards(text, links) {
  const wanted = new Map(cards(text).filter((c) => !c.linked).map((c) => [c.line, c.title]));
  return text
    .split("\n")
    .map((line, at) => {
      const link = links.get(wanted.get(at));
      if (link === undefined) return line;
      const card = /^([-*+] \[.\] )(.*)$/s.exec(line);
      const { rest } = splitCard(card[2].replace(/\r$/, ""));
      return card[1] + link + rest + (line.endsWith("\r") ? "\r" : "");
    })
    .join("\n");
}

/**
 * Cardurile nou apărute față de ce se știa despre tablă. Dacă numărul cardurilor n-a crescut, un
 * titlu necunoscut e un card vechi redenumit, nu unul nou.
 */
function newCards(now, known) {
  const old = new Set(known.titles);
  const fresh = now.filter((c) => !c.linked && !c.done && !old.has(c.title));
  return now.length > known.count ? fresh : [];
}

/** Ce se ține minte despre o tablă. */
function snapshot(now) {
  return { count: now.length, titles: now.filter((c) => !c.linked).map((c) => c.title) };
}

/** Notița principală a unui proiect nou. După `vfm: proiect` recunoaște VFM folderul. */
function projectNote(name, today) {
  return `---\nvfm: proiect\ncreat: ${today}\n---\n\n# ${name}\n\n`;
}

/** Linkul de pe card spre notița principală; titlul rămâne cel scris de om. */
function cardLink(notePath, title) {
  return `[[${notePath.replace(/\.md$/, "")}|${title.replace(/[[\]|]/g, "-")}]]`;
}

/** Data de azi, `AAAA-LL-ZZ`, în ora locală. */
function today(date = new Date()) {
  const two = (n) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())}`;
}

// ───────────────────────── Partea care vorbește cu Obsidian ─────────────────────────

/** Cât se așteaptă după o schimbare: pluginul Kanban salvează tabla în câțiva pași. */
const SETTLE_MS = 800;

/**
 * Cât se ține minte un link abia pus pe tablă. Dacă tabla era deschisă, Kanban ar putea salva peste
 * el varianta dinainte; în timpul acesta, linkul dispărut e pus la loc.
 */
const FRESH_MS = 30000;

const DEFAULTS = {
  /** Folderul în care se fac proiectele. */
  folder: "Proiecte",
  /** Tablele știute: cale → { on, count, titles }. */
  boards: {},
};

class VfmProjects extends Plugin {
  async onload() {
    this.data = Object.assign({}, DEFAULTS, await this.loadData());
    this.data.boards = Object.assign({}, this.data.boards);
    this.waiting = new Map();
    /** Linkurile abia puse: calea tablei → { until, links }. */
    this.recent = new Map();
    // Tablele se prelucrează pe rând, ca două schimbări apropiate să nu facă același proiect.
    this.queue = Promise.resolve();
    this.addSettingTab(new VfmProjectsTab(this.app, this));
    this.addCommand({
      id: "toate-cardurile",
      name: "Fă proiecte din toate cardurile de pe tabla deschisă",
      checkCallback: (checking) => {
        const file = this.app.workspace.getActiveFile();
        if (!(file instanceof TFile) || !this.data.boards[file.path]) return false;
        if (!checking) this.enqueue(() => this.follow(file, true));
        return true;
      },
    });
    // La pornire, Obsidian anunță fiecare fișier ca „creat”: se ascultă abia după.
    this.app.workspace.onLayoutReady(() => {
      this.enqueue(() => this.learnBoards());
      const changed = (file) => this.changed(file);
      this.registerEvent(this.app.vault.on("modify", changed));
      this.registerEvent(this.app.vault.on("create", changed));
      this.registerEvent(this.app.vault.on("rename", (file, old) => this.renamed(file, old)));
      this.registerEvent(this.app.vault.on("delete", (file) => this.forget(file.path)));
    });
  }

  onunload() {
    for (const timer of this.waiting.values()) window.clearTimeout(timer);
    this.waiting.clear();
  }

  /** Rulează `work` după ce s-a terminat ce era înainte; o eroare e arătată, nu înghițită. */
  enqueue(work) {
    this.queue = this.queue.then(work).catch((error) => {
      console.error("VFM Proiecte:", error);
      new Notice(`VFM Proiecte: ${error.message}`);
    });
    return this.queue;
  }

  /** Tablele care există deja: cardurile lor sunt știute, deci rămân cum sunt. */
  async learnBoards() {
    let learned = false;
    for (const file of this.app.vault.getMarkdownFiles()) {
      if (this.data.boards[file.path]) continue;
      const text = await this.app.vault.cachedRead(file);
      if (!isBoard(text)) continue;
      this.data.boards[file.path] = { on: true, ...snapshot(cards(text)) };
      learned = true;
    }
    if (learned) await this.saveData(this.data);
  }

  /** Un fișier s-a schimbat: dacă e o tablă, e prelucrată după ce se liniștește. */
  changed(file) {
    if (!(file instanceof TFile) || file.extension !== "md") return;
    window.clearTimeout(this.waiting.get(file.path));
    this.waiting.set(
      file.path,
      window.setTimeout(() => {
        this.waiting.delete(file.path);
        this.enqueue(() => this.follow(file, false));
      }, SETTLE_MS),
    );
  }

  /** Face proiecte din cardurile noi (sau din toate) și le leagă de pe tablă. */
  async follow(file, all) {
    const text = await this.app.vault.read(file);
    if (!isBoard(text)) return;
    const now = cards(text);
    const known = this.data.boards[file.path];
    if (known === undefined) {
      // O tablă abia făcută: ce e pe ea acum rămâne, ce apare de acum încolo devine proiect.
      this.data.boards[file.path] = { on: true, ...snapshot(now) };
      await this.saveData(this.data);
      return;
    }
    if (!known.on && !all) return;
    const fresh = all ? now.filter((c) => !c.linked && !c.done) : newCards(now, known);
    const lost = this.lostLinks(file.path, now);
    const links = new Map();
    for (const { title } of fresh) {
      if (links.has(title) || lost.has(title) || folderName(title) === "") continue;
      const note = await this.project(folderName(title));
      links.set(title, cardLink(note.path, title));
    }
    if (links.size + lost.size > 0) {
      await this.saveOpen(file);
      // `process` recitește tabla: ce s-a schimbat între timp pe ea rămâne.
      const all = new Map([...lost, ...links]);
      await this.app.vault.process(file, (current) => linkCards(current, all));
      if (links.size > 0) this.recent.set(file.path, { until: Date.now() + FRESH_MS, links: all });
    }
    if (links.size > 0) {
      const names = [...links.keys()].join(", ");
      new Notice(links.size === 1 ? `Proiect nou: ${names}` : `Proiecte noi: ${names}`);
    }
    // Se ține minte tabla citită la început, nu cea scrisă: un card adăugat între timp e încă nou.
    const seen = snapshot(now);
    seen.titles = seen.titles.filter((title) => !links.has(title) && !lost.has(title));
    this.data.boards[file.path] = { on: known.on, ...seen };
    await this.saveData(this.data);
  }

  /** Linkurile abia puse care au dispărut de pe tablă, deși cardurile lor sunt încă acolo. */
  lostLinks(path, now) {
    const recent = this.recent.get(path);
    if (recent === undefined) return new Map();
    if (Date.now() > recent.until) {
      this.recent.delete(path);
      return new Map();
    }
    const bare = new Set(now.filter((c) => !c.linked).map((c) => c.title));
    return new Map([...recent.links].filter(([title]) => bare.has(title)));
  }

  /**
   * Salvează tabla deschisă, dacă are schimbări nesalvate: Obsidian scrie pe disc la două secunde
   * după ultima schimbare, iar un card adăugat chiar acum nu trebuie să se piardă.
   */
  async saveOpen(file) {
    const views = [];
    this.app.workspace.iterateAllLeaves((leaf) => {
      const { view } = leaf;
      if (view?.file?.path === file.path && typeof view.save === "function") views.push(view);
    });
    for (const view of views) await view.save();
  }

  /** Notița principală a proiectului `name`: cea existentă, sau una nouă, cu folderul ei. */
  async project(name) {
    const { vault, fileManager } = this.app;
    const dir = normalizePath(`${this.data.folder}/${name}`);
    const path = normalizePath(`${dir}/${name}.md`);
    // Windows nu deosebește literele mari de cele mici; Obsidian da.
    const same = (wanted) =>
      vault.getAllLoadedFiles().find((f) => f.path.toLowerCase() === wanted.toLowerCase());
    if (same(dir) === undefined) await vault.createFolder(dir);
    const known = same(path);
    if (known instanceof TFile) {
      // Un proiect mai vechi cu același nume, sau o notiță a omului: primește doar semnul din antet.
      await fileManager.processFrontMatter(known, (front) => {
        front.vfm = "proiect";
      });
      return known;
    }
    return vault.create(path, projectNote(name, today()));
  }

  async renamed(file, old) {
    const known = this.data.boards[old];
    if (known === undefined) return;
    delete this.data.boards[old];
    this.data.boards[file.path] = known;
    await this.saveData(this.data);
  }

  async forget(path) {
    if (this.data.boards[path] === undefined) return;
    delete this.data.boards[path];
    await this.saveData(this.data);
  }
}

/** Setările: folderul proiectelor și tablele urmărite. */
class VfmProjectsTab extends PluginSettingTab {
  constructor(app, plugin) {
    super(app, plugin);
    this.plugin = plugin;
  }

  display() {
    const { containerEl, plugin } = this;
    containerEl.empty();
    new Setting(containerEl)
      .setName("Folderul proiectelor")
      .setDesc("Aici se face câte un folder pentru fiecare card nou. Proiectele existente nu se mută.")
      .addText((text) =>
        text.setValue(plugin.data.folder).onChange(async (value) => {
          const folder = normalizePath(value.trim());
          plugin.data.folder = folder === "" || folder === "/" ? DEFAULTS.folder : folder;
          await plugin.saveData(plugin.data);
        }),
      );
    new Setting(containerEl).setName("Table Kanban urmărite").setHeading();
    const paths = Object.keys(plugin.data.boards).sort();
    if (paths.length === 0) {
      containerEl.createEl("p", { text: "Nicio tablă Kanban în vault." });
    }
    for (const path of paths) {
      new Setting(containerEl)
        .setName(path.replace(/\.md$/, ""))
        .setDesc("Cardurile noi de pe ea devin proiecte.")
        .addToggle((toggle) =>
          toggle.setValue(plugin.data.boards[path].on).onChange(async (on) => {
            // Cât a fost oprită, tabla s-a schimbat: cardurile de acum sunt știute, nu noi.
            const file = plugin.app.vault.getAbstractFileByPath(path);
            const text = file instanceof TFile ? await plugin.app.vault.read(file) : "";
            plugin.data.boards[path] = { on, ...snapshot(cards(text)) };
            await plugin.saveData(plugin.data);
          }),
        );
    }
  }
}

module.exports = VfmProjects;
// Pentru teste.
module.exports.text = { isBoard, splitCard, folderName, cards, linkCards, newCards, snapshot, projectNote, cardLink, today };
