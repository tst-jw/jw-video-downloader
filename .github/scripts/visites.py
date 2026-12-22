"""Cumule les visites du dépôt jour par jour (GitHub ne garde que 14 jours).

Usage : visites.py <views.json> <dossier de la branche stats>
Écrit visites.json (détail par jour) et badge-visites.json (pour shields.io).
"""
import json, os, sys

views = json.load(open(sys.argv[1], encoding="utf-8"))
out = sys.argv[2]
path = os.path.join(out, "visites.json")
data = json.load(open(path, encoding="utf-8")) if os.path.exists(path) else {"jours": {}}
for v in views.get("views", []):
    jour = v["timestamp"][:10]
    data["jours"][jour] = {"visites": v["count"], "visiteurs": v["uniques"]}
data["jours"] = dict(sorted(data["jours"].items()))
total = sum(j["visites"] for j in data["jours"].values())
json.dump(data, open(path, "w", encoding="utf-8"), indent=1, ensure_ascii=False)
badge = {"schemaVersion": 1, "label": "Visites", "message": f"{total:,}".replace(",", " "), "color": "1f3a5f"}
json.dump(badge, open(os.path.join(out, "badge-visites.json"), "w", encoding="utf-8"), ensure_ascii=False)
print("Total des visites :", total)
