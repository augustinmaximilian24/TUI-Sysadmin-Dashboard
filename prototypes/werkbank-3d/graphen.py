"""Lädt Wissensgraph und Home-Graph für die Werkbank (ohne GTK, damit auch andere Skripte sie nutzen können)."""
import json
import re
import sys
from pathlib import Path

# Dieselben Dateien wie die Graph-Tabs der GUI (Defaults aus core/src/config.rs). Sie werden nur zur Laufzeit
# eingespielt und landen nie im Repo; fehlt eine Datei, zeigt die Seite Beispieldaten.
GRAPHS = {
    "kg": "~/.claude/activity-log/graphify-out/graph.json",
    "home": "~/.local/share/homegraph/graph.json",
}


def load_graph(path):
    """Liest eine graph.json (NetworkX node_link_data) und verdichtet sie auf das Format der Seite."""
    try:
        g = json.loads(Path(path).expanduser().read_text(encoding="utf-8"))
    except (OSError, ValueError) as e:
        print(f"Graph nicht geladen ({path}): {e}", file=sys.stderr)
        return None
    groups, group_idx, ids, nodes = [], {}, {}, []
    for n in g.get("nodes", []):
        name = str(n.get("community_name") or n.get("community") or "ohne Gruppe")
        if name not in group_idx:
            group_idx[name] = len(groups)
            groups.append(name)
        ids[n["id"]] = len(nodes)
        nodes.append([str(n.get("label") or n["id"]), group_idx[name]])
    links = [
        [ids[l["source"]], ids[l["target"]], int(l.get("confidence") == "EXTRACTED")]
        for l in g.get("links", [])
        if l.get("source") in ids and l.get("target") in ids
    ]
    raw = [(str(n["id"]), str(n.get("source_file") or "")) for n in g.get("nodes", [])]
    return {"groups": groups, "nodes": nodes, "links": links}, raw


def find_bridges(kg, home):
    """Verbindet beide Graphen: [[Index im Wissensgraph, Index im Home-Graph]], nur über eindeutige Bezüge.

    Gleicher Name (Notiz oder Projektordner), Quelldatei des Knotens oder Tagesprotokoll zum selben Datum.
    kg/home = [(id, source_file)]; die Home-IDs sind Pfade relativ zu ~.
    """
    by_id = {i: n for n, (i, _) in enumerate(home)}
    out = set()
    for a, (kid, src) in enumerate(kg):
        targets = [kid]
        for path in by_id:
            if path.endswith(f"/memory/{kid}.md") or (src.endswith(".md") and path.endswith(f"/activity-log/{src}")):
                targets.append(path)
        for day in re.findall(r"20\d\d-\d\d-\d\d", src + " " + re.sub(r"^(\d{4})_(\d\d)_(\d\d).*", r"\1-\2-\3", kid)):
            targets += [f".remember/today-{day}.md", f".remember/today-{day}.done.md"]
        out.update((a, by_id[t]) for t in targets if t in by_id)
    return sorted(out)


def load_all():
    """Beide Graphen im Format der Seite, dazu die Brücken, falls beide lesbar sind."""
    loaded = {k: v for k, v in ((k, load_graph(p)) for k, p in GRAPHS.items()) if v}
    graphs = {k: v[0] for k, v in loaded.items()}
    if len(loaded) == len(GRAPHS):
        graphs["bridges"] = find_bridges(loaded["kg"][1], loaded["home"][1])
    return graphs


if __name__ == "__main__":  # Selbsttest der Brückenregeln
    assert find_bridges([("notiz", ""), ("x", "a.md"), ("2026_10_01_y", ""), ("fremd", "")],
                        [("p/memory/notiz.md", ""), ("q/activity-log/a.md", ""), (".remember/today-2026-10-01.md", "")]) == [(0, 0), (1, 1), (2, 2)]
    print("ok")
