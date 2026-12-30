mod overlay;

use super::*;
use crate::theme::tokens::Tokens;
use gpui::{point, px, size, ContentMask, HeadlessAtlas, NoopTextSystem, Quad};
use std::time::{Duration, Instant};

fn source() -> Source {
    let atlas = Atlas::new(Arc::new(HeadlessAtlas::default()));
    Source::new(WindowId::from(1), atlas, Arc::new(NoopTextSystem))
}

fn area() -> Bounds<Pixels> {
    Bounds::new(point(px(0.), px(40.)), size(px(300.), px(90.)))
}

fn rect(bounds: Bounds<Pixels>, color: Hsla) -> Quad {
    Quad {
        bounds: bounds.scale(1.),
        content_mask: ContentMask {
            bounds: area().scale(1.),
        },
        background: color.into(),
        ..Default::default()
    }
}

fn edge(generation: u32, index: usize) -> Quad {
    let tag = marker(generation, index);
    Quad {
        border_color: tag,
        ..rect(area(), tag.opacity(f32::EPSILON))
    }
}

fn stacked(generation: u32) -> Scene {
    let mut scene = Scene::default();
    let tokens = Tokens::light();
    // The foreground, two plugins and the overlay image deliberately cover
    // the entire source. Bracket boundaries, not color, determine admission.
    let foreign = rect(area(), tokens.danger.into());
    scene.insert_primitive(foreign);
    scene.insert_primitive(edge(generation, 0));
    scene.insert_primitive(rect(area(), tokens.ink.into()));
    scene.insert_primitive(edge(generation, 1));
    scene.insert_primitive(foreign);
    scene.insert_primitive(edge(generation, 2));
    let mut parent = area();
    parent.size.width /= 2.;
    scene.insert_primitive(rect(parent, tokens.window_bg.into()));
    scene.insert_primitive(edge(generation, 3));
    scene.insert_primitive(foreign);
    scene.finish();
    scene
}

#[test]
fn no_sampling_without_current_clean_presentation() {
    let source = source();
    let retained = stacked(1);
    source.presented(&retained, true, 1.);
    assert_eq!(source.counts(), (0, 0, 0));
    // Requesting exclusion is not proof that a clean frame was presented.
    let mut old = source.request(2, 2, area(), 1.);
    assert_eq!(source.counts(), (0, 1, 0));
    source.presented(&retained, true, 1.);
    assert!(matches!(
        old.try_recv(),
        Ok(Some(Err(GlassFailure::UncleanSource)))
    ));
    // Even a matching count must not admit an earlier generation or scale.
    for (generation, visible, scale) in [(2, true, 1.), (1, false, 1.), (1, true, 1.5)] {
        let mut receive = source.request(generation, 2, area(), 1.);
        source.bracket.set(4);
        source.presented(&retained, visible, scale);
        assert!(matches!(receive.try_recv(), Ok(Some(Err(_)))));
        assert_eq!(source.counts(), (0, 0, 0));
    }
    let mut canceled = source.request(1, 2, area(), 1.);
    source.bracket.set(4);
    source.revoke();
    source.presented(&retained, true, 1.);
    assert!(canceled.try_recv().is_err());
    assert_eq!(source.counts(), (0, 0, 0));
}

#[test]
fn revoked_upload_cannot_report_ready_or_leak_texture() {
    use gpui::{AtlasKey, PlatformAtlas, RenderImageParams};
    let source = source();
    let stats = Rc::new(Cell::new(GlassStats::default()));
    source.stats.replace(Rc::downgrade(&stats));
    let mut receive = source.request(4, 2, area(), 1.);
    source.bracket.set(4);
    source.presented(&stacked(4), true, 1.);
    let image = receive
        .try_recv()
        .unwrap()
        .unwrap()
        .unwrap()
        .render(
            Tokens::light().window_bg,
            Instant::now() + Duration::from_secs(2),
        )
        .unwrap();
    let id = image.id;
    let key = AtlasKey::from(RenderImageParams {
        image_id: id,
        frame_index: 0,
    });
    source
        .atlas
        .get_or_insert_with(key, &mut || {
            Ok(Some((image.size(0), image.as_bytes(0).unwrap().into())))
        })
        .unwrap()
        .unwrap();
    source.submitted(Instant::now(), Some(id));
    assert_eq!(source.counts(), (1, 0, 1));
    source.revoke();
    source.finish_submission();
    assert_eq!((stats.get().rebuilds, stats.get().ready), (0, None));
    // 窗口销毁后再没有 UI 帧替它回收最后一次已提交的纹理。
    assert_eq!(source.counts(), (1, 0, 0));
}

#[test]
fn timed_out_or_black_frame_never_becomes_a_background() {
    let source = source();
    for reason in [GlassFailure::BlackFrame, GlassFailure::TimedOut] {
        let mut receive = source.request(7, 1, area(), 1.);
        source.bracket.set(2);
        let mut scene = Scene::default();
        scene.insert_primitive(edge(7, 0));
        scene.insert_primitive(rect(area(), crate::theme::tokens::Tint::solid(0).into()));
        scene.insert_primitive(edge(7, 1));
        scene.finish();
        source.presented(&scene, true, 1.);
        let frame = receive.try_recv().unwrap().unwrap().unwrap();
        let deadline = match reason {
            GlassFailure::TimedOut => Instant::now(),
            _ => Instant::now() + Duration::from_secs(2),
        };
        assert_eq!(
            frame.render(Tokens::dark().window_bg, deadline).err(),
            Some(reason)
        );
    }
    assert_eq!(source.counts(), (2, 0, 0));
}

#[test]
fn only_workspace_and_parent_contribute_to_one_blurred_edge() {
    let source = source();
    let mut receive = source.request(55, 2, area(), 1.);
    source.bracket.set(4);
    source.presented(&stacked(55), true, 1.);
    let frame = receive.try_recv().unwrap().unwrap().unwrap();
    assert_eq!(source.counts(), (1, 0, 0));
    let image = frame
        .render(
            Tokens::light().window_bg,
            Instant::now() + Duration::from_secs(2),
        )
        .unwrap();
    let bytes = image.as_bytes(0).unwrap();
    assert!(bytes
        .as_chunks::<4>()
        .0
        .iter()
        .all(|p| p[0] == p[1] && p[1] == p[2] && p[3] == 255));
    let row = &bytes[..400];
    assert!(
        row[0] > 225 && row[396] == crate::theme::tokens::LIGHT_GLASS_FLOOR,
        "distinct parent and clamped workspace: left={}, right={}",
        row[0],
        row[396]
    );
    let transition = row
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| ((crate::theme::tokens::LIGHT_GLASS_FLOOR + 4)..=236).contains(&p[0]))
        .count();
    // Only the upper slice (212..236) of the Gaussian step survives the 0xD0
    // Light floor clamp, so a single 12 lp blur spans a narrow edge (sharp: 0).
    assert!(
        (2..=5).contains(&transition),
        "one 12 lp blur, not sharp, flat, or twice blurred: {transition}"
    );
    assert_eq!(source.counts(), (1, 0, 0));
}

#[test]
fn polarity_clamp_constants_and_vibrancy_match_2_10_contract() {
    use crate::theme::tokens::{DARK_GLASS_CEILING, LIGHT_GLASS_FLOOR};
    assert_eq!(LIGHT_GLASS_FLOOR, 0xD0);
    assert_eq!(DARK_GLASS_CEILING, 0x68);
    assert!((raster::GLASS_VIBRANCY - 1.30).abs() < f32::EPSILON);
}

#[test]
fn polarity_clamp_enforces_light_floor_and_dark_ceiling() {
    use crate::theme::tokens::{DARK_GLASS_CEILING, LIGHT_GLASS_FLOOR};
    let source = source();
    for (is_dark, left_hex, right_hex, base) in [
        (false, 0x000000, 0xF3F3F3, Tokens::light().window_bg),
        (true, 0xFFFFFF, 0x101010, Tokens::dark().window_bg),
    ] {
        let mut receive = source.request(60 + u32::from(is_dark), 1, area(), 1.);
        source.bracket.set(2);
        let mut scene = Scene::default();
        scene.insert_primitive(edge(60 + u32::from(is_dark), 0));
        let mut left = area();
        left.size.width /= 2.;
        let mut right = area();
        right.origin.x += left.size.width;
        right.size.width /= 2.;
        scene.insert_primitive(rect(
            left,
            crate::theme::tokens::Tint::solid(left_hex).into(),
        ));
        scene.insert_primitive(rect(
            right,
            crate::theme::tokens::Tint::solid(right_hex).into(),
        ));
        scene.insert_primitive(edge(60 + u32::from(is_dark), 1));
        scene.finish();
        source.presented(&scene, true, 1.);
        let image = receive
            .try_recv()
            .unwrap()
            .unwrap()
            .unwrap()
            .render(base, Instant::now() + Duration::from_secs(2))
            .unwrap();
        let bytes = image.as_bytes(0).unwrap();
        for p in bytes.as_chunks::<4>().0 {
            if is_dark {
                assert!(
                    p[0] <= DARK_GLASS_CEILING
                        && p[1] <= DARK_GLASS_CEILING
                        && p[2] <= DARK_GLASS_CEILING,
                    "dark pixel exceeded ceiling {DARK_GLASS_CEILING}: {p:?}"
                );
            } else {
                assert!(
                    p[0] >= LIGHT_GLASS_FLOOR
                        && p[1] >= LIGHT_GLASS_FLOOR
                        && p[2] >= LIGHT_GLASS_FLOOR,
                    "light pixel fell below floor {LIGHT_GLASS_FLOOR}: {p:?}"
                );
            }
        }
    }
}

#[test]
fn transparent_regions_preserve_mica_alpha_and_vibrancy() {
    use crate::theme::tokens::{Tint, DARK_GLASS_BASE_ALPHA, LIGHT_GLASS_BASE_ALPHA};
    let source = source();
    for (gen, base, chip_hex, expected_alpha) in [
        (
            71,
            Tokens::light().window_bg,
            Tokens::dark().accent.rgb_hex(),
            LIGHT_GLASS_BASE_ALPHA,
        ),
        (
            72,
            Tokens::dark().window_bg,
            Tokens::light().accent.rgb_hex(),
            DARK_GLASS_BASE_ALPHA,
        ),
    ] {
        let mut receive = source.request(gen, 1, area(), 1.);
        source.bracket.set(2);
        let mut scene = Scene::default();
        scene.insert_primitive(edge(gen, 0));
        let mut chip = area();
        chip.size.width = px(48.);
        scene.insert_primitive(rect(chip, Tint::rgba(chip_hex, 0.50).into()));
        scene.insert_primitive(edge(gen, 1));
        scene.finish();
        source.presented(&scene, true, 1.);
        let image = receive
            .try_recv()
            .unwrap()
            .unwrap()
            .unwrap()
            .render(base, Instant::now() + Duration::from_secs(2))
            .unwrap();
        let bytes = image.as_bytes(0).unwrap();
        let far_right = &bytes[396..400];
        let want = (expected_alpha * 255.0).round() as i32;
        assert!(
            (i32::from(far_right[3]) - want).abs() <= 2 && far_right[3] < 255,
            "transparent region should preserve Mica alpha ~{want}, got {far_right:?}"
        );
        let tinted = &bytes[..4];
        assert!(
            tinted[1] > tinted[2] && tinted[1] > tinted[0],
            "emerald tint should retain green dominance (BGRA): {tinted:?}"
        );
    }
}
