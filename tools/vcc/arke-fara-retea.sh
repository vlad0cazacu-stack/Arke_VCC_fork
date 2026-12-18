#!/usr/bin/env bash
# Al doilea strat de protecție (VCC), pe Linux: pornește Arke fără acces la rețea.
#
# Arke rulează într-un „spațiu de nume de rețea” propriu, creat de bubblewrap: acolo nu există
# nicio placă de rețea, doar interfața locală (loopback), deci nicio conexiune nu poate ieși din
# calculator, oricare bibliotecă ar încerca. Restul sistemului de fișiere rămâne ca de obicei.
#
# Ce merge în continuare: fereastra (Wayland, sau X11 prin socket-ul din /tmp/.X11-unix),
# D-Bus-ul sesiunii și share-urile montate de sistem (gvfs, /mnt), pentru că pe acelea le
# accesează alte programe, din afara sandbox-ului.
#
# Folosire:   tools/vcc/arke-fara-retea.sh [argumente pentru arke]
#             ARKE=/cale/catre/arke tools/vcc/arke-fara-retea.sh
# Necesită:   bubblewrap (pe CachyOS/Arch: sudo pacman -S bubblewrap). Fără drepturi de root.
set -euo pipefail

ARKE="${ARKE:-arke}"

if ! command -v bwrap >/dev/null 2>&1; then
    echo "Lipsește bubblewrap. Pe CachyOS/Arch: sudo pacman -S bubblewrap" >&2
    exit 1
fi
if ! command -v "$ARKE" >/dev/null 2>&1 && [ ! -x "$ARKE" ]; then
    echo "Nu găsesc Arke ('$ARKE'). Dă calea cu: ARKE=/cale/catre/arke $0" >&2
    exit 1
fi

# --dev-bind / /    : același sistem de fișiere ca de obicei
# --unshare-net     : rețea proprie, fără nicio placă de rețea
# --die-with-parent : sandbox-ul se închide odată cu acest script
exec bwrap --dev-bind / / --unshare-net --die-with-parent -- "$ARKE" "$@"
