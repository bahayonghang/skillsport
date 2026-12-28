import unittest

import lab_metrics as metrics


class WindowsEvidence(unittest.TestCase):
    def test_legacy_video_requires_high_rate_and_ten_inputs(self):
        record = dict(fps=120, list_frames=12, search_frames=[1]*9+[6], scroll_p95_ms=9)
        self.assertEqual(metrics.video(record), dict(interactive_ms=100, search_ms=50,
                                                    present_interval_ms=9))
        for change in (dict(fps=60), dict(search_frames=[1]*9), dict(list_frames=-1),
                       dict(search_frames=[0]*9+[None]), dict(scroll_p95_ms=None)):
            with self.assertRaises(ValueError):
                metrics.video(record | change)

    def test_fixture_process_has_no_inherited_agent_roots_or_credentials(self):
        from windows_check import environment
        from pathlib import Path
        home = Path.cwd() / "fixture" / "home"
        child = environment(home, {"SYSTEMROOT": "os", "GITHUB_TOKEN": "fake",
                                   "PI_CODING_AGENT_DIR": "other", "HOME": "other"})
        self.assertNotIn("GITHUB_TOKEN", child)
        self.assertNotIn("PI_CODING_AGENT_DIR", child)
        self.assertEqual(child["SYSTEMROOT"], "os")
        for key in ("USERPROFILE", "HOME", "APPDATA", "LOCALAPPDATA", "XDG_CONFIG_HOME"):
            self.assertEqual(child[key], str(home))

    def test_native_evidence_detects_missing_names_and_wrong_backdrop(self):
        expected = {"nav-central": ["Hyperlink", "Central Skills"]}
        row = dict(id="nav-central", role="Hyperlink", name="Central Skills")
        shot = dict(nodes=[row], dpi=120, dark=0, backdrop=2, foreground=True,
                    high_contrast=False, motion=True, pixels=50, transparency=True,
                    unobstructed=True, requested="mica", resolved="mica", theme="light")
        self.assertEqual(metrics.inspect_window(shot, expected, "light", "mica"), [])
        for patch in (dict(nodes=[]), dict(nodes=[row | {"name": ""}]),
                      dict(backdrop=1), dict(foreground=False), dict(pixels=1)):
            self.assertTrue(metrics.inspect_window(shot | patch, expected, "light", "mica"))
        forced = shot | dict(backdrop=1, high_contrast=True, dark=1, resolved="solid")
        self.assertEqual(metrics.inspect_window(forced, expected, "light", "mica"), [])

    def test_foreground_materials_require_matching_application_and_uncovered_dwm_sample(self):
        for theme in ("light", "dark"):
            for requested, actual, swapped in (("mica", 2, 4), ("mica_alt", 4, 2)):
                shot = dict(nodes=[], dpi=144, theme=theme, dark=int(theme == "dark"),
                            requested=requested, resolved=requested, backdrop=actual,
                            foreground=True, unobstructed=True, pixels=42,
                            high_contrast=False, transparency=True)
                with self.subTest(theme=theme, material=requested):
                    self.assertEqual(metrics.inspect_window(shot, {}, theme, requested), [])
                    for patch in (dict(backdrop=swapped), dict(foreground=False),
                                  dict(unobstructed=False), dict(unobstructed=None),
                                  dict(pixels=0), dict(pixels=None), dict(capture_error="occluded"),
                                  dict(dpi=0), dict(requested="solid"), dict(resolved="solid"),
                                  dict(resolved=None), dict(theme="system"), dict(transparency=False)):
                        self.assertTrue(metrics.inspect_window(shot | patch, {}, theme, requested), patch)
                    for reason in (dict(high_contrast=True), dict(transparency=False)):
                        forced = shot | reason | dict(backdrop=1, resolved="solid")
                        self.assertEqual(metrics.inspect_window(forced, {}, theme, requested), [])
                        self.assertTrue(metrics.inspect_window(forced | dict(backdrop=actual),
                                                               {}, theme, requested))

    def test_solid_is_measured_without_foreground_or_screen_capture(self):
        shot = dict(nodes=[], dpi=96, theme="dark", dark=1, backdrop=1, foreground=False,
                    high_contrast=False, pixels=30, requested="solid", resolved="solid",
                    transparency=True)
        self.assertEqual(metrics.inspect_window(shot, {}, "dark", "solid"), [])
        self.assertTrue(metrics.inspect_window(shot | dict(backdrop=4), {}, "dark", "solid"))

    def test_wrong_dataset_or_debug_cannot_substitute_for_release(self):
        report = dict(build="release", schema="skillport.perf-report.v1", central_rows=10000,
                      data_dir="sample", scenario={"mode": "script", "search": True},
                      scale_factor=1.25, search={"samples": 71, "p95_ms": 42})
        self.assertEqual(metrics.read_run(report, "search", "sample")["search_ms"], 42)
        for patch in (dict(build="debug"), dict(central_rows=5000), dict(data_dir="elsewhere"),
                      dict(scenario={}), dict(search={"samples": 0, "p95_ms": 0})):
            self.assertRaises(ValueError, metrics.read_run, report | patch, "search", "sample")

    def test_only_count_target_presents_inside_a_complete_window(self):
        lines = ["ProcessID,Runtime,Dropped,QPCTime",
                 "17,DXGI,0,112", "18,DXGI,0,115", "17,DXGI,1,210",
                 "17,Other,0,230", "17,DXGI,1,350", "17,DXGI,0,810"]
        got = metrics.presents(lines, {17}, 100, 10, 210, 810)
        self.assertEqual(got, {"first_present_ms": 1200, "idle_frames_upper": 2})
        self.assertRaises(ValueError, metrics.presents, lines, {8}, 100, 10, 210, 810)
        self.assertRaises(ValueError, metrics.presents, [], {17}, 100, 10, 210, 810)
        self.assertRaises(ValueError, metrics.presents, lines, {17}, 100, 10, 210, 800)

    def test_prior_present_is_a_diagnostic_only(self):
        lines = ["ProcessID,Runtime,Dropped,QPCTime,msBetweenPresents",
                 "17,DXGI,1,1494,36.654", "17,DXGI,1,1500,6"]
        got = metrics.presents(lines, {17}, 1100, 1000, 11100, 71100)
        self.assertEqual(got["first_present_ms"], 394)
        self.assertEqual(got["prior_present_estimate_ms"], 357.346)
        for value in ["NA", "0", "500", "-1", "nan"]:
            data = [lines[0], lines[1].replace("36.654", value)]
            got = metrics.presents(data, {17}, 1100, 1000, 11100, 71100)
            self.assertNotIn("prior_present_estimate_ms", got)

    def test_budget_requires_five_valid_rounds_after_warmup(self):
        self.assertEqual(metrics.grade([100, 101], 350)["status"], "UNVERIFIED")
        result = metrics.grade([900, 349, 351, 349, 350, 310], 350)
        self.assertEqual(result["median"], 349)
        self.assertEqual(result["over"], 1)
        self.assertEqual(result["status"], "PASS")
        self.assertEqual(metrics.grade([123] + [351] * 5, 350)["status"], "FAIL")
        for bad in [None, -1, float("nan"), True]:
            self.assertEqual(metrics.grade([0] * 5 + [bad], 350)["status"], "UNVERIFIED")

    def test_dashboard_report_validates_scroll_and_idle_and_cannot_spoof_central(self):
        report = dict(
            build="release",
            schema="skillport.perf-report.v1",
            central_rows=6,
            data_dir="sample",
            scenario={"mode": "script", "dashboard": True, "scroll": 10},
            scale_factor=1.25,
            scroll={"samples": 600, "p95_ms": 1.8},
            idle={"warmup_secs": 5, "window_secs": 60.0, "frames": 0},
        )
        got = metrics.read_run(report, "dashboard", "sample")
        self.assertEqual(got["dashboard_scroll_ms"], 1.8)
        self.assertEqual(got["dashboard_scroll_samples"], 600)
        self.assertEqual(got["dashboard_idle_frames"], 0)
        self.assertEqual(got["scale"], 1.25)
        # Dashboard report must never be accepted as Central idle/scroll/search.
        for central_mode in ("idle", "scroll", "search"):
            self.assertRaises(ValueError, metrics.read_run, report, central_mode, "sample")
        # Invalid dashboard runs must be rejected.
        for patch in (
            dict(build="debug"),
            dict(central_rows=0),
            dict(scenario={"mode": "script", "dashboard": False, "scroll": 10}),
            dict(scenario={"mode": "script", "dashboard": True, "scroll": 3}),
            dict(scroll={"samples": 5, "p95_ms": 1.0}),
            dict(idle={"warmup_secs": 5, "window_secs": 30.0, "frames": 0}),
        ):
            self.assertRaises(ValueError, metrics.read_run, report | patch, "dashboard", "sample")

    def test_central_grid_scroll_requires_grid_layout_and_10k_rows(self):
        report = dict(
            build="release",
            schema="skillport.perf-report.v1",
            central_rows=10000,
            data_dir="sample",
            scenario={"mode": "script", "cards": "grid", "scroll": 10},
            scale_factor=1.25,
            scroll={"samples": 300, "p95_ms": 3.4},
        )
        got = metrics.read_run(report, "scroll_grid", "sample")
        self.assertEqual(got["scroll_grid_ms"], 3.4)
        self.assertEqual(got["scroll_grid_samples"], 300)
        # Grid report must not satisfy non-grid Central List/idle/search modes.
        for non_grid in ("scroll", "idle", "search"):
            self.assertRaises(ValueError, metrics.read_run, report, non_grid, "sample")
        for patch in (
            dict(central_rows=5000),
            dict(scenario={"mode": "script", "cards": "list", "scroll": 10}),
            dict(scenario={"mode": "script", "dashboard": True, "cards": "grid", "scroll": 10}),
            dict(scroll={"samples": 0, "p95_ms": 0}),
        ):
            self.assertRaises(ValueError, metrics.read_run, report | patch, "scroll_grid", "sample")
