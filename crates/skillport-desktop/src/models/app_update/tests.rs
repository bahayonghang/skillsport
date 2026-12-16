use gpui::{AppContext as _, Entity, TestAppContext};
use std::sync::Mutex;
use std::time::Duration;

use super::*;
use crate::updater::Delivery;

struct Script(Mutex<Vec<Result<Option<Release>, UpdateError>>>);

impl UpdateSource for Script {
    fn check(&self) -> UpdateFuture<Option<Release>> {
        let next = self.0.lock().unwrap().remove(0);
        Box::pin(async move { next })
    }

    fn install(&self, _: Release, _: async_channel::Sender<Progress>) -> UpdateFuture<()> {
        panic!("manual release must never launch")
    }
}

struct WindowsUpdate(async_channel::Receiver<Result<(), UpdateError>>);

impl UpdateSource for WindowsUpdate {
    fn check(&self) -> UpdateFuture<Option<Release>> {
        Box::pin(async {
            Ok(Some(Release {
                version: "2.1.0".into(),
                notes: None,
                pub_date: None,
                delivery: Delivery::Windows(
                    serde_json::from_str(r#"{"url":"mock","signature":"mock"}"#).unwrap(),
                ),
            }))
        })
    }

    fn install(&self, _: Release, progress: async_channel::Sender<Progress>) -> UpdateFuture<()> {
        let results = self.0.clone();
        Box::pin(async move {
            progress
                .send(Progress {
                    downloaded: 20,
                    total: Some(40),
                })
                .await
                .unwrap();
            results.recv().await.unwrap()
        })
    }
}

#[gpui::test]
fn download_progress_is_exclusive_and_launch_failure_allows_retry(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (tx, rx) = async_channel::bounded(1);
    let model = cx.new(|_| AppUpdateModel::new(Arc::new(WindowsUpdate(rx))));
    for result in [Err(UpdateError::Launch), Ok(())] {
        model.update(cx, |model, cx| model.check(cx));
        assert!(matches!(settle(cx, &model), State::Available(_)));
        model.update(cx, |model, cx| {
            model.install(cx);
            model.check(cx);
            model.install(cx);
        });
        for _ in 0..500 {
            cx.run_until_parked();
            if cx.update(|cx| {
                matches!(
                    model.read(cx).state(),
                    State::Downloading(Progress {
                        downloaded: 20,
                        total: Some(40)
                    })
                )
            }) {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(
            settle(cx, &model),
            State::Downloading(Progress {
                downloaded: 20,
                total: Some(40)
            })
        );
        tx.try_send(result).unwrap();
        for _ in 0..500 {
            cx.run_until_parked();
            if cx.update(|cx| matches!(model.read(cx).state(), State::Failed(_) | State::HandedOff))
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(
            settle(cx, &model),
            result.err().map(State::Failed).unwrap_or(State::HandedOff)
        );
    }
}

fn settle(cx: &mut TestAppContext, model: &Entity<AppUpdateModel>) -> State {
    for _ in 0..500 {
        cx.run_until_parked();
        let state = cx.update(|cx| model.read(cx).state().clone());
        if state != State::Checking {
            return state;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("check did not finish")
}

#[gpui::test]
fn rechecking_hides_the_old_offer_and_recovers_from_network_failure(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let release = Release {
        version: "2.1.0".into(),
        notes: Some("Changes".into()),
        pub_date: None,
        delivery: Delivery::DownloadPage,
    };
    let source = Script(Mutex::new(vec![
        Ok(Some(release.clone())),
        Err(UpdateError::Network),
        Ok(None),
    ]));
    let model = cx.new(|_| AppUpdateModel::new(Arc::new(source)));
    model.update(cx, |model, cx| {
        model.check(cx);
        model.check(cx);
    });
    assert_eq!(settle(cx, &model), State::Available(release));
    model.update(cx, |model, cx| {
        model.check(cx);
        assert_eq!(model.state(), &State::Checking);
    });
    assert_eq!(settle(cx, &model), State::Failed(UpdateError::Network));
    model.update(cx, |model, cx| model.check(cx));
    assert_eq!(settle(cx, &model), State::Current);
}
