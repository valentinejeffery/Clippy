use eframe::egui::{self, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2};
use std::f32::consts::{PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClippyMood {
    Idle,
    Alert,
    Thinking,
    Writing,
    Focusing,
    Celebrating,
    Sleeping,
    Curious,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IdleFidget {
    None,
    LookAround,
    EyebrowWave,
    SpringStretch,
    TapGlass,
}

#[derive(Debug, Clone)]
struct ConfettiParticle {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    size: f32,
    color: Color32,
    life: f32,
}

pub struct ClippyCharacter {
    time: f32,
    blink_timer: f32,
    blink_duration: f32,
    next_blink_in: f32,
    double_blink_queued: bool,
    eye_offset: Vec2,
    confetti: Vec<ConfettiParticle>,
    last_mood: ClippyMood,

    // Classic Clippit animation compilation-inspired motion state
    pop_timer: f32,
    fidget: IdleFidget,
    fidget_timer: f32,
    next_fidget_in: f32,
    fidget_counter: usize,
}

impl Default for ClippyCharacter {
    fn default() -> Self {
        Self {
            time: 0.0,
            blink_timer: 0.0,
            blink_duration: 0.13,
            next_blink_in: 2.8,
            double_blink_queued: false,
            eye_offset: Vec2::ZERO,
            confetti: Vec::new(),
            last_mood: ClippyMood::Idle,
            pop_timer: 0.45,
            fidget: IdleFidget::None,
            fidget_timer: 0.0,
            next_fidget_in: 6.0,
            fidget_counter: 0,
        }
    }
}

impl ClippyCharacter {
    /// Triggers a classic spring-pop attention bounce (like Clippit popping up to speak).
    pub fn trigger_pop(&mut self) {
        self.pop_timer = 0.42;
    }

    pub fn trigger_confetti(&mut self) {
        self.trigger_pop();
        let palette = [
            Color32::from_rgb(245, 86, 86),
            Color32::from_rgb(255, 204, 51),
            Color32::from_rgb(76, 187, 118),
            Color32::from_rgb(79, 134, 247),
            Color32::from_rgb(186, 104, 200),
            Color32::from_rgb(255, 138, 76),
        ];
        self.confetti.clear();
        for i in 0..24 {
            let angle = (i as f32 / 24.0) * TAU + (i as f32 * 0.37).sin() * 0.25;
            let speed = 55.0 + ((i * 29) % 70) as f32;
            self.confetti.push(ConfettiParticle {
                x: 0.0,
                y: -8.0,
                vx: angle.cos() * speed,
                vy: angle.sin() * speed - 45.0,
                size: 3.0 + (i % 3) as f32,
                color: palette[i % palette.len()],
                life: 1.4 + (i % 5) as f32 * 0.22,
            });
        }
    }

    pub fn update(&mut self, dt: f32, mood: ClippyMood) {
        let dt = dt.clamp(0.0, 0.05);
        self.time += dt;

        if mood != self.last_mood {
            if mood == ClippyMood::Celebrating {
                self.trigger_confetti();
            } else if mood != ClippyMood::Sleeping {
                self.trigger_pop();
            }
            self.fidget = IdleFidget::None;
            self.fidget_timer = 0.0;
            self.last_mood = mood;
        }

        if self.pop_timer > 0.0 {
            self.pop_timer = (self.pop_timer - dt).max(0.0);
        }

        // Natural blink + occasional playful double-blink
        if mood != ClippyMood::Sleeping {
            self.next_blink_in -= dt;
            if self.next_blink_in <= 0.0 {
                self.blink_timer = self.blink_duration;
                if self.double_blink_queued {
                    self.double_blink_queued = false;
                    self.next_blink_in = 3.2 + ((self.time * 1.73).sin().abs() * 2.8);
                } else if ((self.time * 10.0) as u32).is_multiple_of(3) {
                    self.double_blink_queued = true;
                    self.next_blink_in = 0.24;
                } else {
                    self.next_blink_in = 3.0 + ((self.time * 1.73).sin().abs() * 2.8);
                }
            }
            if self.blink_timer > 0.0 {
                self.blink_timer = (self.blink_timer - dt).max(0.0);
            }
        }

        // Classic Office Assistant idle fidgets (look around, eyebrow wave, spring stretch, tap glass)
        if mood == ClippyMood::Idle {
            if self.fidget != IdleFidget::None {
                self.fidget_timer -= dt;
                if self.fidget_timer <= 0.0 {
                    self.fidget = IdleFidget::None;
                    self.next_fidget_in = 6.5 + ((self.time * 1.37).cos().abs() * 5.0);
                }
            } else {
                self.next_fidget_in -= dt;
                if self.next_fidget_in <= 0.0 {
                    let cycle = [
                        IdleFidget::LookAround,
                        IdleFidget::EyebrowWave,
                        IdleFidget::SpringStretch,
                        IdleFidget::TapGlass,
                    ];
                    self.fidget = cycle[self.fidget_counter % cycle.len()];
                    self.fidget_counter = self.fidget_counter.wrapping_add(1);
                    self.fidget_timer = match self.fidget {
                        IdleFidget::LookAround => 2.2,
                        IdleFidget::EyebrowWave => 1.6,
                        IdleFidget::SpringStretch => 1.2,
                        IdleFidget::TapGlass => 1.5,
                        IdleFidget::None => 0.0,
                    };
                }
            }
        } else {
            self.fidget = IdleFidget::None;
            self.fidget_timer = 0.0;
        }

        // Update confetti particles
        for p in &mut self.confetti {
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.vy += 125.0 * dt;
            p.vx *= 0.98;
            p.life -= dt;
        }
        self.confetti.retain(|p| p.life > 0.0);
    }

    pub fn draw(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        mood: ClippyMood,
        focus_progress: Option<f32>,
    ) {
        let painter = ui.painter_at(rect);
        let center = rect.center() + Vec2::new(0.0, 4.0);
        let base_scale = (rect.width().min(rect.height()) / 132.0).clamp(0.65, 1.45);

        // Elastic spring-pop scale when Clippy speaks or reacts
        let pop_s = if self.pop_timer > 0.0 {
            let p = 1.0 - (self.pop_timer / 0.42);
            (p * PI * 2.5).sin() * (1.0 - p) * 0.14
        } else {
            0.0
        };

        // Squash-and-stretch factors (x, y) for expressive classic Clippit wire elasticity
        let (mut sx, mut sy) = (1.0 - pop_s * 0.6, 1.0 + pop_s);
        let mut extra_bob = 0.0_f32;
        let mut extra_tilt = 0.0_f32;
        let mut tap_zoom = 1.0_f32;

        match self.fidget {
            IdleFidget::SpringStretch => {
                let phase = (1.0 - (self.fidget_timer / 1.2)).clamp(0.0, 1.0);
                let wave = (phase * TAU * 1.5).sin() * (1.0 - phase * 0.35);
                sx *= 1.0 - wave * 0.12;
                sy *= 1.0 + wave * 0.16;
                extra_bob -= wave.max(0.0) * 6.0;
            }
            IdleFidget::TapGlass => {
                let phase = (1.0 - (self.fidget_timer / 1.5)).clamp(0.0, 1.0);
                // Two quick forward leans like knocking on the monitor glass
                let tap = ((phase * PI * 4.0).sin().max(0.0)).powf(2.0);
                tap_zoom = 1.0 + tap * 0.12;
                extra_tilt -= tap * 0.09;
            }
            IdleFidget::LookAround => {
                let phase = (1.0 - (self.fidget_timer / 2.2)).clamp(0.0, 1.0);
                extra_tilt += (phase * TAU).sin() * 0.08;
            }
            IdleFidget::EyebrowWave | IdleFidget::None => {}
        }

        let scale = base_scale * tap_zoom;

        // Motion offsets per mood
        let bob = extra_bob
            + match mood {
                ClippyMood::Sleeping => {
                    let breath = (self.time * 1.4).sin();
                    sy *= 1.0 + breath * 0.035;
                    sx *= 1.0 - breath * 0.025;
                    breath * 1.2
                }
                ClippyMood::Celebrating => {
                    let jump = (self.time * 9.0).sin().abs();
                    sy *= 0.94 + jump * 0.14;
                    sx *= 1.05 - jump * 0.10;
                    -jump * 8.5
                }
                ClippyMood::Alert => -((self.time * 5.2).sin().abs()) * 4.2,
                _ => (self.time * 2.1).sin() * 2.2,
            };

        // Classic Clippit slight clockwise lean (~0.13 rad) matching reference
        let base_tilt = 0.13_f32;
        let tilt = base_tilt
            + extra_tilt
            + match mood {
                ClippyMood::Curious => 0.11 + (self.time * 1.8).sin() * 0.03,
                ClippyMood::Celebrating => (self.time * 9.0).sin() * 0.14,
                ClippyMood::Thinking => -0.09,
                ClippyMood::Sleeping => 0.08 + (self.time * 0.9).sin() * 0.025,
                _ => (self.time * 1.4).sin() * 0.02,
            };

        let origin = center + Vec2::new(0.0, bob * scale);

        // Focus progress ring behind Clippy
        if let Some(progress) = focus_progress {
            self.draw_focus_ring(&painter, center, 56.0 * base_scale, progress.clamp(0.0, 1.0));
        }

        // 1. Classic curved yellow ruled notepad sheet underneath Clippy (per reference)
        draw_yellow_notepad_sheet(
            &painter,
            center + Vec2::new(2.0 * base_scale, 18.0 * base_scale),
            base_scale,
        );

        // Build paperclip wire points in local space, then transform by squash/stretch + tilt
        let local_points = build_paperclip_wire();
        let transform = |pt: Vec2| -> Pos2 {
            let sp = Vec2::new(pt.x * sx, pt.y * sy);
            let (s, c) = tilt.sin_cos();
            let rx = sp.x * c - sp.y * s;
            let ry = sp.x * s + sp.y * c;
            origin + Vec2::new(rx, ry) * scale
        };

        let world_pts: Vec<Pos2> = local_points.iter().map(|&p| transform(p)).collect();

        // Soft cast shadow falling onto the yellow notepad sheet (down-right)
        let shadow_pts: Vec<Pos2> = world_pts
            .iter()
            .map(|&p| p + Vec2::new(9.5 * base_scale, 7.0 * base_scale))
            .collect();
        painter.add(Shape::line(
            shadow_pts,
            Stroke::new(
                8.8 * base_scale,
                Color32::from_rgba_unmultiplied(112, 108, 64, 52),
            ),
        ));

        // 2. Layered 3D lavender-steel paperclip wire (matching reference clippit_8.webp)
        let highlight_pts: Vec<Pos2> = world_pts
            .iter()
            .map(|&p| p + Vec2::new(-1.2 * scale, -1.2 * scale))
            .collect();
        let core_pts: Vec<Pos2> = world_pts
            .iter()
            .map(|&p| p + Vec2::new(-0.4 * scale, -0.4 * scale))
            .collect();

        // Deep lavender-slate shadow edge
        painter.add(Shape::line(
            world_pts,
            Stroke::new(9.2 * scale, Color32::from_rgb(76, 78, 114)),
        ));
        // Classic periwinkle-silver metallic body
        painter.add(Shape::line(
            core_pts,
            Stroke::new(6.2 * scale, Color32::from_rgb(148, 150, 188)),
        ));
        // Bright pale-lavender specular sheen
        painter.add(Shape::line(
            highlight_pts,
            Stroke::new(2.2 * scale, Color32::from_rgb(220, 224, 246)),
        ));

        // 3. Oversized expressive 3D eyes positioned asymmetrically on the upper wire
        let left_eye = transform(Vec2::new(-15.5, -18.5));
        let right_eye = transform(Vec2::new(13.5, -12.5));
        let eye_rx = 12.2 * scale;
        let eye_ry = 10.6 * scale;

        // Smooth cursor-tracking pupil offset (or LookAround fidget sweep)
        let target_offset = if mood == ClippyMood::Sleeping {
            Vec2::ZERO
        } else if self.fidget == IdleFidget::LookAround {
            let phase = (1.0 - (self.fidget_timer / 2.2)).clamp(0.0, 1.0);
            Vec2::new(
                (phase * TAU).sin() * 4.2 * scale,
                -(phase * PI).sin() * 2.0 * scale,
            )
        } else if let Some(pointer) = ui.ctx().pointer_latest_pos() {
            let mid_eyes = Pos2::new(
                (left_eye.x + right_eye.x) * 0.5,
                (left_eye.y + right_eye.y) * 0.5,
            );
            let dir = pointer - mid_eyes;
            let len = dir.length();
            if len > 1.0 {
                let clamped = (len / 75.0).min(1.0);
                (dir / len) * (3.8 * clamped * scale)
            } else {
                Vec2::ZERO
            }
        } else {
            Vec2::new(
                (self.time * 0.9).sin() * 1.5 * scale,
                (self.time * 0.6).cos() * 0.8 * scale,
            )
        };
        self.eye_offset += (target_offset - self.eye_offset) * 0.22;

        let is_blinking = self.blink_timer > 0.0;
        let eyes_closed = mood == ClippyMood::Sleeping || is_blinking;

        for eye_pos in [left_eye, right_eye] {
            if eyes_closed {
                painter.add(Shape::ellipse_filled(
                    eye_pos,
                    Vec2::new(eye_rx, eye_ry * 0.72),
                    Color32::from_rgb(206, 210, 228),
                ));
                let pts: Vec<Pos2> = (0..=12)
                    .map(|i| {
                        let t = i as f32 / 12.0;
                        let angle = PI * 0.1 + t * PI * 0.8;
                        Pos2::new(
                            eye_pos.x - angle.cos() * eye_rx * 0.88,
                            eye_pos.y + angle.sin() * eye_ry * 0.32,
                        )
                    })
                    .collect();
                painter.add(Shape::line(
                    pts,
                    Stroke::new(2.5 * scale, Color32::from_rgb(28, 30, 38)),
                ));
            } else {
                // 3D eyeball lower lavender-gray shading rim
                painter.add(Shape::ellipse_filled(
                    eye_pos + Vec2::new(0.4 * scale, 0.9 * scale),
                    Vec2::new(eye_rx, eye_ry),
                    Color32::from_rgb(168, 173, 202),
                ));
                // Main bright white eyeball dome
                painter.add(Shape::ellipse_filled(
                    eye_pos + Vec2::new(-0.5 * scale, -0.8 * scale),
                    Vec2::new(eye_rx * 0.94, eye_ry * 0.90),
                    Color32::from_rgb(250, 251, 255),
                ));
                // Subtle cool outline
                painter.add(Shape::ellipse_stroke(
                    eye_pos,
                    Vec2::new(eye_rx, eye_ry),
                    Stroke::new(1.1 * scale, Color32::from_rgb(122, 126, 158)),
                ));

                // Large glossy black pupil
                let pupil_pos = eye_pos + self.eye_offset;
                painter.add(Shape::ellipse_filled(
                    pupil_pos,
                    Vec2::new(5.8 * scale, 5.4 * scale),
                    Color32::from_rgb(16, 18, 22),
                ));
                // Soft glossy specular reflection on upper-left of pupil
                painter.add(Shape::ellipse_filled(
                    pupil_pos + Vec2::new(-1.5 * scale, -1.6 * scale),
                    Vec2::new(2.3 * scale, 1.8 * scale),
                    Color32::from_rgba_unmultiplied(150, 156, 170, 140),
                ));
                painter.circle_filled(
                    pupil_pos + Vec2::new(-1.8 * scale, -1.9 * scale),
                    0.9 * scale,
                    Color32::from_rgba_unmultiplied(240, 244, 255, 220),
                );
            }
        }

        // 4. Tapered curved jet-black eyebrows (iconic Clippit look)
        self.draw_eyebrows(&painter, left_eye, right_eye, scale, mood);

        // Tap-glass ripple ring when knocking on the screen
        if self.fidget == IdleFidget::TapGlass {
            let phase = (1.0 - (self.fidget_timer / 1.5)).clamp(0.0, 1.0);
            let tap = (phase * PI * 4.0).sin().max(0.0);
            if tap > 0.35 {
                let r = (6.0 + (1.0 - tap) * 14.0) * scale;
                let alpha = (tap * 140.0) as u8;
                painter.circle_stroke(
                    transform(Vec2::new(18.0, -2.0)),
                    r,
                    Stroke::new(1.4 * scale, Color32::from_rgba_unmultiplied(90, 102, 148, alpha)),
                );
            }
        }

        // 5. Mood-specific accessories & effects
        match mood {
            ClippyMood::Alert => {
                self.draw_lightbulb(&painter, transform(Vec2::new(30.0, -44.0)), scale);
            }
            ClippyMood::Thinking => {
                self.draw_thought_dots(&painter, transform(Vec2::new(30.0, -36.0)), scale);
            }
            ClippyMood::Writing => {
                self.draw_pencil(&painter, transform(Vec2::new(26.0, 20.0)), scale);
            }
            ClippyMood::Focusing => {
                self.draw_glasses(&painter, left_eye, right_eye, eye_rx, eye_ry, scale);
            }
            ClippyMood::Sleeping => {
                self.draw_floating_zs(&painter, transform(Vec2::new(26.0, -36.0)), scale);
            }
            ClippyMood::Curious => {
                let q_pos = transform(Vec2::new(30.0, -38.0))
                    + Vec2::new(0.0, (self.time * 3.5).sin() * 2.5 * scale);
                painter.text(
                    q_pos,
                    egui::Align2::CENTER_CENTER,
                    "?",
                    FontId::proportional(20.0 * scale),
                    Color32::from_rgb(52, 101, 204),
                );
            }
            ClippyMood::Idle | ClippyMood::Celebrating => {}
        }

        // Confetti particles
        for p in &self.confetti {
            let alpha = ((p.life / 1.4).clamp(0.0, 1.0) * 255.0) as u8;
            let col = Color32::from_rgba_unmultiplied(p.color.r(), p.color.g(), p.color.b(), alpha);
            let pos = origin + Vec2::new(p.x, p.y) * scale;
            painter.rect_filled(
                Rect::from_center_size(pos, Vec2::splat(p.size * scale)),
                1.0,
                col,
            );
        }
    }

    fn draw_eyebrows(
        &self,
        painter: &egui::Painter,
        left_eye: Pos2,
        right_eye: Pos2,
        scale: f32,
        mood: ClippyMood,
    ) {
        let brow_col = Color32::from_rgb(18, 20, 26);

        let (mut l_lift, l_arch, mut r_lift, r_arch) = match mood {
            ClippyMood::Alert => (16.5, 5.5, 16.0, 5.5),
            ClippyMood::Thinking => (16.0, 5.0, 11.5, 1.5),
            ClippyMood::Curious => (17.5, 6.0, 12.5, 3.0),
            ClippyMood::Focusing => (12.0, -1.5, 12.0, -1.5),
            ClippyMood::Celebrating => (17.5, 6.0, 17.0, 6.0),
            ClippyMood::Sleeping => (11.5, 1.5, 11.5, 1.5),
            ClippyMood::Writing => (13.0, 2.0, 13.0, 2.0),
            ClippyMood::Idle => (14.5, 4.2, 14.0, 4.2),
        };

        // Classic Clippit alternating eyebrow wiggle fidget
        if self.fidget == IdleFidget::EyebrowWave {
            let phase = (1.0 - (self.fidget_timer / 1.6)).clamp(0.0, 1.0);
            l_lift += (phase * TAU * 2.0).sin().max(0.0) * 3.8;
            r_lift += ((phase * TAU * 2.0) - PI).sin().max(0.0) * 3.8;
        }

        let draw_tapered_brow = |p0: Pos2, ctrl: Pos2, p2: Pos2, inner_at_end: bool| {
            let steps = 10usize;
            let mut prev = p0;
            for i in 1..=steps {
                let t = i as f32 / steps as f32;
                let inv = 1.0 - t;
                let pt = Pos2::new(
                    inv * inv * p0.x + 2.0 * inv * t * ctrl.x + t * t * p2.x,
                    inv * inv * p0.y + 2.0 * inv * t * ctrl.y + t * t * p2.y,
                );
                let thickness = if inner_at_end {
                    (1.3 + t * 3.1) * scale
                } else {
                    (4.4 - t * 3.1) * scale
                };
                painter.line_segment([prev, pt], Stroke::new(thickness, brow_col));
                prev = pt;
            }
        };

        draw_tapered_brow(
            left_eye + Vec2::new(-11.0 * scale, (-l_lift + 3.0) * scale),
            left_eye + Vec2::new(-scale, (-l_lift - l_arch) * scale),
            left_eye + Vec2::new(9.5 * scale, (-l_lift + 1.0) * scale),
            true,
        );

        draw_tapered_brow(
            right_eye + Vec2::new(-8.5 * scale, (-r_lift + 0.5) * scale),
            right_eye + Vec2::new(2.5 * scale, (-r_lift - r_arch) * scale),
            right_eye + Vec2::new(12.5 * scale, (-r_lift + 5.5) * scale),
            false,
        );
    }

    fn draw_lightbulb(&self, painter: &egui::Painter, pos: Pos2, scale: f32) {
        let pulse = 0.85 + 0.15 * (self.time * 6.0).sin();
        painter.circle_filled(
            pos,
            13.5 * scale * pulse,
            Color32::from_rgba_unmultiplied(255, 232, 92, 95),
        );
        painter.circle_filled(pos, 7.5 * scale, Color32::from_rgb(255, 235, 95));
        painter.circle_stroke(
            pos,
            7.5 * scale,
            Stroke::new(1.5 * scale, Color32::from_rgb(176, 132, 24)),
        );
        painter.rect_filled(
            Rect::from_center_size(
                pos + Vec2::new(0.0, 8.5 * scale),
                Vec2::new(6.5 * scale, 4.2 * scale),
            ),
            1.5,
            Color32::from_rgb(130, 138, 150),
        );
        for i in 0..6 {
            let a = (i as f32 / 6.0) * TAU + self.time * 0.8;
            let p1 = pos + Vec2::new(a.cos(), a.sin()) * (10.5 * scale);
            let p2 = pos + Vec2::new(a.cos(), a.sin()) * (14.5 * scale * pulse);
            painter.line_segment(
                [p1, p2],
                Stroke::new(1.6 * scale, Color32::from_rgb(245, 192, 42)),
            );
        }
    }

    fn draw_thought_dots(&self, painter: &egui::Painter, base: Pos2, scale: f32) {
        for i in 0..3 {
            let phase = (self.time * 3.0 - i as f32 * 0.7).sin() * 2.0 * scale;
            let pos = base + Vec2::new((i as f32) * 7.5 * scale, -(i as f32) * 5.5 * scale + phase);
            let r = (2.6 + i as f32 * 1.4) * scale;
            painter.circle_filled(pos, r, Color32::from_rgb(255, 252, 225));
            painter.circle_stroke(
                pos,
                r,
                Stroke::new(1.2 * scale, Color32::from_rgb(90, 84, 62)),
            );
        }
    }

    fn draw_pencil(&self, painter: &egui::Painter, pos: Pos2, scale: f32) {
        let scribble = (self.time * 10.0).sin() * 3.5 * scale;
        let tip = pos + Vec2::new(scribble - 2.0 * scale, 5.0 * scale);
        let tail = tip + Vec2::new(15.0 * scale, -18.0 * scale);
        painter.line_segment(
            [tip, tail],
            Stroke::new(4.0 * scale, Color32::from_rgb(242, 184, 48)),
        );
        painter.circle_filled(tail, 2.2 * scale, Color32::from_rgb(235, 134, 146));
        painter.circle_filled(tip, 1.6 * scale, Color32::from_rgb(40, 42, 48));
    }

    fn draw_glasses(
        &self,
        painter: &egui::Painter,
        left_eye: Pos2,
        right_eye: Pos2,
        eye_rx: f32,
        eye_ry: f32,
        scale: f32,
    ) {
        let rim = Stroke::new(2.0 * scale, Color32::from_rgb(35, 52, 84));
        let tint = Color32::from_rgba_unmultiplied(110, 175, 255, 34);
        let r = eye_rx.max(eye_ry) * 1.02;
        for eye in [left_eye, right_eye] {
            painter.circle_filled(eye, r, tint);
            painter.circle_stroke(eye, r, rim);
        }
        painter.line_segment(
            [
                Pos2::new(left_eye.x + r, left_eye.y),
                Pos2::new(right_eye.x - r, right_eye.y),
            ],
            rim,
        );
    }

    fn draw_focus_ring(&self, painter: &egui::Painter, center: Pos2, radius: f32, progress: f32) {
        let segments = 48;
        painter.circle_stroke(
            center,
            radius,
            Stroke::new(4.5_f32, Color32::from_rgba_unmultiplied(60, 72, 95, 60)),
        );
        let active_segs = ((segments as f32) * progress).ceil() as usize;
        if active_segs >= 2 {
            let pts: Vec<Pos2> = (0..=active_segs)
                .map(|i| {
                    let frac = (i as f32 / segments as f32).min(progress);
                    let angle = -PI * 0.5 + frac * TAU;
                    center + Vec2::new(angle.cos(), angle.sin()) * radius
                })
                .collect();
            painter.add(Shape::line(
                pts,
                Stroke::new(4.5_f32, Color32::from_rgb(76, 175, 114)),
            ));
        }
    }

    fn draw_floating_zs(&self, painter: &egui::Painter, base: Pos2, scale: f32) {
        for i in 0..3 {
            let cycle = (self.time * 0.55 + i as f32 * 0.33) % 1.0;
            let pos = base
                + Vec2::new(
                    (cycle * 14.0 + (cycle * TAU).sin() * 3.0) * scale,
                    -cycle * 28.0 * scale,
                );
            let alpha = ((1.0 - cycle) * 230.0) as u8;
            let size = (11.0 + cycle * 7.0) * scale;
            painter.text(
                pos,
                egui::Align2::CENTER_CENTER,
                "Z",
                FontId::proportional(size),
                Color32::from_rgba_unmultiplied(74, 108, 178, alpha),
            );
        }
    }
}

/// Draws the classic curved yellow ruled notepad sheet behind Clippy (matching clippit_8.webp).
fn draw_yellow_notepad_sheet(painter: &egui::Painter, center: Pos2, scale: f32) {
    let p = |x: f32, y: f32| center + Vec2::new(x * scale, y * scale);

    let sheet = vec![
        p(-42.0, 22.0),
        p(-18.0, -2.0),
        p(8.0, -28.0),
        p(52.0, -16.0),
        p(36.0, 12.0),
        p(22.0, 44.0),
    ];

    let shadow: Vec<Pos2> = sheet
        .iter()
        .map(|&pt| pt + Vec2::new(2.0 * scale, 3.0 * scale))
        .collect();
    painter.add(Shape::convex_polygon(
        shadow,
        Color32::from_rgba_unmultiplied(40, 38, 22, 28),
        Stroke::NONE,
    ));

    painter.add(Shape::convex_polygon(
        sheet,
        Color32::from_rgb(232, 227, 154),
        Stroke::new(0.8 * scale, Color32::from_rgb(196, 190, 118)),
    ));

    let line_stroke = Stroke::new(0.9 * scale, Color32::from_rgba_unmultiplied(178, 174, 108, 170));
    for i in 1..=9 {
        let t = i as f32 / 10.0;
        let left = Pos2::new(
            (1.0 - t) * p(8.0, -28.0).x + t * p(-42.0, 22.0).x,
            (1.0 - t) * p(8.0, -28.0).y + t * p(-42.0, 22.0).y,
        );
        let right = Pos2::new(
            (1.0 - t) * p(52.0, -16.0).x + t * p(22.0, 44.0).x,
            (1.0 - t) * p(52.0, -16.0).y + t * p(22.0, 44.0).y,
        );
        painter.line_segment([left, right], line_stroke);
    }

    painter.line_segment(
        [p(16.0, -25.0), p(-31.0, 25.0)],
        Stroke::new(1.0 * scale, Color32::from_rgba_unmultiplied(208, 146, 118, 140)),
    );
}

/// Builds the classic Clippit paperclip wire matching the exact topology of clippit_8.webp.
fn build_paperclip_wire() -> Vec<Vec2> {
    let mut pts = Vec::with_capacity(96);

    let push_arc = |pts: &mut Vec<Vec2>,
                    cx: f32,
                    cy: f32,
                    rx: f32,
                    ry: f32,
                    a0: f32,
                    a1: f32,
                    steps: usize| {
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let a = a0 + (a1 - a0) * t;
            pts.push(Vec2::new(cx + a.cos() * rx, cy + a.sin() * ry));
        }
    };

    pts.push(Vec2::new(-10.5, -2.0));
    pts.push(Vec2::new(-10.5, 16.0));
    push_arc(&mut pts, -0.5, 16.0, 10.0, 11.5, PI, 0.0, 16);
    pts.push(Vec2::new(9.5, -26.0));
    push_arc(&mut pts, -4.0, -26.0, 13.5, 14.0, 0.0, -PI, 18);
    pts.push(Vec2::new(-17.5, 25.0));
    push_arc(&mut pts, -1.5, 25.0, 16.0, 18.0, PI, 0.0, 20);
    pts.push(Vec2::new(14.5, 8.0));
    pts.push(Vec2::new(18.5, -1.0));

    pts
}

/// Generates a 64x64 procedural RGBA window/taskbar icon of Clippy matching clippit_8.webp.
pub fn generate_window_icon() -> egui::IconData {
    let size = 64usize;
    let mut rgba = vec![0u8; size * size * 4];

    let mut set_px = |x: i32, y: i32, r: u8, g: u8, b: u8, a: u8| {
        if x >= 0 && x < size as i32 && y >= 0 && y < size as i32 {
            let idx = (y as usize * size + x as usize) * 4;
            let alpha = a as f32 / 255.0;
            let inv = 1.0 - alpha;
            rgba[idx] = (r as f32 * alpha + rgba[idx] as f32 * inv) as u8;
            rgba[idx + 1] = (g as f32 * alpha + rgba[idx + 1] as f32 * inv) as u8;
            rgba[idx + 2] = (b as f32 * alpha + rgba[idx + 2] as f32 * inv) as u8;
            rgba[idx + 3] = (a as f32 + rgba[idx + 3] as f32 * inv).min(255.0) as u8;
        }
    };

    let draw_disc = |set_px: &mut dyn FnMut(i32, i32, u8, u8, u8, u8),
                     cx: f32,
                     cy: f32,
                     radius: f32,
                     color: [u8; 4]| {
        let r_ceil = radius.ceil() as i32 + 1;
        for dy in -r_ceil..=r_ceil {
            for dx in -r_ceil..=r_ceil {
                let px = cx.round() as i32 + dx;
                let py = cy.round() as i32 + dy;
                let dist = ((px as f32 - cx).powi(2) + (py as f32 - cy).powi(2)).sqrt();
                if dist <= radius {
                    set_px(px, py, color[0], color[1], color[2], color[3]);
                }
            }
        }
    };

    draw_disc(&mut set_px, 32.0, 32.0, 30.0, [218, 212, 136, 255]);
    draw_disc(&mut set_px, 32.0, 32.0, 28.0, [238, 233, 166, 255]);

    let wire = build_paperclip_wire();
    let tilt = 0.13_f32;
    let (s, c) = tilt.sin_cos();
    let to_icon = |v: Vec2| {
        let rx = v.x * c - v.y * s;
        let ry = v.x * s + v.y * c;
        Vec2::new(32.0 + rx * 0.56, 33.0 + ry * 0.56)
    };

    for (radius, color) in [
        (3.2, [76, 78, 114, 255]),
        (2.0, [154, 156, 194, 255]),
        (0.9, [224, 228, 248, 255]),
    ] {
        for seg in wire.windows(2) {
            let a = to_icon(seg[0]);
            let b = to_icon(seg[1]);
            let steps = ((b - a).length() * 2.0).ceil().max(1.0) as usize;
            for step in 0..=steps {
                let t = step as f32 / steps as f32;
                let p = a + (b - a) * t;
                draw_disc(&mut set_px, p.x, p.y, radius, color);
            }
        }
    }

    for eye_local in [Vec2::new(-15.5, -18.5), Vec2::new(13.5, -12.5)] {
        let e = to_icon(eye_local);
        draw_disc(&mut set_px, e.x, e.y, 6.4, [156, 160, 192, 255]);
        draw_disc(&mut set_px, e.x - 0.3, e.y - 0.4, 5.5, [252, 253, 255, 255]);
        draw_disc(&mut set_px, e.x + 0.5, e.y + 0.2, 3.0, [16, 18, 22, 255]);
        draw_disc(&mut set_px, e.x - 0.3, e.y - 0.7, 0.9, [235, 240, 255, 255]);
    }

    egui::IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}
