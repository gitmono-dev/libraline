"""Recompute paired costs from ordered event logs, or audit the archived LL-45 CSV."""
import csv
import hashlib
import io
import json
import sys
from pathlib import Path
from statistics import median

HERE = Path(__file__).resolve().parent
HISTORY = HERE.parents[2] / "docs/ll-45-pairs.csv"
CASE = HERE.parent / "evidence/case.json"
HISTORY_SHA = "00b69d3f7fde0739d9cf4cfe57b302a9ff452ad078ca2320b55d20328cea4e95"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def verified_case():
    frozen = (HERE / "capabilities.json").read_bytes()
    require(digest(frozen) == (HERE / "SHA256SUMS").read_text().split()[0], "fixture drift")
    data = CASE.read_bytes()
    require(digest(data) == json.loads(frozen)["case_sha256"], "case drift")
    return json.loads(data)


def history(raw):
    require(digest(raw) == HISTORY_SHA, "changed historical input")
    case = verified_case()
    rows = list(csv.DictReader(io.StringIO(raw.decode())))
    require(len(rows) == 9, "historical denominator")
    for i, row in enumerate(rows):
        require(row["case"] == case["scenarios"][i // 3]["id"]
                and row["phase"] == case["checkpoints"][i % 3]["phase"], "order")
        require(all(row[k] == "1" for k in ("manual_correct", "experiment_correct"))
                and all(row[k] == "0" for k in ("missing", "leaks", "source_changes", "timeout")),
                "failed historical row")
    return ([sum(int(r[k + "_repeat"]) for r in rows) for k in ("manual", "experiment")],
            [median(int(r["experiment_" + k]) - int(r["manual_" + k]) for r in rows)
             for k in ("maintenance_us", "handoff_us")])


def order():
    for b in range(3):
        for i in range(9):
            for lane in ("FON", "ONF", "NFO")[(b + i) % 3]:
                yield b, i // 3, i % 3, lane


def expected(lane, phase):
    version = ["v1", "v2", None][phase]
    pins = ["a0", "a1", "b0", "b1"]
    if lane == "F":
        return ([version] + pins + [version, "next", version, "next"]
                if version else pins + ["next"])
    return [version, version, version, "next"] if version else []


def check(row, key):
    require(set(row) == {"batch", "scenario", "phase", "lane", "start_us",
                         "split_us", "end_us", "entries"}, "unexpected or missing fields")
    require(tuple(row[x] for x in ("batch", "scenario", "phase", "lane")) == key,
            "wrong lane or duplicate")
    for k in ("batch", "scenario", "phase", "start_us", "split_us", "end_us"):
        require(type(row[k]) is int, "non-integer")
    require(row["start_us"] == 0 <= row["split_us"] <= row["end_us"] < 120_000_000,
            "invalid clock or timeout")
    require(row["entries"] == expected(key[-1], key[2]), "missing or extra entry")


def score(rows):
    verified_case()
    require(len(rows) == 81, "incomplete trial, retain all 81 slots")
    seen, costs = {}, {}
    repeats = dict.fromkeys("FON", 0)
    for row, key in zip(rows, order(), strict=True):
        check(row, key)
        b, s, _, lane = key
        own = seen.setdefault((b, s, lane), set())
        for fact in row["entries"]:
            repeats[lane] += int(fact in own)
            own.add(fact)
        costs[key] = row["split_us"], row["end_us"] - row["split_us"]
    changes, gains = [], []
    for part in range(2):
        triplets = [[costs[b, s, p, k][part] for k in "FON"]
                    for b, s, p, lane in order() if lane == "N"]
        changes.append(median(n - f for f, _, n in triplets))
        gains.append(median((o - n) / o for _, o, n in triplets)
                     if all(o for _, o, _ in triplets) else None)
    return dict(rows=len(rows), repeats=repeats, delta_us=changes, gain=gains,
                engineering=all(x is not None and x >= .2 for x in gains),
                expansion=max(changes) <= 0 and 10 * repeats["N"] <= 7 * repeats["F"]
                and repeats["F"] > 0)


def render(rows):
    report = io.StringIO()
    writer = csv.writer(report, lineterminator="\n")
    writer.writerow(["batch", "scenario", "phase", "lane", "start_us", "split_us",
                     "end_us", "entries"])
    for r in rows:
        writer.writerow([r[k] for k in ("batch", "scenario", "phase", "lane", "start_us",
                                         "split_us", "end_us")] + [" ".join(r["entries"])])
    return report.getvalue().encode()


def audit(raw, sha, table):
    require(digest(raw) == sha, "event digest")
    rows = [json.loads(line) for line in raw.splitlines()]
    result = score(rows)
    require(table == render(rows), "CSV differs from event log")
    return result


def self_test():
    require(history(HISTORY.read_bytes()) == ([48, 15], [865261, 959826]), "LL-45 mismatch")
    rows = [dict(batch=b, scenario=i, phase=j, lane=k, start_us=0,
                 split_us=10, end_us=20, entries=expected(k, j)) for b, i, j, k in order()]
    raw = b"".join(json.dumps(row).encode() + b"\n" for row in rows)
    require(audit(raw, digest(raw), render(rows))["repeats"] == dict(F=144, O=45, N=45),
            "wrong repeats")
    for bad in (rows[:-1], rows + rows[:1], [rows[1]] + rows[1:],
                *([[dict(rows[0], **change)] + rows[1:] for change in (
                    dict(entries=[]), dict(lane="C"), dict(end_us=120_000_000),
                    dict(leak=True), dict(source_changes=1), dict(failure="omission"))])):
        try:
            score(bad)
        except ValueError:
            continue
        raise AssertionError("accepted failed row")
    for data, table in [(raw, render(rows) + b"x"), (raw + b"x", render(rows))]:
        try:
            audit(data, digest(raw), table)
        except ValueError:
            continue
        raise AssertionError("accepted changed input")
    print("LL-45", history(HISTORY.read_bytes()), "scorer fixtures passed, no U run")


if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        self_test()
    else:
        _, events, sha256, table = sys.argv
        print(json.dumps(audit(Path(events).read_bytes(), sha256, Path(table).read_bytes())))
