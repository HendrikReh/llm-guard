//! Keep modal Keychain access and network waits out of the editor event loop.
use super::{Inspector, LlmVerdict, PreparedReview, ProviderProfile, ReviewService};
use gpui_kit::{
    component::{button::Button, Sizable, WindowExt},
    prelude::*,
    Context, Task, Window,
};
use llm_guard_credentials::CredentialError;
use tokio::sync::oneshot;

pub(super) enum Activity {
    Idle,
    Resolving {
        purpose: Purpose,
        // Dropping the task also prevents queued lookups from starting.
        _task: Task<()>,
    },
    // Invalidating the profile, revision or window drops the sender.
    Sending {
        _cancel_on_drop: oneshot::Sender<()>,
    },
}

#[derive(Clone, Copy)]
pub(super) enum Purpose {
    Validate,
    Preview(usize),
}

fn setup_message(error: &anyhow::Error) -> String {
    let reason = match error.downcast_ref::<CredentialError>() {
        Some(CredentialError::Cancelled) => "Credential lookup cancelled.",
        Some(CredentialError::Denied) => "Credential access denied. Check Keychain permissions.",
        Some(CredentialError::Missing) => "Credential not found. Check the selected reference.",
        Some(CredentialError::Invalid) => "Invalid credential. Check the selected reference.",
        Some(CredentialError::Unavailable) => "Credential store unavailable.",
        None => "Check the selected provider, model, base URL and credential settings.",
    };
    format!("{reason} Nothing sent.")
}

impl Inspector {
    pub(super) fn cancel_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("stop-review")
            .small()
            .label(match self.providers.activity {
                Activity::Sending { .. } => "Cancel review",
                Activity::Resolving {
                    purpose: Purpose::Validate,
                    ..
                } => "Cancel validation",
                _ => "Cancel preview",
            })
            .on_click(cx.listener(|this, _, _, cx| {
                let message = match this.providers.activity {
                    Activity::Idle => return,
                    Activity::Sending { .. } => {
                        "Review cancelled. A request may already have reached the provider."
                    }
                    _ => "Cancelled. Nothing sent.",
                };
                this.providers.invalidate();
                if this.providers.open {
                    this.providers.status = message.into();
                }
                this.providers.message = Some(message.into());
                cx.notify();
            }))
    }

    pub(super) fn resolve_service(
        &mut self,
        profile: ProviderProfile,
        purpose: Purpose,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.providers.busy() {
            return;
        }
        let store = self.providers.store.clone();
        let resolve = move |profile: &ProviderProfile| {
            let settings = profile.settings_with_store(store.as_ref())?;
            ReviewService::new(&settings)
        };
        if profile.keychain_account.is_none() {
            self.service_ready(purpose, &profile, resolve(&profile), window, cx);
            return;
        }

        // macOS may display an authorization prompt. It cannot be interrupted
        // here. Discard a late result without ever preparing or sending a POST.
        let generation = self.providers.generation;
        self.providers.status.clear();
        let task = cx.spawn_in(window, async move |this, cx| {
            let (profile, result) = cx
                .background_spawn(async move {
                    let result = resolve(&profile);
                    (profile, result)
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.providers.generation == generation {
                    this.providers.activity = Activity::Idle;
                    this.service_ready(purpose, &profile, result, window, cx);
                }
            });
        });
        self.providers.activity = Activity::Resolving {
            purpose,
            _task: task,
        };
        cx.notify();
    }

    fn service_ready(
        &mut self,
        purpose: Purpose,
        profile: &ProviderProfile,
        result: anyhow::Result<ReviewService>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        match purpose {
            Purpose::Validate => {
                if self.providers.open
                    && self.providers.form.read(cx).as_ref().ok() == Some(profile)
                {
                    self.providers.status = match result {
                        Ok(_) => "Valid configuration. No request sent.".into(),
                        Err(error) => setup_message(&error),
                    };
                }
            }
            Purpose::Preview(number) => {
                let current = self.session.current(&self.editor.read(cx).value());
                if self.providers.open
                    || window.has_active_dialog(cx)
                    || self.providers.active() != Some(profile)
                    || current.map(|r| r.number) != Some(number)
                {
                    return;
                }
                self.providers.message = None;
                self.providers.verdict = None;
                match result {
                    Ok(service) => self.open_preview(service, window, cx),
                    Err(error) => self.providers.message = Some(setup_message(&error)),
                }
            }
        }
    }

    pub(super) fn request_verdict(
        &mut self,
        request: PreparedReview,
        number: usize,
        cx: &mut Context<Self>,
    ) {
        self.error = None;
        self.providers.invalidate();
        let generation = self.providers.generation;
        let (cancel, stopped) = oneshot::channel();
        self.providers.activity = Activity::Sending {
            _cancel_on_drop: cancel,
        };
        cx.notify();
        let task = cx.background_spawn(async move { review(request, stopped) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.providers.generation != generation {
                    return;
                }
                this.providers.activity = Activity::Idle;
                if this
                    .session
                    .current(&this.editor.read(cx).value())
                    .map(|r| r.number)
                    == Some(number)
                {
                    match result {
                        Ok(verdict) => this.providers.verdict = Some(verdict),
                        Err(message) => this.providers.message = Some(message.into()),
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn review(
    request: PreparedReview,
    stopped: oneshot::Receiver<()>,
) -> Result<LlmVerdict, &'static str> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| "Could not start the model client. Nothing sent.")?;
    runtime.block_on(async {
        tokio::select! {
            biased;
            _ = stopped => Err("Review cancelled."),
            result = request.send() => result.map_err(|_| "Model review unavailable. The local score is unchanged."),
        }
    })
}

#[cfg(test)]
mod tests;
