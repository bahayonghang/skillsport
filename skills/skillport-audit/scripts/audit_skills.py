#!/usr/bin/env python3
"""Deterministic, read-only multi-agent skill disk and three-tier token auditor.

Matches SkillPort Core (`enrichment.rs`) static token estimation:
- CJK characters count 1:1
- Other non-whitespace characters count at ceil(other * 10 / 38) ~= 3.8:1

Incorporates four-state visibility (automatic / name_only / manual_only /
conditional / disabled_by_host), host 8 KB catalog truncation warnings,
per-agent multi-root canonical deduplication with collision resolution,
parent-symlink alias detection, and Central-backed broken-link repair hints.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import os
import re
import shutil
import subprocess
from pathlib import Path
from typing import Any


SCHEMA_VERSION = 2

# Deterministic diagnostic thresholds (aligned with SkillPort 2.11 spec)
HEAVY_CATALOG_TOKENS = 120
HEAVY_CATALOG_CHARS = 400
HEAVY_AGENT_CATALOG_TOKENS = 2_000
DANGER_AGENT_CATALOG_TOKENS = 5_000
HEAVY_AGENT_AUTO_SKILLS = 20
DANGER_AGENT_AUTO_SKILLS = 50
HOST_CATALOG_BYTE_LIMIT = 8_000
HEAVY_BODY_LINES = 500
HEAVY_BODY_TOKENS = 3_500
HEAVY_DISK_BYTES = 1_048_576  # 1 MiB
HEAVY_INSTRUCTION_TOKENS = 1_500
MAX_SKILL_MD_BYTES = 2 * 1024 * 1024  # 2 MiB safety cap
MAX_WALK_FILES = 10_000


def is_cjk(ch: str) -> bool:
    code = ord(ch)
    return (
        0x3400 <= code <= 0x4DBF
        or 0x4E00 <= code <= 0x9FFF
        or 0xF900 <= code <= 0xFAFF
        or 0x20000 <= code <= 0x2EBEF
        or 0x3000 <= code <= 0x303F
        or 0x3040 <= code <= 0x30FF
        or 0xAC00 <= code <= 0xD7AF
    )


def estimate_static_tokens(content: str) -> int:
    """Estimate static tokens identically to SkillPort Core `enrichment.rs`."""
    cjk = 0
    other = 0
    for ch in content:
        if ch.isspace():
            continue
        if is_cjk(ch):
            cjk += 1
        else:
            other += 1
    return cjk + (other * 10 + 37) // 38


def normalize_identity(value: str) -> str:
    return value.strip().lower()


def is_link_path(path: Path) -> bool:
    if path.is_symlink():
        return True
    is_junc = getattr(os.path, "isjunction", None)
    if callable(is_junc):
        try:
            return bool(is_junc(path))
        except OSError:
            return False
    return False


def extract_frontmatter_and_body(content: str) -> tuple[str | None, str]:
    """Extract YAML frontmatter block between `---` fences and return (fm, body)."""
    cleaned = content.lstrip("\ufeff")
    stripped = cleaned.lstrip()
    if not stripped.startswith("---"):
        return None, content
    nl_idx = stripped.find("\n")
    if nl_idx == -1:
        return None, content
    if stripped[:nl_idx].strip() != "---":
        return None, content

    rest = stripped[nl_idx + 1 :]
    offset = 0
    for line in rest.splitlines(keepends=True):
        if line.strip() == "---":
            fm = rest[:offset]
            body = rest[offset + len(line) :]
            return fm, body
        offset += len(line)
    return None, content


def parse_simple_yaml_fields(frontmatter: str) -> dict[str, str]:
    """Zero-dependency YAML parser for top-level scalar/multiline fields and flags."""
    fields: dict[str, str] = {}
    lines = frontmatter.splitlines()
    i = 0
    while i < len(lines):
        raw = lines[i]
        if not raw.strip() or raw.lstrip().startswith("#"):
            i += 1
            continue
        if raw[0].isspace():
            i += 1
            continue
        match = re.match(r"^([A-Za-z0-9_.-]+)\s*:\s*(.*)$", raw)
        if not match:
            i += 1
            continue
        key = match.group(1)
        val = match.group(2).strip()
        if val in (">", ">-", ">+", "|", "|-", "|+"):
            is_folded = val.startswith(">")
            block_lines: list[str] = []
            i += 1
            base_indent: int | None = None
            while i < len(lines):
                nxt = lines[i]
                if not nxt.strip():
                    block_lines.append("")
                    i += 1
                    continue
                indent = len(nxt) - len(nxt.lstrip(" "))
                if indent == 0:
                    break
                if base_indent is None:
                    base_indent = indent
                block_lines.append(nxt[min(indent, base_indent) :])
                i += 1
            if is_folded:
                joined = " ".join(part.strip() for part in block_lines if part.strip())
            else:
                joined = "\n".join(block_lines).strip()
            fields[key] = joined
            continue

        # Capture indented list or nested block as raw text marker (for `paths` / `metadata`)
        parts = [val] if val else []
        nested_lines: list[str] = []
        i += 1
        while i < len(lines):
            nxt = lines[i]
            if not nxt.strip():
                i += 1
                continue
            if nxt[0].isspace():
                nested_lines.append(nxt.strip())
                if not nxt.lstrip().startswith("- ") and ":" not in nxt:
                    parts.append(nxt.strip())
                i += 1
            else:
                break
        if parts:
            combined = " ".join(parts).strip()
            if len(combined) >= 2 and combined[0] == combined[-1] and combined[0] in ("'", '"'):
                combined = combined[1:-1]
            fields[key] = combined
        elif nested_lines:
            fields[key] = "\n".join(nested_lines)
        else:
            fields[key] = ""
    return fields


def parse_bool_flag(raw: str | None) -> bool | None:
    if raw is None:
        return None
    val = raw.strip().lower().strip("'\"")
    if val in ("true", "yes", "on"):
        return True
    if val in ("false", "no", "off"):
        return False
    return None


def read_codex_openai_yaml_implicit(skill_dir: Path) -> bool | None:
    """Read optional `agents/openai.yaml` `allow_implicit_invocation` boolean."""
    yaml_path = skill_dir / "agents" / "openai.yaml"
    if not yaml_path.is_file():
        return None
    try:
        text = yaml_path.read_text(encoding="utf-8", errors="replace")[:65_536]
    except OSError:
        return None
    match = re.search(r"(?m)^\s*allow_implicit_invocation\s*:\s*([^\s#]+)", text)
    if not match:
        return None
    return parse_bool_flag(match.group(1))


def load_host_overrides(home: Path, warnings: list[str]) -> dict[str, Any]:
    """Read-only host config overrides (Claude settings.json & Codex config.toml)."""
    claude_overrides: dict[str, str] = {}
    claude_settings = home / ".claude" / "settings.json"
    if claude_settings.is_file():
        try:
            payload = json.loads(claude_settings.read_text(encoding="utf-8"))
            raw_ov = payload.get("skillOverrides") if isinstance(payload, dict) else None
            if isinstance(raw_ov, dict):
                for key, val in raw_ov.items():
                    if isinstance(key, str) and isinstance(val, str):
                        claude_overrides[normalize_identity(key)] = val.strip().lower()
        except (OSError, ValueError) as exc:
            warnings.append(f"claude settings.json parse skipped: {exc}")

    codex_disabled_paths: set[str] = set()
    codex_disabled_names: set[str] = set()
    codex_config = home / ".codex" / "config.toml"
    if codex_config.is_file():
        try:
            text = codex_config.read_text(encoding="utf-8", errors="replace")[:262_144]
            # Parse [[skills.config]] blocks with zero external TOML parser required
            blocks = re.split(r"(?m)^\s*\[\[skills\.config\]\]\s*$", text)[1:]
            for block in blocks:
                end = re.search(r"(?m)^\s*\[", block)
                section = block[: end.start()] if end else block
                enabled_m = re.search(r"(?m)^\s*enabled\s*=\s*(true|false)\b", section)
                if enabled_m and enabled_m.group(1) == "false":
                    path_m = re.search(r'(?m)^\s*path\s*=\s*["\']([^"\']+)["\']', section)
                    name_m = re.search(r'(?m)^\s*name\s*=\s*["\']([^"\']+)["\']', section)
                    if path_m:
                        p = Path(path_m.group(1)).expanduser()
                        codex_disabled_paths.add(os.path.normcase(os.path.realpath(p)))
                    if name_m:
                        codex_disabled_names.add(normalize_identity(name_m.group(1)))
        except OSError as exc:
            warnings.append(f"codex config.toml read skipped: {exc}")

    return {
        "claude_overrides": claude_overrides,
        "codex_disabled_paths": codex_disabled_paths,
        "codex_disabled_names": codex_disabled_names,
    }


VISIBILITY_PRECEDENCE: dict[str, int] = {
    "automatic": 0,
    "name_only": 1,
    "conditional": 2,
    "manual_only": 3,
    "disabled_by_host": 4,
}


def resolve_visibility(
    agent_id: str,
    slug: str,
    skill_name: str,
    physical_key: str | None,
    resolved_dir: Path,
    fields: dict[str, str],
    frontmatter_raw: str,
    host_overrides: dict[str, Any],
) -> tuple[str, str]:
    """Return (visibility, source_reason) by highest precedence:
    disabled_by_host > manual_only > conditional > name_only > automatic.
    """
    candidates: list[tuple[str, str]] = []

    if agent_id == "claude-code":
        ov_map = host_overrides.get("claude_overrides", {})
        ov = ov_map.get(normalize_identity(slug)) or ov_map.get(normalize_identity(skill_name))
        if ov == "off":
            candidates.append(("disabled_by_host", "claude:settings.skillOverrides=off"))
        elif ov == "user-invocable-only":
            candidates.append(("manual_only", "claude:settings.skillOverrides=user-invocable-only"))
        elif ov == "name-only":
            candidates.append(("name_only", "claude:settings.skillOverrides=name-only"))

    if agent_id == "codex":
        disabled_paths = host_overrides.get("codex_disabled_paths", set())
        disabled_names = host_overrides.get("codex_disabled_names", set())
        if (
            (physical_key and physical_key in disabled_paths)
            or normalize_identity(slug) in disabled_names
            or normalize_identity(skill_name) in disabled_names
        ):
            candidates.append(("disabled_by_host", "codex:config.toml:enabled=false"))
        implicit = read_codex_openai_yaml_implicit(resolved_dir)
        if implicit is False:
            candidates.append(("manual_only", "codex:agents/openai.yaml:allow_implicit_invocation=false"))

    # Generic frontmatter flags
    if parse_bool_flag(fields.get("enabled")) is False:
        candidates.append(("disabled_by_host", "frontmatter:enabled=false"))
    if (
        parse_bool_flag(fields.get("disable-model-invocation")) is True
        or parse_bool_flag(fields.get("disableModelInvocation")) is True
    ):
        candidates.append(("manual_only", "frontmatter:disable-model-invocation"))
    if parse_bool_flag(fields.get("hide")) is True:
        candidates.append(("manual_only", "frontmatter:hide=true"))
    if agent_id == "opencode" and re.search(
        r'["\']?opencode/autoinvoke["\']?\s*:\s*false\b', frontmatter_raw, re.IGNORECASE
    ):
        candidates.append(("manual_only", "frontmatter:metadata.opencode/autoinvoke=false"))
    if fields.get("paths", "").strip() not in ("", "[]"):
        candidates.append(("conditional", "frontmatter:paths"))

    if not candidates:
        return "automatic", "default"
    return max(candidates, key=lambda item: VISIBILITY_PRECEDENCE[item[0]])


def redact_path(path_str: str, home_dir: Path, redact: bool) -> str:
    if not redact:
        return path_str
    home_norm = os.path.normcase(str(home_dir.resolve()))
    path_norm = os.path.normcase(path_str)
    if path_norm == home_norm:
        return "~"
    prefix = home_norm + os.sep
    if path_norm.startswith(prefix):
        rel = path_str[len(str(home_dir.resolve())) :].lstrip("\\/")
        return "~/" + rel.replace("\\", "/")
    return path_str


def dir_disk_stats(target_dir: Path) -> dict[str, Any]:
    """Recursively measure regular file bytes without following directory symlinks."""
    total_bytes = 0
    file_count = 0
    truncated = False
    file_sizes: list[tuple[int, str]] = []

    stack = [target_dir]
    while stack:
        current = stack.pop()
        try:
            with os.scandir(current) as it:
                for entry in it:
                    try:
                        entry_p = Path(entry.path)
                        if is_link_path(entry_p):
                            st = entry.stat(follow_symlinks=False)
                            total_bytes += st.st_size
                            file_count += 1
                            continue
                        if entry.is_dir(follow_symlinks=False):
                            stack.append(entry_p)
                        elif entry.is_file(follow_symlinks=False):
                            st = entry.stat(follow_symlinks=False)
                            total_bytes += st.st_size
                            file_count += 1
                            rel = os.path.relpath(entry.path, target_dir).replace("\\", "/")
                            file_sizes.append((st.st_size, rel))
                    except OSError:
                        continue
                    if file_count >= MAX_WALK_FILES:
                        truncated = True
                        break
        except OSError:
            continue
        if truncated:
            break

    file_sizes.sort(key=lambda item: (-item[0], item[1]))
    top_files = [{"path": rel, "bytes": size} for size, rel in file_sizes[:5]]
    return {
        "total_bytes": total_bytes,
        "file_count": file_count,
        "truncated": truncated,
        "top_files": top_files,
    }


def default_agent_profiles(home: Path) -> list[dict[str, Any]]:
    """Multi-root agent definitions with explicit collision modes and catalog byte limits."""
    universal_dir = home / ".agents" / "skills"
    return [
        {
            "agent_id": "claude-code",
            "display_name": "Claude Code",
            "collision": "keep_all",
            "catalog_byte_limit": HOST_CATALOG_BYTE_LIMIT,
            "roots": [("user", home / ".claude" / "skills")],
        },
        {
            "agent_id": "codex",
            "display_name": "Codex CLI",
            "collision": "keep_all",
            "catalog_byte_limit": HOST_CATALOG_BYTE_LIMIT,
            "roots": [("user", home / ".codex" / "skills"), ("user", universal_dir)],
        },
        {
            "agent_id": "antigravity",
            "display_name": "Antigravity",
            "collision": "first_wins",
            "catalog_byte_limit": None,
            "roots": [
                ("user", home / ".gemini" / "config" / "skills"),
                ("user", universal_dir),
            ],
        },
        {
            "agent_id": "cursor",
            "display_name": "Cursor",
            "collision": "first_wins",
            "catalog_byte_limit": None,
            "roots": [("user", home / ".cursor" / "skills"), ("user", universal_dir)],
        },
        {
            "agent_id": "opencode",
            "display_name": "OpenCode",
            "collision": "last_wins",
            "catalog_byte_limit": None,
            "roots": [("user", universal_dir), ("user", home / ".config" / "opencode" / "skills")],
        },
        {
            "agent_id": "gemini-cli",
            "display_name": "Gemini CLI",
            "collision": "first_wins",
            "catalog_byte_limit": None,
            "roots": [("user", home / ".gemini" / "skills")],
        },
        {
            "agent_id": "grok",
            "display_name": "Grok",
            "collision": "first_wins",
            "catalog_byte_limit": None,
            "roots": [("user", home / ".grok" / "skills")],
        },
        {
            "agent_id": "trae",
            "display_name": "Trae",
            "collision": "first_wins",
            "catalog_byte_limit": None,
            "roots": [("user", home / ".trae" / "skills")],
        },
        {
            "agent_id": "factory-droid",
            "display_name": "Factory Droid",
            "collision": "first_wins",
            "catalog_byte_limit": None,
            "roots": [("user", home / ".factory" / "skills")],
        },
    ]


def default_instruction_files(home: Path) -> list[dict[str, Any]]:
    return [
        {"agent_id": "claude-code", "label": "Claude Global Instructions", "path": home / ".claude" / "CLAUDE.md"},
        {"agent_id": "codex", "label": "Codex Global Instructions", "path": home / ".codex" / "AGENTS.md"},
        {"agent_id": "gemini-cli", "label": "Gemini Global Instructions", "path": home / ".gemini" / "GEMINI.md"},
        {"agent_id": "antigravity", "label": "Antigravity Global Instructions", "path": home / ".gemini" / "config" / "GEMINI.md"},
        {"agent_id": "universal-agents", "label": "Universal Agents Instructions", "path": home / ".agents" / "AGENTS.md"},
    ]


def project_agent_profiles(project_dir: Path) -> list[dict[str, Any]]:
    proj_name = project_dir.name or str(project_dir)
    candidates = [
        ("project-universal", f"Project ({proj_name}) .agents/skills", project_dir / ".agents" / "skills"),
        ("project-claude", f"Project ({proj_name}) .claude/skills", project_dir / ".claude" / "skills"),
        ("project-cursor", f"Project ({proj_name}) .cursor/skills", project_dir / ".cursor" / "skills"),
        ("project-codex", f"Project ({proj_name}) .codex/skills", project_dir / ".codex" / "skills"),
    ]
    return [
        {
            "agent_id": aid,
            "display_name": label,
            "collision": "first_wins",
            "catalog_byte_limit": None,
            "is_project": True,
            "roots": [("user", path)],
        }
        for aid, label, path in candidates
        if path.exists()
    ]


def index_central_skills(central_root: Path) -> dict[str, Path]:
    """Map normalized slug/name to unique valid Central skill directories for repair hints."""
    index: dict[str, list[Path]] = {}
    if not central_root.is_dir():
        return {}
    try:
        with os.scandir(central_root) as it:
            for entry in it:
                if entry.name.startswith("."):
                    continue
                p = Path(entry.path)
                if (p / "SKILL.md").is_file():
                    index.setdefault(normalize_identity(entry.name), []).append(p)
    except OSError:
        return {}
    return {k: v[0] for k, v in index.items() if len(v) == 1}


def probe_skillport_cli() -> dict[str, Any]:
    exe = shutil.which("skillport-cli")
    if not exe:
        return {"available": False, "supports_audit": False, "version": None}
    version: str | None = None
    supports_audit = False
    try:
        ver = subprocess.run([exe, "--version"], capture_output=True, text=True, timeout=5, check=False)
        if ver.returncode == 0:
            version = ver.stdout.strip()
        hlp = subprocess.run([exe, "--help"], capture_output=True, text=True, timeout=5, check=False)
        if hlp.returncode == 0 and re.search(r"\baudit\b", hlp.stdout):
            supports_audit = True
    except (OSError, subprocess.TimeoutExpired):
        pass
    return {"available": True, "supports_audit": supports_audit, "version": version}


def probe_mcp_lists() -> list[dict[str, Any]]:
    probes = [
        ("claude-code", ["claude", "mcp", "list"]),
        ("codex", ["codex", "mcp", "list"]),
        ("gemini-cli", ["gemini", "mcp", "list"]),
    ]
    results: list[dict[str, Any]] = []
    for agent_id, cmd in probes:
        exe = shutil.which(cmd[0])
        if not exe:
            results.append({"agent_id": agent_id, "status": "unavailable", "reason": "cli_not_found", "entries": []})
            continue
        try:
            proc = subprocess.run([exe, *cmd[1:]], capture_output=True, text=True, timeout=10, check=False)
            if proc.returncode != 0:
                results.append(
                    {"agent_id": agent_id, "status": "unavailable", "reason": f"exit_{proc.returncode}", "entries": []}
                )
                continue
            lines = [line.strip() for line in proc.stdout.splitlines() if line.strip()]
            results.append(
                {
                    "agent_id": agent_id,
                    "status": "ok",
                    "entry_count": len(lines),
                    "entries": lines[:50],
                    "truncated": len(lines) > 50,
                }
            )
        except (OSError, subprocess.TimeoutExpired):
            results.append({"agent_id": agent_id, "status": "unavailable", "reason": "timeout_or_error", "entries": []})
    return results


def inspect_skill_entry(
    entry: os.DirEntry[str],
    profile: dict[str, Any],
    source_kind: str,
    root_path: Path,
    root_is_alias: bool,
    central_root: Path,
    central_index: dict[str, Path],
    host_overrides: dict[str, Any],
    home: Path,
    redact: bool,
) -> dict[str, Any]:
    entry_path = Path(entry.path)
    agent_id = profile["agent_id"]
    is_link = is_link_path(entry_path)
    symlink_target: str | None = None
    broken_link = False

    if is_link:
        try:
            symlink_target = os.readlink(entry_path)
        except OSError:
            symlink_target = None
        if not entry_path.exists() or not (Path(os.path.realpath(entry_path)) / "SKILL.md").is_file():
            broken_link = True

    if broken_link:
        repair_hint: str | None = None
        candidates = [normalize_identity(entry.name)]
        if symlink_target:
            candidates.insert(0, normalize_identity(Path(symlink_target).name))
        for cand in candidates:
            if cand in central_index:
                repair_hint = central_index[cand].name
                break
        detail = (
            f"Broken link target (repairable via Central `{repair_hint}`)"
            if repair_hint
            else "Broken link target missing or lacks regular SKILL.md"
        )
        return {
            "instance_key": f"{agent_id}::{entry.name}",
            "agent_id": agent_id,
            "agent_label": profile["display_name"],
            "source_kind": source_kind,
            "is_project": bool(profile.get("is_project", False)),
            "slug": entry.name,
            "name": entry.name,
            "normalized_name": normalize_identity(entry.name),
            "path": redact_path(str(entry_path), home, redact),
            "raw_path": str(entry_path),
            "root_path": redact_path(str(root_path), home, redact),
            "physical_key": None,
            "link_type": "broken_symlink",
            "symlink_target": redact_path(symlink_target, home, redact) if symlink_target else None,
            "central_backed": False,
            "repairable_central_slug": repair_hint,
            "visibility": "automatic",
            "visibility_source": "broken",
            "shadowed_by": None,
            "disk_bytes": 0,
            "file_count": 0,
            "disk_truncated": False,
            "top_files": [],
            "catalog_tokens": None,
            "effective_catalog_tokens": 0,
            "estimated_catalog_bytes": 0,
            "description_chars": 0,
            "body_tokens": None,
            "body_lines": 0,
            "skill_md_sha256": None,
            "usage_coverage": "unavailable",
            "issues": ["broken_or_leftover"],
            "issue_details": [detail],
        }

    resolved_dir = Path(os.path.realpath(entry_path))
    physical_key = os.path.normcase(str(resolved_dir))
    central_norm = os.path.normcase(str(central_root.resolve())) if central_root.exists() else None
    central_backed = bool(central_norm and physical_key.startswith(central_norm + os.sep))

    if is_link:
        link_type = "symlink"
    elif root_is_alias:
        link_type = "alias"
    else:
        link_type = "copy"

    disk = dir_disk_stats(resolved_dir) if resolved_dir.is_dir() else {
        "total_bytes": 0,
        "file_count": 0,
        "truncated": False,
        "top_files": [],
    }

    skill_md = resolved_dir / "SKILL.md"
    issues: list[str] = []
    issue_details: list[str] = []
    name = entry.name
    catalog_tokens: int | None = None
    effective_catalog_tokens = 0
    estimated_catalog_bytes = 0
    body_tokens: int | None = None
    description_chars = 0
    body_lines = 0
    skill_md_sha256: str | None = None
    visibility = "automatic"
    visibility_source = "default"

    if not skill_md.is_file():
        issues.append("broken_or_leftover")
        issue_details.append("Missing SKILL.md in skill directory")
    else:
        try:
            raw_bytes = skill_md.read_bytes()
            if len(raw_bytes) > MAX_SKILL_MD_BYTES:
                issues.append("heavy_body")
                issue_details.append(f"SKILL.md exceeds {MAX_SKILL_MD_BYTES} bytes read safety cap")
            else:
                skill_md_sha256 = hashlib.sha256(raw_bytes).hexdigest()
                text = raw_bytes.decode("utf-8", errors="replace")
                fm, body = extract_frontmatter_and_body(text)
                if fm is None:
                    issues.append("broken_or_leftover")
                    issue_details.append("SKILL.md missing YAML frontmatter block")
                    body_tokens = estimate_static_tokens(text)
                    body_lines = len(text.splitlines())
                else:
                    fields = parse_simple_yaml_fields(fm)
                    parsed_name = fields.get("name", "").strip()
                    description = fields.get("description", "").strip()
                    when_to_use = fields.get("when_to_use", "").strip()
                    if not parsed_name:
                        issues.append("broken_or_leftover")
                        issue_details.append("SKILL.md frontmatter missing required `name` field")
                    else:
                        name = parsed_name

                    visibility, visibility_source = resolve_visibility(
                        agent_id=agent_id,
                        slug=entry.name,
                        skill_name=name,
                        physical_key=physical_key,
                        resolved_dir=resolved_dir,
                        fields=fields,
                        frontmatter_raw=fm,
                        host_overrides=host_overrides,
                    )

                    effective_desc = description
                    if agent_id == "claude-code" and when_to_use:
                        effective_desc = f"{description} {when_to_use}".strip()

                    full_catalog_text = f"{parsed_name} {effective_desc}".strip()
                    catalog_tokens = estimate_static_tokens(full_catalog_text)
                    description_chars = len(effective_desc)
                    body_tokens = estimate_static_tokens(body)
                    body_lines = len(body.splitlines())

                    if visibility == "automatic":
                        effective_catalog_tokens = catalog_tokens
                        line_sample = f"- {parsed_name}: {effective_desc}\n"
                        estimated_catalog_bytes = len(line_sample.encode("utf-8"))
                        if catalog_tokens > HEAVY_CATALOG_TOKENS or description_chars > HEAVY_CATALOG_CHARS:
                            issues.append("heavy_catalog")
                            issue_details.append(
                                f"Always-on frontmatter estimate ~{catalog_tokens} tokens ({description_chars} description chars)"
                            )
                    elif visibility == "name_only":
                        effective_catalog_tokens = estimate_static_tokens(parsed_name)
                        estimated_catalog_bytes = len(f"- {parsed_name}\n".encode("utf-8"))
                    else:
                        effective_catalog_tokens = 0
                        estimated_catalog_bytes = 0

                if body_lines > HEAVY_BODY_LINES or (body_tokens is not None and body_tokens > HEAVY_BODY_TOKENS):
                    issues.append("heavy_body")
                    issue_details.append(
                        f"SKILL.md is {body_lines} lines (~{body_tokens or 0} on-demand tokens)"
                    )
        except OSError as exc:
            issues.append("broken_or_leftover")
            issue_details.append(f"Unreadable SKILL.md: {exc}")

    if disk["total_bytes"] > HEAVY_DISK_BYTES:
        issues.append("heavy_disk")
        mb = disk["total_bytes"] / (1024 * 1024)
        issue_details.append(f"Skill directory occupies {mb:.2f} MiB (> 1.00 MiB)")

    return {
        "instance_key": f"{agent_id}::{entry.name}::{redact_path(str(root_path), home, redact)}",
        "agent_id": agent_id,
        "agent_label": profile["display_name"],
        "source_kind": source_kind,
        "is_project": bool(profile.get("is_project", False)),
        "slug": entry.name,
        "name": name,
        "normalized_name": normalize_identity(name),
        "path": redact_path(str(entry_path), home, redact),
        "raw_path": str(entry_path),
        "root_path": redact_path(str(root_path), home, redact),
        "physical_key": physical_key,
        "link_type": link_type,
        "symlink_target": redact_path(symlink_target, home, redact) if symlink_target else None,
        "central_backed": central_backed,
        "repairable_central_slug": None,
        "visibility": visibility,
        "visibility_source": visibility_source,
        "shadowed_by": None,
        "disk_bytes": disk["total_bytes"],
        "file_count": disk["file_count"],
        "disk_truncated": disk["truncated"],
        "top_files": disk["top_files"],
        "catalog_tokens": catalog_tokens,
        "effective_catalog_tokens": effective_catalog_tokens,
        "estimated_catalog_bytes": estimated_catalog_bytes,
        "description_chars": description_chars,
        "body_tokens": body_tokens,
        "body_lines": body_lines,
        "skill_md_sha256": skill_md_sha256,
        "usage_coverage": "unavailable",
        "issues": issues,
        "issue_details": issue_details,
    }


def apply_agent_collisions(agent_items: list[dict[str, Any]], collision_mode: str) -> None:
    """Resolve same-agent name collisions according to `first_wins` / `last_wins` / `keep_all`."""
    if collision_mode == "keep_all":
        return
    groups: dict[str, list[dict[str, Any]]] = {}
    for item in agent_items:
        if item["link_type"] == "broken_symlink":
            continue
        groups.setdefault(normalize_identity(item["slug"]), []).append(item)

    for group in groups.values():
        if len(group) <= 1:
            continue
        winner = group[0] if collision_mode == "first_wins" else group[-1]
        for peer in group:
            if peer is winner:
                if "duplicate_or_shadow" not in winner["issues"]:
                    winner["issues"].append("duplicate_or_shadow")
                winner["issue_details"].append(
                    f"Shadows `{peer['slug']}` in lower-priority root under `{winner['agent_id']}`"
                )
                continue
            peer["shadowed_by"] = winner["path"]
            peer["effective_catalog_tokens"] = 0
            peer["estimated_catalog_bytes"] = 0
            if "heavy_catalog" in peer["issues"]:
                peer["issues"].remove("heavy_catalog")
            if "duplicate_or_shadow" not in peer["issues"]:
                peer["issues"].append("duplicate_or_shadow")
            peer["issue_details"].append(f"Shadowed by `{winner['path']}` ({collision_mode})")


def detect_cross_agent_duplicates(skills: list[dict[str, Any]]) -> None:
    """Flag independent physical copies (excluding aliases & symlinks sharing one target)."""
    by_norm: dict[str, list[dict[str, Any]]] = {}
    for item in skills:
        if item["is_project"] or item["link_type"] in ("broken_symlink", "alias"):
            continue
        by_norm.setdefault(item["normalized_name"], []).append(item)

    for group in by_norm.values():
        physical_keys = {item["physical_key"] for item in group if item["physical_key"]}
        if len(physical_keys) > 1:
            for item in group:
                if "duplicate_or_shadow" not in item["issues"]:
                    item["issues"].append("duplicate_or_shadow")
                msg = f"Duplicate physical copies across {len(physical_keys)} locations for `{item['name']}`"
                if msg not in item["issue_details"]:
                    item["issue_details"].append(msg)


def audit_environment(
    home: Path,
    extra_roots: list[tuple[str, Path]],
    projects: list[Path],
    check_mcp: bool,
    redact: bool,
    source_filter: str = "all",
) -> dict[str, Any]:
    warnings: list[str] = []
    central_root = home / ".skillsmanage" / "skills"
    central_index = index_central_skills(central_root)
    host_overrides = load_host_overrides(home, warnings)

    profiles = default_agent_profiles(home)
    for agent_id, root_path in extra_roots:
        profiles.append(
            {
                "agent_id": agent_id,
                "display_name": f"Custom ({agent_id})",
                "collision": "first_wins",
                "catalog_byte_limit": None,
                "roots": [("user", root_path)],
            }
        )
    for proj in projects:
        profiles.extend(project_agent_profiles(proj.resolve()))

    skills: list[dict[str, Any]] = []
    agent_summaries: list[dict[str, Any]] = []
    scanned_roots_count = 0

    for profile in profiles:
        agent_id = profile["agent_id"]
        seen_physical_in_agent: set[str] = set()
        agent_items: list[dict[str, Any]] = []
        active_root_paths: list[str] = []

        for source_kind, root_path in profile["roots"]:
            if source_filter != "all" and source_kind != source_filter:
                continue
            scanned_roots_count += 1
            if not root_path.exists() or not root_path.is_dir():
                continue
            active_root_paths.append(redact_path(str(root_path), home, redact))
            root_is_alias = is_link_path(root_path)
            try:
                with os.scandir(root_path) as it:
                    entries = sorted(it, key=lambda e: e.name.lower())
                    for entry in entries:
                        if entry.name.startswith("."):
                            continue
                        entry_p = Path(entry.path)
                        if not (entry.is_dir(follow_symlinks=False) or is_link_path(entry_p)):
                            continue
                        item = inspect_skill_entry(
                            entry=entry,
                            profile=profile,
                            source_kind=source_kind,
                            root_path=root_path,
                            root_is_alias=root_is_alias,
                            central_root=central_root,
                            central_index=central_index,
                            host_overrides=host_overrides,
                            home=home,
                            redact=redact,
                        )
                        pkey = item["physical_key"]
                        if pkey and pkey in seen_physical_in_agent:
                            continue
                        if pkey:
                            seen_physical_in_agent.add(pkey)
                        agent_items.append(item)
            except OSError as exc:
                warnings.append(f"failed to scan {redact_path(str(root_path), home, redact)}: {exc}")

        if not active_root_paths and not agent_items:
            continue

        apply_agent_collisions(agent_items, profile["collision"])
        skills.extend(agent_items)

        auto_count = sum(
            1
            for x in agent_items
            if x["visibility"] == "automatic" and x["shadowed_by"] is None and x["link_type"] != "broken_symlink"
        )
        name_only_count = sum(
            1
            for x in agent_items
            if x["visibility"] == "name_only" and x["shadowed_by"] is None and x["link_type"] != "broken_symlink"
        )
        manual_or_other = sum(
            1
            for x in agent_items
            if x["visibility"] in ("manual_only", "conditional")
            and x["shadowed_by"] is None
            and x["link_type"] != "broken_symlink"
        )
        disabled_count = sum(
            1
            for x in agent_items
            if x["visibility"] == "disabled_by_host" and x["shadowed_by"] is None and x["link_type"] != "broken_symlink"
        )
        cat_tokens = sum(x["effective_catalog_tokens"] for x in agent_items)
        cat_bytes = sum(x["estimated_catalog_bytes"] for x in agent_items)
        body_sum = sum(x["body_tokens"] or 0 for x in agent_items)
        logical_bytes = sum(x["disk_bytes"] for x in agent_items)

        byte_limit = profile.get("catalog_byte_limit")
        truncation_risk = bool(byte_limit and cat_bytes > byte_limit)
        if cat_tokens >= DANGER_AGENT_CATALOG_TOKENS or auto_count >= DANGER_AGENT_AUTO_SKILLS or truncation_risk:
            budget_tier = "danger"
        elif cat_tokens > HEAVY_AGENT_CATALOG_TOKENS or auto_count > HEAVY_AGENT_AUTO_SKILLS:
            budget_tier = "warning"
        else:
            budget_tier = "ok"

        agent_summaries.append(
            {
                "agent_id": agent_id,
                "display_name": profile["display_name"],
                "paths": active_root_paths,
                "skill_count": len(agent_items),
                "automatic_count": auto_count,
                "name_only_count": name_only_count,
                "manual_or_conditional_count": manual_or_other,
                "disabled_count": disabled_count,
                "catalog_tokens_estimate": cat_tokens,
                "estimated_catalog_bytes": cat_bytes,
                "host_catalog_byte_limit": byte_limit,
                "host_truncation_risk": truncation_risk,
                "budget_tier": budget_tier,
                "body_tokens_sum_estimate": body_sum,
                "logical_disk_bytes": logical_bytes,
                "heavy_catalog_budget": budget_tier in ("warning", "danger"),
                "usage_coverage": "unavailable",
            }
        )

    detect_cross_agent_duplicates(skills)

    # Physical disk deduplication across all agents
    unique_physical_bytes: dict[str, int] = {}
    for item in skills:
        pkey = item["physical_key"]
        if pkey and pkey not in unique_physical_bytes:
            unique_physical_bytes[pkey] = item["disk_bytes"]
    total_physical_disk_bytes = sum(unique_physical_bytes.values())

    # Global instruction files
    instructions: list[dict[str, Any]] = []
    for spec in default_instruction_files(home):
        path: Path = spec["path"]
        if not path.is_file():
            continue
        try:
            raw = path.read_bytes()
            text = raw[:MAX_SKILL_MD_BYTES].decode("utf-8", errors="replace")
            tokens = estimate_static_tokens(text)
            instructions.append(
                {
                    "agent_id": spec["agent_id"],
                    "label": spec["label"],
                    "path": redact_path(str(path), home, redact),
                    "bytes": len(raw),
                    "lines": len(text.splitlines()),
                    "static_tokens_estimate": tokens,
                    "heavy_instruction": tokens > HEAVY_INSTRUCTION_TOKENS,
                }
            )
        except OSError as exc:
            warnings.append(f"failed to read instruction {redact_path(str(path), home, redact)}: {exc}")

    issue_counts: dict[str, int] = {}
    for item in skills:
        for code in item["issues"]:
            issue_counts[code] = issue_counts.get(code, 0) + 1

    serializable_skills = []
    for item in skills:
        copied = dict(item)
        if redact:
            copied.pop("raw_path", None)
            if copied.get("physical_key"):
                copied["physical_key"] = redact_path(copied["physical_key"], home, True)
        serializable_skills.append(copied)

    max_agent_catalog = max(
        (s["catalog_tokens_estimate"] for s in agent_summaries),
        default=0,
    )

    return {
        "schema_version": SCHEMA_VERSION,
        "generated_at_utc": dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "token_methodology": "static_estimate_cjk_1_1_other_3_8_ceil",
        "token_disclaimer": (
            "Static file-size estimates only; only automatic/name-only non-shadowed skills count "
            "toward always-on catalog tokens, while body tokens load on demand. Not live billing tokens."
        ),
        "thresholds": {
            "heavy_catalog_tokens": HEAVY_CATALOG_TOKENS,
            "heavy_catalog_chars": HEAVY_CATALOG_CHARS,
            "heavy_agent_catalog_tokens": HEAVY_AGENT_CATALOG_TOKENS,
            "danger_agent_catalog_tokens": DANGER_AGENT_CATALOG_TOKENS,
            "host_catalog_byte_limit": HOST_CATALOG_BYTE_LIMIT,
            "heavy_body_lines": HEAVY_BODY_LINES,
            "heavy_body_tokens": HEAVY_BODY_TOKENS,
            "heavy_disk_bytes": HEAVY_DISK_BYTES,
            "heavy_instruction_tokens": HEAVY_INSTRUCTION_TOKENS,
        },
        "skillport_cli": probe_skillport_cli(),
        "warnings": warnings,
        "summary": {
            "scanned_roots": scanned_roots_count,
            "active_agents": len(agent_summaries),
            "total_skill_instances": len(serializable_skills),
            "unique_physical_skills": len(unique_physical_bytes),
            "total_physical_disk_bytes": total_physical_disk_bytes,
            "max_agent_catalog_tokens_estimate": max_agent_catalog,
            "skills_with_issues": sum(1 for item in serializable_skills if item["issues"]),
            "automatic_count": sum(a["automatic_count"] for a in agent_summaries),
            "name_only_count": sum(a["name_only_count"] for a in agent_summaries),
            "manual_or_conditional_count": sum(a["manual_or_conditional_count"] for a in agent_summaries),
            "disabled_count": sum(a["disabled_count"] for a in agent_summaries),
            "issue_counts": issue_counts,
        },
        "agents": sorted(agent_summaries, key=lambda x: (-x["catalog_tokens_estimate"], x["agent_id"])),
        "skills": sorted(
            serializable_skills,
            key=lambda x: (-x["effective_catalog_tokens"], -x["disk_bytes"], x["agent_id"], x["slug"]),
        ),
        "global_instructions": instructions,
        "mcp_probes": probe_mcp_lists() if check_mcp else [],
    }


def format_bytes(size: int) -> str:
    if size >= 1024 * 1024:
        return f"{size / (1024 * 1024):.2f} MiB"
    if size >= 1024:
        return f"{size / 1024:.1f} KiB"
    return f"{size} B"


def render_markdown(report: dict[str, Any]) -> str:
    s = report["summary"]
    lines = [
        "# Multi-Agent Skill Audit Report",
        "",
        f"- Generated (UTC): `{report['generated_at_utc']}`",
        f"- Physical Disk (deduplicated): **{format_bytes(s['total_physical_disk_bytes'])}** ({s['unique_physical_skills']} unique directories / {s['total_skill_instances']} installed instances)",
        f"- Highest Single-Agent Always-On Catalog Overhead: **~{s['max_agent_catalog_tokens_estimate']:,} tokens** (static estimate)",
        f"- Skills Flagged with Issues: **{s['skills_with_issues']}**",
        f"- Note: {report['token_disclaimer']}",
        "",
        "## Agent Summary (Merged Roots + Visibility-Aware Catalog Budget)",
        "",
        "| Agent | Auto / NameOnly / Manual / Disabled | Always-On Catalog (est.) | Catalog Bytes | Budget Tier | On-Demand Body Sum (est.) | Usage History |",
        "| --- | --- | ---: | ---: | --- | ---: | --- |",
    ]
    for ag in report["agents"]:
        risk = " (8KB truncation risk)" if ag["host_truncation_risk"] else ""
        lines.append(
            f"| {ag['display_name']} | {ag['automatic_count']} auto · {ag['name_only_count']} name-only · {ag['manual_or_conditional_count']} manual/cond · {ag['disabled_count']} disabled | ~{ag['catalog_tokens_estimate']:,} | {format_bytes(ag['estimated_catalog_bytes'])}{risk} | {ag['budget_tier']} | ~{ag['body_tokens_sum_estimate']:,} | {ag['usage_coverage']} |"
        )

    flagged = [item for item in report["skills"] if item["issues"]]
    lines.extend(["", "## Flagged Skills", ""])
    if not flagged:
        lines.append("No deterministic threshold issues found.")
    else:
        lines.append("| Agent | Skill | Visibility | Link | Effective Catalog | Body (est./lines) | Disk | Issues |")
        lines.append("| --- | --- | --- | --- | ---: | ---: | ---: | --- |")
        for item in flagged[:50]:
            cat = f"~{item['effective_catalog_tokens']:,}"
            body = f"~{item['body_tokens']:,} / {item['body_lines']}L" if item["body_tokens"] is not None else "n/a"
            lines.append(
                f"| {item['agent_id']} | `{item['slug']}` | {item['visibility']} | {item['link_type']} | {cat} | {body} | {format_bytes(item['disk_bytes'])} | {', '.join(item['issues'])} |"
            )
        if len(flagged) > 50:
            lines.append(f"\n... truncated {len(flagged) - 50} additional flagged entries (see full JSON snapshot).")

    if report["global_instructions"]:
        lines.extend(["", "## Global Instruction Files (Read-Only)", ""])
        lines.append("| Agent | Path | Size | Lines | Static Tokens (est.) |")
        lines.append("| --- | --- | ---: | ---: | ---: |")
        for inst in report["global_instructions"]:
            mark = " (heavy)" if inst["heavy_instruction"] else ""
            lines.append(
                f"| {inst['agent_id']} | `{inst['path']}` | {format_bytes(inst['bytes'])} | {inst['lines']} | ~{inst['static_tokens_estimate']:,}{mark} |"
            )

    if report["mcp_probes"]:
        lines.extend(["", "## MCP Probes (Read-Only)", ""])
        for probe in report["mcp_probes"]:
            if probe["status"] == "ok":
                lines.append(f"- `{probe['agent_id']}`: {probe['entry_count']} lines returned")
            else:
                lines.append(f"- `{probe['agent_id']}`: unavailable ({probe.get('reason', 'unknown')})")

    if report["warnings"]:
        lines.extend(["", "## Non-Fatal Warnings", ""])
        for warn in report["warnings"]:
            lines.append(f"- {warn}")

    return "\n".join(lines) + "\n"


def parse_extra_root(raw: str) -> tuple[str, Path]:
    if "=" not in raw:
        raise argparse.ArgumentTypeError("extra-root must follow `<agent-id>=<path>`")
    agent_id, path_str = raw.split("=", 1)
    agent_id = agent_id.strip()
    if not agent_id or not path_str.strip():
        raise argparse.ArgumentTypeError("extra-root requires non-empty agent-id and path")
    return agent_id, Path(path_str.strip()).expanduser()


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Read-only multi-agent skills disk and visibility-aware three-tier static token auditor."
    )
    parser.add_argument("--home", type=Path, default=Path.home(), help="Override home directory (for isolated tests).")
    parser.add_argument(
        "--extra-root",
        action="append",
        default=[],
        type=parse_extra_root,
        help="Additional skill root as `<agent-id>=<path>` (repeatable).",
    )
    parser.add_argument(
        "--project",
        action="append",
        default=[],
        type=Path,
        help="Optional project directory whose project-level skill folders should also be scanned.",
    )
    parser.add_argument(
        "--source",
        choices=("all", "user", "plugin"),
        default="all",
        help="Filter scanned skill roots by source kind.",
    )
    parser.add_argument(
        "--check-mcp",
        action="store_true",
        help="Run bounded read-only `mcp list` CLI probes when CLIs exist on PATH.",
    )
    parser.add_argument(
        "--format",
        choices=("markdown", "json"),
        default="markdown",
        help="Stdout output format.",
    )
    parser.add_argument(
        "--json-out",
        type=Path,
        help="Optional file path to write the full JSON audit snapshot.",
    )
    parser.add_argument(
        "--no-redact-home",
        action="store_true",
        help="Keep full absolute home paths instead of redacting home prefix to `~`.",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    home = args.home.expanduser().resolve()
    redact = not args.no_redact_home
    report = audit_environment(
        home=home,
        extra_roots=args.extra_root,
        projects=args.project,
        check_mcp=args.check_mcp,
        redact=redact,
        source_filter=args.source,
    )

    if args.json_out:
        args.json_out.parent.mkdir(parents=True, exist_ok=True)
        args.json_out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    if args.format == "json":
        print(json.dumps(report, ensure_ascii=False, indent=2))
    else:
        print(render_markdown(report), end="")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
