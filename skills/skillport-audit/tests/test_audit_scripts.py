#!/usr/bin/env python3
"""Isolated unit tests for skillport-audit scripts (no real user dirs touched)."""

from __future__ import annotations

import io
import json
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent.parent / "scripts"
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import archive_and_diff  # noqa: E402
import audit_skills  # noqa: E402


def write_skill(root: Path, slug: str, content: str, extra_files: dict[str, bytes] | None = None) -> Path:
    skill_dir = root / slug
    skill_dir.mkdir(parents=True, exist_ok=True)
    (skill_dir / "SKILL.md").write_text(content, encoding="utf-8")
    for rel, data in (extra_files or {}).items():
        fpath = skill_dir / rel
        fpath.parent.mkdir(parents=True, exist_ok=True)
        fpath.write_bytes(data)
    return skill_dir


class AuditScriptsTests(unittest.TestCase):
    def test_token_estimation_matches_skillport_enrichment_formula(self) -> None:
        self.assertEqual(audit_skills.estimate_static_tokens(""), 0)
        self.assertEqual(audit_skills.estimate_static_tokens(" \n\t"), 0)
        self.assertEqual(audit_skills.estimate_static_tokens("abcd"), 2)
        self.assertEqual(audit_skills.estimate_static_tokens("技能"), 2)
        self.assertEqual(audit_skills.estimate_static_tokens("abc 技能"), 3)

    def test_multiline_frontmatter_and_bom_parsing(self) -> None:
        sample = (
            "\ufeff---\r\n"
            "name: demo-skill\r\n"
            "description: >-\r\n"
            "  First line of description\r\n"
            "  second line here.\r\n"
            "---\r\n"
            "# Heading\r\nBody text.\r\n"
        )
        fm, body = audit_skills.extract_frontmatter_and_body(sample)
        self.assertIsNotNone(fm)
        fields = audit_skills.parse_simple_yaml_fields(fm or "")
        self.assertEqual(fields["name"], "demo-skill")
        self.assertEqual(fields["description"], "First line of description second line here.")
        self.assertIn("Body text.", body)

    def test_visibility_exemptions_host_overrides_and_8kb_truncation_risk(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            claude = home / ".claude" / "skills"
            codex = home / ".codex" / "skills"
            claude.mkdir(parents=True)
            codex.mkdir(parents=True)

            long_desc = "token " * 150  # >120 catalog tokens
            # 1. Manual-only via frontmatter (zero always-on catalog & exempt from heavy_catalog)
            write_skill(
                claude,
                "manual-heavy",
                f"---\nname: Manual Heavy\ndescription: {long_desc}\ndisable-model-invocation: true\n---\n# Body\n",
            )
            # 2. Claude settings.json name-only & off overrides
            write_skill(
                claude,
                "name-only-skill",
                f"---\nname: Compact Name\ndescription: {long_desc}\n---\n# Body\n",
            )
            write_skill(
                claude,
                "off-skill",
                f"---\nname: Off Skill\ndescription: {long_desc}\n---\n# Body\n",
            )
            (home / ".claude" / "settings.json").write_text(
                json.dumps({"skillOverrides": {"name-only-skill": "name-only", "off-skill": "off"}}),
                encoding="utf-8",
            )

            # 3. Codex openai.yaml allow_implicit_invocation: false
            write_skill(
                codex,
                "codex-manual",
                f"---\nname: Codex Manual\ndescription: {long_desc}\n---\n# Body\n",
                extra_files={"agents/openai.yaml": b"policy:\n  allow_implicit_invocation: false\n"},
            )
            # 4. Trigger Codex 8 KB host truncation risk with 12 automatic ~750-byte entries
            for idx in range(12):
                write_skill(
                    codex,
                    f"auto-heavy-{idx:02d}",
                    f"---\nname: Auto Heavy {idx:02d}\ndescription: {'payload ' * 95}\n---\n# Body\n",
                )

            report = audit_skills.audit_environment(
                home=home,
                extra_roots=[],
                projects=[],
                check_mcp=False,
                redact=True,
            )

            items = {(i["agent_id"], i["slug"]): i for i in report["skills"]}
            self.assertEqual(items[("claude-code", "manual-heavy")]["visibility"], "manual_only")
            self.assertEqual(items[("claude-code", "manual-heavy")]["effective_catalog_tokens"], 0)
            self.assertNotIn("heavy_catalog", items[("claude-code", "manual-heavy")]["issues"])

            self.assertEqual(items[("claude-code", "name-only-skill")]["visibility"], "name_only")
            self.assertLess(items[("claude-code", "name-only-skill")]["effective_catalog_tokens"], 10)

            self.assertEqual(items[("claude-code", "off-skill")]["visibility"], "disabled_by_host")
            self.assertEqual(items[("claude-code", "off-skill")]["effective_catalog_tokens"], 0)

            self.assertEqual(items[("codex", "codex-manual")]["visibility"], "manual_only")
            self.assertEqual(items[("codex", "codex-manual")]["effective_catalog_tokens"], 0)

            agents = {a["agent_id"]: a for a in report["agents"]}
            self.assertTrue(agents["codex"]["host_truncation_risk"])
            self.assertEqual(agents["codex"]["budget_tier"], "danger")
            self.assertEqual(agents["codex"]["automatic_count"], 12)
            self.assertEqual(agents["codex"]["manual_or_conditional_count"], 1)

    def test_visibility_precedence_and_four_group_counts(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            claude = home / ".claude" / "skills"
            claude.mkdir(parents=True)

            long_desc = "token " * 150
            # 1. ManualOnly must beat NameOnly (TKR-06: DisabledByHost > ManualOnly > Conditional > NameOnly > Automatic)
            write_skill(
                claude,
                "manual-beats-name-only",
                f"---\nname: Manual Beats Name Only\ndescription: {long_desc}\ndisable-model-invocation: true\n---\n# Body\n",
            )
            # 2. Conditional (paths) must beat NameOnly
            write_skill(
                claude,
                "cond-beats-name-only",
                f"---\nname: Cond Beats Name Only\ndescription: {long_desc}\npaths:\n  - src/**\n---\n# Body\n",
            )
            # 3. DisabledByHost (host off) must beat ManualOnly
            write_skill(
                claude,
                "off-beats-manual",
                f"---\nname: Off Beats Manual\ndescription: {long_desc}\ndisable-model-invocation: true\n---\n# Body\n",
            )
            # 4. DisabledByHost (frontmatter enabled: false) must beat ManualOnly
            write_skill(
                claude,
                "disabled-fm-beats-manual",
                f"---\nname: Disabled FM Beats Manual\ndescription: {long_desc}\ndisable-model-invocation: true\nenabled: false\n---\n# Body\n",
            )
            # 5. Pure NameOnly
            write_skill(
                claude,
                "pure-name-only",
                f"---\nname: Pure Name Only\ndescription: {long_desc}\n---\n# Body\n",
            )
            # 6. Pure Automatic
            write_skill(
                claude,
                "pure-auto",
                "---\nname: Pure Auto\ndescription: short description\n---\n# Body\n",
            )

            (home / ".claude" / "settings.json").write_text(
                json.dumps(
                    {
                        "skillOverrides": {
                            "manual-beats-name-only": "name-only",
                            "cond-beats-name-only": "name-only",
                            "off-beats-manual": "off",
                            "pure-name-only": "name-only",
                        }
                    }
                ),
                encoding="utf-8",
            )

            report = audit_skills.audit_environment(
                home=home,
                extra_roots=[],
                projects=[],
                check_mcp=False,
                redact=True,
            )

            items = {(i["agent_id"], i["slug"]): i for i in report["skills"]}
            self.assertEqual(items[("claude-code", "manual-beats-name-only")]["visibility"], "manual_only")
            self.assertEqual(items[("claude-code", "manual-beats-name-only")]["effective_catalog_tokens"], 0)
            self.assertEqual(items[("claude-code", "cond-beats-name-only")]["visibility"], "conditional")
            self.assertEqual(items[("claude-code", "cond-beats-name-only")]["effective_catalog_tokens"], 0)
            self.assertEqual(items[("claude-code", "off-beats-manual")]["visibility"], "disabled_by_host")
            self.assertEqual(items[("claude-code", "disabled-fm-beats-manual")]["visibility"], "disabled_by_host")
            self.assertEqual(items[("claude-code", "pure-name-only")]["visibility"], "name_only")
            self.assertEqual(items[("claude-code", "pure-auto")]["visibility"], "automatic")

            claude_agent = {a["agent_id"]: a for a in report["agents"]}["claude-code"]
            self.assertEqual(claude_agent["automatic_count"], 1)
            self.assertEqual(claude_agent["name_only_count"], 1)
            self.assertEqual(claude_agent["manual_or_conditional_count"], 2)
            self.assertEqual(claude_agent["disabled_count"], 2)

            summary = report["summary"]
            self.assertEqual(summary["automatic_count"], 1)
            self.assertEqual(summary["name_only_count"], 1)
            self.assertEqual(summary["manual_or_conditional_count"], 2)
            self.assertEqual(summary["disabled_count"], 2)

    def test_audit_detects_issues_duplicates_shadows_and_deduplicates_physical_disk(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            universal = home / ".agents" / "skills"
            claude = home / ".claude" / "skills"
            ag_cfg = home / ".gemini" / "config" / "skills"
            for d in (universal, claude, ag_cfg):
                d.mkdir(parents=True, exist_ok=True)

            long_desc = "word " * 140
            write_skill(
                universal,
                "heavy-one",
                f"---\nname: Heavy One\ndescription: {long_desc}\n---\n# Body\nOK\n",
                extra_files={"assets/blob.bin": b"x" * (1_100_000)},
            )
            # Antigravity config shadows universal `heavy-one` (first_wins); shadowed entry must cost 0 catalog under antigravity
            write_skill(
                ag_cfg,
                "heavy-one",
                "---\nname: Heavy One Shadow\ndescription: short\n---\n# Shadow\n",
            )
            write_skill(
                universal,
                "dup-skill",
                "---\nname: Shared Helper\ndescription: concise helper\n---\n# Helper\n",
            )
            write_skill(
                claude,
                "dup-skill",
                "---\nname: Shared Helper\ndescription: concise helper\n---\n# Helper\n",
            )
            many_lines = "\n".join(f"Line {i}" for i in range(501))
            write_skill(
                claude,
                "tall-skill",
                f"---\nname: Tall Skill\ndescription: concise\n---\n{many_lines}\n",
            )
            # Long frontmatter + exactly 500 body lines must NOT trigger heavy_body (TKR-11)
            exact_500_lines = "\n".join(f"Row {i}" for i in range(500))
            write_skill(
                claude,
                "exact-500-body",
                "---\nname: Exact 500\ndescription: >-\n  line1\n  line2\n  line3\n  line4\n  line5\n---\n" + exact_500_lines,
            )
            (claude / "missing-md").mkdir()
            (home / ".claude" / "CLAUDE.md").write_text("# Rules\n" + ("rule " * 400), encoding="utf-8")

            report = audit_skills.audit_environment(
                home=home,
                extra_roots=[],
                projects=[],
                check_mcp=False,
                redact=True,
            )

            ag_items = [i for i in report["skills"] if i["agent_id"] == "antigravity" and i["slug"] == "heavy-one"]
            self.assertEqual(len(ag_items), 2)
            shadowed = [i for i in ag_items if i["shadowed_by"] is not None]
            self.assertEqual(len(shadowed), 1)
            self.assertEqual(shadowed[0]["effective_catalog_tokens"], 0)
            self.assertIn("duplicate_or_shadow", shadowed[0]["issues"])

            claude_dup = [i for i in report["skills"] if i["agent_id"] == "claude-code" and i["slug"] == "dup-skill"][0]
            self.assertIn("duplicate_or_shadow", claude_dup["issues"])
            self.assertTrue(claude_dup["path"].startswith("~/"))
            self.assertTrue(claude_dup["physical_key"].startswith("~/"))

            claude_tall = [i for i in report["skills"] if i["agent_id"] == "claude-code" and i["slug"] == "tall-skill"][0]
            self.assertIn("heavy_body", claude_tall["issues"])
            claude_500 = [i for i in report["skills"] if i["agent_id"] == "claude-code" and i["slug"] == "exact-500-body"][0]
            self.assertEqual(claude_500["body_lines"], 500)
            self.assertNotIn("heavy_body", claude_500["issues"])

            claude_missing = [i for i in report["skills"] if i["agent_id"] == "claude-code" and i["slug"] == "missing-md"][0]
            self.assertIn("broken_or_leftover", claude_missing["issues"])

            # Universal skills appear under codex/cursor/antigravity/opencode, yet unique physical skills stay 7!
            self.assertEqual(report["summary"]["unique_physical_skills"], 7)
            self.assertEqual(len(report["global_instructions"]), 1)

    def test_archive_dry_run_toctou_execute_restore_conflict_and_compare(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            claude = home / ".claude" / "skills"
            archive_root = home / ".skillsmanage" / "archive" / "skills"
            skill_dir = write_skill(
                claude,
                "to-clean",
                "---\nname: To Clean\ndescription: temporary skill for archive test\n---\n# Clean\n",
                extra_files={"notes.txt": b"keep-me-intact"},
            )

            before_json = home / "before.json"
            after_json = home / "after.json"
            with redirect_stdout(io.StringIO()):
                self.assertEqual(
                    audit_skills.main(["--home", str(home), "--format", "json", "--json-out", str(before_json)]),
                    0,
                )

            # Dry run captures fingerprint and leaves skill untouched
            buf = io.StringIO()
            with redirect_stdout(buf):
                rc = archive_and_diff.main(
                    [
                        "archive",
                        "--target",
                        str(skill_dir),
                        "--agent",
                        "claude-code",
                        "--reason",
                        "unused",
                        "--archive-root",
                        str(archive_root),
                        "--home",
                        str(home),
                        "--dry-run",
                    ]
                )
            self.assertEqual(rc, 0)
            preview = json.loads(buf.getvalue())
            expected_sha = preview["manifest"]["content_sha256"]
            self.assertTrue(skill_dir.exists())

            # TOCTOU guard rejects mismatched fingerprint
            drift_buf = io.StringIO()
            with redirect_stdout(drift_buf):
                rc = archive_and_diff.main(
                    [
                        "archive",
                        "--target",
                        str(skill_dir),
                        "--agent",
                        "claude-code",
                        "--expected-sha256",
                        "0" * 64,
                        "--archive-root",
                        str(archive_root),
                        "--home",
                        str(home),
                    ]
                )
            self.assertEqual(rc, 3)
            self.assertTrue(skill_dir.exists())

            # Real archive with matching fingerprint succeeds
            buf = io.StringIO()
            with redirect_stdout(buf):
                rc = archive_and_diff.main(
                    [
                        "archive",
                        "--target",
                        str(skill_dir),
                        "--agent",
                        "claude-code",
                        "--reason",
                        "unused",
                        "--expected-sha256",
                        expected_sha,
                        "--archive-root",
                        str(archive_root),
                        "--home",
                        str(home),
                    ]
                )
            self.assertEqual(rc, 0)
            result = json.loads(buf.getvalue())
            archive_dir = Path(result["archive_dir"])
            self.assertFalse(skill_dir.exists())
            self.assertTrue((archive_dir / "manifest.json").is_file())

            with redirect_stdout(io.StringIO()):
                self.assertEqual(
                    audit_skills.main(["--home", str(home), "--format", "json", "--json-out", str(after_json)]),
                    0,
                )
            cmp_buf = io.StringIO()
            with redirect_stdout(cmp_buf):
                rc = archive_and_diff.main(
                    ["compare", "--before", str(before_json), "--after", str(after_json), "--format", "json"]
                )
            self.assertEqual(rc, 0)
            cmp_data = json.loads(cmp_buf.getvalue())
            self.assertEqual(cmp_data["skill_instances"]["delta"], -1)
            self.assertLess(cmp_data["physical_disk_bytes"]["delta"], 0)
            self.assertEqual(len(cmp_data["removed_instances"]), 1)

            # Conflict guard refuses overwrite without --force
            skill_dir.mkdir(parents=True)
            conflict_buf = io.StringIO()
            with redirect_stdout(conflict_buf):
                rc = archive_and_diff.main(["restore", "--archive-dir", str(archive_dir)])
            self.assertEqual(rc, 2)
            skill_dir.rmdir()

            # Clean restore brings bytes back intact
            restore_buf = io.StringIO()
            with redirect_stdout(restore_buf):
                rc = archive_and_diff.main(["restore", "--archive-dir", str(archive_dir)])
            self.assertEqual(rc, 0)
            self.assertEqual((skill_dir / "notes.txt").read_bytes(), b"keep-me-intact")
            self.assertFalse(archive_dir.exists())

    def test_refuses_forbidden_home_and_container_paths(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            claude_root = home / ".claude" / "skills"
            claude_root.mkdir(parents=True)
            for forbidden in (home, claude_root):
                buf = io.StringIO()
                with redirect_stdout(buf):
                    rc = archive_and_diff.main(
                        [
                            "archive",
                            "--target",
                            str(forbidden),
                            "--agent",
                            "claude-code",
                            "--home",
                            str(home),
                        ]
                    )
                self.assertEqual(rc, 2)
                self.assertTrue(forbidden.exists())


if __name__ == "__main__":
    unittest.main()
