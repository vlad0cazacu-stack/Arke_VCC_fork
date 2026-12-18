"""Caută în tot fișierul markerele de versiune CATIA (nu doar în primii 64 KB, ca parser-ul)."""
import re, sys
TOK = re.compile(rb"V5R(\d{1,2})(?:SP(\d+))?(?:HF(\d+))?|V5-6R(20\d\d)|CATIAV5R(\d{1,2})|B(\d{2})(?:SP\d)?")
for path in sys.argv[1:]:
    data = open(path, "rb").read()
    found = {}
    for m in re.finditer(rb"CNEXTINFOS", data):
        seg = data[m.start(): m.start() + 200]
        t = re.search(rb"V5R\d{1,2}\w*|V5-6R20\d\d\w*", seg)
        if t:
            found.setdefault(t.group().decode(), m.start())
    other = sorted({m.group().decode() for m in re.finditer(rb"V5-6R20\d\d|V5R\d\dSP\d", data)})[:6]
    print(path.split("/")[-1], len(data), "cnext:", dict(list(found.items())[:4]), "tokens:", other)
