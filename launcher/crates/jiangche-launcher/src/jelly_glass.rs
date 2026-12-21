//! Refined Liquid Glass spring-physics engine for egui 0.34 with wall-clock
//! VRR / multi-refresh-rate sampling (60–480 Hz).
//!
//! Tuned for subtle, crisp micro-elasticity (damping = 16.0, omega = 16.0):
//! gentle magnetic hover pull, refined press squash/stretch, smooth settle
//! without exaggerated wobble, and clean vertical/horizontal indicator impulse.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use eframe::egui;

#[derive(Clone, Copy, Default, Debug)]
pub struct Input {
    pub hovered: bool,
    pub pressed: bool,
    pub focused: bool,
    pub disabled: bool,
    pub loading: bool,
    pub static_label: bool,
    pub reduce_motion: bool,
    /// Normalized [0, 1] pointer position relative to unmodified bounds.
    pub pointer: Option<[f32; 2]>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layer {
    pub offset: [f32; 2],
    pub scale: [f32; 2],
}

impl Layer {
    /// Visual-only transform of an egui::Rect. Never use for hit testing.
    pub fn transform_rect(self, rect: egui::Rect) -> egui::Rect {
        let w = rect.width();
        let h = rect.height();
        let nw = w * self.scale[0];
        let nh = h * self.scale[1];
        let min = egui::pos2(
            rect.min.x + (w - nw) * 0.5 + self.offset[0],
            rect.min.y + (h - nh) * 0.5 + self.offset[1],
        );
        egui::Rect::from_min_size(min, egui::vec2(nw, nh))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub base: Layer,
    pub lens: Layer,
    pub pressure: f32,
    pub repaint: bool,
}

#[derive(Default, Clone, Copy)]
struct Axis {
    x: f32,
    v: f32,
}

/// Silk-tuned damped harmonic oscillator (damping = 14.0, omega = 19.0):
/// unmistakable luxury Liquid Glass elasticity with fast, crisp settle.
fn step(layer: &mut [Axis; 3], goal: [f32; 3], dt: f32) -> bool {
    const DAMP: f32 = 14.0;
    const OMEGA: f32 = 19.0;
    let (s, c) = (OMEGA * dt).sin_cos();
    let decay = (-DAMP * dt).exp();
    let mut busy = false;
    for (i, (a, g)) in layer.iter_mut().zip(goal).enumerate() {
        let d = a.x - g;
        let b = (a.v + DAMP * d) / OMEGA;
        let p = d * c + b * s;
        a.x = g + decay * p;
        a.v = decay * (OMEGA * (b * c - d * s) - DAMP * p);
        let (eps, speed) = if i == 2 { (0.003, 0.04) } else { (0.03, 0.20) };
        if (a.x - g).abs() < eps && a.v.abs() < speed {
            a.x = g;
            a.v = 0.0;
        } else {
            busy = true;
        }
    }
    busy
}

#[derive(Default)]
pub struct Motion {
    base: [Axis; 3],
    lens: [Axis; 3],
    release: f32,
    last_tick: Option<Instant>,
}

impl Motion {
    /// Subtle vertical impulse when the active sidebar item changes.
    pub fn sidebar_impulse(&mut self, delta_y: f32) {
        self.lens[1].v = (0.65 * delta_y).clamp(-26.0, 26.0);
        self.release = 0.0;
        self.last_tick = Some(Instant::now());
    }

    pub fn update(&mut self, input: Input, dt: f32) -> Frame {
        let dt = if dt.is_finite() && dt > 0.0 {
            dt.min(0.1)
        } else {
            0.0
        };
        let enabled = !(input.static_label || input.disabled || input.loading);
        let direct = enabled && (input.hovered || input.pressed);
        let pointer = input
            .pointer
            .filter(|_| direct)
            .map(|p| p.map(|v| v.clamp(0.0, 1.0)));
        let [x, y] = pointer.unwrap_or([0.5, 0.5]).map(|v| 2.0 * v - 1.0);
        let press = if enabled && input.pressed { 1.0 } else { 0.0 };
        self.release = if direct || input.focused {
            0.0
        } else {
            self.release + dt
        };
        let repaint = if !enabled || input.reduce_motion || self.release >= 0.45 {
            self.base = Default::default();
            self.lens = Default::default();
            self.release = 0.45;
            false
        } else {
            let a = step(&mut self.base, [x * 0.45, y * 0.35, press], dt);
            let b = step(&mut self.lens, [x * 1.6, y * 1.2, press], dt * 1.04);
            a || b
        };
        let [bx, by, b] = self.base.map(|a| a.x);
        let [lx, ly, p] = self.lens.map(|a| a.x);
        let sx = (self.lens[0].v.abs() * 0.00028).min(0.015);
        let sy = (self.lens[1].v.abs() * 0.00035).min(0.018);
        Frame {
            base: Layer {
                offset: [bx, by + b * 0.9],
                scale: [1.0 + b * 0.004, 1.0 - b * 0.012],
            },
            lens: Layer {
                offset: [lx, ly + 0.8 * p],
                scale: [
                    1.0 + p * 0.016 + sx - sy * 0.35,
                    1.0 - p * 0.026 + sy - sx * 0.35,
                ],
            },
            pressure: p.clamp(0.0, 1.0),
            repaint,
        }
    }
}

fn store() -> &'static Mutex<HashMap<egui::Id, Motion>> {
    static STORE: OnceLock<Mutex<HashMap<egui::Id, Motion>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn pointer_in(ctx: &egui::Context, rect: egui::Rect) -> Option<[f32; 2]> {
    let pos = ctx.input(|i| i.pointer.hover_pos().or(i.pointer.interact_pos()))?;
    if rect.width() <= f32::EPSILON || rect.height() <= f32::EPSILON {
        return None;
    }
    Some([
        ((pos.x - rect.min.x) / rect.width()).clamp(0.0, 1.0),
        ((pos.y - rect.min.y) / rect.height()).clamp(0.0, 1.0),
    ])
}

/// Advances the refined spring `Motion` for `id` using monotonic wall-clock `dt`
/// (adapting smoothly to 60–480 Hz / VRR displays) and stops repainting when idle.
pub fn update_widget(ctx: &egui::Context, id: egui::Id, rect: egui::Rect, input: Input) -> Frame {
    let now = Instant::now();
    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    let motion = guard.entry(id).or_default();
    let dt = match motion.last_tick {
        Some(prev) => {
            let secs = now.saturating_duration_since(prev).as_secs_f32();
            if secs > 0.25 { 0.0 } else { secs }
        }
        None => 0.0,
    };
    motion.last_tick = Some(now);
    let mut inp = input;
    if inp.pointer.is_none() && (inp.hovered || inp.pressed) {
        inp.pointer = pointer_in(ctx, rect);
    }
    let frame = motion.update(inp, dt);
    if frame.repaint {
        ctx.request_repaint();
    }
    frame
}

pub fn sidebar_impulse(id: egui::Id, delta_y: f32) {
    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    let motion = guard.entry(id).or_default();
    motion.sidebar_impulse(delta_y);
}
