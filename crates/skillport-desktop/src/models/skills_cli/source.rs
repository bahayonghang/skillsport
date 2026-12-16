//! Only the Local target may reach these operations, including preferences.
use super::*;
use crate::core_state::CoreState;
use crate::models::central::library::check_target;
use crate::models::core_future::state_error;
use crate::views::skills_cli::{export, public_source, push_recent, recent_sources, RECENT_KEY};
use skillport_core::operations::{settings, skills_cli as op};
use skillport_core::{events::EventSink, AppState};

pub struct CoreSource(pub CoreState, pub Arc<dyn EventSink>);

impl Source for CoreSource {
    fn call(&self, job: String, request: Request) -> CoreFuture<Reply> {
        let core = self.0.clone();
        let events = self.1.clone();
        Box::pin(AppState::for_target("local", async move {
            let state = core.get().await.map_err(state_error)?;
            check_target(&state, "local").await?;
            execute(&state, events, job, request).await
        }))
    }
}

async fn recent(s: &AppState) -> IpcResult<Vec<String>> {
    check_target(s, "local").await?;
    let raw = settings::get_setting(s, RECENT_KEY.into()).await?;
    recent_sources(raw.as_deref())
        .ok_or_else(|| IpcError::new("settings.value_invalid", "Invalid recent sources", false))
}

async fn remember(s: &AppState, source: &str) -> IpcResult<()> {
    let mut list = recent(s).await?;
    push_recent(&mut list, source);
    check_target(s, "local").await?;
    settings::set_setting(s, RECENT_KEY.into(), serde_json::json!(list).to_string()).await
}

async fn execute(
    s: &AppState,
    events: Arc<dyn EventSink>,
    job: String,
    request: Request,
) -> IpcResult<Reply> {
    match request {
        Request::Load => {
            let mut snapshot = op::skills_cli_list_global(s).await?;
            for skill in &mut snapshot.skills {
                skill.source = skill.source.take().filter(|v| public_source(v));
                skill.source_url = skill.source_url.take().filter(|v| public_source(v));
            }
            let (targets, doctor, updates, recent) = tokio::join!(
                op::skills_cli_install_targets(s),
                op::skills_cli_doctor(s),
                op::skills_cli_update_inventory(s),
                recent(s)
            );
            Ok(Reply::Loaded(
                Arc::new(Inventory {
                    snapshot,
                    targets: targets?,
                    doctor,
                    recent: recent.ok(),
                }),
                updates,
            ))
        }
        Request::Preview(source) => op::skills_cli_preview_source(s, source)
            .await
            .map(Reply::Preview),
        Request::Document(name) => op::skills_cli_read_skill_md(s, name)
            .await
            .map(Reply::Document),
        Request::Reveal(name) => op::skills_cli_reveal_skill_folder(s, name)
            .await
            .map(|_| Reply::Revealed),
        Request::Export {
            path,
            inventory,
            selected,
        } => {
            let value = export(
                &inventory.snapshot.skills,
                &inventory.targets,
                selected.as_ref(),
            );
            let mut json = serde_json::to_string_pretty(&value).map_err(|_| task_error())?;
            json.push('\n');
            op::skills_cli_export_inventory(s, path, json).await?;
            Ok(Reply::Exported(selected.is_some()))
        }
        Request::Install(input) => {
            let result =
                op::skills_cli_add_global(s, job, input.source.clone(), input.skills, input.agents)
                    .await?;
            Ok(Reply::Installed(
                result,
                remember(s, &input.source).await.err(),
            ))
        }
        Request::Plan(names) => {
            let mut plans = vec![];
            for name in names {
                plans.push(op::skills_cli_preview_remove_global(s, name).await?);
            }
            Ok(Reply::Plans(plans))
        }
        Request::Remove(name, force) => {
            op::skills_cli_remove_global(s, job, name.clone(), force).await?;
            Ok(Reply::Changed(vec![name]))
        }
        Request::Placement(action, items, skipped) => {
            let outcome = if action == Mutation::Link {
                op::skills_cli_link_platform_batch(s, job, items).await?
            } else {
                op::skills_cli_unlink_platform_batch(s, job, items, action == Mutation::Force)
                    .await?
            };
            Ok(Reply::Placed(action, outcome, skipped))
        }
        Request::Check => op::skills_cli_check_updates(events, s, job)
            .await
            .map(Reply::Updated),
        Request::Verify(names) => op::skills_cli_verify_update_baseline(s, job, names)
            .await
            .map(Reply::Updated),
        Request::Apply(repository_key, selections) => {
            let request = SkillsCliApplyUpdateRequest {
                job_id: job,
                repository_key,
                selections,
            };
            let result = op::skills_cli_apply_updates(events, s, request).await?;
            Ok(Reply::Changed(result.applied_skill_names))
        }
        Request::Recover(id) => op::skills_cli_retry_update_recovery(s, job, id)
            .await
            .map(|_| Reply::Changed(vec![])),
        Request::Cancel => op::cancel_skills_cli_job(s, job)
            .await
            .map(|_| Reply::Cancelled),
    }
}
