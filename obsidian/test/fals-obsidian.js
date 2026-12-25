// Un Obsidian de probă: doar ce folosește pluginul, cu vault-ul ținut în memorie.
"use strict";
class TFile { constructor(path) { this.path = path; this.extension = path.split(".").pop(); } }
class TFolder { constructor(path) { this.path = path; } }
const notices = [];
class Notice { constructor(text) { notices.push(text); } }
class Plugin {
  constructor(app, stored) { this.app = app; this.stored = stored; this.commands = []; }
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
    on: (event, f) => { (heard[event] ??= []).push(f); return {}; },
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
  };
  for (const [path, text] of Object.entries(files)) { loaded.set(path, new TFile(path)); texts.set(path, text); }
  return {
    vault,
    active: null,
    workspace: { onLayoutReady: (f) => f(), getActiveFile() { return this.app.active; }, leaves: [], iterateAllLeaves(f) { this.leaves.forEach(f); } },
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
module.exports = { TFile, TFolder, Notice, Plugin, PluginSettingTab, Setting, normalizePath, makeApp, notices };
