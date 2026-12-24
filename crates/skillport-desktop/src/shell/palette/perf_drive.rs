//! `--perf-report <path> --perf-search`: the scripted search run (W1-08).
//!
//! Once Central has loaded and its skills are indexed, open the command
//! palette (or, with `--perf-page`, focus the page's search field; see
//! `shell/app_shell/perf_run.rs`) and type a fixed query script one key at a time through the
//! window's real key dispatch (the same path as a keyboard), clearing the
//! field between queries. Every text change is one perf search sample
//! (input -> first frame showing its results). Then write the report and
//! quit. Nothing here runs without the flag.

use std::time::Duration;

use gpui::{AsyncWindowContext, Context, Keystroke, Modifiers, Window};

use crate::perf;
use crate::shell::AppShell;

/// Let the first frames and the skills index settle before typing.
pub(in crate::shell) const WARM_UP: Duration = Duration::from_secs(1);
/// Between two keys: a fast typist, slower than one search.
const KEY_GAP: Duration = Duration::from_millis(120);
/// After a query (and after clearing it), before the next one.
const SETTLE: Duration = Duration::from_millis(400);

/// Broad and narrow, ASCII and CJK, hits and no hits (fixture names are
/// `<verb>-<noun>-NNNNN`; see `skillport-core/examples/perf_fixture.rs`).
const QUERIES: &[&str] = &[
    "review",
    "deploy-api",
    "s",
    "report-0004",
    "证据",
    "zzz-none",
    "migrate-schema-00",
    "optimize",
];

fn key(ch: char) -> Keystroke {
    let text = ch.to_string();
    Keystroke {
        modifiers: Modifiers::default(),
        key: if ch == ' ' {
            "space".into()
        } else {
            text.to_lowercase()
        },
        key_char: Some(text),
    }
}

fn chord(source: &'static str) -> Keystroke {
    Keystroke::parse(source).expect("a valid perf keystroke")
}

/// Type the query script into the focused field.
pub(in crate::shell) async fn type_queries(cx: &mut AsyncWindowContext) {
    let executor = cx.background_executor().clone();
    let timer = move |duration| executor.timer(duration);
    for query in QUERIES {
        for ch in query.chars() {
            cx.update(|window, cx| window.dispatch_keystroke(key(ch), cx))
                .ok();
            timer(KEY_GAP).await;
        }
        timer(SETTLE).await;
        cx.update(|window, cx| {
            window.dispatch_keystroke(chord("ctrl-a"), cx);
            window.dispatch_keystroke(chord("backspace"), cx);
        })
        .ok();
        timer(SETTLE).await;
    }
}

pub fn start(skill_count: usize, window: &mut Window, cx: &mut Context<AppShell>) {
    eprintln!("skillport: --perf-search over {skill_count} skills");
    cx.spawn_in(window, async move |shell, cx| {
        cx.background_executor().timer(WARM_UP).await;
        let opened = shell
            .update_in(cx, |shell, window, cx| shell.open_palette(window, cx))
            .ok()
            .flatten();
        if opened.is_some() {
            type_queries(cx).await;
        } else {
            eprintln!("skillport: --perf-search could not open the palette");
        }
        cx.update(|_, cx| perf::finish_run(cx)).ok();
    })
    .detach();
}
