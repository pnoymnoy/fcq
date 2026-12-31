//! Slash commands, after 3.0's `slash_commands.ts`. `/me` and `/warn` are chat text, not commands.

use crate::proto::Client;
use crate::state::{Key, State, starts_with_word, unbracket};
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Send(Client),
    Close,
    Open(String),
    Clear,
    Info(String),
    Copy(String, String),
}

pub const CONSOLE: u8 = 1;
pub const CHANNEL: u8 = 2;
pub const PRIVATE: u8 = 4;
const ANY: u8 = CONSOLE | CHANNEL | PRIVATE;

/// Global-staff commands are hidden from anyone without the permission. Room ranks are the server's
/// to check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    None,
    Admin,
    ChatOp,
    ChannelMod,
    RoomOp,
    RoomOwner,
}

impl Permission {
    pub fn visible(self, mask: u64) -> bool {
        match self {
            Permission::Admin => mask & 1 != 0,
            Permission::ChatOp => mask & 2 != 0,
            Permission::ChannelMod => mask & 4 != 0,
            _ => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum P {
    Str,
    Char,
    Num,
    Status,
    Mode,
    Save,
}

fn n(s: &str) -> i64 {
    s.parse().unwrap_or(0)
}

struct Ctx {
    channel: String,
    channel_name: String,
    partner: String,
}

pub struct Command {
    pub name: &'static str,
    pub context: u8,
    pub permission: Permission,
    pub usage: &'static str,
    /// No description keeps the command out of the help.
    pub text: &'static str,
    params: &'static [P],
    run: fn(&Ctx, &[String]) -> Action,
}

fn raw(code: &str, payload: Value) -> Action {
    Action::Send(Client::Raw(code.into(), Some(payload)))
}

fn bare(code: &str) -> Action {
    Action::Send(Client::Raw(code.into(), None))
}

macro_rules! cmd {
    ($name:literal, $ctx:expr, $perm:ident, $usage:literal, $text:literal, [$($p:ident),*], $run:expr) => {
        Command { name: $name, context: $ctx, permission: Permission::$perm, usage: $usage, text: $text, params: &[$(P::$p),*], run: $run }
    };
}

pub static COMMANDS: &[Command] = &[
    cmd!("reward", ANY, Admin, "<character>", "Reward a user with a special status until they change it or log out.", [Char], |_, v| raw("RWD", json!({"character": v[0]}))),
    cmd!("greports", ANY, ChannelMod, "", "Request the pending chat reports.", [], |_, _| bare("PCR")),
    cmd!("join", ANY, None, "<channel>", "Join a channel by name (official) or ID (private room).", [Str], |_, v| raw("JCH", json!({"channel": v[0]}))),
    cmd!("close", CHANNEL | PRIVATE, None, "", "Close this conversation.", [], |_, _| Action::Close),
    cmd!("priv", ANY, None, "<character>", "Open a conversation with a character.", [Char], |_, v| Action::Open(v[0].clone())),
    cmd!("uptime", ANY, None, "", "Show the server's uptime statistics.", [], |_, _| bare("UPT")),
    cmd!("clear", ANY, None, "", "Empty this tab's messages (logs stay).", [], |_, _| Action::Clear),
    cmd!("status", ANY, None, "<status> [message]", "Set your status (online, looking, away, busy, dnd) and an optional message.", [Status, Str], |_, v| {
        Action::Send(Client::Sta { status: v[0].clone(), statusmsg: v[1].clone() })
    }),
    cmd!("roll", CHANNEL | PRIVATE, None, "<dice>", "Roll dice, e.g. 1d6+1d20-5; everyone here sees the result.", [Str], |c, v| {
        let dice = &v[0];
        if dice.eq_ignore_ascii_case("inf") {
            return Action::Info("Inf took many lives during its reign. Thankfully, you have been spared.".into());
        }
        roll(c, dice)
    }),
    cmd!("bottle", CHANNEL | PRIVATE, None, "", "Spin the bottle: picks a member of this tab.", [], |c, _| roll(c, "bottle")),
    cmd!("kick", CHANNEL, RoomOp, "<character>", "Remove a character from this channel.", [Char], |c, v| raw("CKU", json!({"channel": c.channel, "character": v[0]}))),
    cmd!("ban", CHANNEL, RoomOp, "<character>", "Ban a character from this channel.", [Char], |c, v| raw("CBU", json!({"channel": c.channel, "character": v[0]}))),
    cmd!("unban", CHANNEL, RoomOp, "<character>", "Unban a character from this channel.", [Char], |c, v| raw("CUB", json!({"channel": c.channel, "character": v[0]}))),
    cmd!("banlist", CHANNEL, RoomOp, "", "Request this channel's ban list (the answer shows in the console).", [], |c, _| raw("CBL", json!({"channel": c.channel}))),
    cmd!("timeout", CHANNEL, RoomOp, "<character>, <minutes>", "Ban a character from this channel for a while.", [Char, Num], |c, v| {
        raw("CTU", json!({"channel": c.channel, "character": v[0], "length": n(&v[1])}))
    }),
    cmd!("gkick", ANY, ChatOp, "<character>", "Remove a character from the chat.", [Char], |_, v| raw("KIK", json!({"character": v[0]}))),
    cmd!("gban", ANY, ChatOp, "<character>", "Ban a character from the chat.", [Char], |_, v| raw("ACB", json!({"character": v[0]}))),
    cmd!("gunban", ANY, ChatOp, "<character>", "Unban a character from the chat.", [Char], |_, v| raw("UNB", json!({"character": v[0]}))),
    cmd!("gtimeout", ANY, ChatOp, "<character>, <minutes> <reason>", "Ban a character from the chat for a while.", [Char, Num, Str], |_, v| {
        raw("TMO", json!({"character": v[0], "time": n(&v[1]), "reason": v[2]}))
    }),
    cmd!("setowner", CHANNEL, RoomOwner, "<character>", "Make another character this channel's owner.", [Char], |c, v| raw("CSO", json!({"channel": c.channel, "character": v[0]}))),
    cmd!("ignore", ANY, None, "<character>", "Ignore a character and discard their messages.", [Char], |_, v| raw("IGN", json!({"action": "add", "character": v[0]}))),
    cmd!("unignore", ANY, None, "<character>", "Stop ignoring a character.", [Char], |_, v| raw("IGN", json!({"action": "delete", "character": v[0]}))),
    cmd!("ignorelist", ANY, None, "", "List the characters you ignore.", [], |_, _| Action::Info(String::new())),
    cmd!("makeroom", ANY, None, "<name>", "Create a private room; only those you /invite can join.", [Str], |_, v| raw("CCR", json!({"channel": v[0]}))),
    cmd!("gop", ANY, Admin, "<character>", "Make a character a global chat operator.", [Char], |_, v| raw("AOP", json!({"character": v[0]}))),
    cmd!("gdeop", ANY, Admin, "<character>", "Remove a character's global chat operator rank.", [Char], |_, v| raw("DOP", json!({"character": v[0]}))),
    cmd!("op", CHANNEL, RoomOwner, "<character>", "Make a character an operator of this channel.", [Char], |c, v| raw("COA", json!({"channel": c.channel, "character": v[0]}))),
    cmd!("deop", CHANNEL, RoomOwner, "<character>", "Remove a character's operator rank in this channel.", [Char], |c, v| raw("COR", json!({"channel": c.channel, "character": v[0]}))),
    cmd!("scop", ANY, Admin, "<character>", "Make a character a super channel operator.", [Char], |_, v| raw("SCP", json!({"action": "add", "character": v[0]}))),
    cmd!("scdeop", ANY, Admin, "<character>", "Remove a character's super channel operator rank.", [Char], |_, v| raw("SCP", json!({"action": "remove", "character": v[0]}))),
    cmd!("oplist", CHANNEL, None, "", "List this channel's operators.", [], |c, _| raw("COL", json!({"channel": c.channel}))),
    cmd!("invite", CHANNEL, RoomOp, "<character>", "Invite a character to this channel, even if it's closed.", [Char], |c, v| raw("CIU", json!({"channel": c.channel, "character": v[0]}))),
    cmd!("closeroom", CHANNEL, RoomOwner, "", "Close this room: only invited characters can join.", [], |c, _| raw("RST", json!({"channel": c.channel, "status": "private"}))),
    cmd!("openroom", CHANNEL, RoomOwner, "", "Open this room to everyone and list it.", [], |c, _| raw("RST", json!({"channel": c.channel, "status": "public"}))),
    cmd!("setmode", CHANNEL, RoomOwner, "<ads|chat|both>", "Set whether ads and/or chat are allowed here.", [Mode], |c, v| raw("RMO", json!({"channel": c.channel, "mode": v[0]}))),
    cmd!("setdescription", CHANNEL, RoomOp, "<description>", "Set this room's description (BBCode allowed).", [Str], |c, v| raw("CDS", json!({"channel": c.channel, "description": v[0]}))),
    cmd!("code", CHANNEL, RoomOwner, "", "Copy a BBCode link to this channel.", [], |c, _| {
        Action::Copy(format!("[session={}]{}[/session]", unbracket(&c.channel_name), c.channel), "Channel code copied to your clipboard.".into())
    }),
    cmd!("killchannel", CHANNEL, RoomOwner, "", "Permanently destroy this room.", [], |c, _| raw("KIC", json!({"channel": c.channel}))),
    cmd!("createchannel", ANY, ChatOp, "<name>", "Create an official, staff-moderated channel.", [Str], |_, v| raw("CRC", json!({"channel": v[0]}))),
    cmd!("broadcast", ANY, Admin, "<message>", "Alert everyone connected with a message.", [Str], |_, v| raw("BRO", json!({"message": v[0]}))),
    cmd!("reloadconfig", ANY, Admin, "[save]", "Reload the server's config; \"save\" stores ops, bans and channels first.", [Save], |_, v| if v[0].is_empty() { bare("RLD") } else { raw("RLD", json!({"save": v[0]})) }),
    cmd!("xyzzy", ANY, Admin, "<command> <arguments>", "Run a debug command on the server.", [Str, Str], |_, v| raw("ZZZ", json!({"command": v[0], "arg": v[1]}))),
    Command { name: "elf", context: ANY, permission: Permission::None, usage: "", text: "", params: &[], run: |_, _| elf() },
];

fn roll(c: &Ctx, dice: &str) -> Action {
    if c.channel.is_empty() {
        raw("RLL", json!({"recipient": c.partner, "dice": dice}))
    } else {
        raw("RLL", json!({"channel": c.channel, "dice": dice}))
    }
}

fn elf() -> Action {
    const ELF: &[&str] = &[
        "Love yourself, pet an elf!!!",
        "Don't forget to water your elf today!",
        "Please don't let your elf eat out of the trash can.",
        "What are elves? We just don't know.",
    ];
    Action::Info(ELF[fastrand::usize(..ELF.len())].into())
}

pub fn help(state: &State, key: &Key) -> String {
    let bit = match key {
        Key::Console => CONSOLE,
        Key::Channel(_) => CHANNEL,
        Key::Private(_) => PRIVATE,
    };
    let mask = state.permissions();
    let mut list: Vec<Value> = COMMANDS
        .iter()
        .filter(|c| !c.text.is_empty() && c.context & bit != 0 && c.permission.visible(mask))
        .map(|c| {
            json!({ "name": c.name, "usage": format!("/{} {}", c.name, c.usage).trim_end(), "text": c.text })
        })
        .collect();
    if bit != CONSOLE {
        list.push(json!({ "name": "me", "usage": "/me <message>", "text": "Post as an action your character performs." }));
    }
    if bit == CHANNEL {
        list.push(json!({ "name": "warn", "usage": "/warn <message>", "text": "Post a warning, formatted differently (for moderators)." }));
    }
    list.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    Value::Array(list).to_string()
}

pub fn is_command(text: &str) -> bool {
    text.starts_with('/') && !starts_with_word(text, "/me") && !starts_with_word(text, "/warn")
}

const USAGE: &str = "Please use the Help (click the ? button) if you need further information.";

fn invalid(what: &str) -> String {
    format!("The value for the parameter {what} is invalid. {USAGE}")
}

pub fn parse(state: &State, key: &Key, input: &str) -> Result<Action, String> {
    let (name, args) = match input.find(' ') {
        Some(i) => (&input[1..i], &input[i + 1..]),
        None => (&input[1..], ""),
    };
    let name = name.to_lowercase();
    let mask = state.permissions();
    let Some(cmd) = COMMANDS.iter().find(|c| c.name == name && c.permission.visible(mask)) else {
        return Err("Unknown command. For a list of valid commands, please click the ? button.".into());
    };
    let (ctx_bit, ctx) = match key {
        Key::Console => (CONSOLE, Ctx { channel: String::new(), channel_name: String::new(), partner: String::new() }),
        Key::Channel(id) => {
            let name = state.channel_index(id).map(|i| state.channels[i].conv.name.clone()).unwrap_or_default();
            (CHANNEL, Ctx { channel: id.clone(), channel_name: name, partner: String::new() })
        }
        Key::Private(n) => {
            let partner = state.private_index(n).map_or_else(|| n.clone(), |i| state.privates[i].character.clone());
            (PRIVATE, Ctx { channel: String::new(), channel_name: String::new(), partner })
        }
    };
    if cmd.context & ctx_bit == 0 {
        return Err(format!("This command cannot be used here. {USAGE}"));
    }

    let mut values = Vec::new();
    let mut rest = args;
    for (i, p) in cmd.params.iter().enumerate() {
        rest = rest.trim_start_matches(' ');
        let (value, tail) = rest.split_once(if *p == P::Char { ',' } else { ' ' }).unwrap_or((rest, ""));
        if value.is_empty() {
            if matches!(p, P::Save) || (cmd.name == "status" && i == 1) {
                values.push(String::new());
                continue;
            }
            return Err(format!("This command requires more parameters. {USAGE}"));
        }
        values.push(match p {
            P::Str if i + 1 == cmd.params.len() => rest.to_string(),
            P::Str => value.into(),
            P::Status => {
                let s = crate::state::STATUSES.iter().find(|s| s.3 && s.0.eq_ignore_ascii_case(value));
                s.ok_or_else(|| invalid("status"))?.0.to_string()
            }
            P::Mode if ["ads", "chat", "both"].contains(&value) => value.into(),
            P::Mode => return Err(invalid("mode")),
            P::Save if value == "save" => value.into(),
            P::Save => return Err(invalid(value)),
            P::Num => value.trim().parse::<i64>().map_err(|_| invalid(&i.to_string()))?.to_string(),
            // Server rejects bad names itself. Quotes force a name that isn't listed online.
            P::Char => match value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
                Some(quoted) => quoted.trim().into(),
                None => match state.character(value.trim()).filter(|c| c.status != "offline") {
                    Some(c) => c.name.clone(),
                    None => return Err(format!("The character you entered is not online. Put the name in double quotes if you want to override. {USAGE}")),
                },
            },
        });
        rest = tail;
    }

    if cmd.name == "ignorelist" {
        let mut names: Vec<_> = state.ignored.iter().cloned().collect();
        names.sort();
        return Ok(Action::Info(format!("You are currently ignoring: {}", names.join(", "))));
    }
    Ok((cmd.run)(&ctx, &values))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::Server;
    use crate::settings::CharacterData;

    fn state() -> State {
        let mut s = State::new("Me", CharacterData::default());
        for frame in [
            r#"LIS {"characters":[["Me","Female","online",""],["John Smith","Male","online",""],["Bob","Male","busy",""]]}"#,
            r#"JCH {"channel":"ADH-abc","character":{"identity":"Me"},"title":"[RP] My Room"}"#,
        ] {
            s.apply(Server::parse(frame).unwrap(), 0);
        }
        s
    }

    fn raw_of(a: Action) -> String {
        let Action::Send(c) = a else { panic!("{a:?}") };
        c.encode()
    }

    #[test]
    fn help_lists_what_applies_here() {
        let s = state();
        let names = |k: &Key| serde_json::from_str::<Vec<Value>>(&help(&s, k)).unwrap().iter().map(|c| c["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert!(names(&Key::Console).contains(&"join".to_string()) && !names(&Key::Console).contains(&"kick".to_string()));
        assert!(names(&Key::Channel("adh-abc".into())).contains(&"kick".to_string()) && !names(&Key::Console).contains(&"broadcast".to_string()));
        assert!(COMMANDS.iter().filter(|c| c.name != "elf").all(|c| !c.text.is_empty()));
    }

    #[test]
    fn me_and_warn_are_chat_not_commands() {
        assert!(!is_command("/me waves") && !is_command("/warn stop") && !is_command("hi"));
        assert!(is_command("/roll 1d6") && is_command("/meow"));
    }

    #[test]
    fn parses_parameters_like_f_chat() {
        let s = state();
        let room = Key::Channel("adh-abc".into());
        assert_eq!(raw_of(parse(&s, &room, "/kick John Smith").unwrap()), r#"CKU {"channel":"adh-abc","character":"John Smith"}"#);
        assert_eq!(raw_of(parse(&s, &room, "/op john smith").unwrap()), r#"COA {"channel":"adh-abc","character":"John Smith"}"#);
        assert_eq!(
            raw_of(parse(&s, &room, "/timeout John Smith, 15").unwrap()),
            r#"CTU {"channel":"adh-abc","character":"John Smith","length":15}"#
        );
        assert_eq!(
            raw_of(parse(&s, &Key::Console, "/status BUSY back at 5").unwrap()),
            r#"STA {"status":"busy","statusmsg":"back at 5"}"#
        );
        assert_eq!(raw_of(parse(&s, &Key::Console, "/status away").unwrap()), r#"STA {"status":"away","statusmsg":""}"#);
        assert_eq!(raw_of(parse(&s, &Key::Private("bob".into()), "/roll 2d6+1").unwrap()), r#"RLL {"dice":"2d6+1","recipient":"bob"}"#);
        assert_eq!(parse(&s, &room, "/code").unwrap(), Action::Copy("[session=RP My Room]adh-abc[/session]".into(), "Channel code copied to your clipboard.".into()));
    }

    #[test]
    fn staff_commands_are_unknown_without_the_permission() {
        let mut s = state();
        assert!(parse(&s, &Key::Console, "/gkick Bob").unwrap_err().starts_with("Unknown command"));
        // Like fserv: a JSON real. 3 = admin and chat operator.
        s.apply(Server::parse(r#"VAR {"variable":"permissions","value":3.0}"#).unwrap(), 0);
        assert_eq!(raw_of(parse(&s, &Key::Console, "/gkick Bob").unwrap()), r#"KIK {"character":"Bob"}"#);
        assert_eq!(raw_of(parse(&s, &Key::Console, "/reloadconfig").unwrap()), "RLD");
    }

    #[test]
    fn rejects_bad_input_with_f_chat_messages() {
        let s = state();
        assert!(parse(&s, &Key::Console, "/nope").unwrap_err().starts_with("Unknown command"));
        assert!(parse(&s, &Key::Console, "/kick Bob").unwrap_err().starts_with("This command cannot be used here"));
        assert!(parse(&s, &Key::Console, "/ignore").unwrap_err().starts_with("This command requires more"));
        assert!(parse(&s, &Key::Console, "/ignore Offline Guy").unwrap_err().contains("not online"));
        assert!(raw_of(parse(&s, &Key::Console, r#"/ignore "Offline Guy""#).unwrap()).contains("Offline Guy"));
        assert_eq!(parse(&s, &Key::Console, "/status sleepy").unwrap_err(), invalid("status"));
        assert!(parse(&s, &Key::Channel("adh-abc".into()), "/timeout Bob, soon").is_err());
    }
}
