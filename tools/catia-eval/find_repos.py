"""Caută pe GitHub repository-uri publice recente care conțin fișiere CATIA (.CATPart/.CATProduct).

Pași: căutare de repository-uri după cuvinte-cheie și dată, apoi listarea arborelui fiecăruia
și păstrarea fișierelor CATIA. Exclude repository-urile deja prezente în corpusul parser-ului.
Scrie candidates.json: [{repo, path, size, sha, branch}].
"""
import csv
import json
import subprocess
import sys
import time

QUERIES = [
    "catia", "catia v5", "catpart", "catproduct", "catia model", "catia assembly",
    "formula student catia", "fsae catia", "catia design", "catia drone", "catia robot",
    "catia aircraft", "catia car", "catia project", "cad catia", "solidworks catia",
]
SINCE = "2019-01-01"
MANIFEST = "/home/claude/catpart-parser/manifests/corpus-manifest.csv"


def gh(path):
    p = subprocess.run(["gh", "api", path], capture_output=True, text=True)
    if p.returncode != 0:
        return None, p.stderr[:200]
    return json.loads(p.stdout), None


def known_repos():
    repos = set()
    for row in csv.DictReader(open(MANIFEST)):
        parts = row["source_url"].split("/")
        if len(parts) > 5:
            i = 4 if "media.githubusercontent" in row["source_url"] else 3
            repos.add(f"{parts[i]}/{parts[i + 1]}".lower())
    return repos


def main():
    seen = known_repos()
    print("repo-uri deja în corpus:", len(seen), file=sys.stderr)
    repos = {}
    for q in QUERIES:
        for page in (1, 2):
            query = f"{q} pushed:>{SINCE}".replace(" ", "+")
            data, err = gh(f"search/repositories?q={query}&per_page=100&page={page}")
            if err:
                print("eroare căutare", q, err, file=sys.stderr)
                time.sleep(20)
                continue
            for it in data.get("items", []):
                name = it["full_name"]
                if name.lower() not in seen and it["size"] < 2_000_000:
                    repos[name] = it["default_branch"]
            time.sleep(2.2)  # limita API-ului de căutare: 30 de cereri pe minut
    print("repo-uri noi de verificat:", len(repos), file=sys.stderr)
    json.dump(repos, open("/home/claude/eval2/repos.json", "w"), indent=1)
    return
    cands = []
    for i, (name, branch) in enumerate(sorted(repos.items())):
        tree, err = gh(f"repos/{name}/git/trees/{branch}?recursive=1")
        if err or not tree:
            continue
        for t in tree.get("tree", []):
            low = t["path"].lower()
            if t["type"] == "blob" and (low.endswith(".catpart") or low.endswith(".catproduct")):
                cands.append({"repo": name, "branch": branch, "path": t["path"],
                              "size": t.get("size", 0), "sha": t["sha"]})
        if i % 50 == 0:
            print(i, len(cands), file=sys.stderr)
    json.dump(cands, open("/home/claude/eval2/candidates.json", "w"), indent=1)
    print("fișiere CATIA găsite:", len(cands), "în", len({c["repo"] for c in cands}), "repo-uri", file=sys.stderr)


if __name__ == "__main__":
    main()
