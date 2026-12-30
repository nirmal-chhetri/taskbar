use crate::engine::visibility::position::Edge;

#[derive(Debug, Clone, PartialEq)]
pub enum SmartCmd {
    On,
    Off,
    Status,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Status,
    Hide,
    Show,
    Autohide(Option<bool>),
    Smart(SmartCmd),
    Position(Option<Edge>),
    Help,
}

pub const HELP: &str = "\
taskbar-manager — lightweight Windows 11 taskbar control

USAGE:
    taskbar-manager <command> [args]

COMMANDS:
    status                     Show taskbar state (read-only)
    hide                       Hide the taskbar until `show` or recovery
    show                       Show the taskbar and clear the hidden marker
    autohide [on|off]          Get or set native auto-hide
    smart [on|off|status]      Smart auto-hide daemon (default: status)
    position [left|top|right|bottom]
                               Get or set taskbar edge
    help, --help, -h           Show this help

NOTES:
    `smart on` runs in the foreground until `smart off`.
    Crash markers live in %APPDATA%\\TaskbarManager.";

pub fn parse(args: &[String]) -> Result<Command, String> {
    let Some(cmd) = args.first() else {
        return Ok(Command::Help);
    };
    let rest = &args[1..];
    match cmd.as_str() {
        "status" => Ok(Command::Status),
        "hide" => Ok(Command::Hide),
        "show" => Ok(Command::Show),
        "autohide" => match rest.first().map(|s| s.as_str()) {
            None => Ok(Command::Autohide(None)),
            Some("on") => Ok(Command::Autohide(Some(true))),
            Some("off") => Ok(Command::Autohide(Some(false))),
            Some(other) => Err(format!("unknown autohide argument: {other}")),
        },
        "smart" => match rest.first().map(|s| s.as_str()) {
            None | Some("status") => Ok(Command::Smart(SmartCmd::Status)),
            Some("on") => Ok(Command::Smart(SmartCmd::On)),
            Some("off") => Ok(Command::Smart(SmartCmd::Off)),
            Some(other) => Err(format!("unknown smart argument: {other}")),
        },
        "position" => match rest.first().map(|s| s.as_str()) {
            None => Ok(Command::Position(None)),
            Some(name) => Edge::parse(name)
                .map(|e| Command::Position(Some(e)))
                .ok_or_else(|| format!("unknown position: {name} (use left, top, right, bottom)")),
        },
        "help" | "--help" | "-h" => Ok(Command::Help),
        other => Err(format!("unknown command: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn empty_is_help() {
        assert_eq!(parse(&args(&[])).unwrap(), Command::Help);
    }

    #[test]
    fn parses_simple_commands() {
        assert_eq!(parse(&args(&["status"])).unwrap(), Command::Status);
        assert_eq!(parse(&args(&["hide"])).unwrap(), Command::Hide);
        assert_eq!(parse(&args(&["show"])).unwrap(), Command::Show);
        assert_eq!(parse(&args(&["help"])).unwrap(), Command::Help);
        assert_eq!(parse(&args(&["--help"])).unwrap(), Command::Help);
    }

    #[test]
    fn parses_autohide() {
        assert_eq!(parse(&args(&["autohide"])).unwrap(), Command::Autohide(None));
        assert_eq!(parse(&args(&["autohide", "on"])).unwrap(), Command::Autohide(Some(true)));
        assert_eq!(parse(&args(&["autohide", "off"])).unwrap(), Command::Autohide(Some(false)));
        assert!(parse(&args(&["autohide", "maybe"])).is_err());
    }

    #[test]
    fn parses_smart() {
        assert_eq!(parse(&args(&["smart"])).unwrap(), Command::Smart(SmartCmd::Status));
        assert_eq!(parse(&args(&["smart", "status"])).unwrap(), Command::Smart(SmartCmd::Status));
        assert_eq!(parse(&args(&["smart", "on"])).unwrap(), Command::Smart(SmartCmd::On));
        assert_eq!(parse(&args(&["smart", "off"])).unwrap(), Command::Smart(SmartCmd::Off));
        assert!(parse(&args(&["smart", "bogus"])).is_err());
    }

    #[test]
    fn parses_position() {
        assert_eq!(parse(&args(&["position"])).unwrap(), Command::Position(None));
        for (name, edge) in [
            ("left", Edge::Left),
            ("top", Edge::Top),
            ("right", Edge::Right),
            ("bottom", Edge::Bottom),
        ] {
            assert_eq!(parse(&args(&["position", name])).unwrap(), Command::Position(Some(edge)));
        }
        assert!(parse(&args(&["position", "middle"])).is_err());
    }

    #[test]
    fn rejects_unknown() {
        assert!(parse(&args(&["bogus"])).is_err());
    }
}
