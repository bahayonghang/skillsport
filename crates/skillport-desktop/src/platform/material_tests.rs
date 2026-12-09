//! R1: every branch of the forced-opaque order, its priority, and the
//! Mica / Mica Alt choice on a capable host.

use super::{
    resolve_backdrop, resolve_material, Backdrop, BackdropPreference, HostOs, MaterialInputs,
    OpaqueReason, MICA_MIN_BUILD,
};
use gpui::WindowBackgroundAppearance;

fn capable(preference: BackdropPreference) -> MaterialInputs {
    MaterialInputs {
        os: HostOs::Windows { build: Some(26300) },
        high_contrast: false,
        transparency_effects: Some(true),
        preference,
    }
}

fn reason(inputs: MaterialInputs) -> Option<OpaqueReason> {
    resolve_material(inputs).opaque_reason
}

#[test]
fn capable_host_shows_the_chosen_mica_variant() {
    assert_eq!(
        resolve_backdrop(capable(BackdropPreference::Mica)),
        Backdrop::Mica
    );
    assert_eq!(
        resolve_backdrop(capable(BackdropPreference::MicaAlt)),
        Backdrop::MicaAlt
    );
    assert_eq!(reason(capable(BackdropPreference::Mica)), None);
    assert_eq!(reason(capable(BackdropPreference::MicaAlt)), None);
}

#[test]
fn first_capable_build_is_22621() {
    for (build, expected) in [
        (MICA_MIN_BUILD, Backdrop::Mica),
        (MICA_MIN_BUILD - 1, Backdrop::Opaque),
        (22000, Backdrop::Opaque),
        (19045, Backdrop::Opaque),
    ] {
        let inputs = MaterialInputs {
            os: HostOs::Windows { build: Some(build) },
            ..capable(BackdropPreference::Mica)
        };
        assert_eq!(resolve_backdrop(inputs), expected, "build {build}");
    }
}

#[test]
fn row_1_high_contrast_forces_opaque_for_every_preference() {
    for preference in [
        BackdropPreference::Mica,
        BackdropPreference::MicaAlt,
        BackdropPreference::Solid,
    ] {
        let inputs = MaterialInputs {
            high_contrast: true,
            ..capable(preference)
        };
        assert_eq!(resolve_backdrop(inputs), Backdrop::Opaque);
        assert_eq!(reason(inputs), Some(OpaqueReason::HighContrast));
    }
}

#[test]
fn row_2_in_app_solid_forces_opaque() {
    let inputs = capable(BackdropPreference::Solid);
    assert_eq!(resolve_backdrop(inputs), Backdrop::Opaque);
    assert_eq!(reason(inputs), Some(OpaqueReason::InAppSolid));
}

#[test]
fn row_3_system_transparency_off_forces_opaque_for_mica_and_mica_alt() {
    for preference in [BackdropPreference::Mica, BackdropPreference::MicaAlt] {
        let inputs = MaterialInputs {
            transparency_effects: Some(false),
            ..capable(preference)
        };
        assert_eq!(resolve_backdrop(inputs), Backdrop::Opaque);
        assert_eq!(reason(inputs), Some(OpaqueReason::TransparencyOff));
    }
    // An unanswered query does not force opaque.
    let unknown = MaterialInputs {
        transparency_effects: None,
        ..capable(BackdropPreference::Mica)
    };
    assert_eq!(resolve_backdrop(unknown), Backdrop::Mica);
}

#[test]
fn row_4_old_or_unknown_windows_build_forces_opaque() {
    for build in [Some(MICA_MIN_BUILD - 1), Some(19045), None] {
        let inputs = MaterialInputs {
            os: HostOs::Windows { build },
            ..capable(BackdropPreference::MicaAlt)
        };
        assert_eq!(resolve_backdrop(inputs), Backdrop::Opaque, "{build:?}");
        assert_eq!(reason(inputs), Some(OpaqueReason::UnsupportedBuild));
    }
}

#[test]
fn row_5_macos_and_linux_are_opaque() {
    let inputs = MaterialInputs {
        os: HostOs::Other,
        ..capable(BackdropPreference::Mica)
    };
    assert_eq!(resolve_backdrop(inputs), Backdrop::Opaque);
    assert_eq!(reason(inputs), Some(OpaqueReason::NonWindows));
}

#[test]
fn rows_apply_in_priority_order() {
    let everything = MaterialInputs {
        os: HostOs::Other,
        high_contrast: true,
        transparency_effects: Some(false),
        preference: BackdropPreference::Solid,
    };
    assert_eq!(reason(everything), Some(OpaqueReason::HighContrast));
    let no_contrast = MaterialInputs {
        high_contrast: false,
        ..everything
    };
    assert_eq!(reason(no_contrast), Some(OpaqueReason::InAppSolid));
    let mica = MaterialInputs {
        preference: BackdropPreference::Mica,
        ..no_contrast
    };
    assert_eq!(reason(mica), Some(OpaqueReason::TransparencyOff));
    let transparency_on = MaterialInputs {
        transparency_effects: Some(true),
        os: HostOs::Windows { build: Some(22000) },
        ..mica
    };
    assert_eq!(
        reason(transparency_on),
        Some(OpaqueReason::UnsupportedBuild)
    );
}

#[test]
fn supports_mica_gates_the_settings_options() {
    assert!(HostOs::Windows {
        build: Some(MICA_MIN_BUILD)
    }
    .supports_mica());
    assert!(!HostOs::Windows {
        build: Some(MICA_MIN_BUILD - 1)
    }
    .supports_mica());
    assert!(!HostOs::Windows { build: None }.supports_mica());
    assert!(!HostOs::Other.supports_mica());
}

#[test]
fn backdrop_setting_values_round_trip_and_map_the_legacy_key() {
    for preference in [
        BackdropPreference::Mica,
        BackdropPreference::MicaAlt,
        BackdropPreference::Solid,
    ] {
        assert_eq!(
            BackdropPreference::from_setting(preference.as_setting()),
            Some(preference)
        );
    }
    assert_eq!(BackdropPreference::from_setting("Mica"), None);
    assert_eq!(BackdropPreference::from_setting("off"), None);
    assert_eq!(
        BackdropPreference::from_legacy_window_material("mica"),
        Some(BackdropPreference::Mica)
    );
    assert_eq!(
        BackdropPreference::from_legacy_window_material("off"),
        Some(BackdropPreference::Solid)
    );
    assert_eq!(
        BackdropPreference::from_legacy_window_material("acrylic"),
        None
    );
}

#[test]
fn backdrop_maps_to_window_background_and_root_fill() {
    assert_eq!(
        Backdrop::Mica.window_background(),
        WindowBackgroundAppearance::MicaBackdrop
    );
    assert_eq!(
        Backdrop::MicaAlt.window_background(),
        WindowBackgroundAppearance::MicaAltBackdrop
    );
    assert_eq!(
        Backdrop::Opaque.window_background(),
        WindowBackgroundAppearance::Opaque
    );
    assert!(Backdrop::Mica.root_is_transparent());
    assert!(Backdrop::MicaAlt.root_is_transparent());
    assert!(!Backdrop::Opaque.root_is_transparent());
}
