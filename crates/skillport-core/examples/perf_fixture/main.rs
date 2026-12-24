//! Performance fixture generator (W0-07, spec §8).
//!
//! Builds a complete, isolated SkillPort app data directory with `--count`
//! Central skills generated from `--seed`:
//!
//! ```text
//! <out>/home/                       fake USERPROFILE / HOME (no agent dirs)
//! <out>/home/.skillsmanage/         app data dir (2.0: --data-dir)
//! <out>/home/.skillsmanage/db.sqlite      core migrations + seed + real scan
//! <out>/home/.skillsmanage/skills/<name>/SKILL.md (+ references/notes.md)
//! <out>/fixture.json                manifest (seed, count, content digest)
//! ```
//!
//! Two options add install records for the platform and project pages; without
//! them the output is the same as before they existed:
//!
//! ```text
//! --platform-installs <n>   link the first n skills into Claude Code
//!                           (<out>/home/.claude/skills)
//! --project-installs <n>    add one project with the first n skills installed
//!                           into the shared .agents/skills directory
//!                           (<out>/home/projects/perf-project)
//! ```
//!
//! The database is not written by hand: the generator opens it with
//! `db::open_database` (migrations and agent seeding exactly as the apps do)
//! and indexes the skill folders with the real scanner, so the rows are what
//! 1.x and 2.0 would produce themselves. Same seed and count give the same
//! file tree (`content_sha256` in the manifest); database timestamps are not
//! part of that promise.
//!
//! Safety: the process points `USERPROFILE` / `HOME` at `<out>/home` and
//! installs the app data override before anything resolves a path, so the
//! real `~/.skillsmanage` and real agent folders are never opened. `<out>`
//! must be empty or absent.
//!
//! ```sh
//! cargo run -p skillport-core --example perf_fixture --release -- --count 5000 --seed 20261209 --out D:/perf/fixture-5k
//! cargo run -p skillport-core --example perf_fixture --release -- --count 5000 --platform-installs 1000 --project-installs 1000 --out D:/perf/fixture-pages
//! ```

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sha2::{Digest, Sha256};

const SCHEMA: &str = "skillport.perf-fixture.v1";
const DEFAULT_SEED: u64 = 20_261_209;
/// `--platform-installs`: the platform and its skills folder under the home.
const PLATFORM_AGENT: &str = "claude-code";
const PLATFORM_DIR: &str = ".claude/skills";
/// `--project-installs`: a platform that uses a project's `.agents/skills`,
/// the location every project page shows first.
const PROJECT_AGENT: &str = "codex";

const VERBS: &[&str] = &[
    "analyze",
    "audit",
    "build",
    "bundle",
    "check",
    "clean",
    "compose",
    "convert",
    "debug",
    "deploy",
    "design",
    "diff",
    "draft",
    "explain",
    "extract",
    "format",
    "generate",
    "index",
    "lint",
    "map",
    "merge",
    "migrate",
    "monitor",
    "optimize",
    "parse",
    "plan",
    "profile",
    "publish",
    "refactor",
    "render",
    "review",
    "scan",
    "search",
    "summarize",
    "sync",
    "test",
    "trace",
    "translate",
    "validate",
    "write",
];
const NOUNS: &[&str] = &[
    "api",
    "archive",
    "branch",
    "budget",
    "cache",
    "changelog",
    "chart",
    "commit",
    "config",
    "contract",
    "dataset",
    "deck",
    "diagram",
    "docs",
    "email",
    "font",
    "graph",
    "image",
    "invoice",
    "issue",
    "journal",
    "kernel",
    "layout",
    "log",
    "manifest",
    "notebook",
    "paper",
    "pipeline",
    "prompt",
    "query",
    "release",
    "report",
    "schema",
    "screenshot",
    "script",
    "sheet",
    "spec",
    "table",
    "ticket",
    "workflow",
];
const EN_PHRASES: &[&str] = &[
    "Use when the task needs a careful, repeatable procedure.",
    "Reads the project files first and asks before changing anything.",
    "Produces a short report with the evidence for every claim.",
    "Works offline and keeps credentials out of logs.",
    "Prefers small, reviewable steps over one large rewrite.",
    "Explains each decision so a reviewer can follow it.",
    "Stops and reports when the input is ambiguous.",
    "Keeps the original formatting unless asked otherwise.",
];
const ZH_PHRASES: &[&str] = &[
    "在需要可重复流程的任务中使用。",
    "先阅读项目文件，修改前先确认。",
    "输出简短报告，每条结论都附证据。",
    "离线可用，日志中不出现凭据。",
    "优先小步、可审阅的修改。",
    "输入含糊时停止并说明原因。",
];
const BODY_PARAGRAPHS: &[&str] = &[
    "Start by listing the inputs and confirming that each one exists. Missing inputs are reported, never guessed.",
    "Run the cheapest check first. Only when it passes move on to the slower, more thorough checks.",
    "Keep a short log of every command and its result so the run can be reproduced later.",
    "When a step fails, capture the exact error text, the command and the working directory.",
    "Summarise the outcome in three parts: what changed, what was verified and what is still open.",
    "Large files are processed in chunks so memory stays bounded regardless of the input size.",
    "Never write outside the working directory unless the user named the destination explicitly.",
    "Prefer the project's own scripts over ad-hoc commands; they encode local conventions.",
];

/// SplitMix64: tiny, well-known, and stable across platforms and releases.
struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FixtureSkill {
    /// Folder name and frontmatter `name` (the scanner derives the id from it).
    name: String,
    description: String,
    skill_md: String,
    /// Extra reference file for a share of the skills, like real libraries.
    notes: Option<String>,
}

/// The dataset for `seed` / `count`. Pure: the same inputs give the same skills.
fn generate(seed: u64, count: usize) -> Vec<FixtureSkill> {
    let mut rng = SplitMix64(seed);
    (0..count)
        .map(|index| {
            let name = format!("{}-{}-{index:05}", rng.pick(VERBS), rng.pick(NOUNS));
            let chinese = rng.below(5) == 0;
            let phrases = if chinese { ZH_PHRASES } else { EN_PHRASES };
            let description = (0..1 + rng.below(3))
                .map(|_| rng.pick(phrases))
                .collect::<Vec<_>>()
                .join(if chinese { "" } else { " " });
            let paragraphs = (0..2 + rng.below(7))
                .map(|_| rng.pick(BODY_PARAGRAPHS))
                .collect::<Vec<_>>()
                .join("\n\n");
            let skill_md = format!(
                "---\nname: {name}\ndescription: \"{description}\"\n---\n\n# {name}\n\n{paragraphs}\n"
            );
            let notes = (rng.below(10) == 0).then(|| {
                format!("# Notes for {name}\n\n{}\n", rng.pick(BODY_PARAGRAPHS))
            });
            FixtureSkill {
                name,
                description,
                skill_md,
                notes,
            }
        })
        .collect()
}

/// Write the skill folders under `skills_dir` and return the content digest
/// (sha256 over sorted relative paths and bytes).
fn write_skills(skills_dir: &Path, skills: &[FixtureSkill]) -> std::io::Result<String> {
    let mut files = BTreeMap::new();
    for skill in skills {
        files.insert(format!("{}/SKILL.md", skill.name), skill.skill_md.as_str());
        if let Some(notes) = &skill.notes {
            files.insert(
                format!("{}/references/notes.md", skill.name),
                notes.as_str(),
            );
        }
    }
    let mut hasher = Sha256::new();
    for (relative, content) in &files {
        let path = skills_dir.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, content)?;
        hasher.update(relative.as_bytes());
        hasher.update([0]);
        hasher.update(content.as_bytes());
        hasher.update([0]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Link `skills` into `dir`, as a platform install with the symlink method does.
fn link_skills(dir: &Path, skills_dir: &Path, skills: &[FixtureSkill]) -> Result<(), String> {
    use skillport_core::services::installation::{create_symlink, symlink_target_path};
    fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    for skill in skills {
        let target = symlink_target_path(dir, &skills_dir.join(&skill.name));
        create_symlink(&target, &dir.join(&skill.name)).map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Add the project and install `skills` from Central; returns what a scan of
/// the project finds.
async fn install_project(
    pool: &skillport_core::db::DbPool,
    dir: &Path,
    skills: &[FixtureSkill],
) -> Result<usize, String> {
    use skillport_core::services::projects::{
        add_project_impl, install_skill_to_project_impl, rescan_project_impl,
    };
    fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let project = add_project_impl(pool, &dir.to_string_lossy())
        .await
        .map_err(|error| error.to_string())?;
    for skill in skills {
        install_skill_to_project_impl(pool, &project.id, &skill.name, PROJECT_AGENT, "symlink")
            .await
            .map_err(|error| error.to_string())?;
    }
    rescan_project_impl(pool, &project.id)
        .await
        .map_err(|error| error.to_string())
}

/// `<out>` must not hold anything yet: the generator never mixes with or
/// overwrites existing data.
fn ensure_empty_target(out: &Path) -> Result<(), String> {
    match fs::read_dir(out) {
        Ok(entries) => match entries.into_iter().next() {
            Some(_) => Err(format!(
                "refusing to write into non-empty directory {}",
                out.display()
            )),
            None => Ok(()),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("cannot read {}: {error}", out.display())),
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Args {
    count: usize,
    seed: u64,
    out: PathBuf,
    /// Skills linked into [`PLATFORM_AGENT`]; 0 leaves the platforms empty.
    platform_installs: usize,
    /// Skills installed into one project; 0 adds no project.
    project_installs: usize,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut count = None;
    let mut seed = DEFAULT_SEED;
    let mut out = None;
    let mut platform_installs = 0;
    let mut project_installs = 0;
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--count" => count = Some(value()?.parse().map_err(|_| "--count must be a number")?),
            "--seed" => seed = value()?.parse().map_err(|_| "--seed must be a number")?,
            "--out" => out = Some(PathBuf::from(value()?)),
            "--platform-installs" => {
                platform_installs = value()?
                    .parse()
                    .map_err(|_| "--platform-installs must be a number")?
            }
            "--project-installs" => {
                project_installs = value()?
                    .parse()
                    .map_err(|_| "--project-installs must be a number")?
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let count = count
        .filter(|count| *count > 0)
        .ok_or("--count <n> (> 0) is required")?;
    if platform_installs > count || project_installs > count {
        return Err("installs cannot exceed --count".into());
    }
    Ok(Args {
        count,
        seed,
        out: out.ok_or("--out <dir> is required")?,
        platform_installs,
        project_installs,
    })
}

fn run(args: Args) -> Result<serde_json::Value, String> {
    let out = std::path::absolute(&args.out).map_err(|error| error.to_string())?;
    ensure_empty_target(&out)?;
    let home = out.join("home");
    let data_dir = home.join(".skillsmanage");
    let skills_dir = data_dir.join("skills");

    // Isolation first: nothing below may resolve the real home or app data.
    std::env::set_var("USERPROFILE", &home);
    std::env::set_var("HOME", &home);
    std::env::remove_var("HOMEDRIVE");
    std::env::remove_var("HOMEPATH");
    skillport_core::paths::set_app_data_dir_override(&data_dir)
        .map_err(|error| format!("app data override: {error:?}"))?;

    let skills = generate(args.seed, args.count);
    let digest = write_skills(&skills_dir, &skills).map_err(|error| error.to_string())?;
    if args.platform_installs > 0 {
        let installs = &skills[..args.platform_installs];
        link_skills(&home.join(PLATFORM_DIR), &skills_dir, installs)?;
    }
    let project_dir = home.join("projects").join("perf-project");

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let (indexed, platform_rows, project_rows) = runtime.block_on(async {
        let pool = skillport_core::db::open_database(&skillport_core::paths::app_database_path())
            .await
            .map_err(|error| error.to_string())?;
        skillport_core::services::scanner::scan_all_skills_impl(&pool)
            .await
            .map_err(|error| error.to_string())?;
        let rows = skillport_core::services::central_skills::get_central_skills_impl(&pool)
            .await
            .map_err(|error| error.to_string())?;
        let platform = skillport_core::db::get_skills_by_agent(&pool, PLATFORM_AGENT)
            .await
            .map_err(|error| error.to_string())?;
        let mut project_rows = 0;
        if args.project_installs > 0 {
            let installs = &skills[..args.project_installs];
            project_rows = install_project(&pool, &project_dir, installs).await?;
        }
        pool.close().await;
        Ok::<_, String>((rows.len(), platform.len(), project_rows))
    })?;
    if indexed != args.count {
        return Err(format!(
            "scanner indexed {indexed} Central skills, expected {}",
            args.count
        ));
    }
    if (platform_rows, project_rows) != (args.platform_installs, args.project_installs) {
        return Err(format!(
            "indexed {platform_rows} platform and {project_rows} project installs, expected {} and {}",
            args.platform_installs, args.project_installs
        ));
    }

    let mut manifest = serde_json::json!({
        "schema": SCHEMA,
        "seed": args.seed,
        "count": args.count,
        "content_sha256": digest,
        "home": home,
        "data_dir": data_dir,
        "central_skills_dir": skills_dir,
        "central_rows": indexed,
        "generated_at": chrono::Utc::now().to_rfc3339(),
    });
    if args.platform_installs > 0 {
        manifest["platform"] =
            serde_json::json!({ "agent_id": PLATFORM_AGENT, "skills": platform_rows });
    }
    if args.project_installs > 0 {
        manifest["project"] = serde_json::json!({ "path": project_dir, "skills": project_rows });
    }
    let text = serde_json::to_string_pretty(&manifest).map_err(|error| error.to_string())?;
    fs::write(out.join("fixture.json"), text + "\n").map_err(|error| error.to_string())?;
    Ok(manifest)
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(error) => {
            eprintln!("perf_fixture: {error}");
            eprintln!("usage: perf_fixture --count <n> --out <empty dir> [--seed <u64>] [--platform-installs <n>] [--project-installs <n>]");
            return ExitCode::from(2);
        }
    };
    match run(args) {
        Ok(manifest) => {
            println!("{manifest:#}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("perf_fixture: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests;
