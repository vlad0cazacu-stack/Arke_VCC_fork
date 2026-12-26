// Un Obsidian de probă: doar ce folosește pluginul, cu vault-ul ținut în memorie.
"use strict";
class TFile { constructor(path) { this.path = path; } get extension() { return this.path.split(".").pop(); }
  get basename() { return this.path.split("/").pop().replace(/\.md$/, ""); } }
class TFolder { constructor(path) { this.path = path; } }
const notices = [];
class Notice { constructor(text) { notices.push(text); } }
// Părți de interfață care se pornesc și se opresc împreună.
class Component {
  children = []; events = []; clicks = [];
  addChild(child) { this.children.push(child); child.onload?.(); return child; }
  removeChild(child) { this.children.splice(this.children.indexOf(child), 1); child.unload(); }
  unload() { this.events.forEach((off) => off()); this.events = []; this.onunload?.(); }
  registerEvent(off) { this.events.push(off); }
  registerDomEvent(el, event, f) { this.clicks.push(f); }
}
class MarkdownRenderChild extends Component { constructor(el) { super(); this.containerEl = el; } }
// Un element de pagină: ține minte doar textul (markdownul primit) și ce are în el.
class El {
  constructor(text = "") { this.text = text; this.inside = []; }
  createDiv() { const el = new El(); this.inside.push(el); return el; }
  createEl(tag, { text }) { const el = new El(text); this.inside.push(el); return el; }
  replaceChildren(...all) { this.inside = all; }
  get shown() { return [this.text, ...this.inside.map((el) => el.shown)].filter(Boolean).join("\n\n"); }
}
globalThis.createDiv = () => new El();
const MarkdownRenderer = { render: async (app, text, el) => { el.text += text; } };
const Keymap = { isModEvent: (event) => event.ctrlKey === true };
// Doar valori pe un rând, cum le scrie VFM; un rând fără `:` e o eroare, ca în Obsidian.
const parseYaml = (text) => Object.fromEntries(text.split(/\r?\n/).filter(Boolean).map((line) => {
  const at = line.indexOf(":");
  if (at < 0) throw new Error("YAMLParseError");
  const value = line.slice(at + 1).trim();
  return [line.slice(0, at), /^'.*'$/.test(value) ? value.slice(1, -1).replaceAll("''", "'") : value];
}));
class Plugin {
  constructor(app, stored) { this.app = app; this.stored = stored; this.commands = []; this.blocks = {}; }
  registerMarkdownCodeBlockProcessor(language, f) { this.blocks[language] = f; }
  async loadData() { return this.stored === undefined ? null : JSON.parse(this.stored); }
  async saveData(data) { this.stored = JSON.stringify(data); }
  addSettingTab() {} registerEvent() {}
  addCommand(command) { this.commands.push(command); }
}
class PluginSettingTab { constructor(app) { this.app = app; } }
class Setting {}
const normalizePath = (path) => path.replace(/[\\/]+/g, "/").replace(/^\/|\/$/g, "");

function makeApp(files) {
  const texts = new Map();
  const loaded = new Map();
  const heard = {};
  const say = (event, ...args) => (heard[event] ?? []).forEach((f) => f(...args));
  const vault = {
    texts,
    on: (event, f) => { (heard[event] ??= []).push(f); return () => heard[event].splice(heard[event].indexOf(f), 1); },
    getMarkdownFiles: () => [...loaded.values()].filter((f) => f instanceof TFile),
    getAllLoadedFiles: () => [...loaded.values()],
    getAbstractFileByPath: (path) => loaded.get(path) ?? null,
    read: async (file) => texts.get(file.path),
    cachedRead: async (file) => texts.get(file.path),
    process: async (file, f) => { const text = f(texts.get(file.path)); vault.write(file.path, text); return text; },
    createFolder: async (path) => { if (loaded.has(path)) throw new Error("Folder already exists."); loaded.set(path, new TFolder(path)); },
    create: async (path, text) => {
      if (loaded.has(path)) throw new Error("File already exists.");
      if (!loaded.has(path.slice(0, path.lastIndexOf("/")))) throw new Error("ENOENT");
      const file = new TFile(path); loaded.set(path, file); texts.set(path, text); say("create", file); return file;
    },
    // Ce face omul (sau alt plugin): scrie fișierul.
    write: (path, text) => {
      const known = loaded.get(path); const file = known ?? new TFile(path);
      loaded.set(path, file); texts.set(path, text); say(known ? "modify" : "create", file); return file;
    },
    remove: (path) => { const file = loaded.get(path); loaded.delete(path); texts.delete(path); say("delete", file); },
  };
  for (const [path, text] of Object.entries(files)) { loaded.set(path, new TFile(path)); texts.set(path, text); }
  return {
    vault,
    active: null,
    workspace: { opened: [], openLinkText(...args) { this.opened.push(args); }, onLayoutReady: (f) => f(), getActiveFile() { return this.app.active; }, leaves: [], iterateAllLeaves(f) { this.leaves.forEach(f); } },
    fileManager: {
      processFrontMatter: async (file, f) => {
        const front = {}; f(front);
        const lines = Object.entries(front).map(([k, v]) => `${k}: ${v}\n`).join("");
        const text = texts.get(file.path);
        const old = /^---\n([\s\S]*?)---\n/.exec(text);
        const kept = old ? old[1].split("\n").filter((l) => l && !(l.split(":")[0] in front)).map((l) => `${l}\n`).join("") : "";
        vault.write(file.path, `---\n${kept}${lines}---\n${old ? text.slice(old[0].length) : text}`);
      },
    },
  };
}
module.exports = { Component, El, Keymap, MarkdownRenderChild, MarkdownRenderer, parseYaml, TFile, TFolder, Notice, Plugin, PluginSettingTab, Setting, normalizePath, makeApp, notices };
