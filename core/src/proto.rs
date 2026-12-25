use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Identity {
    pub identity: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ChannelEntry {
    pub name: String,
    #[serde(default)]
    pub title: String,
    pub characters: u32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "t", content = "c", rename_all = "UPPERCASE")]
pub enum Server {
    Adl { ops: Vec<String> },
    Aop { character: String },
    Bro { message: String, #[serde(default)] character: Option<String> },
    Cbu { operator: String, channel: String, character: String },
    Cds { channel: String, description: String },
    Cha { channels: Vec<ChannelEntry> },
    Ciu { sender: String, title: String, name: String },
    Cku { operator: String, channel: String, character: String },
    Coa { character: String, channel: String },
    Col { channel: String, oplist: Vec<String> },
    Con { count: u32 },
    Cor { character: String, channel: String },
    Cso { character: String, channel: String },
    Ctu { operator: String, channel: String, length: u32, character: String },
    Dop { character: String },
    Err { number: i32, message: String },
    Fks { characters: Vec<String> },
    Fln { character: String },
    Frl { characters: Vec<String> },
    Hlo { message: String },
    Ich { users: Vec<Identity>, channel: String, mode: String },
    Idn { character: String },
    Ign { action: String, #[serde(default)] characters: Vec<String>, #[serde(default)] character: Option<String> },
    Jch { channel: String, character: Identity, #[serde(default)] title: String },
    Lch { channel: String, character: String },
    Lis { characters: Vec<(String, String, String, String)> },
    Lrp { character: String, message: String, channel: String },
    Msg { character: String, message: String, channel: String },
    Nln { identity: String, gender: String, status: String },
    Ors { channels: Vec<ChannelEntry> },
    Pin,
    Pri { character: String, message: String },
    Rll(Roll),
    Rmo { mode: String, channel: String },
    Rtb(Rtb),
    Sfc(Value),
    Sta { status: String, character: String, #[serde(default)] statusmsg: String },
    Sys { message: String, #[serde(default)] channel: Option<String> },
    Tpn { character: String, status: String },
    Upt(Value),
    Var { variable: String, value: Value },
    Zzz { message: String },
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Roll {
    #[serde(rename = "type")]
    pub kind: String,
    pub character: String,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub recipient: Option<String>,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub rolls: Vec<String>,
    #[serde(default)]
    pub results: Vec<i64>,
    #[serde(default)]
    pub endresult: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Rtb {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub sender: Option<String>,
    #[serde(default)]
    pub subject: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub id: Option<i64>,
}

impl Server {
    pub fn parse(frame: &str) -> Result<Server, String> {
        let code = frame.get(..3).ok_or_else(|| format!("short frame: {frame:?}"))?;
        // 3.0 only parses a payload when the frame is longer than 6 bytes.
        let json = match frame.get(4..) {
            Some(p) if frame.len() > 6 => format!(r#"{{"t":"{code}","c":{p}}}"#),
            _ => format!(r#"{{"t":"{code}"}}"#),
        };
        serde_json::from_str(&json).map_err(|e| format!("{code}: {e}"))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "t", content = "c", rename_all = "UPPERCASE")]
pub enum Client {
    Idn { method: &'static str, account: String, ticket: String, character: String, cname: &'static str, cversion: &'static str },
    Pin,
    Cha,
    Ors,
    Jch { channel: String },
    Lch { channel: String },
    Pri { recipient: String, message: String },
    Msg { channel: String, message: String },
    Lrp { channel: String, message: String },
    Tpn { character: String, status: &'static str },
    Sta { status: String, statusmsg: String },
    Ign { action: &'static str, character: String },
    #[serde(skip)]
    Raw(String, Option<Value>),
}

impl Client {
    pub fn encode(&self) -> String {
        if let Client::Raw(code, payload) = self {
            return match payload {
                Some(p) => format!("{code} {p}"),
                None => code.clone(),
            };
        }
        let v = serde_json::to_value(self).expect("client commands serialize");
        let code = v["t"].as_str().unwrap();
        match v.get("c") {
            Some(c) => format!("{code} {c}"),
            None => code.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wiki_samples() {
        assert_eq!(Server::parse("PIN"), Ok(Server::Pin));
        assert_eq!(
            Server::parse(r#"MSG {"character":"A","message":"hi","channel":"Frontpage"}"#),
            Ok(Server::Msg { character: "A".into(), message: "hi".into(), channel: "Frontpage".into() })
        );
        let lis = Server::parse(r#"LIS {"characters": [["Alexandrea", "Female", "online", ""], ["Fa", "Female", "busy", "Away"]]}"#).unwrap();
        let Server::Lis { characters } = lis else { panic!() };
        assert_eq!(characters[1], ("Fa".into(), "Female".into(), "busy".into(), "Away".into()));
        assert!(matches!(
            Server::parse(r#"ICH {"users": [{"identity": "Shadlor"}], "channel": "Frontpage", "mode": "chat"}"#),
            Ok(Server::Ich { .. })
        ));
        assert!(matches!(
            Server::parse(r#"RLL {"target":"Teal Deer","channel":"ADH-c7f","message":"[b]M[/b] spins the bottle: [b]Teal Deer[/b]","type":"bottle","character":"M"}"#),
            Ok(Server::Rll(Roll { target: Some(_), .. }))
        ));
        assert!(matches!(Server::parse(r#"VAR {"value":"35868","variable":"permissions"}"#), Ok(Server::Var { .. })));
        assert!(matches!(Server::parse(r#"VAR {"value":["frontpage"],"variable":"icon_blacklist"}"#), Ok(Server::Var { .. })));
        assert!(matches!(Server::parse(r#"STA {"status":"looking","character":"J"}"#), Ok(Server::Sta { .. })));
        assert!(Server::parse(r#"QQQ {"x":1}"#).is_err());
        assert!(Server::parse("PI").is_err());
    }

    #[test]
    fn encodes_client_commands() {
        assert_eq!(Client::Pin.encode(), "PIN");
        assert_eq!(Client::Jch { channel: "Frontpage".into() }.encode(), r#"JCH {"channel":"Frontpage"}"#);
        assert_eq!(Client::Raw("CBL".into(), Some(serde_json::json!({"channel":"x"}))).encode(), r#"CBL {"channel":"x"}"#);
        assert_eq!(Client::Raw("UPT".into(), None).encode(), "UPT");
        let idn = Client::Idn {
            method: "ticket", account: "acc".into(), ticket: "t".into(), character: "C".into(), cname: "n", cversion: "v",
        };
        let enc = idn.encode();
        assert!(enc.starts_with("IDN {") && enc.contains(r#""method":"ticket""#), "{enc}");
    }
}
