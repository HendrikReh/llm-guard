use std::{fs, path::PathBuf};

use gpui_kit::{
    component::{ActiveTheme, Theme, ThemeMode},
    rgb, App, Window,
};

/// Only the appearance is persisted. Editor contents belong to the session.
pub struct Appearance {
    path: Option<PathBuf>,
    follow_system: bool,
}

impl Appearance {
    pub fn load(path: Option<PathBuf>, window: &mut Window, cx: &mut App) -> Self {
        let saved = path.as_ref().and_then(|path| fs::read_to_string(path).ok());
        let mode = match saved.as_deref() {
            Some("dark") => Some(ThemeMode::Dark),
            Some("light") => Some(ThemeMode::Light),
            _ => None,
        };
        apply(mode.unwrap_or_else(|| window.appearance().into()), cx);
        Self {
            path,
            follow_system: mode.is_none(),
        }
    }

    pub fn sync(&self, window: &mut Window, cx: &mut App) {
        if self.follow_system {
            apply(window.appearance().into(), cx);
        }
    }

    pub fn toggle(&mut self, cx: &mut App) {
        let mode = if cx.theme().is_dark() {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        self.follow_system = false;
        apply(mode, cx);
        if let Some(path) = &self.path {
            if let Some(parent) = path.parent() {
                if let Err(error) =
                    fs::create_dir_all(parent).and_then(|_| fs::write(path, mode.name()))
                {
                    eprintln!("Could not save the theme preference ({error})");
                }
            }
        }
    }
}

fn apply(mode: ThemeMode, cx: &mut App) {
    Theme::change(mode, None, cx);
    let dark = mode.is_dark();
    let color = |light, night| rgb(if dark { night } else { light }).into();
    Theme::update(cx, |theme| {
        let colors = &mut theme.colors;
        colors.background = color(0xfbfcfd, 0x0d1218);
        colors.foreground = color(0x17252e, 0xe5eef5);
        colors.muted = color(0xedf1f4, 0x191f26);
        colors.muted_foreground = color(0x536473, 0x9aacbf);
        colors.border = color(0xd5dfe5, 0x2b3641);
        colors.primary = color(0x006c55, 0x6be6bc);
        colors.primary_foreground = color(0xffffff, 0x08251d);
        colors.primary_hover = color(0x00503f, 0x95f6d5);
        colors.primary_active = color(0x004232, 0x5bcba5);
        colors.button_primary = colors.primary;
        colors.button_primary_foreground = colors.primary_foreground;
        colors.button_primary_hover = colors.primary_hover;
        colors.button_primary_active = colors.primary_active;
        colors.ring = colors.primary;
        colors.selection = colors.primary.opacity(0.25);
        colors.warning = color(0x995510, 0xffc573);
        colors.danger = color(0xa63745, 0xff8892);
    });
}
