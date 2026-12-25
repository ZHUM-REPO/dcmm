use super::super::wire::Header;
use super::*;

// Answers as Valve's own definitions write them.
const STARTED: &str = "9300008033000000590100000000000000622641757468656e7469636174696f6e2e426567696e4175746853657373696f6e566961515223316801089582a6efc79e849111122668747470733a2f2f732e7465616d2f712f312f313233343536373839303132333435363738391a10000102030405060708090a0b0c0d0e0f250000a0402a0208043001";
const NEW_LINK: &str = "930000800b0000005902000000000000006801082a121568747470733a2f2f732e7465616d2f712f312f34322800";
const SCANNED: &str = "930000800b00000059030000000000000068012801";
const ALLOWED: &str = "930000800b00000059040000000000000068011ab00165794a30655841694f694a4b5631516966512e65794a7063334d694f6941696333526c595730694c43416963335669496a6f67496a63324e5459784d546b334f5459774d6a59314e7a4d3149697767496d46315a43493649467369593278705a57353049697767496e646c5969497349434a795a57356c6479497349434a6b5a584a70646d556958537767496d563463434936494445344d5455774d4441774d4442392e63326c6e626d463064584a6c22037765622801320976656c766574666f78";
const EXPIRED: &str = "930000800b0000005905000000000000006809";
const LOGGED_ON: &str = "ef0200801400000009070000000100100110f9d2b4ffffffffffff01080110091809a1010700000001001001";
const WRONG_TOKEN: &str = "ef020080090000000907000000010010010805";
const ELSEWHERE: &str = "f5020080000000000806";
const BLOCKED: &str = "8025008000000000100118f2e856";
const WELCOME: &str = "a40f00800000000008b236";
const HISTORY_ANSWER: &str = "9923008009000000590700000000000000080110631a1e08ead9e626100118b41020809badd9062800e001fbffffffffffffffff011a1e08b1d6e626100118dc0b20f0ccacd9062800e001fbffffffffffffffff01";
const KEYS_ANSWER: &str = "d023008009000000590800000000000000080110a6ada8cc0118b2a786bf0320c0ead1d906289403";
const KEYS_TOO_MANY: &str = "d0230080090000005908000000000000000805";
const KEYS_GOES_ON: &str = "d0230080090000005908000000000000000807";

fn packet(hex: &str) -> Packet {
    let bytes: Vec<u8> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
    Packet::decode(&bytes).unwrap()
}

#[test]
fn a_login_goes_from_the_code_to_the_token() {
    let started = packet(STARTED);
    assert!(answers(&started, 1) && !answers(&started, 2));
    let mut login = read_login(&started).unwrap();
    assert_eq!((login.link.as_str(), login.every), ("https://s.team/q/1/1234567890123456789", 5.0));
    let asked = ask_login(2, &login);
    let fields = asked.fields().unwrap();
    assert_eq!((fields.number(1), fields.bytes(2).map(<[u8]>::len)), (Some(1_234_567_890_123_456_789), Some(16)));
    assert_eq!((asked.kind, asked.header.call.as_deref(), asked.header.job_from), (CALL, Some("Authentication.PollAuthSessionStatus#1"), Some(2)));

    // Steam changes the code while nobody has scanned it.
    assert_eq!(read_progress(&packet(NEW_LINK), &mut login), Progress::Waiting { scanned: false });
    assert_eq!(login.link, "https://s.team/q/1/42");
    assert_eq!(ask_login(3, &login).fields().unwrap().number(1), Some(42));
    assert_eq!(read_progress(&packet(SCANNED), &mut login), Progress::Waiting { scanned: true });
    let Progress::Done(done) = read_progress(&packet(ALLOWED), &mut login) else { panic!("not done") };
    assert_eq!((done.account.as_str(), done.owner()), ("velvetfox", Some((76_561_197_960_265_735, 1_815_000_000))));
    assert!(!format!("{done:?}").contains(&done.token), "the token is not printed");
    assert_eq!(read_progress(&packet(EXPIRED), &mut login), Progress::Over);
    // A link to somewhere else is not shown to anybody.
    let elsewhere = Packet { body: Message::default().number(1, 5).text(2, "https://example.com/q/1/5").bytes(3, &[1]).into_bytes(), ..started };
    assert_eq!(read_login(&elsewhere), None);
}

#[test]
fn a_session_is_opened_with_the_token() {
    let mut login = read_login(&packet(STARTED)).unwrap();
    let Progress::Done(login) = read_progress(&packet(ALLOWED), &mut login) else { panic!("not done") };
    let asked = log_on(&login, "PC");
    let fields = asked.fields().unwrap();
    assert_eq!((asked.kind, asked.header.steam_id), (LOG_ON, 76_561_197_960_265_735));
    assert_eq!((fields.text(50).as_deref(), fields.text(108)), (Some("velvetfox"), Some(login.token.clone())));
    // Its own number, not that of the Steam client on the same PC.
    assert_eq!(Fields::read(fields.bytes(11).unwrap()).unwrap().number(1), Some(SESSION.into()));

    let Some(Said::LoggedOn(session, every)) = read(&packet(LOGGED_ON)) else { panic!("not logged on") };
    assert_eq!((session, every), (Session { steam_id: 76_561_197_960_265_735, number: -1_234_567i32 as u32 }, 9));
    let signed = Packet::decode(&session.sign(heartbeat()).encode()).unwrap();
    assert_eq!((signed.kind, signed.header.steam_id, signed.header.session), (HEARTBEAT, session.steam_id, session.number));
    assert_eq!(read(&packet(WRONG_TOKEN)), Some(Said::LoggedOff(5)));
    assert_eq!(read(&packet(ELSEWHERE)), Some(Said::LoggedOff(result::LOGGED_IN_ELSEWHERE)));
    assert_eq!(read(&packet(BLOCKED)), Some(Said::PlaysElsewhere(true)));
    assert_eq!(read(&heartbeat()), None);
}

/// As it arrives from Steam: inside a packet of the kind `FROM_GAME`.
fn from_game(app: u32, hex: &str) -> Option<Said> {
    read(&Packet::new(FROM_GAME, Message::default().number(1, app.into()).bytes(3, &packet(hex).encode())))
}

#[test]
fn the_games_servers_are_asked_for_matches_and_keys() {
    let game = |hex: &str| match from_game(DEADLOCK, hex) {
        Some(Said::Game(packet)) => packet,
        other => panic!("{other:?}"),
    };
    assert!(is_welcome(&game(WELCOME)) && !is_welcome(&game(HISTORY_ANSWER)));
    assert_eq!(from_game(570, WELCOME), None, "from another game");
    let list = read_history(&game(HISTORY_ANSWER), 7).unwrap().unwrap();
    let matches = vec![Played { match_id: 81_374_442, start: 1_798_000_000, length_s: 2100 }, Played { match_id: 81_374_001, start: 1_797_990_000, length_s: 1500 }];
    assert_eq!(list, Page { matches, next: Some(99) });
    assert_eq!(read_history(&game(HISTORY_ANSWER), 6), None, "the answer to another question");
    let key = read_keys(&game(KEYS_ANSWER), 8, 81_374_442).unwrap().unwrap();
    assert_eq!(key, MatchKey { match_id: 81_374_442, cluster_id: 404, metadata_salt: Some(937_530_290), replay_salt: Some(428_480_166) });
    assert_eq!(read_keys(&game(KEYS_TOO_MANY), 8, 1), Some(Err(Refusal::TooMany)));
    assert_eq!(read_keys(&game(KEYS_GOES_ON), 8, 1), Some(Err(Refusal::NotYet)));
    assert_eq!(read_keys(&game(HISTORY_ANSWER), 7, 1), None);

    // A question lies in a packet for Steam, which passes it on.
    let asked = ask_keys(8, 81_374_442);
    let fields = asked.fields().unwrap();
    assert_eq!((asked.kind, asked.header.app, fields.small(1), fields.number(2)), (TO_GAME, Some(DEADLOCK), Some(DEADLOCK), Some(0x8000_0000 | u64::from(ASK_KEYS))));
    let inner = Packet::decode(fields.bytes(3).unwrap()).unwrap();
    assert_eq!((inner.kind, inner.header.job_from, inner.fields().unwrap().number(1)), (ASK_KEYS, Some(8), Some(81_374_442)));
}

#[test]
fn only_steams_own_servers_are_called() {
    let list = serde_json::json!({ "response": { "serverlist": [
        { "endpoint": "ext1-fra1.steamserver.net:443", "type": "websockets" },
        { "endpoint": "1.2.3.4:27017", "type": "netfilter" },
        { "endpoint": "steamserver.net.example.com:443", "type": "websockets" },
        { "endpoint": "a.steamserver.net/x", "type": "websockets" },
        { "endpoint": "ext2-ams1.steamserver.net:27021", "type": "websockets" },
    ], "success": true } });
    assert_eq!(servers(&list), ["ext1-fra1.steamserver.net:443", "ext2-ams1.steamserver.net:27021"]);
    assert!(servers(&serde_json::json!({})).is_empty());
}

// What DCMM sends, as Valve's own definitions write it.
const HELLO_SENT: &str = "4d2600800000000008ac8004";
const START_SENT: &str = "4c26008034000000510100000000000000622641757468656e7469636174696f6e2e426567696e4175746853657373696f6e566961515223318002010a02504310011a110a025043100118b5feffffffffffffff01";
const POLL_SENT: &str = "4c26008034000000510200000000000000622641757468656e7469636174696f6e2e506f6c6c4175746853657373696f6e5374617475732331800201089582a6efc79e8491111210000102030405060708090a0b0c0d0e0f";
const LOG_ON_SENT: &str = "8a1500800b000000090700000001001001100008ac800410c486b5ea0428eb0d3207656e676c69736838b5feffff0f5a050d44434d4d92030976656c766574666f788206025043b00601e20605544f4b454e";
const PLAYING_SENT: &str = "221500801400000009070000000100100110f9d2b4ffffffffffff010a091172b4150000000000";
const NOT_PLAYING_SENT: &str = "221500801400000009070000000100100110f9d2b4ffffffffffff01";
const END_SENT: &str = "970000803e00000009070000000100100110f9d2b4ffffffffffff01510900000000000000621c41757468656e7469636174696f6e2e5265766f6b65546f6b656e23318002010a05544f4b454e1001";
const BEAT_SENT: &str = "bf0200801400000009070000000100100110f9d2b4ffffffffffff01";
const OFF_SENT: &str = "c20200801400000009070000000100100110f9d2b4ffffffffffff01";
const GREET_SENT: &str = "4c1500800400000018f2e85608f2e85610a69f8080081a08a60f008000000000";
const HISTORY_SENT: &str = "4c1500800400000018f2e85608f2e8561098c78080081a15982300800900000051070000000000000008071063";
const KEYS_SENT: &str = "4c1500800400000018f2e85608f2e85610cfc78080081a16cf2300800900000051080000000000000008ead9e626";

#[test]
fn what_is_sent_is_what_valves_definitions_write() {
    let same = |packet: Packet, hex: &str| {
        let sent: String = packet.encode().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(sent, hex);
    };
    let session = Session { steam_id: 76_561_197_960_265_735, number: -1_234_567i32 as u32 };
    let login = Login { account: "velvetfox".into(), token: "TOKEN".into() };
    same(hello(), HELLO_SENT);
    same(ask_login(2, &read_login(&packet(STARTED)).unwrap()), POLL_SENT);
    same(session.sign(playing(true)), PLAYING_SENT);
    same(session.sign(playing(false)), NOT_PLAYING_SENT);
    same(session.sign(end_login(9, &login)), END_SENT);
    same(session.sign(heartbeat()), BEAT_SENT);
    same(session.sign(log_off()), OFF_SENT);
    same(greet_game(), GREET_SENT);
    same(ask_history(7, 7, Some(99)), HISTORY_SENT);
    same(ask_keys(8, 81_374_442), KEYS_SENT);
    // These name the system: the samples were written for Linux.
    if cfg!(not(windows)) {
        same(start_login(1, "PC"), START_SENT);
        let Progress::Done(whose) = read_progress(&packet(ALLOWED), &mut read_login(&packet(STARTED)).unwrap()) else { panic!("not done") };
        same(Packet { header: Header { steam_id: whose.owner().unwrap().0, ..Default::default() }, ..log_on(&login, "PC") }, LOG_ON_SENT);
    }
}
