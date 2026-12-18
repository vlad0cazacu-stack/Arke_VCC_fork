"""Descarcă fișierele CATIA găsite în repository-urile noi și le citește versiunea cu parser-ul.

Pentru fiecare repo ia cel mult MAX_PER_REPO fișiere (sub 25 MB). Fișierele stocate cu Git LFS
se descarcă de pe media.githubusercontent.com. Scrie scan.json cu repo, cale, mărime, versiune.
"""
import json
import os
import subprocess
import sys
import urllib.parse

ROOT = "/home/claude/eval2"
CLI = "/home/claude/catpart-parser/port/target/release/fidelity-cli"
MAX_PER_REPO = 12
MAX_SIZE = 25_000_000


def repo_names():
    names = {}
    for line in open(f"{ROOT}/repos.txt"):
        repo, branch = line.split()
        names[repo.replace("/", "_")] = (repo, branch)
    return names


def curl(url, dest):
    return subprocess.run(["curl", "-sSfL", "--max-time", "120", "-o", dest, url],
                          capture_output=True).returncode == 0


def main():
    names = repo_names()
    done = {}
    if os.path.exists(f"{ROOT}/scan.json"):
        done = {(r["repo"], r["path"]): r for r in json.load(open(f"{ROOT}/scan.json"))}
    os.makedirs(f"{ROOT}/files", exist_ok=True)
    for tf in sorted(os.listdir(f"{ROOT}/trees")):
        stem = tf[:-4]
        if stem not in names:
            continue
        repo, branch = names[stem]
        rows = [l.rstrip("\n").split(None, 4) for l in open(f"{ROOT}/trees/{tf}") if l.strip()]
        rows = [r for r in rows if r[3] != "-" and int(r[3]) < MAX_SIZE][:MAX_PER_REPO]
        for mode, typ, sha, size, path in rows:
            if (repo, path) in done:
                continue
            q = urllib.parse.quote(path)
            dest = f"{ROOT}/files/{sha[:16]}{os.path.splitext(path)[1]}"
            ok = curl(f"https://raw.githubusercontent.com/{repo}/{branch}/{q}", dest)
            if ok and os.path.getsize(dest) < 400 and b"git-lfs" in open(dest, "rb").read():
                ok = curl(f"https://media.githubusercontent.com/media/{repo}/{branch}/{q}", dest)
            rec = {"repo": repo, "path": path, "file": os.path.basename(dest), "ok": ok}
            if ok:
                p = subprocess.run([CLI, "inspect", dest], capture_output=True, timeout=60)
                if p.returncode == 0:
                    meta = json.loads(p.stdout)
                    rec["version"] = meta.get("detected_version")
                    rec["kind"] = meta.get("kind")
                    rec["size"] = meta.get("file_size")
                else:
                    rec["inspect_err"] = p.stderr.decode(errors="replace")[:200]
            done[(repo, path)] = rec
            print(repo, path[-40:], rec.get("version"), file=sys.stderr)
    json.dump(list(done.values()), open(f"{ROOT}/scan.json", "w"), indent=1)


if __name__ == "__main__":
    main()
