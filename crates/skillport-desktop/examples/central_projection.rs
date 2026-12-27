use skillport_desktop::views::central::{project, Row, View};
use std::{hint::black_box, time::Instant};

fn main() {
    let template = serde_json::json!({
        "id":"demo", "uid":"fixture", "name":"demo", "file_path":"/fixture", "is_central":true,
        "scanned_at":"2026-04-17T00:00:00Z", "created_at":"2026-04-17T00:00:00Z", "updated_at":"2026-04-17T00:00:00Z",
        "is_source_unknown":false, "linked_agents":[], "shared_root_agents":[],
        "repository":{"id":"repo", "name":"skills", "owner":"owner", "repo":"skills", "source_type":"github",
                       "pinned":false, "is_unknown":false, "created_at":"", "updated_at":""},
        "tags":[{"id":"a", "name":"Editor", "is_builtin":false, "created_at":"", "updated_at":""},
                {"id":"b", "name":"Tools", "is_builtin":false, "created_at":"", "updated_at":""}]
    });
    let rows: Vec<_> = (0..10000)
        .map(|i| {
            let mut value = template.clone();
            value["id"] = format!("skill-{i}").into();
            value["uid"] = format!("uid-{i}").into();
            value["name"] = format!("skill-{i:05}").into();
            value["repository"]["id"] = format!("repo{}", i % 40).into();
            value["repository"]["owner"] = format!("Team{}", i % 40).into();
            if i % 2 == 1 {
                value["tags"][0]["name"] = "其他".into();
                value["tags"][0]["id"] = "c".into();
            }
            if i % 3 == 0 {
                value["updated_at"] = "2025-01-05T12:35:19Z".into();
            }
            Row::new(serde_json::from_value(value).unwrap(), None, i % 7 == 0)
        })
        .collect();
    let now = 1776470400000; // 2026-04-18 UTC
    for run in 0..=10 {
        for (name, q) in [
            ("all", ""),
            ("text", "skill-017"),
            ("tag_repo", "tag:EDITOR repo:team1*/skills"),
            ("absolute", "updated:>=2026-01-01"),
            ("relative", "updated:2d"),
            ("miss", "no-such-skill"),
        ] {
            let mut view = View::parse("");
            view.q = q.to_string();
            let start = Instant::now();
            let result = black_box(project(black_box(&rows), &[], black_box(&view), now));
            let micros = start.elapsed().as_secs_f64() * 1e6;
            let expected: Vec<usize> = (0..10000)
                .filter(|&i| match name {
                    "all" => true,
                    "text" => (1700..1800).contains(&i),
                    "tag_repo" => i % 2 == 0 && (10..20).contains(&(i % 40)),
                    "absolute" | "relative" => i % 3 != 0,
                    _ => false,
                })
                .collect();
            assert_eq!(result.matches.len(), expected.len(), "{name}");
            assert_eq!(result.matches, expected);
            assert_eq!(result.counts.smart, [10000, 0, 0, 1429]);
            assert!(result.invalid.is_empty());
            assert_eq!(result.counts.tags.len(), 3);
            assert_eq!(result.counts.tags["a"], 5000);
            assert_eq!(result.counts.tags["b"], 10000);
            assert_eq!(result.counts.tags["c"], 5000);
            assert_eq!(result.counts.repositories.len(), 41);
            assert_eq!(result.counts.repositories["all"], 10000);
            for i in 0..40 {
                assert_eq!(result.counts.repositories[&format!("repo{i}")], 250);
            }
            println!("{run},{name},{micros:.3},{}", result.matches.len());
        }
    }
}
