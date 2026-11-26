use crate::character::ClippyMood;
use crate::math_eval::{eval_expression, format_number, try_eval_clipboard_math};
use crate::storage::PersonalityMode;
use chrono::Local;
use rand::Rng;
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BubbleTab {
    Assistant,
    Notes,
    Timers,
    Context,
}

#[derive(Debug, Clone)]
pub enum QuickAction {
    CopyText {
        label: String,
        text: String,
    },
    SaveNote {
        label: String,
        text: String,
    },
    AppendScratchpad {
        label: String,
        text: String,
    },
    StartTimer {
        label: String,
        seconds: u64,
        title: String,
    },
    OpenTab {
        label: String,
        tab: BubbleTab,
    },
    TriggerQuip {
        label: String,
    },
    CheckUpdates {
        label: String,
    },
    DownloadAndInstallUpdate {
        label: String,
        url: String,
    },
    Dismiss {
        label: String,
    },
}

impl QuickAction {
    pub fn label(&self) -> &str {
        match self {
            Self::CopyText { label, .. }
            | Self::SaveNote { label, .. }
            | Self::AppendScratchpad { label, .. }
            | Self::StartTimer { label, .. }
            | Self::OpenTab { label, .. }
            | Self::TriggerQuip { label }
            | Self::CheckUpdates { label }
            | Self::DownloadAndInstallUpdate { label, .. }
            | Self::Dismiss { label } => label,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SpeechBubble {
    pub title: String,
    pub body: String,
    pub mood: ClippyMood,
    pub actions: Vec<QuickAction>,
    pub color_swatch: Option<[u8; 3]>,
}

impl SpeechBubble {
    pub fn welcome(personality: PersonalityMode) -> Self {
        let body = match personality {
            PersonalityMode::Classic => {
                "Hi! I'm Clippy, your personal desktop assistant. It looks like you're getting things done — would you like help?"
            }
            PersonalityMode::Helpful => {
                "Clippy is ready. I can track quick notes, run focus timers, set reminders, and help with whatever you copy."
            }
            PersonalityMode::Sassy => {
                "Guess who's back in pure Rust with zero Electron bloat. Copy some JSON, start a timer, or type a command — I'm watching."
            }
        };
        Self {
            title: "Welcome back!".into(),
            body: body.into(),
            mood: ClippyMood::Alert,
            actions: vec![
                QuickAction::StartTimer {
                    label: "Start a 25m focus sprint".into(),
                    seconds: 25 * 60,
                    title: "Focus Sprint".into(),
                },
                QuickAction::OpenTab {
                    label: "Open Notes & Scratchpad".into(),
                    tab: BubbleTab::Notes,
                },
                QuickAction::TriggerQuip {
                    label: "Give me a tip or joke".into(),
                },
            ],
            color_swatch: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum CommandOutcome {
    Speak(SpeechBubble),
    StartTimer {
        seconds: u64,
        title: String,
        reply: SpeechBubble,
    },
    AddReminder {
        seconds: u64,
        label: String,
        reply: SpeechBubble,
    },
    AddNote {
        text: String,
        reply: SpeechBubble,
    },
    CopyToClipboard {
        text: String,
        reply: SpeechBubble,
    },
    ToggleSleep,
    CheckForUpdates,
}

#[derive(Default)]
pub struct ContextBrain {
    last_rule_fired: HashMap<String, Instant>,
    last_any_window_reaction: Option<Instant>,
}

impl ContextBrain {
    fn can_fire(
        &mut self,
        rule_id: &str,
        rule_cooldown: Duration,
        global_cooldown: Duration,
    ) -> bool {
        let now = Instant::now();
        if let Some(last_any) = self.last_any_window_reaction {
            if now.duration_since(last_any) < global_cooldown {
                return false;
            }
        }
        if let Some(last) = self.last_rule_fired.get(rule_id) {
            if now.duration_since(*last) < rule_cooldown {
                return false;
            }
        }
        self.last_rule_fired.insert(rule_id.to_string(), now);
        self.last_any_window_reaction = Some(now);
        true
    }

    /// Reacts to an active window / application switch (with polite cooldowns).
    pub fn react_to_window(
        &mut self,
        process_name: &str,
        window_title: &str,
        personality: PersonalityMode,
        focus_timer_running: bool,
    ) -> Option<SpeechBubble> {
        let proc_low = process_name.to_lowercase();
        let title_low = window_title.to_lowercase();

        // Never react to Clippy itself or empty titles
        if title_low.is_empty()
            || title_low.contains("personal clippy")
            || proc_low.contains("personal-clippy")
        {
            return None;
        }

        // 1. Focus-mode distraction guard! (short cooldown so it's actually helpful)
        let distraction_sites = [
            "youtube",
            "reddit",
            "twitch",
            "tiktok",
            "netflix",
            "x /",
            "twitter",
            "instagram",
        ];
        if focus_timer_running
            && distraction_sites
                .iter()
                .any(|site| title_low.contains(site))
        {
            if self.can_fire(
                "distraction_guard",
                Duration::from_secs(120),
                Duration::from_secs(20),
            ) {
                let body = match personality {
                    PersonalityMode::Classic => format!(
                        "Ahem! It looks like you wandered into \"{}\" while your focus timer is running. Want to jump back in?",
                        truncate(window_title, 42)
                    ),
                    PersonalityMode::Helpful => format!(
                        "Gentle focus nudge: your timer is still ticking while viewing \"{}\".",
                        truncate(window_title, 42)
                    ),
                    PersonalityMode::Sassy => format!(
                        "Oh, \"{}\" — very productive! Your focus timer is staring at us right now.",
                        truncate(window_title, 42)
                    ),
                };
                return Some(SpeechBubble {
                    title: "Focus Check!".into(),
                    body,
                    mood: ClippyMood::Alert,
                    actions: vec![
                        QuickAction::OpenTab {
                            label: "Check Focus Timer".into(),
                            tab: BubbleTab::Timers,
                        },
                        QuickAction::Dismiss {
                            label: "Just a quick peek, dismiss".into(),
                        },
                    ],
                    color_swatch: None,
                });
            }
            return None;
        }

        // Standard polite cooldowns for ambient window observations
        let rule_cd = Duration::from_secs(600);
        let global_cd = Duration::from_secs(75);

        // 2. Classic "writing a letter" trigger!
        let is_writing = proc_low.contains("winword")
            || proc_low.contains("outlook")
            || proc_low.contains("notepad")
            || title_low.contains("google docs")
            || title_low.contains("gmail")
            || title_low.contains("compose")
            || title_low.contains("notion")
            || title_low.contains("obsidian");

        if is_writing && self.can_fire("writing", rule_cd, global_cd) {
            let body = match personality {
                PersonalityMode::Classic => {
                    "It looks like you're writing a letter! Would you like help, or a scratchpad to draft ideas?"
                }
                PersonalityMode::Helpful => {
                    "Looks like you're drafting something. Need a quick scratchpad or a 20m writing sprint?"
                }
                PersonalityMode::Sassy => {
                    "It looks like you're writing a letter! (Yes, I legally had to say the line.) Need a timer?"
                }
            };
            return Some(SpeechBubble {
                title: "Writing Mode".into(),
                body: body.into(),
                mood: ClippyMood::Writing,
                actions: vec![
                    QuickAction::OpenTab {
                        label: "Open Scratchpad".into(),
                        tab: BubbleTab::Notes,
                    },
                    QuickAction::StartTimer {
                        label: "20m writing sprint".into(),
                        seconds: 20 * 60,
                        title: "Writing Sprint".into(),
                    },
                    QuickAction::Dismiss {
                        label: "I've got this".into(),
                    },
                ],
                color_swatch: None,
            });
        }

        // 3. Coding / IDE trigger!
        let is_coding = proc_low.contains("code")
            || proc_low.contains("cursor")
            || proc_low.contains("rustrover")
            || proc_low.contains("devenv")
            || proc_low.contains("idea")
            || proc_low.contains("zed")
            || title_low.contains("visual studio code")
            || title_low.contains(".rs")
            || title_low.contains(".py")
            || title_low.contains(".ts");

        if is_coding && self.can_fire("coding", rule_cd, global_cd) {
            let rust_bonus = title_low.contains(".rs") || title_low.contains("cargo");
            let body = if rust_bonus {
                "It looks like you're writing Rust! Don't forget to say hi to my strict cousin `cargo clippy`."
            } else {
                match personality {
                    PersonalityMode::Classic => {
                        "It looks like you're writing code! Want to kick off a 25-minute deep work sprint?"
                    }
                    PersonalityMode::Helpful => {
                        "Coding session detected. Copy any JSON, hex color, or error trace and I'll help inspect or stash it."
                    }
                    PersonalityMode::Sassy => {
                        "Coding time! Remember: six hours of debugging can save you five minutes of reading the docs."
                    }
                }
            };
            return Some(SpeechBubble {
                title: "Dev Companion".into(),
                body: body.into(),
                mood: ClippyMood::Curious,
                actions: vec![
                    QuickAction::StartTimer {
                        label: "Start 25m deep-work sprint".into(),
                        seconds: 25 * 60,
                        title: "Coding Sprint".into(),
                    },
                    QuickAction::OpenTab {
                        label: "Jot down a quick todo".into(),
                        tab: BubbleTab::Notes,
                    },
                    QuickAction::Dismiss {
                        label: "Back to coding".into(),
                    },
                ],
                color_swatch: None,
            });
        }

        // 4. Terminal trigger
        let is_terminal = proc_low.contains("windowsterminal")
            || proc_low == "wt.exe"
            || proc_low.contains("powershell")
            || proc_low.contains("pwsh")
            || proc_low == "cmd.exe"
            || proc_low.contains("alacritty")
            || proc_low.contains("wezterm");

        if is_terminal && self.can_fire("terminal", rule_cd, global_cd) {
            return Some(SpeechBubble {
                title: "Terminal Spotted".into(),
                body: "Command-line power user! Need a scratchpad to save tricky one-liners?"
                    .into(),
                mood: ClippyMood::Thinking,
                actions: vec![
                    QuickAction::OpenTab {
                        label: "Open Scratchpad".into(),
                        tab: BubbleTab::Notes,
                    },
                    QuickAction::Dismiss {
                        label: "Dismiss".into(),
                    },
                ],
                color_swatch: None,
            });
        }

        // 5. Spreadsheets
        let is_sheet = proc_low.contains("excel") || title_low.contains("google sheets");
        if is_sheet && self.can_fire("sheets", rule_cd, global_cd) {
            return Some(SpeechBubble {
                title: "Spreadsheet Wizard".into(),
                body: "It looks like you're wrangling a spreadsheet! Copy any math expression and I'll calculate it on the spot."
                    .into(),
                mood: ClippyMood::Alert,
                actions: vec![QuickAction::Dismiss {
                    label: "Got it!".into(),
                }],
                color_swatch: None,
            });
        }

        None
    }
}

/// Analyzes freshly copied clipboard text and returns a helpful interactive SpeechBubble if recognized.
pub fn analyze_clipboard(text: &str, personality: PersonalityMode) -> Option<SpeechBubble> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.len() > 20_000 {
        return None;
    }

    // 1. Hex color (#RGB or #RRGGBB)
    if let Some([r, g, b]) = parse_hex_color(trimmed) {
        let rgb_str = format!("rgb({r}, {g}, {b})");
        let hex_upper = format!("#{r:02X}{g:02X}{b:02X}");
        return Some(SpeechBubble {
            title: "Color Detected!".into(),
            body: format!("Ooh, nice color! {hex_upper} is {rgb_str}."),
            mood: ClippyMood::Curious,
            actions: vec![
                QuickAction::CopyText {
                    label: format!("Copy {rgb_str}"),
                    text: rgb_str,
                },
                QuickAction::SaveNote {
                    label: format!("Save {hex_upper} to Notes"),
                    text: format!("Color: {hex_upper} (rgb({r}, {g}, {b}))"),
                },
                QuickAction::Dismiss {
                    label: "Dismiss".into(),
                },
            ],
            color_swatch: Some([r, g, b]),
        });
    }

    // 2. Valid JSON object or array
    if (trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
    {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
            if let (Ok(pretty), Ok(compact)) = (
                serde_json::to_string_pretty(&val),
                serde_json::to_string(&val),
            ) {
                let kind = match &val {
                    serde_json::Value::Object(map) => format!("JSON object ({} keys)", map.len()),
                    serde_json::Value::Array(arr) => format!("JSON array ({} items)", arr.len()),
                    _ => "JSON".into(),
                };
                return Some(SpeechBubble {
                    title: "JSON Spotted!".into(),
                    body: format!(
                        "It looks like you copied a {kind}. Want me to format or minify it for you?"
                    ),
                    mood: ClippyMood::Alert,
                    actions: vec![
                        QuickAction::CopyText {
                            label: "Copy Pretty-Printed JSON".into(),
                            text: pretty.clone(),
                        },
                        QuickAction::CopyText {
                            label: "Copy Minified JSON".into(),
                            text: compact,
                        },
                        QuickAction::AppendScratchpad {
                            label: "Drop into Scratchpad".into(),
                            text: pretty,
                        },
                    ],
                    color_swatch: None,
                });
            }
        }
    }

    // 3. Math expression
    if let Some((expr, answer)) = try_eval_clipboard_math(trimmed) {
        return Some(SpeechBubble {
            title: "Quick Math!".into(),
            body: format!("I crunched that for you:\n{expr} = {answer}"),
            mood: ClippyMood::Alert,
            actions: vec![
                QuickAction::CopyText {
                    label: format!("Copy answer ({answer})"),
                    text: answer,
                },
                QuickAction::Dismiss {
                    label: "Nice, thanks!".into(),
                },
            ],
            color_swatch: None,
        });
    }

    // 4. URL
    if (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
        && !trimmed.contains(char::is_whitespace)
    {
        return Some(SpeechBubble {
            title: "Link Copied!".into(),
            body: format!(
                "It looks like you copied a link:\n{}\nWant to bookmark it in your notes?",
                truncate(trimmed, 56)
            ),
            mood: ClippyMood::Curious,
            actions: vec![
                QuickAction::SaveNote {
                    label: "Bookmark in Notes".into(),
                    text: trimmed.to_string(),
                },
                QuickAction::AppendScratchpad {
                    label: "Append to Scratchpad".into(),
                    text: trimmed.to_string(),
                },
                QuickAction::Dismiss {
                    label: "No thanks".into(),
                },
            ],
            color_swatch: None,
        });
    }

    // 5. Stack trace / error message
    let low = trimmed.to_lowercase();
    if low.contains("panicked at")
        || low.contains("traceback (most recent")
        || low.contains("error[e")
        || low.contains("exception:")
        || low.contains("fatal:")
    {
        let quip = match personality {
            PersonalityMode::Sassy => {
                "Oof, that looks like a spicy error message. Want to stash it before it scrolls away?"
            }
            _ => "It looks like you're debugging an error! Want me to save this snippet to your scratchpad?",
        };
        return Some(SpeechBubble {
            title: "Bug Hunt!".into(),
            body: quip.into(),
            mood: ClippyMood::Thinking,
            actions: vec![
                QuickAction::AppendScratchpad {
                    label: "Save error to Scratchpad".into(),
                    text: trimmed.to_string(),
                },
                QuickAction::StartTimer {
                    label: "Start 25m debug sprint".into(),
                    seconds: 25 * 60,
                    title: "Debug Sprint".into(),
                },
                QuickAction::Dismiss {
                    label: "Dismiss".into(),
                },
            ],
            color_swatch: None,
        });
    }

    // 6. Long prose block -> helpful word count + scratchpad save
    let words = trimmed.split_whitespace().count();
    if words >= 25 {
        let chars = trimmed.chars().count();
        let read_secs = ((words as f32 / 220.0) * 60.0).ceil() as usize;
        return Some(SpeechBubble {
            title: "Text Stats".into(),
            body: format!(
                "That snippet has {words} words ({chars} chars, ~{read_secs}s read). Want to keep a copy in your scratchpad?"
            ),
            mood: ClippyMood::Writing,
            actions: vec![
                QuickAction::AppendScratchpad {
                    label: "Append to Scratchpad".into(),
                    text: trimmed.to_string(),
                },
                QuickAction::Dismiss {
                    label: "Dismiss".into(),
                },
            ],
            color_swatch: None,
        });
    }

    None
}

/// Parses natural commands entered in Clippy's command box.
pub fn parse_command(raw: &str, personality: PersonalityMode) -> CommandOutcome {
    let input = raw.trim();
    if input.is_empty() {
        return CommandOutcome::Speak(random_quip(personality));
    }

    let lower = input.to_lowercase();

    // `help`
    if lower == "help" || lower == "?" || lower == "/help" {
        return CommandOutcome::Speak(SpeechBubble {
            title: "Clippy Commands".into(),
            body: concat!(
                "Try any of these right here:\n",
                "• timer 25m  (or 90s / 1h / pomo)\n",
                "• remind 10m stretch & hydrate\n",
                "• note buy coffee beans\n",
                "• calc (1920 / 16) * 9\n",
                "• uuid  |  time  |  joke  |  party  |  sleep  |  update"
            )
            .into(),
            mood: ClippyMood::Alert,
            actions: vec![QuickAction::StartTimer {
                label: "Try 25m Pomodoro".into(),
                seconds: 25 * 60,
                title: "Pomodoro".into(),
            }],
            color_swatch: None,
        });
    }

    // `update` / `check updates`
    if lower == "update"
        || lower == "updates"
        || lower == "check update"
        || lower == "check updates"
        || lower == "check for updates"
    {
        return CommandOutcome::CheckForUpdates;
    }

    // `pomodoro` / `pomo`
    if lower == "pomo" || lower == "pomodoro" {
        return CommandOutcome::StartTimer {
            seconds: 25 * 60,
            title: "Pomodoro".into(),
            reply: SpeechBubble {
                title: "Pomodoro Started!".into(),
                body: "25 minutes on the clock! Putting on my focus glasses — I'll chime when time's up."
                    .into(),
                mood: ClippyMood::Focusing,
                actions: vec![QuickAction::OpenTab {
                    label: "View Timer".into(),
                    tab: BubbleTab::Timers,
                }],
                color_swatch: None,
            },
        };
    }

    // `timer <duration> [label]`
    if let Some(rest) = strip_prefix_ci(input, "timer ") {
        let mut parts = rest.splitn(2, char::is_whitespace);
        let dur_tok = parts.next().unwrap_or("");
        let label = parts.next().unwrap_or("Focus Timer").trim();
        if let Some(secs) = parse_duration_secs(dur_tok) {
            let title = if label.is_empty() {
                "Focus Timer".to_string()
            } else {
                label.to_string()
            };
            return CommandOutcome::StartTimer {
                seconds: secs,
                title: title.clone(),
                reply: SpeechBubble {
                    title: "Timer Running!".into(),
                    body: format!(
                        "Started \"{title}\" for {}. You've got this!",
                        format_duration(secs)
                    ),
                    mood: ClippyMood::Focusing,
                    actions: vec![QuickAction::OpenTab {
                        label: "Open Timers".into(),
                        tab: BubbleTab::Timers,
                    }],
                    color_swatch: None,
                },
            };
        }
    }

    // `remind [in] <duration> <label>`
    if let Some(rest) = strip_prefix_ci(input, "remind ") {
        let rest = strip_prefix_ci(rest.trim(), "me ").unwrap_or(rest.trim());
        let rest = strip_prefix_ci(rest.trim(), "in ").unwrap_or(rest.trim());
        let mut parts = rest.splitn(2, char::is_whitespace);
        let dur_tok = parts.next().unwrap_or("");
        let label = parts.next().unwrap_or("Check in!").trim();
        if let Some(secs) = parse_duration_secs(dur_tok) {
            let final_label = if label.is_empty() {
                "Reminder!".to_string()
            } else {
                label.to_string()
            };
            return CommandOutcome::AddReminder {
                seconds: secs,
                label: final_label.clone(),
                reply: SpeechBubble {
                    title: "Reminder Set!".into(),
                    body: format!(
                        "I'll remind you to \"{final_label}\" in {}.",
                        format_duration(secs)
                    ),
                    mood: ClippyMood::Writing,
                    actions: vec![QuickAction::OpenTab {
                        label: "View Reminders".into(),
                        tab: BubbleTab::Timers,
                    }],
                    color_swatch: None,
                },
            };
        }
    }

    // `note <text>` or `todo <text>`
    if let Some(note_text) =
        strip_prefix_ci(input, "note ").or_else(|| strip_prefix_ci(input, "todo "))
    {
        let cleaned = note_text.trim();
        if !cleaned.is_empty() {
            return CommandOutcome::AddNote {
                text: cleaned.to_string(),
                reply: SpeechBubble {
                    title: "Note Saved!".into(),
                    body: format!("Jotted down: \"{cleaned}\""),
                    mood: ClippyMood::Writing,
                    actions: vec![QuickAction::OpenTab {
                        label: "Open Notes".into(),
                        tab: BubbleTab::Notes,
                    }],
                    color_swatch: None,
                },
            };
        }
    }

    // `uuid`
    if lower == "uuid" || lower == "guid" {
        let uuid = generate_uuid_v4();
        return CommandOutcome::CopyToClipboard {
            text: uuid.clone(),
            reply: SpeechBubble {
                title: "Fresh UUID v4".into(),
                body: format!("Generated & copied to clipboard:\n{uuid}"),
                mood: ClippyMood::Alert,
                actions: vec![QuickAction::CopyText {
                    label: "Copy again".into(),
                    text: uuid,
                }],
                color_swatch: None,
            },
        };
    }

    // `time` / `now` / `timestamp`
    if lower == "time" || lower == "now" || lower == "timestamp" {
        let now = Local::now();
        let unix = now.timestamp().to_string();
        let iso = now.format("%Y-%m-%d %H:%M:%S").to_string();
        return CommandOutcome::Speak(SpeechBubble {
            title: "Current Time".into(),
            body: format!("Local: {iso}\nUnix:  {unix}"),
            mood: ClippyMood::Idle,
            actions: vec![
                QuickAction::CopyText {
                    label: format!("Copy Unix ({unix})"),
                    text: unix,
                },
                QuickAction::CopyText {
                    label: "Copy ISO time".into(),
                    text: iso,
                },
            ],
            color_swatch: None,
        });
    }

    // Fun animation triggers
    if lower == "party" || lower == "dance" || lower == "celebrate" {
        return CommandOutcome::Speak(SpeechBubble {
            title: "Party Time!".into(),
            body: "Woohoo! Uncoiling with maximum joy — pure Rust confetti!".into(),
            mood: ClippyMood::Celebrating,
            actions: vec![],
            color_swatch: None,
        });
    }

    if lower == "sleep" || lower == "nap" || lower == "dnd" || lower == "quiet" {
        return CommandOutcome::ToggleSleep;
    }

    if lower == "joke" || lower == "tip" || lower == "quip" {
        return CommandOutcome::Speak(random_quip(personality));
    }

    // `calc <expr>` or `= <expr>` or direct arithmetic
    let math_candidate = strip_prefix_ci(input, "calc ")
        .or_else(|| input.strip_prefix('='))
        .unwrap_or(input);
    if let Ok(val) = eval_expression(math_candidate) {
        let formatted = format_number(val);
        return CommandOutcome::Speak(SpeechBubble {
            title: "Calculator".into(),
            body: format!("{} = {}", math_candidate.trim(), formatted),
            mood: ClippyMood::Alert,
            actions: vec![QuickAction::CopyText {
                label: format!("Copy {formatted}"),
                text: formatted,
            }],
            color_swatch: None,
        });
    }

    // Friendly fallback conversation
    let reply = if lower.contains("hello") || lower.contains("hi") || lower.contains("hey") {
        "Hey there! Need a timer, a quick note, or just someone to keep you company while you work?"
    } else if lower.contains("thank") {
        "Anytime! That's what a trusty steel paperclip is here for."
    } else if lower.contains("rust") {
        "Zero-cost abstractions, fearless concurrency, and one very shiny paperclip. What's not to love?"
    } else {
        match personality {
            PersonalityMode::Classic => {
                "It looks like you're chatting with me! Type `help` to see my quick commands like `timer 25m`, `note ...`, or `calc ...`."
            }
            PersonalityMode::Helpful => {
                "I didn't recognize a command there. Try `timer 15m`, `remind 5m stretch`, `note ...`, `calc 42*7`, or `help`."
            }
            PersonalityMode::Sassy => {
                "Intriguing! I have no cloud LLM attached, just pure local Rust brainpower. Try `help` for tricks I can actually pull off!"
            }
        }
    };

    CommandOutcome::Speak(SpeechBubble {
        title: "Clippy says...".into(),
        body: reply.into(),
        mood: ClippyMood::Thinking,
        actions: vec![QuickAction::SaveNote {
            label: format!("Save \"{}\" as a Note", truncate(input, 26)),
            text: input.to_string(),
        }],
        color_swatch: None,
    })
}

pub fn random_quip(personality: PersonalityMode) -> SpeechBubble {
    let classic = [
        ("Classic Wisdom", "It looks like you're building something awesome! Remember to save early and commit often.", ClippyMood::Alert),
        ("Paperclip Fact", "Did you know I weigh less than 1 gram of steel and ~20 MB of RAM? Eat your heart out, Electron!", ClippyMood::Celebrating),
        ("Posture Check", "Quick ergonomic check: unclench your jaw, drop your shoulders, and take a sip of water!", ClippyMood::Curious),
        ("Pro Tip", "Copy any JSON, hex color like #4F86F7, or math like (1920/16)*9 — I'll automatically inspect it for you!", ClippyMood::Alert),
        ("Office '97 Energy", "Fun fact: I was originally named Clippit, designed by Kevan Atteberry. Still rocking these eyebrows!", ClippyMood::Thinking),
    ];
    let sassy = [
        ("Hot Take", "I run in native Rust with zero garbage collection. Truly, the peak evolution of office stationery.", ClippyMood::Celebrating),
        ("Gentle Roast", "It looks like you have 47 browser tabs open. Would you like me to pretend they're all 'research'?", ClippyMood::Thinking),
        ("Hydration Police", "Drink water right now or I will start asking if you're writing a letter every 15 seconds.", ClippyMood::Alert),
        ("Compiler Solidarity", "If the borrow checker yells at you today, just remember: it only does it because it cares.", ClippyMood::Curious),
    ];

    let pool: &[(&str, &str, ClippyMood)] = match personality {
        PersonalityMode::Sassy => &sassy,
        _ => &classic,
    };
    let idx = rand::thread_rng().gen_range(0..pool.len());
    let (title, body, mood) = pool[idx];
    SpeechBubble {
        title: title.into(),
        body: body.into(),
        mood,
        actions: vec![
            QuickAction::TriggerQuip {
                label: "Another one!".into(),
            },
            QuickAction::Dismiss {
                label: "Thanks, Clippy".into(),
            },
        ],
        color_swatch: None,
    }
}

pub fn parse_hex_color(input: &str) -> Option<[u8; 3]> {
    let hex = input.strip_prefix('#')?;
    match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some([r, g, b])
        }
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            Some([r, g, b])
        }
        _ => None,
    }
}

pub fn parse_duration_secs(token: &str) -> Option<u64> {
    let t = token.trim().to_lowercase();
    if t.is_empty() {
        return None;
    }
    if let Some(num) = t.strip_suffix("sec").or_else(|| t.strip_suffix('s')) {
        return num.parse::<u64>().ok().filter(|&n| n > 0);
    }
    if let Some(num) = t.strip_suffix("min").or_else(|| t.strip_suffix('m')) {
        return num.parse::<u64>().ok().filter(|&n| n > 0).map(|n| n * 60);
    }
    if let Some(num) = t.strip_suffix("hr").or_else(|| t.strip_suffix('h')) {
        return num.parse::<u64>().ok().filter(|&n| n > 0).map(|n| n * 3600);
    }
    // Plain number defaults to minutes
    t.parse::<u64>().ok().filter(|&n| n > 0).map(|n| n * 60)
}

pub fn format_duration(total_secs: u64) -> String {
    let hrs = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hrs > 0 {
        format!("{hrs:02}:{mins:02}:{secs:02}")
    } else {
        format!("{mins:02}:{secs:02}")
    }
}

pub fn truncate(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn strip_prefix_ci<'a>(input: &'a str, prefix: &str) -> Option<&'a str> {
    if input.len() < prefix.len() {
        return None;
    }
    let head = input.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        Some(&input[prefix.len()..])
    } else {
        None
    }
}

fn generate_uuid_v4() -> String {
    let mut bytes = [0u8; 16];
    rand::thread_rng().fill(&mut bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40; // version 4
    bytes[8] = (bytes[8] & 0x3f) | 0x80; // variant RFC 4122
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3],
        bytes[4], bytes[5],
        bytes[6], bytes[7],
        bytes[8], bytes[9],
        bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analyzes_json_and_hex_and_math_clipboard() {
        let json_bubble =
            analyze_clipboard(r#"{"clippy":true,"lang":"rust"}"#, PersonalityMode::Classic)
                .expect("should detect JSON");
        assert_eq!(json_bubble.title, "JSON Spotted!");

        let color_bubble = analyze_clipboard("#4F86F7", PersonalityMode::Classic)
            .expect("should detect hex color");
        assert_eq!(color_bubble.color_swatch, Some([0x4F, 0x86, 0xF7]));

        let math_bubble = analyze_clipboard("(120 + 30) * 2", PersonalityMode::Classic)
            .expect("should detect math");
        assert!(math_bubble.body.contains("300"));
    }

    #[test]
    fn parses_natural_commands() {
        match parse_command("timer 15m deep work", PersonalityMode::Classic) {
            CommandOutcome::StartTimer { seconds, title, .. } => {
                assert_eq!(seconds, 900);
                assert_eq!(title, "deep work");
            }
            other => panic!("unexpected outcome: {other:?}"),
        }

        match parse_command("remind in 5m grab tea", PersonalityMode::Classic) {
            CommandOutcome::AddReminder { seconds, label, .. } => {
                assert_eq!(seconds, 300);
                assert_eq!(label, "grab tea");
            }
            other => panic!("unexpected outcome: {other:?}"),
        }

        match parse_command("note finish clippy", PersonalityMode::Classic) {
            CommandOutcome::AddNote { text, .. } => assert_eq!(text, "finish clippy"),
            other => panic!("unexpected outcome: {other:?}"),
        }
    }

    #[test]
    fn window_brain_triggers_and_respects_cooldown() {
        let mut brain = ContextBrain::default();
        let first = brain.react_to_window(
            "WINWORD.EXE",
            "Letter.docx - Word",
            PersonalityMode::Classic,
            false,
        );
        assert!(first.is_some());
        // Immediate second call should be silenced by cooldown
        let second = brain.react_to_window(
            "WINWORD.EXE",
            "Letter.docx - Word",
            PersonalityMode::Classic,
            false,
        );
        assert!(second.is_none());
    }
}
