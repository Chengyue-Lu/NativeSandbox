"""Import the approved T1 task map. Run from any directory with Python 3.10+."""
import csv
import heapq
import json
from math import hypot, inf
from pathlib import Path
import re
import sys

REPO = Path(__file__).resolve().parent.parent
DESTINATION = REPO / "engine/client/src/handbook/farming_map.rs"
ROLES = {
    "开工": "Foundation",
    "核心": "Research",
    "主路": "Main",
    "起步": "Side",
    "支线": "Side",
    "替代": "Side",
    "结业": "Graduation",
    "指引": "Side",
}
CENTERS = {"Bench", "Research"}
PRIMARY_ROLES = {"开工", "核心", "主路", "结业"}


def crosses(start, end, box):
    low, high = 0.0, 1.0
    for axis in range(2):
        delta = end[axis] - start[axis]
        if not delta:
            if not box[axis] <= start[axis] <= box[axis + 2]:
                return False
            continue
        limits = sorted((box[i] - start[axis]) / delta for i in (axis, axis + 2))
        low, high = max(low, limits[0]), min(high, limits[1])
        if low > high:
            return False
    return True


def route(start, end, obstacles):
    """Keep clear of intervening cards and titles on the same square grid."""
    points = [start, end]
    boxes = []
    for _ in range(len(obstacles) + 1):
        added = [b for b in obstacles if b not in boxes and any(
            crosses(a, z, b) for a, z in zip(points, points[1:]))]
        if not added:
            return points
        boxes.extend(added)
        nodes = [start, end] + [
            (x, y) for left, top, right, bottom in boxes
            for x in (left - 5, right + 5) for y in (top - 5, bottom + 5)
            if not any(l <= x <= r and t <= y <= b for l, t, r, b in boxes)
        ]
        distances = [0.0] + [inf] * (len(nodes) - 1)
        parent = [None] * len(nodes)
        pending = [(0.0, 0)]
        while pending:
            length, i = heapq.heappop(pending)
            if i == 1:
                break
            if length != distances[i]:
                continue
            for j, other in enumerate(nodes[1:], 1):
                here = nodes[i]
                cost = length + hypot(*(b - a for a, b in zip(here, other)))
                if j != 1:
                    cost += 9.0
                if cost < distances[j] and not any(crosses(here, other, box) for box in boxes):
                    distances[j] = cost
                    parent[j] = i
                    heapq.heappush(pending, (cost, j))
        if parent[1] is None:
            raise ValueError(f"No clear route between {start} and {end}")
        points = []
        i = 1
        while i is not None:
            points.append(nodes[i])
            i = parent[i]
        points.reverse()
    raise ValueError(f"Route between {start} and {end} did not settle")


def port(center, toward, id_):
    dx, dy = (b - a for a, b in zip(center, toward))
    half = 36 if id_ in CENTERS else 32
    vertical = half + (20 if dy > 0 else 5)
    fraction = min((half + 5) / abs(dx) if dx else inf, vertical / abs(dy) if dy else inf)
    return (center[0] + dx * fraction, center[1] + dy * fraction)


def source_cards(project):
    delivery = project / "mc_native_plan_v0.2/delivery"
    layout = json.loads((delivery / "t1_radial_layout.json").read_text(encoding="utf-8"))
    if layout["format"] != "mc-t1-grid-v1" or layout["step"] != 56 or layout["unplaced"]:
        raise ValueError("Expected a complete mc-t1-grid-v1 export with 56-unit cells")
    with (delivery / "t1_task_relations.csv").open(encoding="utf-8-sig", newline="") as file:
        rows = {row["任务ID"]: row for row in csv.DictReader(file)}
    positions = {node["id"]: (node["col"], node["row"]) for node in layout["nodes"]}
    if (rows.keys() != positions.keys() or len(positions) != len(layout["nodes"])
            or len(set(positions.values())) != len(positions)):
        raise ValueError("Task IDs or grid cells disagree between the map and relation table")
    dependencies = {}
    for node in layout["nodes"]:
        id_ = node["id"]
        row = rows[id_]
        if (node["label"] != row["任务"]
                or positions[id_] != (int(row["列"]), int(row["行"]))):
            raise ValueError(f"Task description or placement disagrees for {id_}")
        expression = row["前序ID表达式"]
        ids = re.split(r"[+/]", expression) if expression else []
        if not set(ids) <= rows.keys() or "+" in expression and "/" in expression:
            raise ValueError(f"Unsupported prerequisites for {id_}: {expression}")
        dependencies[id_] = ("Any" if "/" in expression else "All", ids)
    outbound = [(id_, to) for id_, row in rows.items() for to in row["后续ID"].split()]
    inbound = [(start, to) for to, (_, required) in dependencies.items() for start in required]
    if sorted(inbound) != sorted(outbound):
        raise ValueError("Incoming and outgoing edges disagree")
    return rows, positions, dependencies, outbound


def generate(project):
    rows, cells, dependencies, edges = source_cards(project)
    centers = {id_: (x * 56, y * 56) for id_, (x, y) in cells.items()}
    boxes = {}
    for id_, (x, y) in centers.items():
        half = 36 if id_ in CENTERS else 32
        label = max(half, len(rows[id_]["任务"]) * 7) + 5
        boxes[id_] = (x - label, y - half - 5, x + label, y + half + 22)
    lines = [
        "// Generated from t1_radial_layout.json and t1_task_relations.csv by tools/sync-t1-task-map.py.",
        "use engine_core::FarmingTask::*;",
        "",
        "use super::{Card, NodeId, Prerequisites, Route, RouteKind, TaskStyle};",
        "",
        "pub(super) const STEP: f32 = 56.0;",
        "",
        "#[rustfmt::skip]",
        "pub(super) const CARDS: &[Card] = &[",
    ]
    for id_, (x, y) in cells.items():
        row = rows[id_]
        rule, required = dependencies[id_]
        title, note, proof = [json.dumps(row[key], ensure_ascii=False)
                              for key in ("任务", "卡片短说明", "工位与判据")]
        lines.append(
            f"    Card {{ id: {id_}, cell: [{x}, {y}], style: TaskStyle::{ROLES[row['性质']]},"
            f" requires: Prerequisites::{rule}(&[{', '.join(required)}]),"
            f" title: {title}, note: {note}, proof: {proof} }},"
        )
    lines.extend(["];", "", "#[rustfmt::skip]", "pub(super) const ROUTES: &[Route<NodeId>] = &["])
    for start, end in edges:
        points = route(centers[start], centers[end],
                       [box for id_, box in boxes.items() if id_ not in (start, end)])
        start_port = port(points[0], points[1], start)
        end_port = port(points[-1], points[-2], end)
        points = [start_port, *points[1:-1], end_port]
        kind = "Main" if all(rows[id_]["性质"] in PRIMARY_ROLES for id_ in (start, end)) else "Side"
        coords = ", ".join(f"[{x:.3f}, {y:.3f}]" for x, y in points)
        lines.append(f'    Route {{ from: {start}, to: {end}, kind: RouteKind::{kind}, points: &[{coords}], note: "" }},')
    return "\n".join([*lines, "];", ""])


if __name__ == "__main__":
    project = Path(sys.argv[1]) if len(sys.argv) > 1 else REPO.parent
    DESTINATION.write_text(generate(project), encoding="utf-8", newline="\n")
