#!/usr/bin/env python3
"""Öffnet den Werkbank-Prototyp als eigenes Programmfenster (GTK 3 + WebKitGTK 4.1) statt im Browser."""
import base64
import hashlib
import json
import re
import socket
import subprocess
import sys
import threading
import time
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from pathlib import Path

import gi

gi.require_version("Gdk", "3.0")
gi.require_version("Gtk", "3.0")
gi.require_version("WebKit2", "4.1")
from gi.repository import Gdk, GLib, Gtk, WebKit2  # noqa: E402

from graphen import GRAPHS, load_all  # noqa: E402

# Muss zur StartupWMClass der .desktop-Datei passen, damit die Taskleiste das Fenster dem Starter zuordnet.
GLib.set_prgname("logsentry-werkbank")
Gdk.set_program_class("logsentry-werkbank")
page = Path(__file__).resolve().with_name("index.html")

# Tastenbilder des aktiven OpenDeck-Profils für das Tastenfeld auf dem Tisch, ebenfalls nur zur Laufzeit.
OPENDECK = Path("~/.var/app/me.amankhanna.opendeck/config/opendeck").expanduser()
MIME = {".png": "image/png", ".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".svg": "image/svg+xml"}


def load_deck():
    """Bild und Text der sechs Displaytasten, oder None (dann zeigt die Seite Beispieltasten)."""
    try:
        device = next((OPENDECK / "profiles").glob("*.json"))
        profile = json.loads(device.read_text(encoding="utf-8"))["selected_profile"]
        keys = json.loads((device.with_suffix("") / f"{profile}.json").read_text(encoding="utf-8"))["keys"]
        out = []
        for i, key in enumerate(keys[:6]):
            state = key["states"][key.get("current_state", 0)] if key else {}
            name = state.get("image_override") or state.get("image") or ""
            # Eigene Bilder stehen nur mit Dateinamen im Profil, Plugin-Symbole mit Pfad ab dem Config-Ordner
            img = OPENDECK / name if "/" in name else OPENDECK / "images" / device.stem / profile / f"Keypad.{i}.0" / name
            data = base64.b64encode(img.read_bytes()).decode() if img.suffix in MIME and img.is_file() else None
            out.append({"img": data and f"data:{MIME[img.suffix]};base64,{data}",
                        "text": (state.get("text_override") or state.get("text") or "") if state.get("show") else ""})
        return out
    except (OSError, ValueError, KeyError, IndexError, TypeError, StopIteration) as e:
        print(f"OpenDeck-Profil nicht geladen: {e!r}", file=sys.stderr)
        return None


# Motiv des Mauspads (lizenzgeschützt, daher nur lokal und nie im Repo); fehlt die Datei, zeigt die Seite eine eigene Karte.
PAD = Path("~/.local/share/logsentry/werkbank-mauspad.jpg").expanduser()


def load_pad():
    """Mauspad-Bild als Data-URI oder None."""
    try:
        return "data:image/jpeg;base64," + base64.b64encode(PAD.read_bytes()).decode()
    except OSError:
        return None


# Festplatten-Stadt: von stadt.py gebaut (just werkbank-stadt). Enthält alle Dateinamen der Platte, daher nie im Repo.
STADT = Path("~/.local/share/logsentry/festplatten-stadt.html").expanduser()


def load_stadt():
    """Adresse der Stadt und Größen der Viertel für die Kachel, oder None (dann fehlt die Kachel)."""
    try:
        info = json.loads(STADT.with_suffix(".json").read_text(encoding="utf-8"))
        return {**info, "url": STADT.as_uri()} if STADT.is_file() else None
    except (OSError, ValueError) as e:
        print(f"Festplatten-Stadt nicht geladen (just werkbank-stadt baut sie): {e}", file=sys.stderr)
        return None


# Kern und Schale: ausführliche 3D-Seite aus Wissensgraph und Home-Graph, ebenfalls nur lokal.
KERN = Path("~/wissensgraph-3d/index.html").expanduser()


def load_kern():
    """Adresse, Kennzahlen und Vorschaubild der 3D-Seite, oder None (dann zeigt die Seite ihre einfache Darstellung)."""
    try:
        info = json.loads(KERN.with_suffix(".json").read_text(encoding="utf-8"))
        img = KERN.with_name("vorschau.jpg")
        data = "data:image/jpeg;base64," + base64.b64encode(img.read_bytes()).decode() if img.is_file() else None
        return {**info, "url": KERN.as_uri(), "img": data} if KERN.is_file() else None
    except (OSError, ValueError) as e:
        print(f"Kern und Schale (3D) nicht geladen: {e}", file=sys.stderr)
        return None


def file_stamps():
    """Änderungszeiten der Graph-Dateien, 0 = fehlt."""
    def stamp(p):
        try:
            return Path(p).expanduser().stat().st_mtime_ns
        except OSError:
            return 0
    return {"graphs": [stamp(p) for p in GRAPHS.values()], "stadt": [stamp(STADT.with_suffix(".json"))],
            "seite": [stamp(KERN)], "kern": [stamp(KERN.with_suffix(".json")), stamp(KERN), stamp(KERN.with_name("vorschau.jpg"))]}


stamps_at_start = file_stamps()  # vor dem Einlesen, damit keine Änderung dazwischen verloren geht
content = WebKit2.UserContentManager()
content.add_script(WebKit2.UserScript.new(
    "window.WERKBANK_GRAPHS = " + json.dumps(load_all(), ensure_ascii=False) + ";"
    "window.WERKBANK_DECK = " + json.dumps(load_deck(), ensure_ascii=False) + ";"
    "window.WERKBANK_STADT = " + json.dumps(load_stadt(), ensure_ascii=False) + ";"
    "window.WERKBANK_KERN = " + json.dumps(load_kern(), ensure_ascii=False) + ";"
    "window.WERKBANK_PAD = " + json.dumps(load_pad()) + ";",
    WebKit2.UserContentInjectedFrames.TOP_FRAME, WebKit2.UserScriptInjectionTime.START, None, None))

# Live-Werte vom Daemon (nur lesend: Hello mit Abo, danach werden nur Zeilen gelesen; keine Aktionen).
# Protokoll siehe proto/src/wire.rs: JSON-Zeilen, Version 2.
SOCKET = "/run/logsentry/collector.sock"
PROTOCOL_VERSION = 2
ANSI = re.compile(r"\x1b\[[0-9;]*[A-Za-z]")
LEVEL = {"info": "INFO", "warn": "WARN", "critical": "CRIT"}


def compact(a):
    """AnomalyEvent -> [id, Zeit ms, Stufe, Unit, Score, Template, Zeile] ohne ANSI-Farbcodes."""
    return [a["id"], a["timestamp_us"] // 1000, LEVEL.get(a["level"], "INFO"), a.get("unit") or "–",
            round(a["breakdown"]["combined"], 2), ANSI.sub("", a["template_text"])[:400],
            ANSI.sub("", a["sample_message"])[:800]]


def push(msg):
    """Reicht eine Nachricht an die Seite weiter (nur im GTK-Hauptthread)."""
    js = "window.werkbankLive && window.werkbankLive(" + json.dumps(msg, ensure_ascii=False) + ")"
    GLib.idle_add(lambda: view.evaluate_javascript(js, -1, None, None, None, None, None) and False)


def system_values(sy):
    """Systemwerte des Daemons (dieselben wie in der GUI) plus GPU-Werte, die der Daemon nicht liefert."""
    return {
        "cpu": sy["cpu"]["global_usage_percent"],
        "mem": [sy["memory"]["used_bytes"], sy["memory"]["total_bytes"], sy["memory"]["used_percent"]],
        "load": [sy["load"]["one"], sy["load"]["five"], sy["load"]["fifteen"]],
        "disks": {d["mount_point"]: [d["used_percent"], d["available_bytes"]] for d in sy.get("disks", [])},
        "parts": PARTITIONS,
        "temps": {t["label"]: t["celsius"] for t in sy.get("temperatures", [])},
        "gpu": gpu_values(),
    }


def partitions(disk="/dev/nvme0n1"):
    """Partitionen der System-SSD als [Dateisystem, Bytes, Einhängepunkt] aus lsblk (ohne Root); leer bei Fehler."""
    try:
        out = subprocess.run(["lsblk", "-b", "-J", "-o", "NAME,SIZE,FSTYPE,MOUNTPOINT", disk],
                             capture_output=True, text=True, timeout=5, check=True).stdout
        return [[p["fstype"], p["size"], p["mountpoint"]] for p in json.loads(out)["blockdevices"][0].get("children", [])]
    except (OSError, ValueError, KeyError, IndexError, subprocess.SubprocessError):
        return []


PARTITIONS = partitions()


def find_gpu():
    """Geräteordner der dedizierten AMD-Karte (größter VRAM), nicht der iGPU des Ryzen."""
    best = None
    for dev in Path("/sys/class/drm").glob("card[0-9]*/device"):
        try:
            if (dev / "vendor").read_text().strip() != "0x1002":
                continue
            vram = int((dev / "mem_info_vram_total").read_text())
        except (OSError, ValueError):
            continue
        if not best or vram > best[0]:
            best = (vram, dev)
    return best[1] if best else None


GPU_DEV = find_gpu()


def gpu_values():
    """Auslastung, VRAM, Leistung und Lüfter aus amdgpu-sysfs (ohne Root lesbar); fehlende Werte bleiben None."""
    if not GPU_DEV:
        return None

    def read(rel, scale=1):
        try:
            return int(next(GPU_DEV.glob(rel)).read_text()) / scale
        except (OSError, ValueError, StopIteration):
            return None

    return {"busy": read("gpu_busy_percent"), "vram": [read("mem_info_vram_used"), read("mem_info_vram_total")],
            "power": read("hwmon/hwmon*/power1_average", 1e6), "fan": read("hwmon/hwmon*/fan1_input")}


# Weltkugel: dieselben Daten wie der Netzwerk-Tab, geliefert von `logsentry-gui --netzkarte-json`
# (Verbindungen, Orte, Routen). Nur ein Build aus diesem Repo kennt den Schalter; eine ältere installierte
# GUI würde stattdessen ihr Fenster öffnen, deshalb kein Rückfall auf den PATH.
REPO = Path(__file__).resolve().parents[2]
NETMAP_BINARIES = [REPO / "target/release/logsentry-gui", REPO / "target/debug/logsentry-gui"]


def netmap_bridge():
    exe = max((b for b in NETMAP_BINARIES if b.exists()), key=lambda b: b.stat().st_mtime, default=None)
    if not exe:
        print("Weltkugel: kein logsentry-gui-Build gefunden (just werkbank baut ihn)", file=sys.stderr)
        return
    while True:
        try:
            with subprocess.Popen([str(exe), "--netzkarte-json"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                                  text=True) as proc:
                for line in proc.stdout:
                    if line.startswith("{"):  # Log-Zeilen der GUI landen ebenfalls auf stdout
                        push({"t": "net", "d": json.loads(line)})
        except (OSError, ValueError) as e:
            print(f"Weltkugel-Export fehlgeschlagen: {e}", file=sys.stderr)
        time.sleep(5)


def daemon_bridge():
    hello = {"type": "hello", "protocol_version": PROTOCOL_VERSION, "client_name": "logsentry-werkbank",
             "client_version": "0.1", "subscription": {"snapshots": True, "anomalies": True, "snapshot_interval_ms": 1000}}
    while True:
        try:
            with socket.socket(socket.AF_UNIX) as s:
                s.connect(SOCKET)
                s.sendall((json.dumps(hello) + "\n").encode())
                for line in s.makefile(encoding="utf-8"):
                    m = json.loads(line)
                    t = m.get("type")
                    if t == "snapshot":
                        w = m["window"]
                        push({"t": "snap", "e": w["entropy_bits"], "z": w["entropy_z"], "n": w["events_in_window"]})
                        if m.get("system"):
                            push({"t": "sys", "s": system_values(m["system"])})
                    elif t == "recent_anomalies":
                        push({"t": "recent", "a": [compact(a) for a in m["anomalies"]]})
                    elif t == "anomaly":
                        push({"t": "anom", "a": compact(m)})
                    elif t == "goodbye":
                        print(f"Daemon beendet die Verbindung: {m.get('reason')}", file=sys.stderr)
                        if (m.get("reason") or {}).get("reason") == "version_mismatch":
                            push({"t": "offline"})
                            return  # passt nicht zu diesem Daemon; Neuversuche wären sinnlos
                        break
        except (OSError, ValueError, KeyError) as e:
            print(f"Daemon nicht erreichbar ({SOCKET}): {e}", file=sys.stderr)
        push({"t": "offline"})
        time.sleep(5)


# Router an der Wand: Verbindungsstatus und Geräteliste der Fritz!Box über TR-064 (nur lesende Aktionen, Digest-Login
# mit eigenem Benutzer). Das Ereignisprotokoll kommt aus der Weboberfläche (data.lua, Filter „Alle"), weil TR-064
# (GetDeviceLog) nur einen Teil liefert: ohne System-Meldungen wie die der Powerline-Adapter. Zugangsdaten liegen
# außerhalb des Repos in FRITZ_CRED.
FRITZ = "http://fritz.box:49000"
FRITZ_WEB = "http://fritz.box"
FRITZ_CRED = Path("~/.config/fritzbox-cred").expanduser()
FRITZ_INTERVAL = 30
# Meldungen, die auf eine Störung hindeuten. Die nächtliche Zwangstrennung („getrennt") gilt bewusst nicht als Problem.
PROBLEM = re.compile(r"antwortet nicht|Zeitüberschreitung|unzulässige Verkabelung|fehlgeschlagen|Fehler|Störung|gestört"
                     r"|nicht erreichbar|ungültig|abgelehnt|Überlast", re.IGNORECASE)


def fritz_cred():
    cred = dict(l.split("=", 1) for l in FRITZ_CRED.read_text(encoding="utf-8").splitlines() if "=" in l)
    return cred["FRITZ_USERNAME"].strip(), cred["FRITZ_PASSWORD"].strip()


def fritz_opener():
    pm = urllib.request.HTTPPasswordMgrWithDefaultRealm()
    pm.add_password(None, FRITZ, *fritz_cred())
    return urllib.request.build_opener(urllib.request.HTTPDigestAuthHandler(pm))


def tr064(op, control, service, action):
    """Eine TR-064-Aktion ohne Argumente; liefert die New*-Ausgabewerte."""
    body = ('<?xml version="1.0"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" '
            's:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/"><s:Body>'
            f'<u:{action} xmlns:u="{service}"/></s:Body></s:Envelope>')
    req = urllib.request.Request(FRITZ + control, body.encode(), {
        "Content-Type": 'text/xml; charset="utf-8"', "SOAPAction": f"{service}#{action}"})
    with op.open(req, timeout=10) as r:
        return {e.tag: e.text for e in ET.fromstring(r.read()).iter() if e.tag.startswith("New")}


def web_login():
    """Anmeldung an der Weboberfläche (login_sid.lua, PBKDF2-Verfahren ab FRITZ!OS 7.24); liefert die Sitzungs-ID."""
    user, pw = fritz_cred()
    url = FRITZ_WEB + "/login_sid.lua?version=2"
    with urllib.request.urlopen(url, timeout=10) as r:
        challenge = ET.fromstring(r.read()).findtext("Challenge") or ""
    if not challenge.startswith("2$"):
        raise ValueError("Fritz!Box bietet kein PBKDF2-Login an")
    _, it1, salt1, it2, salt2 = challenge.split("$")
    h1 = hashlib.pbkdf2_hmac("sha256", pw.encode(), bytes.fromhex(salt1), int(it1))
    response = salt2 + "$" + hashlib.pbkdf2_hmac("sha256", h1, bytes.fromhex(salt2), int(it2)).hex()
    with urllib.request.urlopen(url, urllib.parse.urlencode({"username": user, "response": response}).encode(),
                                timeout=10) as r:
        sid = ET.fromstring(r.read()).findtext("SID")
    if not sid or sid == "0" * 16:
        raise ValueError("Anmeldung an der Fritz!Box abgelehnt")
    return sid


web_sid = None  # Sitzung wird weiterverwendet, sonst stünde alle 30 s eine neue Anmeldung im Protokoll der Box


def fritz_log():
    """Ereignisprotokoll (Filter „Alle") -> [Zeit ms, Text, Problem?, Gruppe], neueste zuerst wie in der Box."""
    global web_sid
    for _ in range(2):
        web_sid = web_sid or web_login()
        form = urllib.parse.urlencode({"sid": web_sid, "page": "log", "lang": "de", "filter": "all", "xhr": 1})
        with urllib.request.urlopen(FRITZ_WEB + "/data.lua", form.encode(), timeout=15) as r:
            body = r.read()
        try:
            entries = json.loads(body)["data"]["log"]
            break
        except (ValueError, KeyError, TypeError):
            web_sid = None  # Sitzung abgelaufen: einmal neu anmelden
    else:
        raise ValueError("Ereignisprotokoll der Fritz!Box nicht lesbar")
    out = []
    for e in entries:
        d, mo, y = (int(v) for v in e["date"].split("."))
        h, mi, s = (int(v) for v in e["time"].split(":"))
        ts = time.mktime((2000 + y, mo, d, h, mi, s, 0, 0, -1))
        msg = str(e.get("msg", "")).strip()
        out.append([int(ts * 1000), msg, bool(PROBLEM.search(msg)), e.get("group") or ""])
    return out


def fritz_snapshot(op):
    log = fritz_log()
    st = tr064(op, "/upnp/control/wanpppconn1", "urn:dslforum-org:service:WANPPPConnection:1", "GetStatusInfo")
    path = tr064(op, "/upnp/control/hosts", "urn:dslforum-org:service:Hosts:1",
                 "X_AVM-DE_GetHostListPath")["NewX_AVM-DE_HostListPath"]
    with op.open(FRITZ + path, timeout=10) as r:
        items = ET.fromstring(r.read()).findall("Item")
    hosts = [[i.findtext("HostName") or "–", i.findtext("IPAddress") or "", i.findtext("MACAddress") or "",
              i.findtext("Active") == "1", i.findtext("InterfaceType") or "", i.findtext("X_AVM-DE_Guest") == "1",
              int(i.findtext("X_AVM-DE_Speed") or 0)] for i in items]
    return {"log": log, "conn": st.get("NewConnectionStatus"), "uptime": int(st.get("NewUptime") or 0), "hosts": hosts}


def fritz_bridge():
    global web_sid
    while True:
        try:
            push({"t": "fritz", "d": fritz_snapshot(fritz_opener())})
        except FileNotFoundError:
            push({"t": "fritz", "d": {"err": f"Keine Zugangsdaten ({FRITZ_CRED})"}})
            return  # ohne Zugangsdaten bleibt der Router aus; kein Dauer-Neuversuch
        except (OSError, ValueError, KeyError, ET.ParseError) as e:  # urllib-Fehler sind OSError
            # Sitzung verwerfen: nach einem Neustart der Box wäre sie ungültig, und eine ungültige Sitzungs-ID wertet
            # die Box als gescheiterte Anmeldung und beendet alle Sitzungen dieser IP (auch die im Browser).
            web_sid = None
            print(f"Fritz!Box nicht erreichbar: {e}", file=sys.stderr)
            push({"t": "fritz", "d": {"err": "Fritz!Box nicht erreichbar"}})
        time.sleep(FRITZ_INTERVAL)


FILES_EVERY = 5  # Sekunden zwischen zwei Blicken auf die Änderungszeiten


def files_bridge(seen):
    """Meldet geänderte Graph-Dateien an die Seite, damit sie ohne Neustart aktuell bleibt."""
    before = seen
    while True:
        time.sleep(FILES_EVERY)
        now = file_stamps()
        # Erst übernehmen, wenn zwei Blicke hintereinander gleich sind: dann schreibt gerade niemand mehr
        changed = [k for k in now if now[k] != seen[k] and now[k] == before[k]]
        before = now
        msg = {}
        if "graphs" in changed:
            graphs = load_all()
            if len(graphs) > len(GRAPHS):  # beide Graphen und die Brücken; sonst beim nächsten Blick noch einmal
                msg["graphs"] = graphs
                seen = {**seen, "graphs": now["graphs"]}
        if "stadt" in changed and (stadt := load_stadt()):
            msg["stadt"] = stadt
            seen = {**seen, "stadt": now["stadt"]}
        if "kern" in changed and (kern := load_kern()):
            msg["kern"] = {**kern, "neu": now["seite"] != seen["seite"]}  # neu = die 3D-Seite selbst, nicht nur das Bild
            seen = {**seen, "kern": now["kern"], "seite": now["seite"]}
        if msg:
            push({"t": "files", "d": msg})


def on_load(_view, event):
    if event == WebKit2.LoadEvent.FINISHED and not getattr(on_load, "started", False):
        on_load.started = True
        threading.Thread(target=daemon_bridge, daemon=True).start()
        threading.Thread(target=netmap_bridge, daemon=True).start()
        threading.Thread(target=fritz_bridge, daemon=True).start()
        threading.Thread(target=files_bridge, args=(stamps_at_start,), daemon=True).start()


settings = WebKit2.Settings(
    enable_webgl=True,
    hardware_acceleration_policy=WebKit2.HardwareAccelerationPolicy.ALWAYS,
    enable_developer_extras="--debug" in sys.argv,
    enable_write_console_messages_to_stdout=True,
)
view = WebKit2.WebView(settings=settings, user_content_manager=content)
view.connect("load-changed", on_load)
view.load_uri(page.as_uri())

win = Gtk.Window(title="logsentry Werkbank")
win.set_icon_name("utilities-system-monitor")
win.set_default_size(1600, 1000)
win.add(view)
win.connect("destroy", Gtk.main_quit)
win.maximize()
win.show_all()
Gtk.main()
