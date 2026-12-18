#!/usr/bin/env python3
"""Paza de rețea a build-ului VCC: nicio conexiune de rețea în afara locurilor aprobate.

Rulează înainte de compilare (vezi .github/workflows/build-vcc.yml) și oprește build-ul dacă:

1. **Codul lui Arke** folosește un apel de rețea (socket, căutare DNS, HTTP, SFTP) într-un fișier
   care nu e pe lista aprobată. Fișierele aprobate care deschid conexiuni trebuie să întrebe
   robinetul unic `network_allowed()` (crates/core/src/net.rs), oprit în build-urile VCC.
2. **Parser-ul CATIA** (dependența aleasă de noi pentru preview) conține orice apel de rețea.
3. **O bibliotecă externă** conține apeluri de rețea și nu e pe lista celor verificate. Cele de pe
   listă sunt folosite doar prin codul care întreabă robinetul (de exemplu SFTP, prin russh și
   tokio). O bibliotecă nouă cu cod de rețea, sau una existentă care primește cod de rețea la o
   actualizare, oprește build-ul până o verifică cineva și o adaugă aici, cu motivul.

Limita: o verificare a textului sursă găsește apelurile directe, nu și pe cele ascunse (de exemplu
o funcție de sistem încărcată după nume la rulare). Pentru garanția completă există al doilea
strat, în sistemul de operare: tools/vcc/firewall-windows.ps1 și tools/vcc/arke-fara-retea.sh.

Folosire: python3 tools/vcc/net_guard.py [--target x86_64-pc-windows-msvc] [--verbose]
"""

import argparse
import json
import os
import re
import subprocess
import sys

# Apeluri care deschid conexiuni sau caută nume în rețea. Nu doar tipurile (o adresă IP doar
# citită dintr-un text, `std::net::IpAddr`, nu e o conexiune).
NETWORK_CALLS = re.compile(
    r"""
    TcpStream::connect | UdpSocket::bind | TcpListener::bind | \.to_socket_addrs\(
    | tokio::net:: | lookup_host | russh::client::connect
    | \bureq:: | \breqwest:: | \bhyper:: | \bcurl:: | \bisahc:: | \bsurf:: | \battohttpc::
    | \bminreq:: | \bquinn:: | tungstenite::connect
    | WinHttpOpen | WinHttpConnect | \bInternetOpen | \bInternetConnect\b | URLDownloadTo
    | WSAStartup | WSASocket | GetAddrInfoW | \bgetaddrinfo\b | DnsQuery
    | Win32::Networking::(WinSock|WinHttp|WinInet)
    | \bTcpSocket::new | \bSocket::new\(
    """,
    re.VERBOSE,
)

# ── 1. Codul lui Arke ─────────────────────────────────────────────────────────────────────────
# Fișierele care deschid conexiuni: fiecare trebuie să întrebe robinetul.
GATED = {
    "crates/core/src/net.rs": "testul pe portul 445 al share-urilor",
    "crates/platform/src/windows/net.rs": "căutarea numelor de servere (Windows)",
    "crates/platform/src/windows/http.rs": "descărcări HTTP (update-uri, Windows)",
    "crates/platform/src/linux/http.rs": "clientul HTTP (update-uri și WebDAV, Linux)",
    "crates/remote/src/http.rs": "WebDAV prin WinHTTP (Windows)",
    "crates/remote/src/sftp.rs": "SFTP",
}
# Fișiere care folosesc tipuri de rețea, dar conexiunea o fac prin unul din cele de mai sus.
VIA_GATED = {
    "crates/platform/src/linux/dav.rs": "WebDAV pe Linux: clientul vine din linux/http.rs agent()",
}
# Fișiere folosite doar de teste (servere locale de test).
TEST_ONLY = {
    "crates/remote/src/testing_dav.rs": "server WebDAV local pentru teste (cfg test / test-support)",
    "crates/remote/src/testing.rs": "server SFTP local pentru teste (cfg test / test-support)",
    "crates/remote/src/live_tests.rs": "teste SFTP cap-coadă (cfg test)",
}
VALVE = "network_allowed()"

# Programele livrate; dependențele se urmăresc de la ele.
SHIPPED = {"arke-app", "arke-indexd"}

# ── 2. Cititoarele de fișiere CAD: niciun apel de rețea ───────────────────────────────────────
# port = parser-ul CATIA; step2glb-core, tess2-rust și md5 = cititorul STEP (fork-ul step2glb__).
STRICT_PACKAGES = {"port", "step2glb-core", "tess2-rust", "md5"}

# ── 3. Biblioteci externe verificate ──────────────────────────────────────────────────────────
# Conțin cod de rețea, dar Arke ajunge la el doar prin fișierele din GATED.
REVIEWED_PACKAGES = {
    # Legături către sistemul de operare: conțin toate funcțiile, inclusiv de rețea; Arke le
    # apelează pe cele de rețea doar din fișierele GATED.
    "windows": "legături către API-urile Windows",
    "windows-sys": "legături către API-urile Windows",
    "winapi": "legături vechi către API-urile Windows (dependență indirectă)",
    "libc": "legături către biblioteca C",
    "rustix": "legături către apelurile de sistem Linux",
    "nix": "legături către apelurile de sistem Linux",
    "gio-sys": "legături către GLib/GIO (Linux)",
    # SFTP: ajunse doar prin crates/remote/src/sftp.rs, care întreabă robinetul
    "russh": "clientul SSH (SFTP)",
    "tokio": "runtime-ul asincron al lui russh (SFTP)",
    "tokio-util": "sub russh (SFTP)",
    "mio": "sub tokio (SFTP)",
    "socket2": "sub tokio (SFTP)",
    "pageant": "agentul SSH Windows pentru SFTP (canal local, nu rețea)",
    # HTTP pe Linux: ajuns doar prin agent() din crates/platform/src/linux/http.rs
    "ureq": "clientul HTTP pe Linux (update-uri, WebDAV)",
    # Interfața grafică și sistemul local
    "gpui-pre": "GPUI: codul de rețea e doar hot_reload, compilat numai cu cfg(gpui_hot_reload), oprit",
    "x11rb": "serverul grafic X11: socket local; TCP doar dacă DISPLAY indică un alt calculator",
    "zbus": "D-Bus: socket local; TCP doar dacă adresa magistralei din mediu indică rețeaua",
    "async-io": "sub zbus (D-Bus local)",
    "async-net": "sub zbus (D-Bus local)",
    "polling": "sub async-io (Linux)",
    "filedescriptor": "perechi de socket-uri locale între procese",
    "sysinfo": "citește interfețele de rețea locale (statistici), nu deschide conexiuni",
    "url": "Url::socket_addrs, o funcție ajutătoare pe care Arke n-o apelează",
}


def strip_comments(text):
    """Scoate comentariile de tip `//` (inclusiv `///` și `//!`), ca să nu prindem explicații."""
    return "\n".join(line.split("//", 1)[0] for line in text.splitlines())


def scan_file(path):
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            text = f.read()
    except OSError:
        return [], ""
    code = strip_comments(text)
    hits = sorted({m.group(0).strip() for m in NETWORK_CALLS.finditer(code)})
    return hits, text


def rust_files(root, skip=("target", ".git")):
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = [d for d in dirnames if d not in skip]
        for name in filenames:
            if name.endswith(".rs"):
                yield os.path.join(dirpath, name)


def check_arke(repo, problems, verbose):
    for path in rust_files(os.path.join(repo, "crates")):
        rel = os.path.relpath(path, repo).replace(os.sep, "/")
        hits, text = scan_file(path)
        if not hits:
            continue
        is_test_file = "/tests/" in rel or rel.endswith("/tests.rs")
        if rel in GATED:
            if VALVE not in text:
                problems.append(f"{rel}: deschide conexiuni ({', '.join(hits)}) fără să întrebe {VALVE}")
        elif rel in VIA_GATED or rel in TEST_ONLY or is_test_file:
            pass
        else:
            problems.append(f"{rel}: apel de rețea în afara locurilor aprobate: {', '.join(hits)}")
        if verbose:
            print(f"  arke {rel}: {', '.join(hits)}")


def check_dependencies(repo, target, problems, verbose):
    cmd = ["cargo", "metadata", "-q", "--format-version", "1", "--locked"]
    if target:
        cmd += ["--filter-platform", target]
    meta = json.loads(subprocess.run(cmd, cwd=repo, check=True, capture_output=True, text=True, encoding="utf-8").stdout)
    workspace = set(meta["workspace_members"])
    # Doar ce intră în program: `cargo tree` pentru cele două programe livrate (arke.exe și
    # serviciul de indexare), cu dependențele normale și de build și cu funcțiile (features)
    # activate exact ca la build; fără uneltele din workspace și fără ce folosesc doar testele.
    tree = ["cargo", "tree", "-q", "--locked", "-e", "normal,build", "--prefix", "none", "--format", "{p}"]
    for name in sorted(SHIPPED):
        tree += ["-p", name]
    if target:
        tree += ["--target", target]
    out = subprocess.run(tree, cwd=repo, check=True, capture_output=True, text=True, encoding="utf-8").stdout
    shipped_names = {tuple(line.split()[:2]) for line in out.splitlines() if line.strip()}
    shipped = {
        p["id"] for p in meta["packages"] if (p["name"], "v" + p["version"]) in shipped_names
    }
    seen = 0
    for pkg in meta["packages"]:
        if pkg["id"] in workspace or pkg["id"] not in shipped:
            continue
        seen += 1
        root = os.path.dirname(pkg["manifest_path"])
        hits = set()
        # Doar codul bibliotecii, nu testele, exemplele sau benchmark-urile ei.
        for path in rust_files(root, skip=("target", ".git", "tests", "examples", "benches")):
            found, _ = scan_file(path)
            hits.update(found)
        if not hits:
            continue
        name = pkg["name"]
        if verbose:
            print(f"  dep {name} {pkg['version']}: {', '.join(sorted(hits))}")
        if name in STRICT_PACKAGES:
            problems.append(f"{name} {pkg['version']} (cititor de fișiere CAD) conține apeluri de rețea: {', '.join(sorted(hits))}")
        elif name not in REVIEWED_PACKAGES:
            problems.append(
                f"biblioteca {name} {pkg['version']} conține apeluri de rețea ({', '.join(sorted(hits))}) "
                "și nu e pe lista verificată din tools/vcc/net_guard.py"
            )
    return seen


def main():
    # Pe Windows, consola folosește implicit altă codare; textele (și diacriticele) sunt UTF-8.
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--target", help="platforma pentru care se verifică dependențele")
    ap.add_argument("--verbose", action="store_true")
    args = ap.parse_args()
    repo = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    problems = []
    check_arke(repo, problems, args.verbose)
    deps = check_dependencies(repo, args.target, problems, args.verbose)
    if problems:
        print("Paza de rețea VCC: build oprit.")
        for p in problems:
            print(f"  - {p}")
        return 1
    print(f"Paza de rețea VCC: OK (codul lui Arke și {deps} biblioteci verificate).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
