mod preview;

use super::Inspector;
use anyhow::{Context as _, Result};
use gpui_kit::{
    component::{
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputState},
        switch::Switch,
        v_flex, ActiveTheme, Disableable, Placement, Selectable, Sizable,
    },
    div,
    prelude::*,
    px, App, Context, Div, Entity, FontWeight, SharedString, Window,
};
use llm_guard_core::{
    build_client,
    llm::{
        LlmSettings, PreparedReview, ProviderKind, ProviderProfile, ProviderProfiles,
        MAX_PROVIDER_EXCERPT_CHARS, MAX_PROVIDER_FINDINGS,
    },
    LlmVerdict,
};
use std::path::PathBuf;

const PRESETS: &[(&str, &str, &str, &str)] = &[
    ("Ollama", "ollama", "llama3.2", ""),
    ("oMLX", "omlx", "", ""),
    ("Hermes", "hermes", "hermes-agent", ""),
    (
        "OpenRouter",
        "openrouter",
        "openai/gpt-4o-mini",
        "OPENROUTER_API_KEY",
    ),
    ("OpenAI", "openai", "gpt-4o-mini", "OPENAI_API_KEY"),
    (
        "Anthropic",
        "anthropic",
        "claude-haiku-4-5",
        "ANTHROPIC_API_KEY",
    ),
    ("Gemini", "gemini", "gemini-2.5-flash", "GEMINI_API_KEY"),
    ("Azure", "azure", "", "AZURE_OPENAI_API_KEY"),
    ("Noop", "noop", "", ""),
];

fn preset(index: usize) -> ProviderProfile {
    let (_, name, model, key) = PRESETS[index];
    ProviderProfile {
        name: name.into(),
        provider: Some(name.into()),
        model: (!model.is_empty()).then(|| model.into()),
        api_key_env: (!key.is_empty()).then(|| key.into()),
        endpoint: ProviderKind::from_provider(name)
            .unwrap()
            .default_endpoint()
            .map(String::from),
        ..Default::default()
    }
}

const LABELS: [&str; 12] = [
    "Profile name",
    "Provider",
    "Model",
    "Base URL",
    "API key variable",
    "Keychain account",
    "Timeout (seconds)",
    "Max retries",
    "Deployment",
    "API version",
    "Project",
    "Workspace",
];

struct Form {
    index: Option<usize>,
    fields: Vec<Entity<InputState>>,
    max_excerpt_chars: Entity<InputState>,
    max_findings: Entity<InputState>,
    include_scan_details: Option<bool>,
    allow_private_http: Option<bool>,
    legacy_key: bool,
}

impl Form {
    fn new(
        index: Option<usize>,
        profile: &ProviderProfile,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let values = [
            Some(profile.name.clone()),
            Some(profile.provider_name().to_owned()),
            profile.model.clone(),
            profile.endpoint.clone(),
            profile.api_key_env.clone(),
            profile.keychain_account.clone(),
            profile.timeout_secs.map(|n| n.to_string()),
            profile.max_retries.map(|n| n.to_string()),
            profile.deployment.clone(),
            profile.api_version.clone(),
            profile.project.clone(),
            profile.workspace.clone(),
        ];
        let fields = values
            .into_iter()
            .enumerate()
            .map(|(i, value)| {
                let placeholder = match i {
                    2 => "Server model ID",
                    3 => "Provider default",
                    4 => "Environment variable",
                    5 => "Existing account",
                    6 => "30",
                    7 => "0 for Hermes, 2 otherwise",
                    _ => "",
                };
                cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder(placeholder)
                        .default_value(value.unwrap_or_default())
                })
            })
            .collect();
        let mut limit_input = |value: Option<usize>, default: usize| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(default.to_string())
                    .default_value(value.map(|n| n.to_string()).unwrap_or_default())
            })
        };
        Self {
            index,
            fields,
            max_excerpt_chars: limit_input(profile.max_excerpt_chars, MAX_PROVIDER_EXCERPT_CHARS),
            max_findings: limit_input(profile.max_findings, MAX_PROVIDER_FINDINGS),
            include_scan_details: profile.include_scan_details,
            allow_private_http: profile.allow_private_http,
            legacy_key: profile.api_key.is_some(),
        }
    }

    fn is_offline(&self, cx: &App) -> bool {
        ProviderKind::from_provider(self.fields[1].read(cx).value().trim())
            .is_ok_and(|kind| kind == ProviderKind::Noop)
    }

    fn read(&self, cx: &App) -> Result<ProviderProfile> {
        let value = |i: usize| {
            let input = self.fields[i].read(cx).value();
            let text = input.trim();
            (!text.is_empty()).then(|| text.to_owned())
        };
        let limit = |field: &Entity<InputState>| {
            let input = field.read(cx).value();
            let text = input.trim();
            (!text.is_empty())
                .then(|| text.parse::<usize>())
                .transpose()
        };
        let profile = ProviderProfile {
            name: value(0).context("Enter a profile name.")?,
            provider: Some(value(1).context("Enter a provider ID.")?),
            model: value(2),
            endpoint: value(3),
            api_key_env: value(4),
            keychain_account: value(5),
            api_key: None,
            timeout_secs: value(6)
                .map(|v| v.parse())
                .transpose()
                .context("Enter a positive timeout in seconds.")?,
            max_retries: value(7)
                .map(|v| v.parse())
                .transpose()
                .context("Retries must be a nonnegative integer.")?,
            deployment: value(8),
            api_version: value(9),
            project: value(10),
            workspace: value(11),
            max_excerpt_chars: limit(&self.max_excerpt_chars)
                .context("Enter a positive whole number for the masked excerpt limit.")?,
            max_findings: limit(&self.max_findings)
                .context("Max findings must be zero or a positive whole number.")?,
            include_scan_details: self.include_scan_details,
            allow_private_http: self.allow_private_http,
        };
        anyhow::ensure!(
            !self.legacy_key || profile.api_key_env.is_some() || profile.keychain_account.is_some(),
            "Replace the legacy plaintext key with a credential reference before saving."
        );
        profile.validate()?;
        Ok(profile)
    }

    fn controls(&self, cx: &App) -> Div {
        v_flex()
            .gap_3()
            .children(self.fields.chunks(2).enumerate().map(|(row, pair)| {
                h_flex()
                    .gap_4()
                    .children(pair.iter().enumerate().map(|(column, field)| {
                        let label = LABELS[row * 2 + column];
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(label),
                            )
                            .child(Input::new(field).aria_label(label).w_full())
                    }))
            }))
    }
}

pub struct Providers {
    path: PathBuf,
    profiles: ProviderProfiles,
    form: Form,
    status: String,
    confirm_delete: bool,
    pub open: bool,
    generation: u64,
    busy: bool,
    verdict: Option<LlmVerdict>,
}

impl Providers {
    pub fn new(path: PathBuf, window: &mut Window, cx: &mut App) -> Self {
        let (profiles, status) = match ProviderProfiles::load_optional(&path) {
            Ok(p) => (p, String::new()),
            Err(e) => (ProviderProfiles::default(), e.to_string()),
        };
        let index = profiles
            .default_provider
            .as_deref()
            .and_then(|name| {
                profiles
                    .providers
                    .iter()
                    .position(|p| p.name.eq_ignore_ascii_case(name))
            })
            .or_else(|| (!profiles.providers.is_empty()).then_some(0));
        let profile = index
            .map(|i| profiles.providers[i].clone())
            .unwrap_or_else(|| preset(0));
        let form = Form::new(index, &profile, window, cx);
        Self {
            path,
            profiles,
            form,
            status,
            confirm_delete: false,
            open: false,
            generation: 0,
            busy: false,
            verdict: None,
        }
    }

    pub fn invalidate(&mut self) {
        self.generation += 1;
        self.busy = false;
        self.verdict = None;
    }

    fn edit(
        &mut self,
        index: Option<usize>,
        profile: &ProviderProfile,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.form = Form::new(index, profile, window, cx);
        self.confirm_delete = false;
        self.status.clear();
    }

    fn save(&mut self, window: &mut Window, cx: &mut App) -> Result<()> {
        let profile = self.form.read(cx)?;
        let mut next = self.profiles.clone();
        let index = self.form.index.unwrap_or(next.providers.len());
        if self.form.index.is_some() {
            next.providers[index] = profile.clone();
        } else {
            next.providers.push(profile.clone());
        }
        next.default_provider = Some(profile.name.clone());
        next.save(&self.path, &self.profiles)?;
        self.profiles = next;
        self.edit(Some(index), &profile, window, cx);
        self.invalidate();
        self.status = format!("Saved. Active profile is {}.", profile.name);
        Ok(())
    }

    fn delete(&mut self, window: &mut Window, cx: &mut App) -> Result<()> {
        let index = self.form.index.context("Choose a saved profile.")?;
        if !self.confirm_delete {
            self.confirm_delete = true;
            self.status = "Click again to delete this profile from the file.".into();
            return Ok(());
        }
        let mut next = self.profiles.clone();
        let removed = next.providers.remove(index);
        if next
            .default_provider
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case(&removed.name))
        {
            next.default_provider = None;
        }
        next.save(&self.path, &self.profiles)?;
        self.reload(window, cx);
        self.status = "Profile deleted.".into();
        Ok(())
    }

    fn deactivate(&mut self) -> Result<()> {
        let mut next = self.profiles.clone();
        next.default_provider = None;
        next.save(&self.path, &self.profiles)?;
        self.profiles = next;
        self.invalidate();
        self.status = "No active model profile. Saved profiles are unchanged.".into();
        Ok(())
    }

    fn reload(&mut self, window: &mut Window, cx: &mut App) {
        let generation = self.generation + 1;
        *self = Self::new(self.path.clone(), window, cx);
        self.generation = generation;
        self.open = true;
    }

    fn active(&self) -> Option<&ProviderProfile> {
        self.profiles
            .get(self.profiles.default_provider.as_deref()?)
    }

    fn active_kind(&self) -> Option<ProviderKind> {
        ProviderKind::from_provider(self.active()?.provider_name()).ok()
    }

    pub fn privacy_notice(&self) -> SharedString {
        const LOCAL: &str = "Scans run locally. History stays in memory on this device.";
        if self.active_kind() == Some(ProviderKind::Noop) {
            return format!("{LOCAL}\nWith Noop selected, “Send masked excerpt” sends nothing.")
                .into();
        }
        let active = self.active();
        let limit = active
            .and_then(|p| p.max_excerpt_chars)
            .unwrap_or(MAX_PROVIDER_EXCERPT_CHARS);
        let unit = if limit == 1 {
            "character"
        } else {
            "characters"
        };
        let findings = match active
            .and_then(|p| p.max_findings)
            .unwrap_or(MAX_PROVIDER_FINDINGS)
        {
            0 => "Individual findings stay local.".to_owned(),
            1 => "It includes the rule ID, position and weight of up to 1 match.".to_owned(),
            n => format!("It includes rule IDs, positions and weights for up to {n} matches."),
        };
        let sharing = if active
            .and_then(|p| p.include_scan_details)
            .unwrap_or(LlmSettings::DEFAULT_INCLUDE_SCAN_DETAILS)
        {
            "on"
        } else {
            "off"
        };
        format!(
            "{LOCAL}\n\n\
             “Send masked excerpt” opens an editable preview.\n\
             After confirmation, the provider receives your excerpt\n\
             (up to {limit} {unit}). “Include scan details” starts {sharing}.\n\
             When on, it also sends the risk score and level.\n\
             {findings}\n\n\
             Short prompts may be sent in full. Masking can miss secrets."
        )
        .into()
    }
}

impl Inspector {
    pub fn settings_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = &self.providers;
        let theme = cx.theme();
        let mut sidebar = v_flex()
            .id("profiles")
            .w(px(215.))
            .h_full()
            .flex_shrink_0()
            .p_4()
            .overflow_y_scroll()
            .gap_2()
            .bg(theme.muted.opacity(0.5))
            .border_r_1()
            .border_color(theme.border)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Saved profiles"),
            );
        if state.profiles.providers.is_empty() {
            sidebar = sidebar.child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("Choose a preset below."),
            );
        }
        if state.active().is_some() {
            sidebar = sidebar.child(
                Button::new("deactivate")
                    .small()
                    .ghost()
                    .label("Unset default")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Err(e) = this.providers.deactivate() {
                            this.providers.status = e.to_string();
                        }
                        cx.notify();
                    })),
            );
        }
        for (i, p) in state.profiles.providers.iter().enumerate() {
            let active = state.active().is_some_and(|a| a.name == p.name);
            sidebar = sidebar.child(
                Button::new(("profile", i))
                    .small()
                    .selected(state.form.index == Some(i))
                    .label(format!("{}{}", if active { "✓  " } else { "" }, p.name))
                    .tooltip(p.name.clone())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let p = this.providers.profiles.providers[i].clone();
                        this.providers.edit(Some(i), &p, window, cx);
                        cx.notify();
                    })),
            );
        }
        sidebar = sidebar.child(
            div()
                .pt_3()
                .font_weight(FontWeight::SEMIBOLD)
                .child("New profile"),
        );
        for (i, (name, ..)) in PRESETS.iter().enumerate() {
            sidebar = sidebar.child(
                Button::new(("preset", i))
                    .small()
                    .ghost()
                    .label(*name)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.providers.edit(None, &preset(i), window, cx);
                        cx.notify();
                    })),
            );
        }
        let heading = v_flex()
            .gap_3()
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Model provider"))
            .when(!state.form.is_offline(cx), |heading| {
                let limit = h_flex()
                    .gap_2()
                    .text_sm()
                    .child("Masked excerpt limit")
                    .child(
                        Input::new(&state.form.max_excerpt_chars)
                            .id("profile-excerpt-limit")
                            .small()
                            .w(px(72.))
                            .aria_label("Masked excerpt limit (characters)"),
                    )
                    .child(div().text_color(theme.muted_foreground).child("characters"));
                let findings = h_flex()
                    .gap_2()
                    .text_sm()
                    .child("Max findings")
                    .child(
                        Input::new(&state.form.max_findings)
                            .id("profile-max-findings")
                            .small()
                            .w(px(64.))
                            .aria_label("Max findings in scan details"),
                    );
                let include = state.form.include_scan_details
                    .unwrap_or(LlmSettings::DEFAULT_INCLUDE_SCAN_DETAILS);
                let details = Switch::new("profile-scan-details")
                    .small()
                    .label("Include scan details by default")
                    .checked(include)
                    .tooltip("Share the score, risk level and highest-weight matches.\nSet Max findings to 0 to keep all match details local.\nThe CLI uses these settings too.")
                    .on_change(cx.listener(|this, checked: &bool, _, cx| {
                        this.providers.form.include_scan_details = Some(*checked);
                        this.providers.confirm_delete = false;
                        this.providers.status = "Select Save & use to apply this default.".into();
                        cx.notify();
                    }));
                heading.child(
                    h_flex().flex_wrap().justify_between().gap_3()
                        .child(limit)
                        .child(findings)
                        .child(details)
                        .child(Switch::new("allow-private-http")
                            .small()
                            .label("Allow HTTP for this private IP")
                            .checked(state.form.allow_private_http.unwrap_or(false))
                            .tooltip("Unencrypted. Applies only to a literal private IP in this profile.")
                            .on_change(cx.listener(|this, checked: &bool, _, cx| {
                                this.providers.form.allow_private_http = Some(*checked);
                                this.providers.confirm_delete = false;
                                cx.notify();
                            }))),
                )
            });
        let form = v_flex().id("settings-form").overflow_y_scroll().min_h_0().flex_1().p_5().gap_3()
            .child(heading)
            .child(state.form.controls(cx))
            .child(div().text_sm().text_color(theme.muted_foreground)
                .child("Use a Keychain account or an environment variable. Keychain service is llm-guard: followed by the base URL without a trailing slash. Saving removes YAML comments."))
            .child(div().text_sm().text_color(theme.muted_foreground)
                .child("Deployment is for Azure. API version applies to Azure and Anthropic. Retries range from 0 to 2. Hermes defaults to 0."))
            .child(div().text_sm().text_color(theme.warning)
                .child("For Hermes use an isolated inference server with tools disabled. A local gateway may forward data."));
        let actions = v_flex()
            .gap_2()
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(theme.border)
            .child(
                div()
                    .text_sm()
                    .truncate()
                    .child(state.path.display().to_string()),
            )
            .when(!state.status.is_empty(), |el| {
                el.child(
                    div()
                        .text_sm()
                        .text_color(theme.foreground)
                        .child(state.status.clone()),
                )
            })
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        Button::new("save-profile")
                            .label("Save & use")
                            .primary()
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Err(e) = this.providers.save(window, cx) {
                                    this.providers.status = e.to_string();
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("validate-profile")
                            .label("Validate")
                            .tooltip("Check settings without a network request")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.providers.status = match this
                                    .providers
                                    .form
                                    .read(cx)
                                    .and_then(|profile| profile.settings())
                                    .and_then(|s| build_client(&s))
                                {
                                    Ok(_) => "Valid configuration. No request sent.".into(),
                                    Err(e) => e.to_string(),
                                };
                                cx.notify();
                            })),
                    )
                    .child(Button::new("reload").label("Reload").on_click(cx.listener(
                        |this, _, window, cx| {
                            this.providers.reload(window, cx);
                            cx.notify();
                        },
                    )))
                    .child(
                        Button::new("delete")
                            .ghost()
                            .disabled(state.form.index.is_none())
                            .label(if state.confirm_delete {
                                "Confirm delete"
                            } else {
                                "Delete"
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Err(e) = this.providers.delete(window, cx) {
                                    this.providers.status = e.to_string();
                                }
                                cx.notify();
                            })),
                    ),
            );
        h_flex()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .child(sidebar)
            .child(v_flex().flex_1().min_w_0().child(form).child(actions))
    }

    pub fn provider_action(&self, privacy: SharedString, cx: &mut Context<Self>) -> Div {
        let state = &self.providers;
        let mut section = v_flex()
            .gap_2()
            .pt_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .text_sm()
            .child("Optional model review");
        let Some(profile) = state.active() else {
            return section.child(
                Button::new("setup")
                    .small()
                    .label("Configure provider")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.providers.open = true;
                        cx.notify();
                    })),
            );
        };
        let kind = state.active_kind();
        let endpoint = profile
            .endpoint
            .as_deref()
            .or_else(|| kind?.default_endpoint())
            .unwrap_or("No network");
        section = section
            .child(format!(
                "{}   ·   {}",
                profile.name,
                profile.model.as_deref().unwrap_or(profile.provider_name())
            ))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(endpoint.to_owned()),
            )
            .when(kind == Some(ProviderKind::Hermes), |el| {
                el.child(
                    div()
                        .text_color(cx.theme().warning)
                        .child("Use a trusted Hermes instance with agent tools disabled."),
                )
            })
            .child(
                Button::new("ask")
                    .small()
                    .tooltip(privacy)
                    .tooltip_placement(Placement::Left)
                    .disabled(state.busy)
                    .label(if state.busy {
                        "Waiting…"
                    } else {
                        "Send masked excerpt"
                    })
                    .on_click(cx.listener(|this, _, window, cx| this.preview_review(window, cx))),
            );
        if let Some(verdict) = &state.verdict {
            section = section
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(verdict.label.clone()),
                )
                .child(verdict.rationale.clone())
                .child(verdict.mitigation.clone());
        }
        section
    }

    fn request_verdict(&mut self, request: PreparedReview, cx: &mut Context<Self>) {
        self.error = None;
        self.providers.invalidate();
        let generation = self.providers.generation;
        self.providers.busy = true;
        cx.notify();
        let task = cx.background_spawn(async move { review(request) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.providers.generation != generation {
                    return;
                }
                this.providers.busy = false;
                match result {
                    Ok(verdict) => this.providers.verdict = Some(verdict),
                    Err(message) => this.error = Some(message),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn review(request: PreparedReview) -> Result<LlmVerdict, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| "Could not start the model client.")?;
    runtime
        .block_on(request.send())
        .map_err(|_| "Model review failed. The local score is unchanged.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{
        component::WindowExt,
        test::{TestQueryExt, TestWindowExt},
        TestAppContext, WindowOptions,
    };

    #[gpui_kit::test]
    fn privacy_descriptions_follow_the_active_provider(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("providers.yaml");
        let (handle, view) = cx.update(|cx| {
            crate::init_app(cx);
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| Inspector::new(None, config, window, cx))
            })
            .unwrap()
        });
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let footer = window.find("scan-privacy");
            let notice = footer.description().unwrap();
            for detail in [
                "locally",
                "editable preview",
                "800 characters",
                "Include scan details",
                "risk score",
                "8 matches",
                "miss secrets",
            ] {
                assert!(notice.contains(detail), "missing {detail}");
            }
            window.click("setup", cx);
            window.click("save-profile", cx);
            window.click("inspect", cx);
            assert_eq!(window.find("ask").description(), Some(notice));
            window.hover("ask", cx);
            window.hover("scan-privacy", cx);
            assert!(!view.read(cx).providers.busy);

            window.click("providers", cx);
            let noop = PRESETS.iter().position(|p| p.1 == "noop").unwrap();
            window.click(("preset", noop), cx);
            assert!(window.try_find("profile-scan-details").is_none());
            assert!(window.try_find("profile-max-findings").is_none());
            assert!(window
                .try_find_by_label("Masked excerpt limit (characters)")
                .is_none());
            window.click("save-profile", cx);
            window.click("inspect", cx);
            let offline = window.find("ask");
            assert!(offline.description().unwrap().contains("sends nothing"));
            assert_eq!(
                window.find("scan-privacy").description(),
                offline.description()
            );
            window.click("ask", cx);
            assert!(window.has_active_dialog(cx));
            assert!(window.try_find("review-json").is_none());
            assert!(window.try_find("include-scan-details").is_none());
            window.click("confirm-review", cx);
            assert_eq!(
                view.read(cx).providers.verdict.as_ref().unwrap().label,
                "unavailable"
            );
            assert!(!view.read(cx).providers.busy);
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn profile_scan_defaults_are_saved_and_preview_overrides_are_temporary(
        cx: &mut TestAppContext,
    ) {
        const DEFAULT: &str = "profile-scan-details";
        const PREVIEW: &str = "include-scan-details";
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("providers.yaml");
        std::fs::write(&config, "default_provider: desk\nproviders:\n  - name: desk\n    provider: ollama\n    model: local\n  - name: remote\n    provider: ollama\n    model: local\n    include_scan_details: false\n").unwrap();
        let (handle, view) = cx.update(|cx| {
            crate::init_app(cx);
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| Inspector::new(None, config.clone(), window, cx))
            })
            .unwrap()
        });
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("providers", cx);
            assert_eq!(window.find(DEFAULT).checked(), Some(true));
            window.click(("profile", 1usize), cx);
            assert_eq!(window.find(DEFAULT).checked(), Some(false));
            window.click("save-profile", cx);
            window.click("reload", cx);
            let saved = std::fs::read(&config).unwrap();
            window.click(DEFAULT, cx);
            assert_eq!(window.find(DEFAULT).checked(), Some(true));
            // Unsaved form edits cannot affect a review.
            window.click("inspect", cx);
            assert!(window
                .find("ask")
                .description()
                .unwrap()
                .contains("starts off"));
            window.click("ask", cx);
            assert_eq!(window.find(PREVIEW).checked(), Some(false));
            window.click("review-json", cx);
            let shows_score = |window: &Window| {
                window
                    .find_by_label("Exact JSON request body")
                    .value()
                    .unwrap()
                    .contains("risk_band")
            };
            assert!(!shows_score(window));
            window.click(PREVIEW, cx);
            assert!(shows_score(window));
            window.click("cancel-review", cx);
            window.click("ask", cx);
            assert_eq!(window.find(PREVIEW).checked(), Some(false));
            window.press("escape", cx);
            assert_eq!(std::fs::read(&config).unwrap(), saved);
            window.click("providers", cx);
            window.click("reload", cx);
            window.click(DEFAULT, cx);
            window.click("save-profile", cx);
            window.click(("profile", 0usize), cx);
            window.click(DEFAULT, cx);
            window.click("save-profile", cx);
            window.click("reload", cx);
            let profiles = ProviderProfiles::load(&config).unwrap();
            assert_eq!(
                profiles.get("remote").unwrap().include_scan_details,
                Some(true)
            );
            assert_eq!(
                profiles.get("desk").unwrap().include_scan_details,
                Some(false)
            );
            assert_eq!(window.find(DEFAULT).checked(), Some(false));
            window.click("inspect", cx);
            window.click("ask", cx);
            assert_eq!(window.find(PREVIEW).checked(), Some(false));
            window.click("review-json", cx);
            assert!(!shows_score(window));
            assert!(!view.read(cx).providers.busy);
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn editor_rejects_live_provider_named_noop(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("providers.yaml");
        let (handle, view) = cx.update(|cx| {
            crate::init_app(cx);
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| Inspector::new(None, config.clone(), window, cx))
            })
            .unwrap()
        });
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("providers", cx);
            window.click(("preset", 0usize), cx);
            let name = view.read(cx).providers.form.fields[0].clone();
            name.update(cx, |field, cx| field.set_value("NoOp", window, cx));
            window.click("save-profile", cx);
            assert!(view.read(cx).providers.status.contains("reserved"));
            assert!(view.read(cx).providers.active().is_none());
            assert!(!config.exists());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn legacy_key_is_neither_displayed_nor_silently_removed(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("providers.yaml");
        let original = "providers:\n  - name: openai\n    api_key: synthetic-sentinel\n";
        std::fs::write(&config, original).unwrap();
        let (handle, view) = cx.update(|cx| {
            crate::init_app(cx);
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| Inspector::new(None, config.clone(), window, cx))
            })
            .unwrap()
        });
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("providers", cx);
            assert!(view
                .read(cx)
                .providers
                .form
                .fields
                .iter()
                .all(|field| !field.read(cx).value().contains("synthetic-sentinel")));
            window.click("save-profile", cx);
            assert!(view.read(cx).providers.status.contains("legacy plaintext"));
            assert!(std::fs::read_to_string(&config).unwrap() == original);
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn edit_reload_and_delete_named_profiles(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("providers.yaml");
        let (handle, view) = cx.update(|cx| {
            crate::init_app(cx);
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| Inspector::new(None, config.clone(), window, cx))
            })
            .unwrap()
        });
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("providers", cx);
            window.click(("preset", 3usize), cx);
            let fields = view.read(cx).providers.form.fields.clone();
            for (i, value) in [
                (0, "router-work"),
                (2, "example/model"),
                (4, "WORK_ROUTER_KEY"),
                (6, "45"),
                (7, "1"),
            ] {
                fields[i].update(cx, |field, cx| field.set_value(value, window, cx));
            }
            window.click("save-profile", cx);
            window.click("reload", cx);
            let active = view.read(cx).providers.active().unwrap();
            assert_eq!(active.name, "router-work");
            assert_eq!(active.provider_name(), "openrouter");
            assert_eq!(active.api_key_env.as_deref(), Some("WORK_ROUTER_KEY"));
            assert!(active.api_key.is_none());
            assert_eq!(active.model.as_deref(), Some("example/model"));
            assert_eq!(active.timeout_secs, Some(45));
            assert_eq!(active.max_retries, Some(1));
            // Editing and saving a reference must not look up the item.
            let fields = view.read(cx).providers.form.fields.clone();
            fields[5].update(cx, |field, cx| field.set_value("work", window, cx));
            window.click("save-profile", cx);
            assert!(view
                .read(cx)
                .providers
                .status
                .contains("one credential source"));
            fields[4].update(cx, |field, cx| field.set_value("", window, cx));
            window.click("save-profile", cx);
            window.click("reload", cx);
            let active = view.read(cx).providers.active().unwrap();
            assert_eq!(active.keychain_account.as_deref(), Some("work"));
            assert!(active.api_key_env.is_none() && active.api_key.is_none());
            assert!(std::fs::read_to_string(&config)
                .unwrap()
                .contains("keychain_account: work"));
            window.click("deactivate", cx);
            assert!(view.read(cx).providers.active().is_none());
            window.click("delete", cx);
            assert_eq!(ProviderProfiles::load(&config).unwrap().providers.len(), 1);
            window.click("delete", cx);
            assert!(ProviderProfiles::load_optional(&config)
                .unwrap()
                .providers
                .is_empty());
        })
        .unwrap();
    }
}
