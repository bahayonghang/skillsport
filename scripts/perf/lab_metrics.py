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
    if mode not in ("idle", "scroll", "scroll_grid", "search", "dashboard"):
        raise ValueError("unknown perf mode: " + str(mode))
    scenario = report.get("scenario") or {}
    expected_dashboard = mode == "dashboard"
    rows = report.get("central_rows")
    rows_ok = (isinstance(rows, int) and not isinstance(rows, bool) and rows >= 1) if expected_dashboard else (
        rows == (5000 if mode == "idle" else 10000)
    )
    if (report.get("schema") != "skillport.perf-report.v1" or report.get("build") != "release"
            or report.get("data_dir") != str(data_dir)
            or not rows_ok
            or scenario.get("mode") != "script"
            or scenario.get("dashboard", False) != expected_dashboard
            or scenario.get("search", False) != (mode == "search")
            or (mode == "scroll_grid") != (scenario.get("cards") == "grid")):
        raise ValueError("wrong report, dataset or build")
    row = {"scale": report["scale_factor"]}
    if mode == "idle":
        idle = report.get("idle") or {}
        if idle.get("warmup_secs") != 5 or idle.get("window_secs", 0) < 60:
            raise ValueError("short idle report")
        row.update(first_paint_ms=report.get("startup_first_frame_ms"),
                   interactive_ms=report.get("central_list_interactive_ms"),
                   app_idle_frames=idle.get("frames"))
    elif mode == "dashboard":
        stats = report.get("scroll") or {}
        idle = report.get("idle") or {}
        samples = stats.get("samples", 0)
        if samples < 10 or scenario.get("scroll") != 10:
            raise ValueError("insufficient dashboard scroll samples")
        if idle.get("warmup_secs") != 5 or idle.get("window_secs", 0) < 60:
            raise ValueError("short dashboard idle report")
        row.update(dashboard_scroll_ms=stats.get("p95_ms"),
                   dashboard_scroll_samples=samples,
                   dashboard_idle_frames=idle.get("frames"))
    else:
        key = "scroll" if mode == "scroll_grid" else mode
        stats = report.get(key) or {}
        samples = stats.get("samples", 0)
        if samples < 10 or (key == "scroll" and scenario.get("scroll") != 10):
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
    if shot.get("theme") != theme or shot.get("requested") != material:
        errors.append("wrong application sample")
    if not valid(shot.get("dpi")) or shot["dpi"] == 0:
        errors.append("missing DPI")
    if not valid(shot.get("pixels")) or shot["pixels"] < 8 or shot.get("capture_error"):
        errors.append("empty screenshot")
    if material != "solid":
        if shot.get("foreground") is not True:
            errors.append("Mica requires foreground")
        if shot.get("unobstructed") is not True:
            errors.append("Mica requires uncovered client")
        if type(shot.get("transparency")) is not bool:
            errors.append("unknown transparency setting")
    forced = shot["high_contrast"] or shot.get("transparency") is False
    resolved = "solid" if forced else material
    if shot.get("resolved") != resolved:
        errors.append("application material")
    if shot["backdrop"] != {"solid": 1, "mica": 2, "mica_alt": 4}[resolved]:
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
