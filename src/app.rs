use crate::brain::{
    analyze_clipboard, format_duration, parse_command, parse_duration_secs, random_quip, truncate,
    BubbleTab, CommandOutcome, ContextBrain, QuickAction, SpeechBubble,
};
use crate::character::{ClippyCharacter, ClippyMood};
use crate::context::{play_notification_chime, ActiveWindowInfo, ContextEvent, ContextWatcher};
use crate::storage::{AppState, NoteItem, PersonalityMode, ReminderItem};
use crate::updater::{
    check_for_updates_async, download_installer_async, launch_installer, UpdateEvent,
    CURRENT_VERSION,
};
use chrono::Local;
use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, Pos2, Rect, Sense, Stroke, Vec2};
use std::collections::VecDeque;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const EXPANDED_SIZE: [f32; 2] = [365.0, 505.0];
const COLLAPSED_SIZE: [f32; 2] = [150.0, 175.0];

const PARCHMENT_BG: Color32 = Color32::from_rgb(255, 255, 204);
const PARCHMENT_HEADER: Color32 = Color32::from_rgb(240, 234, 174);
const PARCHMENT_HOVER: Color32 = Color32::from_rgb(235, 228, 166);
const PARCHMENT_BORDER: Color32 = Color32::from_rgb(58, 53, 32);
const INK_DARK: Color32 = Color32::from_rgb(32, 29, 18);
const INK_MUTED: Color32 = Color32::from_rgb(104, 95, 64);
const CLIPPY_BLUE: Color32 = Color32::from_rgb(20, 72, 176);

struct ActiveTimer {
    title: String,
    total_secs: u64,
    remaining_secs: f32,
    paused: bool,
}

pub struct ClippyApp {
    state: AppState,
    watcher: ContextWatcher,
    brain: ContextBrain,
    character: ClippyCharacter,

    update_tx: mpsc::Sender<UpdateEvent>,
    update_rx: mpsc::Receiver<UpdateEvent>,
    update_busy: bool,

    bubble: SpeechBubble,
    bubble_open: bool,
    active_tab: BubbleTab,
    mood: ClippyMood,
    mood_reset_at: Option<Instant>,
    sleeping_manual: bool,
    sleeping_idle: bool,

    command_input: String,
    new_note_input: String,
    custom_timer_input: String,
    reminder_dur_input: String,
    reminder_label_input: String,

    active_timer: Option<ActiveTimer>,
    active_window: Option<ActiveWindowInfo>,
    clipboard_history: VecDeque<String>,

    last_frame: Instant,
    work_streak_start: Instant,
    last_break_nudge: Option<Instant>,
}

impl ClippyApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let state = AppState::load();
        configure_visuals(&cc.egui_ctx);

        let watcher = ContextWatcher::spawn(
            cc.egui_ctx.clone(),
            state.watch_windows,
            state.watch_clipboard,
        );
        let (update_tx, update_rx) = mpsc::channel();
        let bubble = SpeechBubble::welcome(state.personality);
        let mood = bubble.mood;
        let now = Instant::now();

        Self {
            state,
            watcher,
            brain: ContextBrain::default(),
            character: ClippyCharacter::default(),
            update_tx,
            update_rx,
            update_busy: false,
            bubble,
            bubble_open: true,
            active_tab: BubbleTab::Assistant,
            mood,
            mood_reset_at: Some(now + Duration::from_secs(6)),
            sleeping_manual: false,
            sleeping_idle: false,
            command_input: String::new(),
            new_note_input: String::new(),
            custom_timer_input: "15m".into(),
            reminder_dur_input: "10m".into(),
            reminder_label_input: String::new(),
            active_timer: None,
            active_window: None,
            clipboard_history: VecDeque::new(),
            last_frame: now,
            work_streak_start: now,
            last_break_nudge: None,
        }
    }

    fn is_sleeping(&self) -> bool {
        self.sleeping_manual || self.sleeping_idle
    }

    fn set_bubble_open(&mut self, ctx: &egui::Context, open: bool) {
        if self.bubble_open != open {
            self.bubble_open = open;
            let size = if open { EXPANDED_SIZE } else { COLLAPSED_SIZE };
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::from(size)));
        }
    }

    fn show_bubble(&mut self, ctx: &egui::Context, bubble: SpeechBubble) {
        let new_mood = bubble.mood;
        self.bubble = bubble;
        self.active_tab = BubbleTab::Assistant;
        self.set_mood(new_mood, Some(Duration::from_secs(8)));
        self.character.trigger_pop();
        self.set_bubble_open(ctx, true);
    }

    fn set_mood(&mut self, mood: ClippyMood, hold: Option<Duration>) {
        self.mood = mood;
        if mood == ClippyMood::Celebrating {
            self.character.trigger_confetti();
        }
        self.mood_reset_at = hold.map(|d| Instant::now() + d);
    }

    fn start_timer(&mut self, seconds: u64, title: String) {
        self.active_timer = Some(ActiveTimer {
            title,
            total_secs: seconds.max(1),
            remaining_secs: seconds.max(1) as f32,
            paused: false,
        });
        self.sleeping_manual = false;
        self.mood = ClippyMood::Focusing;
        self.mood_reset_at = None;
    }

    fn add_note(&mut self, text: String) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        let id = self.state.alloc_id();
        self.state.notes.insert(
            0,
            NoteItem {
                id,
                text: trimmed.to_string(),
                done: false,
                created_at: Local::now().format("%H:%M").to_string(),
            },
        );
        self.state.save();
    }

    fn append_scratchpad(&mut self, text: &str) {
        if !self.state.scratchpad.is_empty() && !self.state.scratchpad.ends_with('\n') {
            self.state.scratchpad.push_str("\n\n");
        }
        self.state.scratchpad.push_str(text);
        self.state.save();
    }

    fn add_reminder(&mut self, seconds: u64, label: String) {
        let id = self.state.alloc_id();
        let fire_at_unix = Local::now().timestamp() + seconds as i64;
        self.state.reminders.push(ReminderItem {
            id,
            label,
            fire_at_unix,
        });
        self.state.reminders.sort_by_key(|r| r.fire_at_unix);
        self.state.save();
    }

    fn execute_quick_action(&mut self, ctx: &egui::Context, action: QuickAction) {
        match action {
            QuickAction::CopyText { text, .. } => {
                let _ = self.watcher.copy_text_quietly(&text);
                self.show_bubble(
                    ctx,
                    SpeechBubble {
                        title: "Copied!".into(),
                        body: format!("Copied to clipboard:\n{}", truncate(&text, 120)),
                        mood: ClippyMood::Celebrating,
                        actions: vec![QuickAction::Dismiss {
                            label: "Awesome".into(),
                        }],
                        color_swatch: None,
                    },
                );
            }
            QuickAction::SaveNote { text, .. } => {
                self.add_note(text.clone());
                self.show_bubble(
                    ctx,
                    SpeechBubble {
                        title: "Saved to Notes".into(),
                        body: format!("Added \"{}\" to your checklist.", truncate(&text, 80)),
                        mood: ClippyMood::Writing,
                        actions: vec![QuickAction::OpenTab {
                            label: "View Notes".into(),
                            tab: BubbleTab::Notes,
                        }],
                        color_swatch: None,
                    },
                );
            }
            QuickAction::AppendScratchpad { text, .. } => {
                self.append_scratchpad(&text);
                self.active_tab = BubbleTab::Notes;
                self.set_mood(ClippyMood::Writing, Some(Duration::from_secs(4)));
            }
            QuickAction::StartTimer {
                seconds, title, ..
            } => {
                self.start_timer(seconds, title.clone());
                self.show_bubble(
                    ctx,
                    SpeechBubble {
                        title: "Focus Mode Active!".into(),
                        body: format!(
                            "\"{title}\" started for {}. I'll keep watch and chime when it finishes.",
                            format_duration(seconds)
                        ),
                        mood: ClippyMood::Focusing,
                        actions: vec![QuickAction::OpenTab {
                            label: "Open Timers".into(),
                            tab: BubbleTab::Timers,
                        }],
                        color_swatch: None,
                    },
                );
            }
            QuickAction::OpenTab { tab, .. } => {
                self.active_tab = tab;
                self.set_bubble_open(ctx, true);
            }
            QuickAction::TriggerQuip { .. } => {
                let quip = random_quip(self.state.personality);
                self.show_bubble(ctx, quip);
            }
            QuickAction::CheckUpdates { .. } => {
                self.start_update_check(ctx);
            }
            QuickAction::DownloadAndInstallUpdate { url, .. } => {
                self.start_update_download(ctx, url);
            }
            QuickAction::Dismiss { .. } => {
                self.set_bubble_open(ctx, false);
            }
        }
    }

    fn start_update_check(&mut self, ctx: &egui::Context) {
        if self.update_busy {
            return;
        }
        self.update_busy = true;
        self.show_bubble(
            ctx,
            SpeechBubble {
                title: "Checking for Updates…".into(),
                body: format!(
                    "Currently running Personal Clippy v{CURRENT_VERSION}. Checking GitHub for the latest release…"
                ),
                mood: ClippyMood::Thinking,
                actions: vec![],
                color_swatch: None,
            },
        );
        check_for_updates_async(ctx.clone(), self.update_tx.clone());
    }

    fn start_update_download(&mut self, ctx: &egui::Context, url: String) {
        if self.update_busy {
            return;
        }
        self.update_busy = true;
        self.show_bubble(
            ctx,
            SpeechBubble {
                title: "Downloading Update…".into(),
                body: "Fetching the latest Windows installer from GitHub. I'll launch Setup automatically once it's ready!"
                    .into(),
                mood: ClippyMood::Thinking,
                actions: vec![],
                color_swatch: None,
            },
        );
        download_installer_async(ctx.clone(), url, self.update_tx.clone());
    }

    fn submit_command(&mut self, ctx: &egui::Context) {
        let raw = std::mem::take(&mut self.command_input);
        match parse_command(&raw, self.state.personality) {
            CommandOutcome::Speak(bubble) => self.show_bubble(ctx, bubble),
            CommandOutcome::StartTimer {
                seconds,
                title,
                reply,
            } => {
                self.start_timer(seconds, title);
                self.show_bubble(ctx, reply);
            }
            CommandOutcome::AddReminder {
                seconds,
                label,
                reply,
            } => {
                self.add_reminder(seconds, label);
                self.show_bubble(ctx, reply);
            }
            CommandOutcome::AddNote { text, reply } => {
                self.add_note(text);
                self.show_bubble(ctx, reply);
            }
            CommandOutcome::CopyToClipboard { text, reply } => {
                let _ = self.watcher.copy_text_quietly(&text);
                self.show_bubble(ctx, reply);
            }
            CommandOutcome::ToggleSleep => {
                self.sleeping_manual = !self.sleeping_manual;
                if self.sleeping_manual {
                    self.set_bubble_open(ctx, false);
                } else {
                    self.show_bubble(
                        ctx,
                        SpeechBubble {
                            title: "Good morning!".into(),
                            body: "I'm awake and ready to help again!".into(),
                            mood: ClippyMood::Alert,
                            actions: vec![],
                            color_swatch: None,
                        },
                    );
                }
            }
            CommandOutcome::CheckForUpdates => {
                self.start_update_check(ctx);
            }
        }
    }

    fn poll_background_events(&mut self, ctx: &egui::Context, dt: f32) {
        let now = Instant::now();

        // 0. Drain background updater events
        while let Ok(ev) = self.update_rx.try_recv() {
            self.update_busy = false;
            match ev {
                UpdateEvent::CheckFinished(Ok(info)) => {
                    if info.is_newer {
                        self.show_bubble(
                            ctx,
                            SpeechBubble {
                                title: "Update Available!".into(),
                                body: format!(
                                    "A new version of Personal Clippy is ready on GitHub!\nCurrent: v{CURRENT_VERSION}  →  Latest: v{}",
                                    info.latest_version
                                ),
                                mood: ClippyMood::Alert,
                                actions: vec![
                                    QuickAction::DownloadAndInstallUpdate {
                                        label: format!(
                                            "Download & Install v{}",
                                            info.latest_version
                                        ),
                                        url: info.download_url,
                                    },
                                    QuickAction::Dismiss {
                                        label: "Maybe later".into(),
                                    },
                                ],
                                color_swatch: None,
                            },
                        );
                    } else {
                        self.show_bubble(
                            ctx,
                            SpeechBubble {
                                title: "You're Up to Date!".into(),
                                body: format!(
                                    "Personal Clippy v{CURRENT_VERSION} matches the latest version on GitHub (v{}).",
                                    info.latest_version
                                ),
                                mood: ClippyMood::Celebrating,
                                actions: vec![
                                    QuickAction::DownloadAndInstallUpdate {
                                        label: "Reinstall latest from GitHub anyway".into(),
                                        url: info.download_url,
                                    },
                                    QuickAction::Dismiss {
                                        label: "Awesome, thanks!".into(),
                                    },
                                ],
                                color_swatch: None,
                            },
                        );
                    }
                }
                UpdateEvent::CheckFinished(Err(err)) => {
                    self.show_bubble(
                        ctx,
                        SpeechBubble {
                            title: "Update Check Failed".into(),
                            body: format!("Couldn't check GitHub for updates:\n{err}"),
                            mood: ClippyMood::Thinking,
                            actions: vec![
                                QuickAction::CheckUpdates {
                                    label: "Try again".into(),
                                },
                                QuickAction::Dismiss {
                                    label: "Dismiss".into(),
                                },
                            ],
                            color_swatch: None,
                        },
                    );
                }
                UpdateEvent::DownloadFinished(Ok(installer_path)) => {
                    self.state.save();
                    match launch_installer(&installer_path) {
                        Ok(()) => {
                            // Close Clippy so NSIS Setup can cleanly replace personal-clippy.exe
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        Err(err) => {
                            self.show_bubble(
                                ctx,
                                SpeechBubble {
                                    title: "Couldn't Launch Installer".into(),
                                    body: format!(
                                        "{err}\nSaved to: {}",
                                        installer_path.display()
                                    ),
                                    mood: ClippyMood::Thinking,
                                    actions: vec![QuickAction::Dismiss {
                                        label: "Dismiss".into(),
                                    }],
                                    color_swatch: None,
                                },
                            );
                        }
                    }
                }
                UpdateEvent::DownloadFinished(Err(err)) => {
                    self.show_bubble(
                        ctx,
                        SpeechBubble {
                            title: "Download Failed".into(),
                            body: format!("Couldn't download the update:\n{err}"),
                            mood: ClippyMood::Thinking,
                            actions: vec![
                                QuickAction::CheckUpdates {
                                    label: "Check again".into(),
                                },
                                QuickAction::Dismiss {
                                    label: "Dismiss".into(),
                                },
                            ],
                            color_swatch: None,
                        },
                    );
                }
            }
        }

        // 1. Drain ContextWatcher events
        while let Ok(event) = self.watcher.rx.try_recv() {
            match event {
                ContextEvent::ActiveWindowChanged(info) => {
                    let focus_running = self
                        .active_timer
                        .as_ref()
                        .map(|t| !t.paused)
                        .unwrap_or(false);
                    if !self.is_sleeping() {
                        if let Some(bubble) = self.brain.react_to_window(
                            &info.process_name,
                            &info.window_title,
                            self.state.personality,
                            focus_running,
                        ) {
                            self.show_bubble(ctx, bubble);
                        }
                    }
                    self.active_window = Some(info);
                }
                ContextEvent::ClipboardTextChanged(text) => {
                    // Maintain session clipboard history (dedup + cap at 15)
                    self.clipboard_history.retain(|item| item != &text);
                    self.clipboard_history.push_front(text.clone());
                    while self.clipboard_history.len() > 15 {
                        self.clipboard_history.pop_back();
                    }

                    if !self.is_sleeping() {
                        if let Some(bubble) = analyze_clipboard(&text, self.state.personality) {
                            self.show_bubble(ctx, bubble);
                        }
                    }
                }
                ContextEvent::IdleSeconds(idle_secs) => {
                    if idle_secs >= 300 {
                        self.sleeping_idle = true;
                        self.work_streak_start = now;
                    } else {
                        if idle_secs >= 120 {
                            self.work_streak_start = now;
                        }
                        self.sleeping_idle = false;
                    }
                }
            }
        }

        // 2. Tick active focus timer
        let mut timer_done_title = None;
        if let Some(timer) = self.active_timer.as_mut() {
            if !timer.paused {
                timer.remaining_secs -= dt;
                if timer.remaining_secs <= 0.0 {
                    timer_done_title = Some(timer.title.clone());
                }
            }
        }
        if let Some(title) = timer_done_title {
            self.active_timer = None;
            if self.state.sound_enabled {
                play_notification_chime();
            }
            self.show_bubble(
                ctx,
                SpeechBubble {
                    title: "Time's Up!".into(),
                    body: format!("Woohoo! \"{title}\" is complete. Great focus session!"),
                    mood: ClippyMood::Celebrating,
                    actions: vec![
                        QuickAction::StartTimer {
                            label: "Take a 5m break".into(),
                            seconds: 5 * 60,
                            title: "Short Break".into(),
                        },
                        QuickAction::StartTimer {
                            label: "Start another 25m sprint".into(),
                            seconds: 25 * 60,
                            title: "Focus Sprint".into(),
                        },
                        QuickAction::Dismiss {
                            label: "Dismiss".into(),
                        },
                    ],
                    color_swatch: None,
                },
            );
        }

        // 3. Check due reminders
        let now_unix = Local::now().timestamp();
        let mut due = Vec::new();
        self.state.reminders.retain(|r| {
            if r.fire_at_unix <= now_unix {
                due.push(r.label.clone());
                false
            } else {
                true
            }
        });
        if !due.is_empty() {
            self.state.save();
            if self.state.sound_enabled {
                play_notification_chime();
            }
            let body = if due.len() == 1 {
                format!("Reminder: {}", due[0])
            } else {
                format!("Reminders:\n• {}", due.join("\n• "))
            };
            self.show_bubble(
                ctx,
                SpeechBubble {
                    title: "Ding! Reminder".into(),
                    body,
                    mood: ClippyMood::Alert,
                    actions: vec![QuickAction::Dismiss {
                        label: "Got it!".into(),
                    }],
                    color_swatch: None,
                },
            );
        }

        // 4. Continuous-work break nudge (every 50 minutes of uninterrupted active work)
        if self.state.break_nudges_enabled && !self.is_sleeping() {
            let worked = now.duration_since(self.work_streak_start);
            let nudge_ok = self
                .last_break_nudge
                .map(|last| now.duration_since(last) >= Duration::from_secs(50 * 60))
                .unwrap_or(true);
            if worked >= Duration::from_secs(50 * 60) && nudge_ok {
                self.last_break_nudge = Some(now);
                self.work_streak_start = now;
                self.show_bubble(
                    ctx,
                    SpeechBubble {
                        title: "Break Check!".into(),
                        body: "You've been going strong for ~50 minutes! Want to take a quick 5-minute stretch and water break?"
                            .into(),
                        mood: ClippyMood::Curious,
                        actions: vec![
                            QuickAction::StartTimer {
                                label: "Start 5m break timer".into(),
                                seconds: 5 * 60,
                                title: "Stretch Break".into(),
                            },
                            QuickAction::Dismiss {
                                label: "Maybe later".into(),
                            },
                        ],
                        color_swatch: None,
                    },
                );
            }
        }

        // 5. Reset transient mood back to baseline (Focusing / Sleeping / Idle)
        if let Some(reset_at) = self.mood_reset_at {
            if now >= reset_at {
                self.mood_reset_at = None;
                self.mood = if self.is_sleeping() {
                    ClippyMood::Sleeping
                } else if self.active_timer.as_ref().is_some_and(|t| !t.paused) {
                    ClippyMood::Focusing
                } else {
                    ClippyMood::Idle
                };
            }
        }
    }

    fn effective_mood(&self) -> ClippyMood {
        if self.is_sleeping() {
            ClippyMood::Sleeping
        } else if self.mood_reset_at.is_some() {
            self.mood
        } else if self.active_timer.as_ref().is_some_and(|t| !t.paused) {
            ClippyMood::Focusing
        } else {
            self.mood
        }
    }

    fn focus_progress(&self) -> Option<f32> {
        self.active_timer.as_ref().map(|t| {
            let elapsed = (t.total_secs as f32 - t.remaining_secs).max(0.0);
            (elapsed / t.total_secs as f32).clamp(0.0, 1.0)
        })
    }

    fn draw_speech_bubble(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let bubble_frame = Frame::new()
            .fill(PARCHMENT_BG)
            .stroke(Stroke::new(1.6_f32, PARCHMENT_BORDER))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(10))
            .shadow(egui::Shadow {
                offset: [2, 4],
                blur: 10,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(20, 18, 12, 70),
            });

        let response = bubble_frame.show(ui, |ui| {
            ui.set_min_width(328.0);
            ui.set_max_width(328.0);
            ui.set_min_height(312.0);
            ui.set_max_height(312.0);

            // Header bar: left drag handle + right action buttons (NO overlapping hitboxes!)
            ui.horizontal(|ui| {
                let drag_width = (ui.available_width() - 58.0).max(120.0);
                let (drag_rect, drag_resp) =
                    ui.allocate_exact_size(Vec2::new(drag_width, 22.0), Sense::drag());

                // Paint title + live timer inside the non-overlapping drag handle
                let mut header_text = "📎 Personal Clippy".to_string();
                if let Some(timer) = &self.active_timer {
                    let rem = timer.remaining_secs.ceil().max(0.0) as u64;
                    header_text.push_str(&format!("   ⏱ {}", format_duration(rem)));
                }
                ui.painter().text(
                    drag_rect.left_center() + Vec2::new(2.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    header_text,
                    egui::FontId::proportional(13.0),
                    INK_DARK,
                );

                if drag_resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::Grab);
                }
                if drag_resp.dragged_by(egui::PointerButton::Primary)
                    && ui.input(|i| i.pointer.delta().length() > 1.0)
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }

                // Right-side buttons: completely separate from drag_rect
                let sleep_icon = if self.sleeping_manual { "☀" } else { "🌙" };
                let sleep_btn = ui
                    .add(egui::Button::new(egui::RichText::new(sleep_icon).size(12.0)).min_size(Vec2::new(24.0, 22.0)))
                    .on_hover_text("Toggle Do Not Disturb / Sleep")
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if sleep_btn.clicked() {
                    self.sleeping_manual = !self.sleeping_manual;
                    if self.sleeping_manual {
                        self.set_bubble_open(ctx, false);
                    }
                }

                let close_btn = ui
                    .add(egui::Button::new(egui::RichText::new("×").strong().size(13.0)).min_size(Vec2::new(24.0, 22.0)))
                    .on_hover_text("Collapse to Clippy")
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if close_btn.clicked() {
                    self.set_bubble_open(ctx, false);
                }
            });

            // Tab bar
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                for (tab, label) in [
                    (BubbleTab::Assistant, "Assistant"),
                    (BubbleTab::Notes, "Notes"),
                    (BubbleTab::Timers, "Timers"),
                    (BubbleTab::Context, "Context"),
                ] {
                    let selected = self.active_tab == tab;
                    let fill = if selected {
                        PARCHMENT_HEADER
                    } else {
                        Color32::TRANSPARENT
                    };
                    let btn = egui::Button::new(
                        egui::RichText::new(label)
                            .size(12.0)
                            .strong()
                            .color(if selected { INK_DARK } else { INK_MUTED }),
                    )
                    .fill(fill)
                    .stroke(if selected {
                        Stroke::new(1.0_f32, PARCHMENT_BORDER)
                    } else {
                        Stroke::NONE
                    })
                    .corner_radius(CornerRadius::same(6));
                    if ui
                        .add(btn)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.active_tab = tab;
                    }
                }
            });

            ui.separator();

            // Tab body
            match self.active_tab {
                BubbleTab::Assistant => self.draw_assistant_tab(ui, ctx),
                BubbleTab::Notes => self.draw_notes_tab(ui),
                BubbleTab::Timers => self.draw_timers_tab(ui),
                BubbleTab::Context => self.draw_context_tab(ui, ctx),
            }
        });

        // Draw classic speech-bubble tail pointing down toward Clippy
        let rect = response.response.rect;
        let tail_x = rect.center().x + 12.0;
        let tail_y = rect.bottom();
        let pts = vec![
            Pos2::new(tail_x - 12.0, tail_y - 1.5),
            Pos2::new(tail_x + 10.0, tail_y - 1.5),
            Pos2::new(tail_x - 2.0, tail_y + 16.0),
        ];
        ui.painter().add(egui::Shape::convex_polygon(
            pts.clone(),
            PARCHMENT_BG,
            Stroke::NONE,
        ));
        ui.painter().line_segment([pts[0], pts[2]], Stroke::new(1.6_f32, PARCHMENT_BORDER));
        ui.painter().line_segment([pts[1], pts[2]], Stroke::new(1.6_f32, PARCHMENT_BORDER));
    }

    fn draw_assistant_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut pending_action = None;

        egui::ScrollArea::vertical()
            .id_salt("assistant_scroll")
            .min_scrolled_height(198.0)
            .max_height(198.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new(&self.bubble.title)
                        .strong()
                        .size(14.0)
                        .color(INK_DARK),
                );
                ui.add_space(4.0);

                if let Some([r, g, b]) = self.bubble.color_swatch {
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(28.0, 18.0), Sense::hover());
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(4),
                            Color32::from_rgb(r, g, b),
                        );
                        ui.painter().rect_stroke(
                            rect,
                            CornerRadius::same(4),
                            Stroke::new(1.0_f32, PARCHMENT_BORDER),
                            egui::StrokeKind::Outside,
                        );
                        ui.label(
                            egui::RichText::new(format!("#{r:02X}{g:02X}{b:02X}"))
                                .monospace()
                                .color(INK_DARK),
                        );
                    });
                    ui.add_space(4.0);
                }

                ui.label(
                    egui::RichText::new(&self.bubble.body)
                        .size(12.5)
                        .color(INK_DARK),
                );
                ui.add_space(8.0);

                // Classic Office '97 blue-bulleted quick actions
                for action in &self.bubble.actions {
                    let btn = egui::Button::new(
                        egui::RichText::new(format!("●  {}", action.label()))
                            .size(12.0)
                            .color(CLIPPY_BLUE),
                    )
                    .fill(Color32::from_rgba_unmultiplied(240, 234, 174, 90))
                    .stroke(Stroke::new(0.6_f32, Color32::from_rgba_unmultiplied(160, 148, 98, 120)))
                    .corner_radius(CornerRadius::same(5))
                    .min_size(Vec2::new(ui.available_width() - 4.0, 24.0))
                    .wrap();
                    let resp = ui
                        .add(btn)
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if resp.clicked() {
                        pending_action = Some(action.clone());
                    }
                }
            });

        if let Some(action) = pending_action {
            self.execute_quick_action(ctx, action);
        }

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let resp = ui.add_sized(
                [264.0, 24.0],
                egui::TextEdit::singleline(&mut self.command_input)
                    .hint_text("Type a command (help, timer 25m, calc 6*7)…"),
            );
            let ask_clicked = ui
                .add(egui::Button::new("Ask").min_size(Vec2::new(48.0, 24.0)))
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked();
            let enter_pressed =
                resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ask_clicked || enter_pressed {
                self.submit_command(ctx);
            }
        });
    }

    fn draw_notes_tab(&mut self, ui: &mut egui::Ui) {
        // Add new todo
        ui.horizontal(|ui| {
            let resp = ui.add_sized(
                [256.0, 22.0],
                egui::TextEdit::singleline(&mut self.new_note_input)
                    .hint_text("Add a quick todo…"),
            );
            let add = ui.button("+ Add").clicked()
                || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
            if add && !self.new_note_input.trim().is_empty() {
                let text = std::mem::take(&mut self.new_note_input);
                self.add_note(text);
                self.set_mood(ClippyMood::Writing, Some(Duration::from_secs(3)));
            }
        });

        ui.add_space(4.0);

        // Todo checklist
        let mut changed = false;
        let mut celebrated = false;
        let mut delete_id = None;

        egui::ScrollArea::vertical()
            .id_salt("notes_scroll")
            .max_height(105.0)
            .show(ui, |ui| {
                if self.state.notes.is_empty() {
                    ui.label(
                        egui::RichText::new("No todos yet — add one above or type `note ...`.")
                            .italics()
                            .size(11.5)
                            .color(INK_MUTED),
                    );
                }
                for item in &mut self.state.notes {
                    ui.horizontal(|ui| {
                        let was_done = item.done;
                        if ui.checkbox(&mut item.done, "").changed() {
                            changed = true;
                            if !was_done && item.done {
                                celebrated = true;
                            }
                        }
                        let mut rt = egui::RichText::new(&item.text).size(12.0).color(INK_DARK);
                        if item.done {
                            rt = rt.strikethrough().color(INK_MUTED);
                        }
                        ui.label(rt);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("🗑").clicked() {
                                delete_id = Some(item.id);
                            }
                        });
                    });
                }
            });

        if let Some(id) = delete_id {
            self.state.notes.retain(|n| n.id != id);
            changed = true;
        }
        if celebrated {
            self.set_mood(ClippyMood::Celebrating, Some(Duration::from_secs(3)));
        }
        if changed {
            self.state.save();
        }

        ui.separator();

        // Scratchpad header & quick clipboard buttons
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Scratchpad")
                    .strong()
                    .size(12.0)
                    .color(INK_DARK),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Clear").clicked() {
                    self.state.scratchpad.clear();
                    self.state.save();
                }
                if ui.small_button("Copy").clicked() {
                    let _ = self.watcher.copy_text_quietly(&self.state.scratchpad);
                }
                if ui.small_button("Paste").clicked() {
                    if let Some(clip) = self.watcher.read_clipboard_text() {
                        self.append_scratchpad(&clip);
                    }
                }
            });
        });

        egui::ScrollArea::vertical()
            .id_salt("scratchpad_scroll")
            .max_height(88.0)
            .show(ui, |ui| {
                if ui
                    .add(
                        egui::TextEdit::multiline(&mut self.state.scratchpad)
                            .desired_width(f32::INFINITY)
                            .desired_rows(4)
                            .hint_text("Draft thoughts, snippets, or one-liners here (auto-saved)…"),
                    )
                    .changed()
                {
                    self.state.save();
                }
            });
    }

    fn draw_timers_tab(&mut self, ui: &mut egui::Ui) {
        // Active timer status
        if let Some(timer) = self.active_timer.as_mut() {
            let rem = timer.remaining_secs.ceil().max(0.0) as u64;
            let progress = ((timer.total_secs as f32 - timer.remaining_secs)
                / timer.total_secs as f32)
                .clamp(0.0, 1.0);
            let mut stop_clicked = false;

            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(&timer.title)
                        .strong()
                        .size(13.0)
                        .color(INK_DARK),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Stop").clicked() {
                        stop_clicked = true;
                    }
                    let toggle_lbl = if timer.paused { "Resume" } else { "Pause" };
                    if ui.small_button(toggle_lbl).clicked() {
                        timer.paused = !timer.paused;
                    }
                });
            });
            ui.label(
                egui::RichText::new(format_duration(rem))
                    .monospace()
                    .strong()
                    .size(20.0)
                    .color(Color32::from_rgb(38, 118, 68)),
            );
            ui.add(egui::ProgressBar::new(progress).desired_height(8.0));

            if stop_clicked {
                self.active_timer = None;
                self.mood = ClippyMood::Idle;
            }
        } else {
            ui.label(
                egui::RichText::new("Focus Timer Presets")
                    .strong()
                    .size(12.5)
                    .color(INK_DARK),
            );
            ui.horizontal(|ui| {
                for (lbl, secs, title) in [
                    ("5m", 5 * 60, "Quick Break"),
                    ("15m", 15 * 60, "Mini Sprint"),
                    ("25m", 25 * 60, "Pomodoro"),
                    ("45m", 45 * 60, "Deep Work"),
                ] {
                    if ui.button(lbl).clicked() {
                        self.start_timer(secs, title.into());
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.add_sized(
                    [90.0, 22.0],
                    egui::TextEdit::singleline(&mut self.custom_timer_input)
                        .hint_text("e.g. 20m"),
                );
                if ui.button("Start Custom").clicked() {
                    if let Some(secs) = parse_duration_secs(&self.custom_timer_input) {
                        self.start_timer(secs, "Focus Timer".into());
                    }
                }
            });
        }

        ui.separator();

        // Reminders
        ui.label(
            egui::RichText::new("Reminders")
                .strong()
                .size(12.5)
                .color(INK_DARK),
        );
        ui.horizontal(|ui| {
            ui.add_sized(
                [52.0, 22.0],
                egui::TextEdit::singleline(&mut self.reminder_dur_input).hint_text("10m"),
            );
            let resp = ui.add_sized(
                [195.0, 22.0],
                egui::TextEdit::singleline(&mut self.reminder_label_input)
                    .hint_text("Remind me to…"),
            );
            let add = ui.button("Set").clicked()
                || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
            if add {
                if let Some(secs) = parse_duration_secs(&self.reminder_dur_input) {
                    let label = if self.reminder_label_input.trim().is_empty() {
                        "Check in!".into()
                    } else {
                        std::mem::take(&mut self.reminder_label_input)
                    };
                    self.add_reminder(secs, label);
                }
            }
        });

        let now_unix = Local::now().timestamp();
        let mut del_rem = None;
        egui::ScrollArea::vertical()
            .id_salt("reminders_scroll")
            .max_height(88.0)
            .show(ui, |ui| {
                if self.state.reminders.is_empty() {
                    ui.label(
                        egui::RichText::new("No upcoming reminders.")
                            .italics()
                            .size(11.5)
                            .color(INK_MUTED),
                    );
                }
                for rem in &self.state.reminders {
                    let left = (rem.fire_at_unix - now_unix).max(0) as u64;
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("🔔 {} — {}", format_duration(left), rem.label))
                                .size(12.0)
                                .color(INK_DARK),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("×").clicked() {
                                del_rem = Some(rem.id);
                            }
                        });
                    });
                }
            });
        if let Some(id) = del_rem {
            self.state.reminders.retain(|r| r.id != id);
            self.state.save();
        }
    }

    fn draw_context_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut settings_changed = false;

        // Active window info
        let win_text = match &self.active_window {
            Some(w) => format!("{} — {}", w.process_name, truncate(&w.window_title, 34)),
            None => "Listening for active window…".into(),
        };
        ui.label(
            egui::RichText::new(format!("Active: {win_text}"))
                .size(11.5)
                .color(INK_MUTED),
        );
        ui.add_space(4.0);

        // Toggles
        ui.horizontal(|ui| {
            if ui
                .checkbox(&mut self.state.watch_windows, "Window Watcher")
                .changed()
            {
                settings_changed = true;
            }
            if ui
                .checkbox(&mut self.state.watch_clipboard, "Clipboard Inspector")
                .changed()
            {
                settings_changed = true;
            }
        });
        ui.horizontal(|ui| {
            if ui
                .checkbox(&mut self.state.sound_enabled, "Chime Sound")
                .changed()
            {
                settings_changed = true;
            }
            if ui
                .checkbox(&mut self.state.break_nudges_enabled, "Break Nudges")
                .changed()
            {
                settings_changed = true;
            }
        });

        // Personality selector
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Personality:").size(12.0).color(INK_DARK));
            for mode in [
                PersonalityMode::Classic,
                PersonalityMode::Helpful,
                PersonalityMode::Sassy,
            ] {
                if ui
                    .selectable_value(&mut self.state.personality, mode, mode.label())
                    .changed()
                {
                    settings_changed = true;
                }
            }
        });

        if settings_changed {
            self.watcher
                .set_flags(self.state.watch_windows, self.state.watch_clipboard);
            self.state.save();
        }

        // Version & GitHub Updater row
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("Version: v{CURRENT_VERSION}"))
                    .size(11.5)
                    .color(INK_MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let lbl = if self.update_busy {
                    "Checking…"
                } else {
                    "🔄 Check for Updates"
                };
                let btn = ui
                    .add_enabled(!self.update_busy, egui::Button::new(lbl).small())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if btn.clicked() {
                    self.start_update_check(ctx);
                }
            });
        });

        ui.separator();

        // Session clipboard history
        ui.label(
            egui::RichText::new("Session Clipboard History")
                .strong()
                .size(12.0)
                .color(INK_DARK),
        );
        let mut copy_item = None;
        let mut stash_item = None;
        egui::ScrollArea::vertical()
            .id_salt("clip_hist_scroll")
            .max_height(78.0)
            .show(ui, |ui| {
                if self.clipboard_history.is_empty() {
                    ui.label(
                        egui::RichText::new("Copy text anywhere to see it here.")
                            .italics()
                            .size(11.5)
                            .color(INK_MUTED),
                    );
                }
                for item in &self.clipboard_history {
                    let preview = truncate(&item.replace('\n', " ↵ "), 34);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(preview).size(11.5).color(INK_DARK));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Stash").clicked() {
                                stash_item = Some(item.clone());
                            }
                            if ui.small_button("Copy").clicked() {
                                copy_item = Some(item.clone());
                            }
                        });
                    });
                }
            });
        if let Some(txt) = copy_item {
            let _ = self.watcher.copy_text_quietly(&txt);
        }
        if let Some(txt) = stash_item {
            self.append_scratchpad(&txt);
            self.active_tab = BubbleTab::Notes;
        }
    }

    fn draw_clippy_area(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let size = if self.bubble_open {
            Vec2::new(340.0, 145.0)
        } else {
            Vec2::new(132.0, 156.0)
        };
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());

        let mood = self.effective_mood();
        let focus_prog = self.focus_progress();

        // Draw Clippy centered in the right-center when expanded, or full rect when collapsed
        let char_rect = if self.bubble_open {
            Rect::from_center_size(rect.center() + Vec2::new(28.0, 0.0), Vec2::new(138.0, 138.0))
        } else {
            rect
        };
        self.character.draw(ui, char_rect, mood, focus_prog);

        let drag_dist = ui.input(|i| {
            i.pointer
                .press_origin()
                .zip(i.pointer.interact_pos())
                .map(|(a, b)| a.distance(b))
                .unwrap_or(0.0)
        });

        if response.dragged_by(egui::PointerButton::Primary) && drag_dist > 4.0 {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        } else if response.clicked() {
            if self.sleeping_manual {
                self.sleeping_manual = false;
            }
            if !self.bubble_open {
                self.set_bubble_open(ctx, true);
                self.character.trigger_pop();
            } else {
                let quip = random_quip(self.state.personality);
                self.show_bubble(ctx, quip);
            }
        }

        // Right-click context menu on Clippy
        response.context_menu(|ui| {
            let toggle_txt = if self.bubble_open {
                "Hide Speech Bubble"
            } else {
                "Open Speech Bubble"
            };
            if ui.button(toggle_txt).clicked() {
                self.set_bubble_open(ctx, !self.bubble_open);
                ui.close_menu();
            }
            if ui.button("Start 25m Focus Sprint").clicked() {
                self.start_timer(25 * 60, "Focus Sprint".into());
                self.set_bubble_open(ctx, true);
                self.active_tab = BubbleTab::Timers;
                ui.close_menu();
            }
            if ui.button("Party Confetti!").clicked() {
                self.set_mood(ClippyMood::Celebrating, Some(Duration::from_secs(4)));
                ui.close_menu();
            }
            let sleep_lbl = if self.sleeping_manual {
                "Wake Up Clippy"
            } else {
                "Sleep (Do Not Disturb)"
            };
            if ui.button(sleep_lbl).clicked() {
                self.sleeping_manual = !self.sleeping_manual;
                if self.sleeping_manual {
                    self.set_bubble_open(ctx, false);
                }
                ui.close_menu();
            }
            if ui.button("Check for Updates…").clicked() {
                self.start_update_check(ctx);
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Quit Personal Clippy").clicked() {
                self.state.save();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    }
}

impl eframe::App for ClippyApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;

        self.poll_background_events(ctx, dt);
        let mood = self.effective_mood();
        self.character.update(dt, mood);

        egui::CentralPanel::default()
            .frame(Frame::NONE.inner_margin(Margin::symmetric(8, 6)))
            .show(ctx, |ui| {
                if self.bubble_open {
                    self.draw_speech_bubble(ui, ctx);
                    ui.add_space(12.0);
                }
                self.draw_clippy_area(ui, ctx);
            });

        // Smooth 30fps animation cadence while keeping CPU usage tiny
        ctx.request_repaint_after(Duration::from_millis(33));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.state.save();
    }
}

fn configure_visuals(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::light();
    // Keep popups / context menus / tooltips opaque parchment; CentralPanel uses Frame::NONE for transparency
    visuals.window_fill = PARCHMENT_BG;
    visuals.window_stroke = Stroke::new(1.2_f32, PARCHMENT_BORDER);
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.widgets.noninteractive.fg_stroke.color = INK_DARK;
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(246, 240, 190);
    visuals.widgets.inactive.fg_stroke.color = INK_DARK;
    visuals.widgets.hovered.bg_fill = PARCHMENT_HOVER;
    visuals.widgets.active.bg_fill = Color32::from_rgb(224, 214, 148);
    visuals.extreme_bg_color = Color32::from_rgb(255, 255, 238);
    ctx.set_visuals(visuals);
}
