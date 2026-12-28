"""Windows 11 pre-release evidence. Run from repo root. See docs/agents/build-and-test.md."""
import argparse
import ctypes
import hashlib
import json
import os
from pathlib import Path
import platform
import sqlite3
import statistics
import subprocess as sp
import sys
import time
import uuid
from contextlib import contextmanager

import lab_metrics

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
RELEASE = ROOT / "target/release"
DESKTOP = RELEASE / "skillport.exe"
GENERATOR = RELEASE / "examples/perf_fixture.exe"
BUDGETS = dict(first_present_ms=350, first_paint_ms=350, interactive_ms=800,
               idle_frames_upper=1, private_ws_mb=200, scroll_ms=8, search_ms=50)
DASHBOARD_BUDGETS = dict(dashboard_scroll_ms=8, dashboard_idle_frames=0,
                         scroll_ms=8, scroll_grid_ms=8, search_ms=50)
HIGH_PERFORMANCE = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c"


def environment(home, source=os.environ):
    # Explicit allow-list: never forward SSH agents, API tokens or path overrides.
    env = {k: v for k, v in source.items() if k.upper() in {
        "SYSTEMROOT", "SYSTEMDRIVE", "WINDIR", "PATH", "PATHEXT", "COMSPEC",
        "PROGRAMFILES", "PROGRAMFILES(X86)", "PROGRAMW6432", "PROGRAMDATA",
        "PROCESSOR_ARCHITECTURE", "NUMBER_OF_PROCESSORS", "OS"}}
    for key in ("HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "TMP", "TEMP", "TMPDIR",
                "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME", "XDG_DATA_HOME"):
        env[key] = str(home)
    return env


def save(path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf8")


def load(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def powershell(script, *args, timeout=35):
    result = sp.run(["powershell.exe", "-NoProfile", "-NonInteractive", "-File", HERE / script,
                     *map(str, args)], capture_output=True, timeout=timeout, creationflags=sp.CREATE_NO_WINDOW)
    if result.returncode:
        message = result.stderr.decode("utf8", "replace").strip() or "PowerShell probe failed"
        raise RuntimeError(" ".join(message.splitlines()[:3])[:270])
    return json.loads(result.stdout.decode("utf-8-sig")) if result.stdout.strip() else None


def generate(out, count):
    path = out / ("fixture-" + str(count))
    if path.exists():
        raise FileExistsError(path)
    sp.run([GENERATOR, "--count", str(count), "--out", path], cwd=out, env=environment(out),
           check=True, timeout=360, stdout=sp.DEVNULL)
    manifest = load(path / "fixture.json")
    home = path / "home"
    data = home / ".skillsmanage"
    if (manifest["schema"] != "skillport.perf-fixture.v1" or manifest["count"] != count
            or manifest["central_rows"] != count or Path(manifest["data_dir"]) != data
            or data.resolve() != data or not (data / "db.sqlite").is_file()):
        raise ValueError("fixture did not match request")
    return home, manifest["content_sha256"]


def seed(home, theme="light", backdrop="solid"):
    with sqlite3.connect((home / ".skillsmanage/db.sqlite").as_uri()+"?mode=rw", uri=True) as db:
        db.executemany("INSERT OR REPLACE INTO settings(key,value) VALUES (?,?)", [
            ("onboarding_completed_v2", "true"), ("theme_v2", theme), ("backdrop", backdrop),
            ("ui_language_v2", "en"), ("central_sidebar_pinned_v2", "false")])
    db.close()


@contextmanager
def application(exe, home, args, *, activate=False):
    info = sp.STARTUPINFO()
    info.dwFlags |= sp.STARTF_USESHOWWINDOW
    info.wShowWindow = 1 if activate else 4  # SW_SHOWNORMAL / SW_SHOWNOACTIVATE
    child = sp.Popen([exe, *args], env=environment(home), cwd=home, startupinfo=info,
                     stdout=sp.DEVNULL, stderr=sp.DEVNULL)
    try:
        yield child
    finally:
        if child.poll() is None:
            powershell("probe-window.ps1", "-ProcessId", child.pid, "-Mode", "close", timeout=8)
            child.wait(10)


def flags(home, report):
    return ["--data-dir", home / ".skillsmanage", "--perf-report", report, "--perf-fixture"]


def visual(out, home, foreground):
    baseline = load(HERE / "uia-en.json")
    results = {}
    for material in (["solid", "mica", "mica_alt"] if foreground else ["solid"]):
        for theme in ["light", "dark"]:
            case = theme + "-" + material
            print("Capturing", case, flush=True)
            seed(home, theme, material)
            try:
                app_report = out / (case+"-app.json")
                with application(DESKTOP, home, [*flags(home, app_report), "--perf-manual"],
                                 activate=material != "solid") as app:
                    time.sleep(4)
                    if app.poll() is not None:
                        raise RuntimeError("fixture closed before probe")
                    shot = powershell("probe-window.ps1", "-ProcessId", app.pid, "-OutputFile",
                                      out / (case+".png"), "-Mode", material)
                # The manual report is written on a normal quit. Do not infer
                # the application's decision from the seed or the DWM attribute.
                report = load(app_report)
                if (app.returncode or report.get("schema") != "skillport.perf-report.v1"
                        or report.get("build") != "release"
                        or report.get("data_dir") != str(home / ".skillsmanage")
                        or (report.get("scenario") or {}).get("mode") != "manual"):
                    raise ValueError("wrong application report")
                appearance = report.get("window_material") or {}
                shot.update({k: appearance.get(k) for k in ("theme", "requested", "resolved")})
                save(out / (case+".json"), shot)
                errors = lab_metrics.inspect_window(shot, baseline, theme, material)
                results[case] = dict(status="FAIL" if errors else "PASS", errors=errors,
                                     dpi=shot["dpi"], nodes=len(shot["nodes"]),
                                     motion=shot["motion"], high_contrast=shot["high_contrast"],
                                     resolved=shot["resolved"], backdrop=shot["backdrop"])
                if shot.get("capture_error"):
                    checks = [e for e in errors if e not in ("empty screenshot", "Mica requires foreground",
                                                            "Mica requires uncovered client")]
                    results[case].update(status="FAIL" if checks else "UNVERIFIED",
                                         errors=checks+[shot["capture_error"]])
            except (sp.SubprocessError, RuntimeError, ValueError, OSError) as error:
                results[case] = {"status": "UNVERIFIED", "reason": str(error)[:270]}
            save(out / "visual.json", results)
    return results


def elapsed_ticks():
    value = ctypes.c_longlong()
    ctypes.windll.kernel32.QueryPerformanceCounter(ctypes.byref(value))
    return value.value


def wait_live(proc, duration):
    if duration <= 0:
        return
    try:
        proc.wait(timeout=duration)
    except sp.TimeoutExpired:
        return
    raise RuntimeError("early process exit during measurement")


def memory(pid, out, legacy):
    data = powershell("measure-presentmon.ps1", "-Mode", "memory", "-ProcessId", pid, "-Samples", 1,
                      "-OutDir", out, *(["-IncludeChildren"] if legacy else []))
    processes = data["samples"][0]["processes"]
    if not any(p["pid"] == pid for p in processes) or data["last_total_private_ws_mb"] <= 0:
        raise RuntimeError("private working set unavailable")
    return data["last_total_private_ws_mb"]


@contextmanager
def recording(pm, out, exe, legacy):
    if not pm:
        yield None
        return
    # Never take over an existing ETW session. Only record our test executable names.
    args = [pm, "--process_name", exe.name, "--session_name", "SkillPort-"+uuid.uuid4().hex,
            "--v1_metrics", "--qpc_time", "--no_console_stats", "--terminate_after_timed",
            "--timed", "78", "--output_file", out / "frames.csv"]
    if legacy:
        args.extend(["--process_name", "msedgewebview2.exe"])
    with (out / "presentmon.log").open("xb") as log:
        trace = sp.Popen(args, stdout=log, stderr=sp.STDOUT, creationflags=sp.CREATE_NO_WINDOW)
        try:
            wait_live(trace, 3)
            yield trace
        finally:
            if trace.poll() is None:
                trace.terminate()
                trace.wait(10)


def measure_idle(out, home, pm, legacy_exe=None):
    import psutil
    legacy = bool(legacy_exe)
    exe = legacy_exe or DESKTOP
    report = out / "idle.json"
    args = [] if legacy else [*flags(home, report), "--perf-scroll-secs", "0", "--perf-idle-secs", "80"]
    hz = ctypes.c_longlong()
    ctypes.windll.kernel32.QueryPerformanceFrequency(ctypes.byref(hz))
    row = {}
    with recording(pm, out, exe, legacy) as trace, application(exe, home, args) as child:
        process = psutil.Process(child.pid)
        started = process.create_time()
        created = elapsed_ticks() - round((time.time()-started)*hz.value)
        # A single trace includes the startup present and the full idle interval.
        # App must outlive the trace. No polling of UIA or screenshots during this window.
        wait_live(child, 10)
        start = elapsed_ticks()
        wait_live(child, 60)
        end = start + 60*hz.value
        ids = {child.pid}
        if legacy:
            ids.update(c.pid for c in process.children(recursive=True))
        try:
            row["private_ws_mb"] = memory(child.pid, out, legacy)
        except (RuntimeError, sp.SubprocessError, ValueError, TypeError):
            row["memory_unverified"] = True
        if trace:
            if trace.wait(timeout=30) or child.poll() is not None:
                raise RuntimeError("incomplete PresentMon run")
            save(out / "trace.json", dict(pids=sorted(ids), frequency=hz.value,
                                          created=created, idle_start=start, idle_end=end))
            try:
                with (out / "frames.csv").open(encoding="utf-8-sig") as f:
                    row.update(lab_metrics.presents(f, ids, created, hz.value, start, end))
            except (KeyError, ValueError, FileNotFoundError) as error:
                row["trace_unverified"] = str(error)
        if not legacy:
            if child.wait(timeout=45):
                raise RuntimeError("idle scenario failed")
            row.update(lab_metrics.read_run(load(report), "idle", home / ".skillsmanage"))
    return row


def run_perf(out, homes, opts):
    legacy = opts.legacy_exe
    dashboard_phase = opts.phase == "dashboard"
    rows = []
    if not legacy:
        for home in homes.values():
            seed(home)
    modes = (["idle"] if legacy else
             ["dashboard", "scroll", "scroll_grid", "search"] if dashboard_phase else
             ["idle", "scroll", "search"])
    for index in range(opts.runs + 1):
        stage = out / ("warmup" if not index else "round-"+str(index))
        stage.mkdir()
        row = {}
        for mode in modes:
            print(stage.name, mode, flush=True)
            try:
                if mode == "idle":
                    row.update(measure_idle(stage, homes[5000], opts.presentmon, legacy))
                else:
                    home = homes[5000] if mode == "dashboard" else homes[10000]
                    file = stage / (mode+".json")
                    extra = (["--perf-dashboard"] if mode == "dashboard" else
                             ["--perf-search"] if mode == "search" else
                             ["--perf-cards", "grid", "--perf-idle-secs", "0"] if mode == "scroll_grid" else
                             ["--perf-idle-secs", "0"])
                    activate = opts.foreground and (mode == "dashboard" or dashboard_phase)
                    with application(DESKTOP, home, [*flags(home, file), *extra],
                                     activate=activate) as child:
                        if child.wait(140):
                            raise RuntimeError(f"{mode} child failed")
                    run = lab_metrics.read_run(load(file), mode, home / ".skillsmanage")
                    if row.get("scale", run["scale"]) != run["scale"]:
                        raise ValueError("DPI changed")
                    row.update(run)
            except (RuntimeError, ValueError, OSError, sp.SubprocessError) as error:
                row[mode+"_error"] = str(error)[:180]
                print(row[mode+"_error"], flush=True)
        rows.append(row)
        save(out / "rounds.json", rows)
        if any(k.endswith("_error") for k in row):
            break
    return rows


def report(out, machine, rows, shots, opts):
    legacy = machine["phase"] == "legacy"
    dashboard_phase = machine["phase"] == "dashboard"
    metrics = {}
    pending = ["Maintainer review"]
    if rows:
        if (machine["power"] != "Online" or machine["scheme"] != HIGH_PERFORMANCE
                or machine["dpi"] != 120 or any(r.get("scale", 1.25) != 1.25 for r in rows)):
            pending.append("Reference power/DPI conditions")
        budgets = DASHBOARD_BUDGETS if dashboard_phase else BUDGETS
        for name, target in budgets.items():
            if legacy and name in ("first_paint_ms", "scroll_ms"):
                continue
            item = lab_metrics.grade([r.get(name) for r in rows], target)
            if legacy:
                item["budget"] = None
                if item["status"] != "UNVERIFIED":
                    item["status"] = "RECORDED"
            metrics[name] = item
        if dashboard_phase:
            pending.append("PresentMon ETW capture")
        if legacy and all("present_interval_ms" in r for r in rows):
            metrics["present_interval_ms"] = dict(status="REFERENCE", budget=None,
                median=statistics.median(r["present_interval_ms"] for r in rows[1:]),
                samples=len(rows)-1)
        if all("prior_present_estimate_ms" in r for r in rows) and len(rows) > 1:
            metrics["prior_present_estimate_ms"] = dict(status="ESTIMATE", budget=None,
                median=statistics.median(r["prior_present_estimate_ms"] for r in rows[1:]),
                samples=len(rows)-1)
        if not opts.nsis:
            pending.append("Matching NSIS artifact")
        else:
            size = opts.nsis.stat().st_size
            metrics["nsis_bytes"] = dict(median=size, samples=1, sha256=digest(opts.nsis),
                budget=None if legacy else 25000000, status="RECORDED" if legacy else
                ("PASS" if 0 < size <= 25000000 else "FAIL"))
    if shots:
        for dpi in (96, 120, 144):
            for theme in ("light", "dark"):
                for material in ("solid", "mica", "mica_alt"):
                    case = theme+"-"+material
                    shot = shots.get(case, {})
                    if (shot.get("status") != "PASS" or shot.get("dpi") != dpi
                            or shot["high_contrast"] or shot.get("resolved") != material):
                        pending.append(f"{case} at {dpi} DPI")
        for key, value in [("motion", False), ("high_contrast", True)]:
            if not any(s.get("status") == "PASS" and s[key] == value for s in shots.values()):
                pending.append(f"{key}={value}")
    checks = {**metrics, **shots}
    status = "FAIL" if any(v["status"] == "FAIL" for v in checks.values()) else (
        "UNVERIFIED" if any(v["status"] == "UNVERIFIED" for v in checks.values()) else "RECORDED")
    save(out / "summary.json", dict(automation=status, metrics=metrics, visual=shots,
                                   pending=pending, acceptance="PENDING"))
    lines = ["# SkillPort Windows evidence", "", f"Automation **{status}** · acceptance **PENDING**",
             "", "See environment.json and datasets.json for provenance. Round zero excluded.",
             "first_present_ms uses the earliest observed CSV row. A preceding present",
             "inferred from msBetweenPresents is a diagnostic estimate only.",
             "", "| Metric | Median | n | Budget | Result |", "|---|---:|---:|---:|---|"]
    for k, v in metrics.items():
        lines.append(f"| {k} | {v['median']} | {v['samples']} | {v['budget']} | {v['status']} |")
    lines.extend(["", "## Window probes", ""])
    for k, v in shots.items():
        lines.append(f"- {k} {v['status']} {v.get('errors', v.get('reason', ''))}")
    lines.extend(["", "## Outstanding for this run", "", *["- "+s for s in pending]])
    (out / "report.md").write_text("\n".join(lines)+"\n", encoding="utf8")
    print(status, out / "report.md", flush=True)
    return {"RECORDED": 0, "FAIL": 1, "UNVERIFIED": 2}[status]


def legacy_inputs(out, homes, opts, rows):
    records = []
    for i in range(len(rows)):
        print("10k", i, "of", len(rows)-1, flush=True)
        with application(opts.legacy_exe, homes[10000], []) as app:
            input("Open Central. Press Enter to start a 10 s scroll after 3 s. ")
            stage = out / ("warmup" if not i else "round-"+str(i))
            data = powershell("measure-presentmon.ps1", "-Mode", "idle", "-ProcessId", app.pid,
                              "-IncludeChildren", "-WarmupSeconds", 3, "-WindowSeconds", 10,
                              "-PresentMonPath", opts.presentmon, "-OutDir", stage)
            print("Record >=10 searches at >=120 fps.", flush=True)
            input("Press Enter when finished. ")
            records.append(dict(fps=None, list_frames=None, search_frames=[],
                                scroll_p95_ms=data["present_interval"]["p95_ms"]))
            save(out / "observations.json", records)



def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", required=True, type=Path, help="New output directory")
    parser.add_argument("--phase", choices=["prepare", "visual", "perf", "dashboard", "all", "legacy"], default="all")
    parser.add_argument("--foreground", action="store_true", help="Include foreground Mica and Mica Alt")
    parser.add_argument("--presentmon", type=Path, help="PresentMon 2.x console executable")
    parser.add_argument("--runs", type=int, choices=range(1, 6), default=5)
    parser.add_argument("--nsis", type=Path, help="Matching NSIS artifact")
    parser.add_argument("--legacy-exe", type=Path, help="Installed 1.x on disposable Windows account only")
    parser.add_argument("--disposable-account", action="store_true")
    parser.add_argument("--record-inputs", action="store_true", help="Prompt for legacy scroll and search")
    parser.add_argument("--summarize-legacy", action="store_true", help="Read completed observations in --out")
    opts = parser.parse_args()
    if sys.platform != "win32":
        parser.error("Windows 11 required")
    if opts.summarize_legacy:
        out = opts.out.resolve(strict=True)
        machine = load(out / "environment.json")
        if opts.phase != "legacy" or machine["phase"] != "legacy":
            parser.error("requires --phase legacy with existing legacy results")
        rows = load(out / "rounds.json")
        for row, observation in zip(rows, load(out / "observations.json"), strict=True):
            row.update(lab_metrics.video(observation))
        return report(out, machine, rows, {}, opts)
    if opts.record_inputs and opts.phase != "legacy":
        parser.error("--record-inputs requires --phase legacy")
    if opts.phase == "dashboard" and opts.presentmon:
        parser.error("--phase dashboard records --perf-report metrics only; use --phase perf or all with --presentmon")
    if opts.phase == "legacy":
        if not opts.legacy_exe or not opts.disposable_account or not opts.presentmon:
            parser.error("1.x requires --legacy-exe, --presentmon and --disposable-account")
        import psutil
        if opts.legacy_exe.name.lower() != "skillport.exe":
            parser.error("expected installed 1.x skillport.exe")
        if any(p.info["name"] and p.info["name"].lower() == "skillport.exe"
               for p in psutil.process_iter(["name"])):
            parser.error("exit 1.x before the measurement")
    elif opts.legacy_exe:
        parser.error("--legacy-exe is valid in legacy mode only")
    for key in ("nsis", "legacy_exe", "presentmon"):
        path = getattr(opts, key)
        if path:
            setattr(opts, key, path.resolve(strict=True))
    if opts.phase not in ("prepare", "legacy") and b"--perf-fixture" not in DESKTOP.read_bytes():
        parser.error("rebuild the desktop with --perf-fixture support")
    out = opts.out.resolve()
    if ".skillsmanage" in [p.casefold() for p in out.parts]:
        parser.error("never put output in an application library")
    out.mkdir(parents=True, exist_ok=False)
    machine = powershell("probe-window.ps1", "-Mode", "environment")
    machine.update(windows=platform.version(), source=sp.check_output(
        ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
        dirty=bool(sp.check_output(["git", "status", "--porcelain"], cwd=ROOT)),
        phase=opts.phase, presentmon=opts.presentmon.name if opts.presentmon else None,
        generator_sha256=digest(GENERATOR))
    if opts.phase != "prepare":
        machine["binary_sha256"] = digest(opts.legacy_exe or DESKTOP)
    save(out / "environment.json", machine)
    homes = {}
    seeds = {}
    counts = [128] if opts.phase == "visual" else [5000, 10000]
    for count in counts:
        print("Generating", count, flush=True)
        homes[count], seeds[count] = generate(out, count)
    save(out / "datasets.json", seeds)
    if opts.phase == "prepare":
        return 0
    rows, shots = [], {}
    if opts.phase in ("perf", "dashboard", "all", "legacy"):
        rows = run_perf(out, homes, opts)
        if opts.record_inputs and len(rows) == opts.runs + 1:
            legacy_inputs(out, homes, opts, rows)
    if opts.phase in ("visual", "all"):
        shots = visual(out, homes[counts[0]], opts.foreground)
    return report(out, machine, rows, shots, opts)


if __name__ == "__main__":
    sys.exit(main())
