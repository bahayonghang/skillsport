#!/usr/bin/env python3
"""Safe backup-first archiving, restoration, and measured before/after snapshot diffing."""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import os
import re
import shutil
import uuid
from pathlib import Path
from typing import Any


MANIFEST_SCHEMA_VERSION = 1


def default_archive_root(home: Path) -> Path:
    return home / ".skillsmanage" / "archive" / "skills"


def is_link_entry(path: Path) -> bool:
    if path.is_symlink():
        return True
    is_junc = getattr(os.path, "isjunction", None)
    if callable(is_junc):
        try:
            return bool(is_junc(path))
        except OSError:
            return False
    return False


def is_forbidden_target(target: Path, home: Path) -> str | None:
    resolved_parent = target.parent.resolve()
    candidate = resolved_parent / target.name
    home_resolved = home.resolve()

    if candidate == candidate.anchor or str(candidate) == candidate.anchor:
        return "Refusing to archive filesystem root"
    if os.path.normcase(str(candidate)) == os.path.normcase(str(home_resolved)):
        return "Refusing to archive user home directory"
    if candidate.parent == candidate:
        return "Refusing to archive root directory"
    if candidate.name.lower() == "skills" and candidate.parent.name.startswith("."):
        return "Refusing to archive entire agent skills container; target a specific skill folder"
    return None


def directory_stats_and_digest(target: Path) -> tuple[int, str]:
    hasher = hashlib.sha256()
    total_bytes = 0
    if is_link_entry(target):
        link_val = os.readlink(target)
        hasher.update(link_val.encode("utf-8", errors="replace"))
        return 0, hasher.hexdigest()

    files: list[Path] = []
    for root, dirs, filenames in os.walk(target, followlinks=False):
        dirs.sort()
        for fname in sorted(filenames):
            fpath = Path(root) / fname
            if fpath.is_file() and not is_link_entry(fpath):
                files.append(fpath)
    for fpath in files:
        rel = fpath.relative_to(target).as_posix()
        hasher.update(rel.encode("utf-8"))
        data = fpath.read_bytes()
        total_bytes += len(data)
        hasher.update(data)
    return total_bytes, hasher.hexdigest()


def safe_slug(text: str) -> str:
    cleaned = re.sub(r"[^A-Za-z0-9._-]+", "-", text.strip()).strip("-")
    return cleaned or "skill"


def cmd_archive(args: argparse.Namespace) -> int:
    home = args.home.expanduser().resolve()
    target = args.target.expanduser()
    if not target.exists() and not is_link_entry(target):
        print(json.dumps({"ok": False, "error": f"Target does not exist: {target}"}, ensure_ascii=False))
        return 2

    forbidden = is_forbidden_target(target, home)
    if forbidden:
        print(json.dumps({"ok": False, "error": forbidden}, ensure_ascii=False))
        return 2

    archive_root = (args.archive_root or default_archive_root(home)).expanduser().resolve()
    is_link = is_link_entry(target)
    symlink_target = os.readlink(target) if is_link else None
    link_type = "symlink" if is_link else "copy"
    byte_size, digest = directory_stats_and_digest(target)

    if args.expected_sha256 and digest != args.expected_sha256.strip().lower():
        print(
            json.dumps(
                {
                    "ok": False,
                    "error": "Target content fingerprint drifted since preview (TOCTOU guard); aborting without changes",
                    "expected_sha256": args.expected_sha256.strip().lower(),
                    "actual_sha256": digest,
                },
                ensure_ascii=False,
            )
        )
        return 3

    now = dt.datetime.now(dt.timezone.utc)
    archive_id = f"{now.strftime('%Y%m%d-%H%M%S')}-{safe_slug(args.agent)}-{safe_slug(target.name)}-{uuid.uuid4().hex[:6]}"
    archive_dir = archive_root / archive_id
    payload_dir = archive_dir / "payload"

    manifest = {
        "schema_version": MANIFEST_SCHEMA_VERSION,
        "archive_id": archive_id,
        "archived_at_utc": now.strftime("%Y-%m-%dT%H:%M:%SZ"),
        "agent_id": args.agent,
        "skill_slug": target.name,
        "original_path": str(target.parent.resolve() / target.name),
        "original_link_type": link_type,
        "symlink_target": symlink_target,
        "reason": args.reason,
        "byte_size": byte_size,
        "content_sha256": digest,
    }

    if args.dry_run:
        print(
            json.dumps(
                {
                    "ok": True,
                    "dry_run": True,
                    "archive_dir": str(archive_dir),
                    "manifest": manifest,
                },
                ensure_ascii=False,
                indent=2,
            )
        )
        return 0

    archive_dir.mkdir(parents=True, exist_ok=False)
    manifest_path = archive_dir / "manifest.json"
    if is_link:
        manifest_path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        try:
            target.unlink()
        except PermissionError:
            os.rmdir(target)
    else:
        shutil.copytree(target, payload_dir, symlinks=True)
        copied_bytes, copied_digest = directory_stats_and_digest(payload_dir)
        if copied_digest != digest or copied_bytes != byte_size:
            shutil.rmtree(archive_dir, ignore_errors=True)
            print(
                json.dumps(
                    {"ok": False, "error": "Archive verification checksum mismatch; original left untouched"},
                    ensure_ascii=False,
                )
            )
            return 1
        manifest_path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        shutil.rmtree(target)

    print(
        json.dumps(
            {
                "ok": True,
                "dry_run": False,
                "archive_dir": str(archive_dir),
                "manifest": manifest,
            },
            ensure_ascii=False,
            indent=2,
        )
    )
    return 0


def cmd_restore(args: argparse.Namespace) -> int:
    archive_dir = args.archive_dir.expanduser().resolve()
    manifest_path = archive_dir / "manifest.json"
    if not manifest_path.is_file():
        print(json.dumps({"ok": False, "error": f"Missing manifest.json in {archive_dir}"}, ensure_ascii=False))
        return 2

    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    original_path = Path(manifest["original_path"])
    if original_path.exists() or is_link_entry(original_path):
        if not args.force:
            print(
                json.dumps(
                    {
                        "ok": False,
                        "error": f"Destination already exists: {original_path} (refusing to overwrite without --force)",
                    },
                    ensure_ascii=False,
                )
            )
            return 2
        if is_link_entry(original_path):
            try:
                original_path.unlink()
            except PermissionError:
                os.rmdir(original_path)
        elif original_path.is_dir():
            shutil.rmtree(original_path)
        else:
            original_path.unlink()

    original_path.parent.mkdir(parents=True, exist_ok=True)
    if manifest.get("original_link_type") == "symlink":
        link_target = manifest.get("symlink_target")
        if not link_target:
            print(json.dumps({"ok": False, "error": "Manifest missing symlink_target"}, ensure_ascii=False))
            return 1
        os.symlink(link_target, original_path, target_is_directory=True)
    else:
        payload_dir = archive_dir / "payload"
        if not payload_dir.is_dir():
            print(json.dumps({"ok": False, "error": f"Missing payload directory in {archive_dir}"}, ensure_ascii=False))
            return 1
        shutil.copytree(payload_dir, original_path, symlinks=True)

    shutil.rmtree(archive_dir)
    print(
        json.dumps(
            {
                "ok": True,
                "restored_path": str(original_path),
                "archive_id": manifest.get("archive_id"),
            },
            ensure_ascii=False,
            indent=2,
        )
    )
    return 0


def format_delta(before: int, after: int, unit: str = "") -> str:
    diff = after - before
    sign = "+" if diff > 0 else ""
    pct = f" ({(diff / before) * 100:+.1f}%)" if before > 0 else ""
    suffix = f" {unit}" if unit else ""
    return f"{before:,}{suffix} -> {after:,}{suffix} ({sign}{diff:,}{suffix}{pct})"


def cmd_compare(args: argparse.Namespace) -> int:
    before = json.loads(args.before.read_text(encoding="utf-8"))
    after = json.loads(args.after.read_text(encoding="utf-8"))

    bs = before["summary"]
    as_ = after["summary"]

    before_agents = {a["agent_id"]: a for a in before.get("agents", [])}
    after_agents = {a["agent_id"]: a for a in after.get("agents", [])}
    all_agent_ids = sorted(set(before_agents) | set(after_agents))
    agent_deltas = []
    for aid in all_agent_ids:
        b_cat = before_agents.get(aid, {}).get("catalog_tokens_estimate", 0)
        a_cat = after_agents.get(aid, {}).get("catalog_tokens_estimate", 0)
        b_cnt = before_agents.get(aid, {}).get("skill_count", 0)
        a_cnt = after_agents.get(aid, {}).get("skill_count", 0)
        agent_deltas.append(
            {
                "agent_id": aid,
                "skills_before": b_cnt,
                "skills_after": a_cnt,
                "catalog_tokens_before": b_cat,
                "catalog_tokens_after": a_cat,
                "catalog_tokens_delta": a_cat - b_cat,
            }
        )

    before_keys = {item["instance_key"]: item for item in before.get("skills", [])}
    after_keys = {item["instance_key"]: item for item in after.get("skills", [])}
    removed = sorted(set(before_keys) - set(after_keys))
    added = sorted(set(after_keys) - set(before_keys))

    diff_payload = {
        "before_generated_at_utc": before.get("generated_at_utc"),
        "after_generated_at_utc": after.get("generated_at_utc"),
        "physical_disk_bytes": {
            "before": bs["total_physical_disk_bytes"],
            "after": as_["total_physical_disk_bytes"],
            "delta": as_["total_physical_disk_bytes"] - bs["total_physical_disk_bytes"],
        },
        "skill_instances": {
            "before": bs["total_skill_instances"],
            "after": as_["total_skill_instances"],
            "delta": as_["total_skill_instances"] - bs["total_skill_instances"],
        },
        "max_agent_catalog_tokens_estimate": {
            "before": bs["max_agent_catalog_tokens_estimate"],
            "after": as_["max_agent_catalog_tokens_estimate"],
            "delta": as_["max_agent_catalog_tokens_estimate"] - bs["max_agent_catalog_tokens_estimate"],
        },
        "skills_with_issues": {
            "before": bs["skills_with_issues"],
            "after": as_["skills_with_issues"],
            "delta": as_["skills_with_issues"] - bs["skills_with_issues"],
        },
        "agent_deltas": agent_deltas,
        "removed_instances": removed,
        "added_instances": added,
    }

    if args.format == "json":
        print(json.dumps(diff_payload, ensure_ascii=False, indent=2))
        return 0

    lines = [
        "# Measured Before / After Optimization Comparison",
        "",
        f"- Physical Disk (bytes): {format_delta(bs['total_physical_disk_bytes'], as_['total_physical_disk_bytes'], 'B')}",
        f"- Installed Skill Instances: {format_delta(bs['total_skill_instances'], as_['total_skill_instances'])}",
        f"- Highest Single-Agent Always-On Catalog (est.): {format_delta(bs['max_agent_catalog_tokens_estimate'], as_['max_agent_catalog_tokens_estimate'], 'tokens')}",
        f"- Flagged Skills: {format_delta(bs['skills_with_issues'], as_['skills_with_issues'])}",
        "",
        "## Per-Agent Always-On Catalog Delta (Static Estimate)",
        "",
        "| Agent | Skills (Before -> After) | Catalog Tokens (Before -> After) | Delta |",
        "| --- | --- | --- | ---: |",
    ]
    for row in agent_deltas:
        delta = row["catalog_tokens_delta"]
        sign = "+" if delta > 0 else ""
        lines.append(
            f"| `{row['agent_id']}` | {row['skills_before']} -> {row['skills_after']} | ~{row['catalog_tokens_before']:,} -> ~{row['catalog_tokens_after']:,} | {sign}{delta:,} |"
        )
    if removed:
        lines.extend(["", f"## Removed Instances ({len(removed)})", ""])
        for key in removed:
            lines.append(f"- `{key}`")
    if added:
        lines.extend(["", f"## Added Instances ({len(added)})", ""])
        for key in added:
            lines.append(f"- `{key}`")

    print("\n".join(lines))
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Safe backup-first archiving, restore, and snapshot comparison.")
    sub = parser.add_subparsers(dest="command", required=True)

    p_arc = sub.add_parser("archive", help="Archive a single skill directory or symlink with manifest.json.")
    p_arc.add_argument("--target", type=Path, required=True, help="Skill directory or symlink path to archive.")
    p_arc.add_argument("--agent", required=True, help="Agent identifier (e.g. codex, claude-code).")
    p_arc.add_argument("--reason", default="manual-cleanup", help="Short reason recorded in manifest.json.")
    p_arc.add_argument("--expected-sha256", help="Optional TOCTOU digest from dry-run; abort if target changed.")
    p_arc.add_argument("--archive-root", type=Path, help="Override archive root directory.")
    p_arc.add_argument("--home", type=Path, default=Path.home(), help="Override home directory (for safety guards/tests).")
    p_arc.add_argument("--dry-run", action="store_true", help="Preview archive plan without modifying disk.")
    p_arc.set_defaults(func=cmd_archive)

    p_res = sub.add_parser("restore", help="Restore an archived skill directory or symlink from manifest.json.")
    p_res.add_argument("--archive-dir", type=Path, required=True, help="Path to a single archive item directory.")
    p_res.add_argument("--force", action="store_true", help="Overwrite destination if it already exists.")
    p_res.set_defaults(func=cmd_restore)

    p_cmp = sub.add_parser("compare", help="Compare before and after audit_skills.py JSON snapshots.")
    p_cmp.add_argument("--before", type=Path, required=True, help="Baseline JSON snapshot path.")
    p_cmp.add_argument("--after", type=Path, required=True, help="Post-optimization JSON snapshot path.")
    p_cmp.add_argument("--format", choices=("markdown", "json"), default="markdown", help="Output format.")
    p_cmp.set_defaults(func=cmd_compare)

    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    return int(args.func(args))


if __name__ == "__main__":
    raise SystemExit(main())
