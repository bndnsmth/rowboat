//! App-local palette ownership. Disk reads run off-thread, independently of renders
//! and shell ticks. Late system observations always resolve against the saved choice.
use gpui_kit::{
    App, BorrowAppContext, Global, Hsla, Pixels, SharedString, Task, WindowAppearance, px, rgb,
};
use gpui_omarchy::Theme;
use rowboat_services::Preferences;
use std::{io::Read, path::Path, time::Duration};

pub const INTERFACE: &str = "Rowboat Sans";
pub const MONOSPACE: &str = "Rowboat Mono";

pub fn interface_size(cx: &App) -> Pixels {
    px(cx
        .try_global::<Controller>()
        .map_or(13., |s| s.interface_size))
}

pub fn family(saved: &str, default: &'static str, installed: &[String]) -> SharedString {
    if (default == INTERFACE && saved == ".SystemUIFont")
        || !saved.is_empty() && installed.iter().any(|name| name == saved)
    {
        saved.to_owned().into()
    } else {
        default.into()
    }
}

fn bundled(mut t: Theme) -> Theme {
    t.font = INTERFACE.into();
    t.mono_font = MONOSPACE.into();
    t
}

pub struct Palette {
    pub id: &'static str,
    pub name: &'static str,
    pub colors: &'static str,
}
macro_rules! palettes {
    ($(($id:literal, $name:literal)),* $(,)?) => {
        pub const PALETTES: &[Palette] = &[$(Palette {
            id: $id, name: $name,
            colors: include_str!(concat!("../assets/themes/", $id, ".toml")),
        }),*];
    }
}
palettes![
    ("catppuccin", "Catppuccin"),
    ("catppuccin-latte", "Catppuccin Latte"),
    ("ethereal", "Ethereal"),
    ("everforest", "Everforest"),
    ("flexoki-light", "Flexoki Light"),
    ("gruvbox", "Gruvbox"),
    ("hackerman", "Hackerman"),
    ("kanagawa", "Kanagawa"),
    ("last-horizon", "Last Horizon"),
    ("lumon", "Lumon"),
    ("lupine", "Lupine"),
    ("matte-black", "Matte Black"),
    ("miasma", "Miasma"),
    ("nord", "Nord"),
    ("osaka-jade", "Osaka Jade"),
    ("retro-82", "Retro 82"),
    ("ristretto", "Ristretto"),
    ("rose-pine", "Rose Pine"),
    ("solitude", "Solitude"),
    ("tokyo-night", "Tokyo Night"),
    ("vantablack", "Vantablack"),
    ("white", "White"),
];

pub fn embedded(id: &str) -> Option<Theme> {
    let palette = PALETTES.iter().find(|p| p.id == id)?;
    Theme::from_colors_toml(palette.name, palette.colors)
        .ok()
        .map(bundled)
}
/// The work surface, rail, and window frame are three separate planes.
pub(crate) fn studio(light: bool) -> Theme {
    let mut t = if light {
        Theme::flexoki_light()
    } else {
        Theme::tokyo_night()
    };
    let c = |l, d| Hsla::from(rgb(if light { l } else { d }));
    t.name = if light {
        "Rowboat Light"
    } else {
        "Rowboat Dark"
    }
    .into();
    t.background = c(0xffffff, 0x1b1c1f);
    t.surface = c(0xfbfbfa, 0x17181a);
    t.inset = c(0xf7f7f6, 0x131416);
    t.foreground = c(0x212225, 0xeeeef0);
    t.bright = t.foreground;
    t.secondary = c(0x54555b, 0xb6b7be);
    t.border = c(0xe1e1df, 0x313235);
    t.accent = c(0x235fc5, 0x96baff);
    t.on_accent = c(0xffffff, 0x131416);
    t.selection = c(0xeaf2ff, 0x263653);
    t.success = c(0x197647, 0x73ce97);
    t.danger = c(0xb82b22, 0xff9087);
    t.warning = c(0xa35509, 0xffc47b);
    t.chart = [
        t.accent,
        c(0x7340ad, 0xc5aaff),
        c(0x116799, 0x8ecfff),
        t.warning,
        t.success,
    ];
    bundled(t)
}

fn native_theme(appearance: WindowAppearance) -> Theme {
    studio(matches!(
        appearance,
        WindowAppearance::Light | WindowAppearance::VibrantLight
    ))
}

pub(crate) struct Controller {
    choice: String,
    interface: String,
    mono: String,
    interface_size: f32,
    appearance: WindowAppearance,
    omarchy: Option<Theme>,
    resolved: Theme,
    source: &'static str,
    _watch: Option<Task<()>>,
}
impl Global for Controller {}
impl Controller {
    fn resolve(&mut self, cx: &mut App) {
        let (mut next, source) = if matches!(self.choice.as_str(), "light" | "dark") {
            (studio(self.choice == "light"), "Fixed appearance")
        } else if let Some(theme) = embedded(&self.choice) {
            (theme, "Embedded palette")
        } else if let Some(theme) = self.omarchy.as_ref().filter(|_| self.choice == "omarchy") {
            (theme.clone(), "System · Omarchy")
        } else {
            (native_theme(self.appearance), "System · desktop appearance")
        };
        if !self.interface.is_empty() || !self.mono.is_empty() {
            let installed = cx.text_system().all_font_names();
            next.font = family(&self.interface, INTERFACE, &installed);
            next.mono_font = family(&self.mono, MONOSPACE, &installed);
        }
        let changed = next != self.resolved || source != self.source;
        self.source = source;
        if changed {
            self.resolved = next.clone();
            next.apply(cx);
        }
    }
}

/// Initialize state without launching I/O (also used by isolated GUI fixtures).
pub fn ensure(cx: &mut App) {
    if cx.try_global::<Controller>().is_some() {
        return;
    }
    let appearance = cx.window_appearance();
    let resolved = native_theme(appearance);
    // Theme::apply also stops gpui-omarchy's watcher. One controller owns colors.
    resolved.clone().apply(cx);
    cx.set_global(Controller {
        choice: "system".into(),
        interface: String::new(),
        mono: String::new(),
        interface_size: 13.,
        appearance,
        omarchy: None,
        resolved,
        source: "System · desktop appearance",
        _watch: None,
    });
}

/// One serial background check per second also survives missing directories,
/// atomic symlink replacement, malformed palettes, and a later Omarchy install.
pub fn init(cx: &mut App) {
    ensure(cx);
    let home = std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(std::path::PathBuf::from);
    let watch = cx.spawn(async move |cx| {
        loop {
            if cx.update(|cx| cx.global::<Controller>().choice == "omarchy") {
                let home = home.clone();
                let theme = cx
                    .background_executor()
                    .spawn(async move { home.as_deref().and_then(load_omarchy) })
                    .await;
                cx.update(|cx| system_observed(theme, cx));
            }
            cx.background_executor().timer(Duration::from_secs(1)).await;
        }
    });
    cx.global_mut::<Controller>()._watch = Some(watch);
}

fn bounded_text(path: &Path, limit: u64) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut contents = String::new();
    file.take(limit + 1).read_to_string(&mut contents).ok()?;
    (contents.len() as u64 <= limit).then_some(contents)
}
pub(crate) fn load_omarchy(home: &Path) -> Option<Theme> {
    let current = home.join(".local/state/omarchy/current");
    let current = match std::fs::symlink_metadata(&current) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            home.join(".config/omarchy/current")
        }
        _ => current,
    };
    let colors = bounded_text(&current.join("theme/colors.toml"), 64 * 1024)?;
    let name = bounded_text(&current.join("theme.name"), 256)
        .filter(|name| !name.trim().is_empty() && !name.trim().chars().any(char::is_control))
        .unwrap_or_else(|| "Omarchy".into());
    Theme::from_colors_toml(name.trim(), &colors)
        .ok()
        .map(bundled)
}

pub fn sync(prefs: &Preferences, cx: &mut App) {
    ensure(cx);
    let current = cx.global::<Controller>();
    if current.choice == prefs.theme
        && current.interface == prefs.interface_font
        && current.mono == prefs.mono_font
        && current.interface_size == prefs.interface_font_size
    {
        return;
    }
    cx.update_global::<Controller, _>(|s, cx| {
        s.choice.clone_from(&prefs.theme);
        s.interface.clone_from(&prefs.interface_font);
        s.mono.clone_from(&prefs.mono_font);
        s.interface_size = prefs.interface_font_size;
        s.resolve(cx);
        cx.refresh_windows();
    });
}
pub fn appearance_changed(appearance: WindowAppearance, cx: &mut App) {
    ensure(cx);
    cx.update_global::<Controller, _>(|s, cx| {
        s.appearance = appearance;
        s.resolve(cx);
    });
}
pub(crate) fn system_observed(theme: Option<Theme>, cx: &mut App) {
    cx.update_global::<Controller, _>(|s, cx| {
        // An observation never captures the selection from when its I/O started.
        if s.omarchy != theme {
            s.omarchy = theme;
            s.resolve(cx);
        }
    });
}
/// Resolve the draft locally: a preview must not change another window's theme.
pub fn preview(choice: &str, cx: &App) -> Theme {
    let controller = cx.try_global::<Controller>();
    let system =
        || native_theme(controller.map_or_else(|| cx.window_appearance(), |s| s.appearance));
    match choice {
        "light" => studio(true),
        "dark" => studio(false),
        "system" => system(),
        "omarchy" => controller
            .and_then(|s| s.omarchy.clone())
            .unwrap_or_else(system),
        id => embedded(id).unwrap_or_else(system),
    }
}
pub fn description(cx: &App) -> String {
    match cx.try_global::<Controller>() {
        Some(s) => format!(
            "Currently: {} — {}{}",
            s.resolved.name,
            s.source,
            if !matches!(s.choice.as_str(), "system" | "light" | "dark" | "omarchy")
                && !PALETTES.iter().any(|p| p.id == s.choice)
            {
                " (saved palette unavailable)"
            } else {
                ""
            }
        ),
        None => "System switches between Rowboat Light and Dark.".into(),
    }
}
