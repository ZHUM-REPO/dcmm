//! Launch options: what Deadlock is started with.
//!
//! The switches offered here were checked against the game's own files (build
//! 6916, 20 December 2026). Source 2 keeps the options it knows as hashed
//! names, and these are among them: `-novid`, `-console`, `-condebug`,
//! `-high`, `-nojoy`, `-novsync`, `-dx11`, `-vulkan`, `-fullscreen`, `-sw`
//! and `-noborder`. Some that guides often name are not, for example
//! `-windowed`, `-preload` and `-exec`; they are kept when somebody types
//! them, but not offered.
//!
//! A `+` starts a console command that runs when the game has started.

use serde::{Deserialize, Serialize};

const MAX_OWN: usize = 50;
const MAX_NAME: usize = 60;
const MAX_ARGS: usize = 500;

/// Which graphics API the game is told to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Renderer {
    /// Whatever the game's own settings say.
    #[default]
    Game,
    Dx11,
    Vulkan,
}

/// How the game's window is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Window {
    /// Whatever the game's own settings say.
    #[default]
    Game,
    Fullscreen,
    Borderless,
    Window,
}

/// Options the user typed, with a switch and a name of their own.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OwnOption {
    /// May be empty: the options themselves are shown then.
    pub name: String,
    pub args: String,
    pub on: bool,
}

/// Everything Deadlock is started with, as switches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LaunchOptions {
    /// `-novid`
    pub skip_intro: bool,
    /// `-console`
    pub console: bool,
    /// `-condebug`: the console is also written to `console.log`.
    pub console_log: bool,
    /// `-high`
    pub high_priority: bool,
    /// `-nojoy`
    pub no_controller: bool,
    /// `-novsync`
    pub no_vsync: bool,
    /// `+exec autoexec`. The engine runs that file by itself at every start;
    /// this runs it once more.
    pub autoexec: bool,
    pub renderer: Renderer,
    pub window: Window,
    pub own: Vec<OwnOption>,
    /// "Launch without mods" uses the options, too.
    pub without_mods: bool,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        LaunchOptions {
            skip_intro: false,
            console: false,
            console_log: false,
            high_priority: false,
            no_controller: false,
            no_vsync: false,
            autoexec: false,
            renderer: Renderer::Game,
            window: Window::Game,
            own: Vec::new(),
            without_mods: true,
        }
    }
}

/// Splits typed options into arguments: at spaces, except inside double
/// quotes (which are taken off).
pub fn split(text: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let (mut quoted, mut started) = (false, false);
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    args.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            c if c.is_control() => {}
            c => {
                current.push(c);
                started = true;
            }
        }
    }
    if started {
        args.push(current);
    }
    args.retain(|a| !a.is_empty());
    args
}

/// Arguments as one line, the way they are typed.
pub fn join(args: &[String]) -> String {
    args.iter()
        .map(|a| {
            if a.contains(char::is_whitespace) {
                format!("\"{a}\"")
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The same options as a log or a note may have them: without the password
/// for a server.
pub fn without_password(args: &[String]) -> Vec<String> {
    let mut hide = false;
    args.iter().map(|a| if std::mem::replace(&mut hide, is_same(a, "+password")) { "***".to_string() } else { a.clone() }).collect()
}

fn is_same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Takes every `flag` out of `args`; `true` if there was one.
fn take(args: &mut Vec<String>, flag: &str) -> bool {
    let before = args.len();
    args.retain(|a| !is_same(a, flag));
    args.len() != before
}

fn has(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| is_same(a, flag))
}

impl LaunchOptions {
    /// Switches on what is typed among the options DCMM has a switch for, and
    /// returns the rest.
    fn absorb(&mut self, mut args: Vec<String>) -> Vec<String> {
        for (flag, switch) in [
            ("-novid", &mut self.skip_intro),
            ("-console", &mut self.console),
            ("-condebug", &mut self.console_log),
            ("-high", &mut self.high_priority),
            ("-nojoy", &mut self.no_controller),
            ("-novsync", &mut self.no_vsync),
        ] {
            if take(&mut args, flag) {
                *switch = true;
            }
        }
        // The last one typed is the one that is meant.
        let last = args
            .iter()
            .rev()
            .find(|a| is_same(a, "-dx11") || is_same(a, "-vulkan"))
            .cloned();
        if let Some(last) = last {
            self.renderer = if is_same(&last, "-dx11") {
                Renderer::Dx11
            } else {
                Renderer::Vulkan
            };
            take(&mut args, "-dx11");
            take(&mut args, "-vulkan");
        }
        if take(&mut args, "-fullscreen") {
            self.window = Window::Fullscreen;
        } else if has(&args, "-sw") {
            // Without -sw, -noborder is left as it was typed.
            take(&mut args, "-sw");
            self.window = if take(&mut args, "-noborder") {
                Window::Borderless
            } else {
                Window::Window
            };
        }
        while let Some(i) = args.windows(2).position(|pair| {
            is_same(&pair[0], "+exec")
                && (is_same(&pair[1], "autoexec") || is_same(&pair[1], "autoexec.cfg"))
        }) {
            args.drain(i..i + 2);
            self.autoexec = true;
        }
        args
    }

    /// Tidies what came from the window or a hand-edited file: options with a
    /// switch of their own become that switch, empty entries go.
    pub fn sanitized(mut self) -> Self {
        let mut kept = Vec::new();
        for own in std::mem::take(&mut self.own).into_iter().take(MAX_OWN) {
            let text: String = own.args.chars().take(MAX_ARGS).collect();
            let mut args = split(&text);
            // One that is switched off changes nothing until it is used.
            if own.on {
                args = self.absorb(args);
            }
            if args.is_empty() {
                continue;
            }
            let name: String = own
                .name
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(MAX_NAME)
                .collect();
            kept.push(OwnOption {
                name,
                args: join(&args),
                on: own.on,
            });
        }
        self.own = kept;
        self
    }

    /// The one line of text that versions before 0.52.0 kept.
    pub fn take_over(&mut self, text: &str) {
        if !text.trim().is_empty() {
            self.own.push(OwnOption {
                name: String::new(),
                args: text.trim().to_string(),
                on: true,
            });
        }
    }

    /// The arguments for a start with or without mods.
    pub fn args(&self, modded: bool) -> Vec<String> {
        if !modded && !self.without_mods {
            return Vec::new();
        }
        let mut args: Vec<String> = Vec::new();
        for (on, flag) in [
            (self.skip_intro, "-novid"),
            (self.console, "-console"),
            (self.console_log, "-condebug"),
            (self.high_priority, "-high"),
            (self.no_controller, "-nojoy"),
            (self.no_vsync, "-novsync"),
        ] {
            if on {
                args.push(flag.into());
            }
        }
        match self.renderer {
            Renderer::Game => {}
            Renderer::Dx11 => args.push("-dx11".into()),
            Renderer::Vulkan => args.push("-vulkan".into()),
        }
        match self.window {
            Window::Game => {}
            Window::Fullscreen => args.push("-fullscreen".into()),
            Window::Borderless => args.extend(["-sw".into(), "-noborder".into()]),
            Window::Window => args.push("-sw".into()),
        }
        // Commands run in this order: what the user typed comes after
        // autoexec.cfg and so has the last word.
        if self.autoexec {
            args.extend(["+exec".into(), "autoexec".into()]);
        }
        for own in self.own.iter().filter(|o| o.on) {
            args.extend(split(&own.args));
        }
        args
    }

    /// The arguments as one line, to show and to log.
    pub fn line(&self, modded: bool) -> String {
        join(&self.args(modded))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str) -> LaunchOptions {
        let mut options = LaunchOptions::default();
        options.take_over(text);
        options.sanitized()
    }

    #[test]
    fn a_password_for_a_server_stays_out_of_logs() {
        let args = |text: &str| text.split(' ').map(str::to_string).collect::<Vec<_>>();
        assert_eq!(without_password(&args("-condebug +password secret +connect [A:1:1:1]")), args("-condebug +password *** +connect [A:1:1:1]"));
        assert_eq!(without_password(&args("+Password a +password b -high")), args("+Password *** +password *** -high"));
        assert_eq!(without_password(&args("-high +password")), args("-high +password"));
    }

    #[test]
    fn typed_options_become_switches_and_the_rest_is_kept() {
        let o = typed("  -novid -HIGH +fps_max 240  -w 1920 -h 1080 ");
        assert!(o.skip_intro && o.high_priority && !o.console);
        assert_eq!(o.own.len(), 1);
        assert_eq!(o.own[0].args, "+fps_max 240 -w 1920 -h 1080");
        assert!(o.own[0].on && o.own[0].name.is_empty());
        assert_eq!(o.line(true), "-novid -high +fps_max 240 -w 1920 -h 1080");

        let o = typed("-novid -console -condebug -nojoy -novsync");
        assert!(o.own.is_empty(), "nothing is left to type");
        assert_eq!(o.line(true), "-novid -console -condebug -nojoy -novsync");
        assert_eq!(typed("").line(true), "");
        assert_eq!(typed(" \t ").own.len(), 0);
    }

    #[test]
    fn options_that_exclude_each_other_are_one_choice() {
        assert_eq!(typed("-dx11 -vulkan").renderer, Renderer::Vulkan);
        assert_eq!(typed("-vulkan -dx11").line(true), "-dx11");
        assert_eq!(typed("-sw -noborder").window, Window::Borderless);
        assert_eq!(typed("-noborder -sw").line(true), "-sw -noborder");
        assert_eq!(typed("-sw").window, Window::Window);
        assert_eq!(typed("-fullscreen").window, Window::Fullscreen);
        // Deadlock does not know -windowed: it stays what was typed.
        let o = typed("-windowed -noborder");
        assert_eq!(o.window, Window::Game);
        assert_eq!(o.line(true), "-windowed -noborder");
    }

    #[test]
    fn autoexec_runs_before_what_was_typed() {
        let o = typed("+fps_max 0 +exec autoexec.cfg +exec practice");
        assert!(o.autoexec);
        assert_eq!(o.line(true), "+exec autoexec +fps_max 0 +exec practice");
    }

    #[test]
    fn quotes_keep_an_argument_together() {
        assert_eq!(split(r#"+say "good luck" -x"#), ["+say", "good luck", "-x"]);
        assert_eq!(split(r#""never closed"#), ["never closed"]);
        assert_eq!(split("a\nb\tc"), ["a", "b", "c"]);
        assert_eq!(split(r#""""#), Vec::<String>::new());
        let o = typed(r#"+say "good luck""#);
        assert_eq!(o.line(true), r#"+say "good luck""#);
        assert_eq!(o.args(true), ["+say", "good luck"]);
    }

    #[test]
    fn a_switched_off_entry_is_left_alone_and_not_used() {
        let own = vec![
            OwnOption { name: "  Low \n latency ".into(), args: "-novid +fps_max 60".into(), on: false },
            OwnOption { name: "Nothing".into(), args: "  ".into(), on: true },
        ];
        let o = LaunchOptions { own, ..Default::default() }.sanitized();
        assert!(!o.skip_intro);
        assert_eq!(o.own.len(), 1);
        assert_eq!(o.own[0].name, "Low latency");
        assert_eq!(o.own[0].args, "-novid +fps_max 60");
        assert_eq!(o.line(true), "");
    }

    #[test]
    fn launching_without_mods_can_leave_the_options_out() {
        let mut o = typed("-novid");
        assert_eq!(o.line(false), "-novid", "as it always was");
        o.without_mods = false;
        assert_eq!(o.line(false), "");
        assert_eq!(o.line(true), "-novid");
    }

    #[test]
    fn odd_input_is_cut_to_size() {
        let mut o = LaunchOptions::default();
        for i in 0..80 {
            o.own.push(OwnOption { name: "n".repeat(200), args: format!("+a{i} {}", "x".repeat(900)), on: true });
        }
        let o = o.sanitized();
        assert_eq!(o.own.len(), MAX_OWN);
        assert_eq!(o.own[0].name.len(), MAX_NAME);
        assert!(o.own[0].args.len() <= MAX_ARGS);
        // Unknown or missing fields in the file do no harm.
        let o: LaunchOptions = serde_json::from_str(r#"{"skipIntro":true,"later":1}"#).unwrap();
        assert!(o.skip_intro && o.without_mods);
    }
}
