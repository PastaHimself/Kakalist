"""Recognize original vertical synthetic list rows, not duplicates in the nested Spotlight rail."""
from benchmark_android_home import ROW
from benchmark_android_library import bounds


def frame(nodes):
    choices = [(bounds(n), n) for n in nodes if n.get("scrollable") == "true"]
    if not choices:
        return None
    r, root = max(choices, key=lambda x: (x[0][3]-x[0][1])*(x[0][2]-x[0][0]))
    rows = set()
    def descend(n):
        if n is not root and n.get("scrollable") == "true":
            return
        if n.get("visible-to-user") == "false":
            return
        label = " ".join(n.get(k, "") for k in ("text","content-desc"))
        matched = ROW.findall(label)
        if matched:
            b = bounds(n)
            if max(b[0],r[0]) < min(b[2],r[2]) and max(b[1],r[1]) < min(b[3],r[3]):
                rows.update(map(int, matched))
        for child in n.findall("node"):
            descend(child)
    descend(root)
    return r, sorted(rows)
