//! Only manual performance runs publish these numeric window properties.
//! NULL means absent. Every value is biased by one, including the seqlock:
//! readers accept matching *decoded* even sequences before and after a read.
//! This is a write-only sink. No property can influence application state.

use std::cell::Cell;

use windows_sys::w;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{RemovePropW, SetPropW};

use crate::ui::GlassStats;

const SEQUENCE: *const u16 = w!("SkillPort.Glass.sequence");
const NAMES: [*const u16; 12] = [
    w!("SkillPort.Glass.generation"),
    w!("SkillPort.Glass.captures"),
    w!("SkillPort.Glass.active_sessions"),
    w!("SkillPort.Glass.in_flight"),
    w!("SkillPort.Glass.rebuilds"),
    w!("SkillPort.Glass.textures"),
    w!("SkillPort.Glass.exclusions"),
    w!("SkillPort.Glass.foreground_us"),
    w!("SkillPort.Glass.ready_us"),
    w!("SkillPort.Glass.failure"),
    w!("SkillPort.Glass.excluded_at"),
    w!("SkillPort.Glass.captured_at"),
];

pub(super) struct Probe {
    hwnd: HWND,
    sequence: Cell<usize>,
    previous: Cell<Option<GlassStats>>,
}

impl Probe {
    pub(super) fn new(window: &gpui::Window) -> Option<Self> {
        if crate::perf::scenario()?.mode != crate::perf::ScenarioMode::Manual {
            return None;
        }
        Some(Self {
            hwnd: crate::platform::raw_hwnd(window)? as HWND,
            sequence: Cell::new(0),
            previous: Cell::default(),
        })
    }

    pub(super) fn publish(&self, stats: GlassStats) {
        if self.previous.get() == Some(stats) {
            return;
        }
        let seq = self.sequence.get();
        if !self.set(SEQUENCE, Some(seq + 1)) {
            return;
        }
        let values = [
            Some(stats.generation as usize),
            Some(stats.captures as usize),
            Some(stats.active_sessions),
            Some(stats.in_flight),
            Some(stats.rebuilds as usize),
            Some(stats.textures),
            Some(stats.exclusions as usize),
            stats.foreground.map(|d| d.as_micros() as usize),
            stats.ready.map(|d| d.as_micros() as usize),
            Some(stats.failure.map_or(0, |reason| reason as usize)),
            stats.excluded_at.map(|n| n as usize),
            stats.captured_at.map(|n| n as usize),
        ];
        if NAMES
            .into_iter()
            .zip(values)
            .all(|(name, value)| self.set(name, value))
            && self.set(SEQUENCE, Some(seq + 2))
        {
            self.previous.set(Some(stats));
            self.sequence.set(seq + 2);
        } else {
            self.previous.set(None);
        }
    }

    fn set(&self, name: *const u16, value: Option<usize>) -> bool {
        // SAFETY: the platform surface owns this HWND until the probe is
        // dropped. Names are static NUL-terminated strings. Values are opaque
        // integers, never a pointer to a Rust object or an owned kernel handle.
        unsafe {
            if let Some(value) = value {
                SetPropW(self.hwnd, name, (value + 1) as _) != 0
            } else {
                RemovePropW(self.hwnd, name);
                true
            }
        }
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        self.set(SEQUENCE, None);
        for name in NAMES {
            self.set(name, None);
        }
    }
}
