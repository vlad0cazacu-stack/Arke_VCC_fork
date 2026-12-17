"""Faza 1: rulează parser-ul catpart (portul Rust, nativ) pe eșantionul public și măsoară.

Pentru fiecare fișier: `inspect` (metadate) și `export` (plasă PLY), cu timp, memorie maximă și rezultat.
Scrie results.json și afișează un rezumat.
"""
import json
import os
import resource
import struct
import subprocess
import sys
import time

CLI = "/home/claude/catpart-parser/port/target/release/fidelity-cli"
FILES = "/home/claude/corpus/files"
OUT = "/home/claude/eval/out"
TIMEOUT = 60


def run(args):
    """Rulează o comandă și întoarce (cod, stdout, stderr, secunde, MB memorie maximă)."""
    t0 = time.perf_counter()
    before = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
    try:
        p = subprocess.run(args, capture_output=True, timeout=TIMEOUT)
        code, out, err = p.returncode, p.stdout, p.stderr
    except subprocess.TimeoutExpired:
        code, out, err = "timeout", b"", b""
    secs = time.perf_counter() - t0
    # ru_maxrss e maximul tuturor copiilor de până acum; bun ca plafon, nu exact per fișier.
    peak = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss / 1024
    return code, out, err, secs, peak if peak > before / 1024 else None


def ply_counts(path):
    """Citește din antetul PLY numărul de vârfuri și de fețe."""
    verts = faces = 0
    with open(path, "rb") as f:
        for raw in f:
            line = raw.decode("ascii", "replace").strip()
            if line.startswith("element vertex"):
                verts = int(line.split()[-1])
            elif line.startswith("element face"):
                faces = int(line.split()[-1])
            elif line == "end_header":
                break
    return verts, faces


def main():
    os.makedirs(OUT, exist_ok=True)
    rows = []
    for name in sorted(os.listdir(FILES)):
        path = os.path.join(FILES, name)
        row = {"file": name, "size": os.path.getsize(path)}
        code, out, err, secs, _ = run([CLI, "inspect", path])
        row["inspect_ok"] = code == 0
        row["inspect_s"] = round(secs, 4)
        if code == 0:
            meta = json.loads(out)
            row["meta_keys"] = sorted(meta.keys())
            row["meta"] = {k: meta[k] for k in list(meta)[:12]}
        else:
            row["inspect_err"] = (err.decode(errors="replace") or str(code))[:300]
        if name.endswith(".CATPart"):
            ply = os.path.join(OUT, name + ".ply")
            code, out, err, secs, _ = run([CLI, "export", path, ply])
            row["export_ok"] = code == 0
            row["export_s"] = round(secs, 4)
            if code == 0 and os.path.exists(ply):
                row["verts"], row["faces"] = ply_counts(ply)
                try:
                    row["export_summary"] = json.loads(out)
                except json.JSONDecodeError:
                    pass
            else:
                row["export_err"] = (err.decode(errors="replace") or str(code))[:300]
        rows.append(row)
        print(name, row.get("inspect_ok"), row.get("export_ok"), row.get("faces"), file=sys.stderr)
    with open("/home/claude/eval/results.json", "w") as f:
        json.dump(rows, f, indent=1)


if __name__ == "__main__":
    main()
