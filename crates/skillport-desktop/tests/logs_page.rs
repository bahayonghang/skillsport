//! Isolated operation history -> runtime evidence -> operation history.
mod support;
use gpui::{TestAppContext, VisualTestContext};
use skillport_core::{db, paths, runtime, test_support};
use skillport_desktop::{core_state::CoreState, shell::route::Route};
use support::shell::{mount_shell_with, ShellOptions};
use support::ui::{click, modal_ids, press, redraw};

fn wait(cx: &mut VisualTestContext, id: &'static str) {
    for _ in 0..300 {
        redraw(cx);
        if cx.debug_bounds(id).is_some() {
            return;
        }
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(30));
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("missing {id}, modals {:?}", modal_ids(cx))
}

fn tap(cx: &mut VisualTestContext, id: &'static str) {
    wait(cx, id);
    let p = cx.debug_bounds(id).unwrap().center();
    click(cx, p.x, p.y);
}

fn assert_centered(cx: &mut VisualTestContext) {
    use gpui::px;
    use skillport_desktop::theme::tokens::size;
    wait(cx, "modal-surface");
    let frame = cx.debug_bounds("modal-surface").unwrap();
    let view = cx.update(|w, _| w.viewport_size());
    let left = frame.left();
    let right = view.width - frame.right();
    let top = frame.top() - size::TITLE_BAR;
    let bottom = view.height - frame.bottom();
    assert!(
        left >= px(15.) && (left - right).abs() <= px(1.),
        "{frame:?}"
    );
    assert!(
        top >= px(15.) && (top - bottom).abs() <= px(1.),
        "{frame:?}"
    );
    assert!(cx.debug_bounds("dialog-top-highlight").is_some());
    assert!(cx.debug_bounds("dialog-close").is_some());
}

#[gpui::test]
fn trace_from_a_filtered_virtual_row_and_return_by_exact_id(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    paths::set_app_data_dir_override(dir.path()).unwrap();
    let core = CoreState::pending();
    let (state,id)=cx.foreground_executor().block_test(runtime::spawn(async{
    let state=test_support::app_state(test_support::mem_pool().await);
    let mut id=String::new();
    for index in 0..102 {
        let entry=db::insert_operation_log(&state.db,serde_json::from_value(serde_json::json!({
          "level":"info","targetKind":"local","targetId":"private.invalid","category":"logs","action":"clear_operation_logs",
          "status":if index==0{"failed"}else{"succeeded"},"summary":"private.invalid",
          "detailsJson":"{\"phase\":\"apply\",\"retryable\":true,\"path\":\"private.invalid\"}"
        })).unwrap()).await.unwrap();
        if index==0{id=entry.id;}
    }
    use skillport_core::services::central_operation::{OperationManifest,ManagedPath,DeleteManifest,MANIFEST_VERSION};
    let root=paths::app_data_dir();
    test_support::seed_central_skill(&state.db,&root.join("demo"),"demo","demo").await;
    let operation="65e8ecdf-c398-4ed7-a4a1-87f193f0dd25";
    let manifest=OperationManifest::Delete(DeleteManifest{version:MANIFEST_VERSION,operation_id:operation.into(),paths:vec![ManagedPath{
      original:root.join("missing").to_string_lossy().into_owned(), backup:root.join("backup").to_string_lossy().into_owned(),
      marker:root.join("marker").to_string_lossy().into_owned(),expected_present:true,fingerprint:None,
    }]});
    std::fs::write(root.join("marker"),"blocked").unwrap();
    db::insert_fs_db_operation(&state.db,db::NewFsDbOperation{
        id:operation,batch_id:None,target_id:"local",target_kind:"local",operation_kind:"central_delete",skill_id:"demo",
        manifest_version:MANIFEST_VERSION,manifest_json:&serde_json::to_string(&manifest).unwrap(),old_fingerprint:None,new_fingerprint:None
    }).await.unwrap();
    (state,id)
 })).unwrap();
    assert!(core.install(state));
    let folder = dir.path().join("logs");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("skillport-2026-08-20.log"),format!("INFO legacy\nERROR skillport::ipc: problem event_source=backend source=ipc.failure operation_id={id}\n")).unwrap();
    let (_, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core),
            start: Route::OperationLogs,
            ..Default::default()
        },
    );
    wait(cx, "logs-row-0");
    assert!(cx.debug_bounds("logs-row-99").is_none());
    tap(cx, "logs-recovery");
    assert_centered(cx);
    tap(cx, "logs-preview");
    wait(cx, "logs-blocked");
    assert!(cx.debug_bounds("logs-reconcile").is_none());
    std::fs::remove_file(dir.path().join("marker")).unwrap();
    tap(cx, "logs-preview");
    wait(cx, "logs-reconcile");
    press(cx, "escape");
    tap(cx, "logs-recovery");
    tap(cx, "logs-preview");
    tap(cx, "logs-reconcile");
    wait(cx, "logs-recovered");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    assert!(cx.debug_bounds("logs-recovery").is_none());
    wait(cx, "logs-row-0");
    let h = cx.debug_bounds("logs-row-0").unwrap().size.height;
    tap(cx, "logs-density");
    cx.update(|_, cx| {
        use skillport_desktop::models::settings::{LogsDensity, SettingsModel};
        assert_eq!(
            SettingsModel::global(cx).read(cx).logs_density(),
            LogsDensity::Compact
        );
    });
    redraw(cx);
    assert!(cx.debug_bounds("logs-row-0").unwrap().size.height < h);
    tap(cx, "logs-more");
    wait(cx, "logs-all-loaded");
    tap(cx, "logs-filters");
    assert_centered(cx);
    let initial = cx.update(|w, _| w.viewport_size());
    cx.simulate_resize(gpui::size(gpui::px(760.), gpui::px(480.)));
    assert_centered(cx);
    let field = cx.debug_bounds("logs-id-draft").unwrap();
    let target = cx.debug_bounds("logs-target").unwrap();
    assert!((field.right() - target.right()).abs() <= gpui::px(1.));
    tap(cx, "logs-id-draft");
    cx.simulate_input("abc");
    let viewport = cx.debug_bounds("dialog-body").unwrap();
    let close = cx.debug_bounds("dialog-close").unwrap();
    cx.simulate_event(gpui::ScrollEvent {
        position: viewport.center(),
        delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), gpui::px(-800.))),
        ..Default::default()
    });
    redraw(cx);
    let submit = cx.debug_bounds("logs-filter-submit").unwrap();
    assert!(viewport.contains(&submit.center()));
    assert_eq!(cx.debug_bounds("dialog-close"), Some(close));
    tap(cx, "logs-filter-submit");
    wait(cx, "logs-invalid-filter");
    press(cx, "escape");
    cx.simulate_resize(initial);
    wait(cx, "logs-row-1");
    tap(cx, "logs-filters");
    tap(cx, "logs-id-draft");
    cx.simulate_input("abc");
    tap(cx, "logs-filter-submit");
    wait(cx, "logs-invalid-filter");
    press(cx, "escape");
    tap(cx, "logs-failed");
    tap(cx, "logs-row-0");
    wait(cx, "logs-copy-id");
    assert!(cx.debug_bounds("logs-safe-json").is_none());
    tap(cx, "logs-expand");
    wait(cx, "logs-safe-json");
    tap(cx, "logs-copy-id");
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        id
    );
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    press(cx, "enter");
    tap(cx, "logs-jump");
    tap(cx, "runtime-row-0");
    assert!(cx.debug_bounds("runtime-row-1").is_none());
    tap(cx, "logs-jump");
    tap(cx, "logs-row-0");
    assert!(cx.debug_bounds("logs-row-1").is_none());
    click(cx, gpui::px(24.), gpui::px(160.));
    assert!(modal_ids(cx).is_empty());
    tap(cx, "logs-clear");
    assert!(!modal_ids(cx).is_empty());
    press(cx, "escape");
    tap(cx, "logs-row-0");
    wait(cx, "logs-copy-id");
    press(cx, "escape");
    press(cx, "e");
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| None);
    redraw(cx);
    let path = dir.path().join("selected.json");
    press(cx, "e");
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    support::shell::settle(cx, |_| path.is_file());
    let data: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(data["total"], 1);
    assert_eq!(data["entries"][0]["id"], id);
    press(cx, "/");
    cx.simulate_input("no-matching-event");
    press(cx, "e");
    assert!(!cx.did_prompt_for_new_path());
    wait(cx, "logs-empty");
}
