#!/usr/bin/env python3
"""Baut die Festplatten-Stadt: liest die Linux-Platte (/) ein und schreibt eine Offline-Seite für den Reiter „Graphen".

Das Ergebnis enthält alle Ordner- und Dateinamen, liegt deshalb nur lokal unter OUT und nie im Repo.
"""
import array, base64, gzip, json, os, subprocess, sys, time
from pathlib import Path

HERE = Path(__file__).resolve().parent
OUT = Path("~/.local/share/logsentry/festplatten-stadt.html").expanduser()
INFO = OUT.with_suffix(".json")  # Kurzfassung für die Kachel in der Werkbank
# Eigene Viertelnamen, nur lokal: {"Pfad relativ zu ~": ["Name", Farbgruppe 0-5]}
EXTRA = OUT.with_name("festplatten-stadt-viertel.json")
BIG = 256  # KB. Dateien ab hier sind eigene Gebäude, kleinere werden je Ordner zu einem Haus zusammengefasst
HOME = str(Path.home())[1:]
# Pfad -> (Viertelname, Farbgruppe). Farbe vererbt sich nach unten.
THEME = {
    "": ("Festplatte", 2), "home": ("Home", 5), HOME: ("Home", 5),
    HOME + "/.steam": ("Steam-Spiele", 0), HOME + "/Games": ("Spiele", 0), HOME + "/.wine": ("Wine", 0),
    "timeshift": ("Timeshift-Backups", 1),
    "usr": ("Programme und Bibliotheken", 2), "var": ("Systemdaten", 2), "boot": ("Boot und Kernel", 2), "etc": ("Einstellungen", 2),
    HOME + "/logsentry": ("logsentry", 3),
    HOME + "/.local": ("Lokale App-Daten", 4), HOME + "/.var": ("Flatpak-Daten", 4), HOME + "/.cache": ("Cache", 4),
    HOME + "/.config": ("App-Einstellungen", 4), HOME + "/.rustup": ("Rust", 3), HOME + "/.cargo": ("Cargo", 3),
    HOME + "/.claude": ("Claude", 4), HOME + "/.npm": ("npm", 3), HOME + "/.nvm": ("Node", 3), HOME + "/.vscode-oss": ("VSCodium", 4),
}


def load_extra():
    try:
        return {f"{HOME}/{p}": tuple(v) for p, v in json.loads(EXTRA.read_text(encoding="utf-8")).items()}
    except FileNotFoundError:
        return {}


def rows(root):
    """find liefert Vorordnung (Ordner direkt vor seinem Inhalt); belegter Platz statt Dateilänge."""
    p = subprocess.Popen(["find", root, "-xdev", "-printf", r"%y %b %n %i %d %f\0"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    rest = b""
    while chunk := p.stdout.read(1 << 22):
        parts = (rest + chunk).split(b"\0")
        rest = parts.pop()
        for r in parts:
            y, b, n, i, d, name = r.split(b" ", 5)
            yield y, int(b), n, i, int(d), name


def scan(root):
    kind, depth, size, count, names = array.array("B"), array.array("B"), array.array("I"), array.array("I"), []
    seen, small, nfiles = set(), [], 0

    def add(k, d, s, c, n):
        kind.append(k); depth.append(d); size.append(min(s, 2**32 - 1)); count.append(c); names.append(n)

    def close(to):  # offene Ordner bis Tiefe `to` schließen, kleine Dateien als Sammelhaus anhängen
        while len(small) > to:
            c, s = small.pop()
            if c:
                add(2, len(small) + 1, (s + 1) // 2, c, b"")

    for y, b, n, i, d, name in rows(root):
        if y == b"d":
            close(d)
            add(0, d, b // 2, 0, name)
            small.append([0, 0])
            continue
        nfiles += 1
        if n != b"1":  # Hardlinks (Timeshift) nur einmal zählen
            if i in seen:
                b = 0
            seen.add(i)
        close(d)
        if b >= BIG * 2:
            add(1, d, b // 2, 1, name)
        else:
            small[-1][0] += 1
            small[-1][1] += b
    close(0)
    return kind, depth, size, count, names, nfiles


def pack(kind, depth, size, count, names):
    blob = b"".join([len(kind).to_bytes(4, "little"), size.tobytes(), count.tobytes(), kind.tobytes(), depth.tobytes(), b"\0".join(names)])
    return base64.b64encode(gzip.compress(blob, 6)).decode()


def mark(kind, depth, names):
    """Nicht lesbare Ordner auf Art 3 setzen (nur blattlose prüfen), Viertel den Knotennummern zuordnen."""
    theme, path = {}, []
    for i, (k, d) in enumerate(zip(kind, depth)):
        if k:
            continue
        del path[d:]
        path.append(names[i])
        if d <= 4:
            p = b"/".join(path[1:]).decode("utf8", "replace")
            if p in THEME:
                theme[i] = THEME[p]
        if (i + 1 == len(kind) or depth[i + 1] <= d) and not os.access(b"/" + b"/".join(path[1:]), os.R_OK | os.X_OK):
            kind[i] = 3
    return theme


def summary(depth, size, theme, meta):
    """Größe je benanntem Viertel, absteigend: [[Name, KB, Farbgruppe]]; Durchgangsordner (/, home) ausgelassen."""
    out = []
    for i, (name, colour) in theme.items():
        end = i + 1
        while end < len(depth) and depth[end] > depth[i]:
            end += 1
        if name not in ("Festplatte", "Home"):
            out.append([name, sum(size[i:end]), colour])
    return {"used": meta["used"], "date": meta["date"], "dirs": meta["dirs"], "hoods": sorted(out, key=lambda h: -h[1])}


def write(path, text):
    """Nur für den eigenen Benutzer lesbar und in einem Schritt ersetzt, damit die Werkbank nie eine halbe Datei lädt."""
    tmp = path.with_suffix(".tmp")
    tmp.touch(mode=0o600)
    tmp.write_text(text, encoding="utf-8")
    tmp.replace(path)


def selftest():
    import tempfile
    with tempfile.TemporaryDirectory() as t:
        r = Path(t)
        (r / "a/b/c").mkdir(parents=True)
        (r / "a/gross").write_bytes(os.urandom(600_000))
        (r / "a/klein").write_bytes(b"x")
        os.link(r / "a/gross", r / "a/b/link")
        k, d, s, c, n, f = scan(t)
        assert f == 3 and list(k).count(0) == 4 and list(k).count(1) == 1, (list(k), n)
        du = int(subprocess.check_output(["du", "-sk", t]).split()[0])
        assert abs(sum(s) - du) <= 4, (sum(s), du)
        assert all(d[i + 1] <= d[i] + 1 for i in range(len(d) - 1))


if __name__ == "__main__":
    selftest()
    THEME.update(load_extra())
    t = time.time()
    kind, depth, size, count, names, nfiles = scan("/")
    theme = mark(kind, depth, names)
    st = os.statvfs("/")
    meta = {"total": st.f_blocks * st.f_frsize / 1024, "free": st.f_bavail * st.f_frsize / 1024, "used": (st.f_blocks - st.f_bfree) * st.f_frsize / 1024,
            "date": time.strftime("%d.%m.%Y, %H:%M"), "big": BIG, "theme": theme}
    ks = list(kind)
    html = (HERE / "stadt.html").read_text(encoding="utf-8")
    for key, val in (("/*META*/", "const META=" + json.dumps(meta, ensure_ascii=False).replace("<", "\\u003c")), ("/*DATA*/", pack(kind, depth, size, count, names))):
        assert html.count(key) == 1, key
        html = html.replace(key, val)
    OUT.parent.mkdir(parents=True, exist_ok=True)
    write(OUT, html)
    write(INFO, json.dumps(summary(depth, size, theme, {**meta, "dirs": ks.count(0) + ks.count(3)}), ensure_ascii=False))
    print(f"{ks.count(0) + ks.count(3)} Ordner ({ks.count(3)} nicht lesbar), {nfiles} Dateien, davon {ks.count(1)} einzeln; "
          f"{sum(size) / 2**20:.1f} GB von {meta['used'] / 2**20:.1f} GB belegt; {len(html) / 1e6:.1f} MB HTML; {time.time() - t:.0f} s -> {OUT}")
