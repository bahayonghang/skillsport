"""Pure evidence checks for docs/specs/2.0-gpui/perf-baseline.md."""
import csv
import math
import statistics


def valid(value):
    return type(value) in (int, float) and math.isfinite(value) and value >= 0


def grade(rounds, budget):
    samples = [v for v in rounds[1:] if valid(v)]
    median = statistics.median(samples) if samples else None
    status = "UNVERIFIED"
    if len(samples) == len(rounds) - 1 == 5 and valid(rounds[0]):
        status = "PASS" if median <= budget else "FAIL"
    return dict(status=status, budget=budget, median=median, samples=len(samples),
                over=sum(x > budget for x in samples))


def prior_estimate(first_ms, interval):
    # Some v1 captures first emit a row with a nonzero interval. The preceding
    # present is inferred, so never use it as direct evidence for the budget.
    if interval not in (None, "", "NA"):
        delta = float(interval)
        if 0 < delta < first_ms:
            return {"prior_present_estimate_ms": round(first_ms-delta, 3)}
    return {}


def presents(lines, ids, created, hz, start, end):
    """v1_metrics with --qpc_time. Missing startup proves nothing about idle."""
    if end - start != 60 * hz or start < created + 5 * hz:
        raise ValueError("incomplete idle interval")
    first = interval = None
    dxgi = displayed = 0
    for row in csv.DictReader(lines):
        if int(row["ProcessID"]) not in ids:
            continue
        qpc = int(row["QPCTime"])
        if qpc < created:
            continue
        if first is None or qpc < first:
            first = qpc
            interval = row.get("msBetweenPresents")
        if start <= qpc < end:
            displayed += int(row["Dropped"]) == 0
            dxgi += row["Runtime"].upper() == "DXGI"
    if first is None or first > start - 5 * hz:
        raise ValueError("no target present before warm-up")
    observed = round((first-created)*1000/hz, 3)
    return dict(first_present_ms=observed, idle_frames_upper=max(dxgi, displayed),
                **prior_estimate(observed, interval))


def read_run(report, mode, data_dir):
    scenario = report.get("scenario") or {}
    if (report.get("schema") != "skillport.perf-report.v1" or report.get("build") != "release"
            or report.get("data_dir") != str(data_dir)
            or report.get("central_rows") != (5000 if mode == "idle" else 10000)
            or scenario.get("mode") != "script" or scenario.get("search", False) != (mode == "search")):
        raise ValueError("wrong report, dataset or build")
    row = {"scale": report["scale_factor"]}
    if mode == "idle":
        idle = report.get("idle") or {}
        if idle.get("warmup_secs") != 5 or idle.get("window_secs", 0) < 60:
            raise ValueError("short idle report")
        row.update(first_paint_ms=report.get("startup_first_frame_ms"),
                   interactive_ms=report.get("central_list_interactive_ms"),
                   app_idle_frames=idle.get("frames"))
    else:
        stats = report.get(mode) or {}
        samples = stats.get("samples", 0)
        if samples < 10 or (mode == "scroll" and scenario.get("scroll") != 10):
            raise ValueError("insufficient " + mode + " samples")
        row.update({mode + "_ms": stats.get("p95_ms"), mode + "_samples": samples})
    if not all(valid(x) for x in row.values()):
        raise ValueError("missing measurement")
    return row


def inspect_window(shot, expected, theme, material):
    errors = []
    for key, label in expected.items():
        matches = [[n["role"], n["name"]] for n in shot["nodes"] if n["id"] == key]
        if matches != [label]:
            errors.append("UIA: " + key)
    if shot["pixels"] < 8:
        errors.append("empty screenshot")
    if material == "mica" and not shot["foreground"]:
        errors.append("Mica requires foreground")
    if shot["backdrop"] != (1 if material == "solid" or shot["high_contrast"] else 2):
        errors.append("DWM backdrop")
    if not shot["high_contrast"] and bool(shot["dark"]) != (theme == "dark"):
        errors.append("DWM dark mode")
    return errors


def video(record):
    """1.x human frame counts. Scroll is a PresentMon interval, never CPU time."""
    fps = record["fps"]
    frames = record["search_frames"]
    count = record["list_frames"]
    interval = record["scroll_p95_ms"]
    if (not valid(fps) or fps < 120 or not valid(interval) or interval == 0
            or not isinstance(frames, list) or len(frames) < 10
            or any(type(n) is not int or n < 0 for n in [count, *frames])):
        raise ValueError("need >=120 fps, list frame count, >=10 search counts and scroll p95")
    p95 = sorted(frames)[math.ceil(.95 * len(frames)) - 1]
    return dict(interactive_ms=round(1000*count/fps, 3), search_ms=round(1000*p95/fps, 3),
                present_interval_ms=interval)
