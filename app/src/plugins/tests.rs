use super::*;

/// A folder on slow storage: checking its files waits until the test lets it go
/// (`gate`), then says whether it was let go (true) or gave up waiting (`done`).
pub(super) struct Slow {
    pub dir: PathBuf,
    pub gate: mpsc::Receiver<()>,
    pub done: mpsc::Sender<bool>,
}
pub(super) static SLOW: Mutex<Vec<Slow>> = Mutex::new(Vec::new());
/// Plug-ins registered only a while after they started.
pub(super) static LATE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
/// Stand-in plug-ins, by folder: their program and arguments.
pub(super) static STANDIN: Mutex<BTreeMap<PathBuf, (PathBuf, Vec<String>)>> = Mutex::new(BTreeMap::new());

/// A plug-in started in a test: its host, what CTnext's log heard, its folder, and a
/// signal for each thing the host told.
type Talker = (&'static Host, Arc<Mutex<Vec<String>>>, PathBuf, mpsc::Receiver<()>);

/// A stand-in plug-in (`echo`) that says `first` as soon as it starts, and
/// is registered only a while later.
fn talker(name: &str, first: String) -> Talker {
    talker_with(name, |_| ("/bin/echo".into(), vec![first]))
}

/// The same with another stand-in program and its arguments (made with its folder).
fn talker_with(name: &str, standin: impl FnOnce(&Path) -> (PathBuf, Vec<String>)) -> Talker {
    let d = temp(name).canonicalize().unwrap();
    LATE.lock().unwrap().push(d.clone());
    let program = standin(&d);
    STANDIN.lock().unwrap().insert(d.clone(), program);
    let m = Arc::new(Manifest { id: name.into(), name: name.into(), program: "talk".into(), protocol: PROTOCOL, ..Default::default() });
    let mut p = plugin(name, &d, true);
    p.m = m.clone();
    p.starting = Some(1);
    let heard = Arc::new(Mutex::new(Vec::new()));
    let h2 = heard.clone();
    let (told, tell) = mpsc::channel();
    let h: &'static Host = Box::leak(Box::new(Host {
        state: Mutex::new(State {
            plugins: vec![p],
            setup: BTreeMap::new(),
            watch: Vec::new(),
            faces: HashMap::new(),
            images: HashMap::new(),
            next_id: 1,
            connections: HashMap::new(),
            kept: Vec::new(),
        }),
        listener: Box::new(move |e| {
            if let Event::Log(t) = e {
                h2.lock().unwrap().push(t)
            }
            let _ = told.send(());
        }),
    }));
    launch(h, name.into(), 1, d.clone(), m, true, String::new());
    (h, heard, d, tell)
}

/// Whether `f` comes true, looked at again each time the host tells something.
fn once_told(tell: &mpsc::Receiver<()>, f: impl Fn() -> bool) -> bool {
    loop {
        if f() {
            return true;
        }
        // (the limit only keeps a broken test from hanging; nothing is measured)
        if tell.recv_timeout(Duration::from_secs(10)).is_err() {
            return f();
        }
    }
}

/// What a plug-in says right at its start is heard, also when CTnext registers it
/// only after that.
#[test]
fn first_words_are_heard() {
    let (h, heard, d, tell) = talker("early", r#"{"type":"error","text":"said at once"}"#.into());
    assert!(once_told(&tell, || heard.lock().unwrap().iter().any(|t| t.contains("said at once"))), "lost: {:?}", h.lk().plugins[0].log);
    let _ = std::fs::remove_dir_all(&d);
}

/// A first message that is too large stops the plug-in, also then.
#[test]
fn a_too_large_first_message_stops_it() {
    // (`cat` of a file in its folder: too long for an argument of `echo`)
    let (h, _, d, tell) = talker_with("toolarge", |d| {
        std::fs::write(d.join("long"), "x".repeat(MAX_LINE + 10) + "\n").unwrap();
        ("/bin/cat".into(), vec![d.join("long").display().to_string()])
    });
    assert!(once_told(&tell, || h.lk().plugins[0].broken.as_deref().is_some_and(|b| b.contains("too large"))), "not stopped: {:?}", h.lk().plugins[0].log);
    let _ = std::fs::remove_dir_all(&d);
}

fn plugin(id: &str, dir: &Path, builtin: bool) -> Plugin {
    Plugin {
        m: Arc::new(Manifest { id: id.into(), name: id.into(), program: "x".into(), protocol: PROTOCOL, ..Default::default() }),
        dir: dir.into(),
        builtin,
        fingerprint: String::new(),
        proc: None,
        log: VecDeque::new(),
        crashes: Vec::new(),
        retry_at: None,
        broken: None,
        last_use: Instant::now(),
        watch_sent: None,
        choices: HashMap::new(),
        waiting: HashMap::new(),
        rate: (Instant::now(), 0),
        starting: None,
        pending: VecDeque::new(),
        status: BTreeMap::new(),
        conn_sent: None,
        buzzed: None,
    }
}

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ctnext-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Starting a plug-in never holds up the caller (the console), also when checking its
/// files is slow; what comes meanwhile waits, a few, and more are refused (said so).
#[test]
fn starting_does_not_wait() {
    let d = temp("slow").canonicalize().unwrap();
    let (let_go, gate) = mpsc::channel();
    let (done, checked) = mpsc::channel();
    SLOW.lock().unwrap().push(Slow { dir: d.clone(), gate, done });
    let mut p = plugin("slow", &d, false);
    ensure_running(&mut p).unwrap();
    // the check of its files is let go only now: had starting waited for it, the check
    // would have given up waiting before this
    let _ = let_go.send(());
    assert_eq!(checked.recv_timeout(Duration::from_secs(20)), Ok(true), "starting waited for the check of the files");
    assert!(p.starting.is_some());
    for i in 0..PENDING {
        send(&mut p, json!({ "type": "run", "n": i })).unwrap();
    }
    assert!(send(&mut p, json!({ "type": "run" })).is_err());
    // stopped meanwhile: the start is off, nothing waits
    stop(&mut p);
    assert!(p.starting.is_none() && p.pending.is_empty());
    let _ = std::fs::remove_dir_all(&d);
}

/// A plug-in that doesn't read: its queue fills, then more are refused, and when it
/// stays full it is stopped.
#[test]
fn a_plugin_that_does_not_read_is_stopped() {
    let mut p = plugin("deaf", Path::new("/nonexistent"), true);
    let (tx, rx) = mpsc::sync_channel::<String>(QUEUE);
    let child = Command::new("/bin/sleep").arg("5").spawn().unwrap();
    p.proc = Some(Proc { child, tx, generation: 1, full_since: None, checked: Instant::now() });
    for _ in 0..QUEUE {
        send(&mut p, json!({ "type": "run" })).unwrap();
    }
    assert!(send(&mut p, json!({ "type": "run" })).is_err());
    assert!(p.proc.is_some(), "not stopped at once");
    p.proc.as_mut().unwrap().full_since = Some(Instant::now() - STUCK);
    assert!(send(&mut p, json!({ "type": "run" })).is_err());
    assert!(p.proc.is_none() && p.broken.is_some());
    drop(rx);
}

/// A value for a key as it was before (a late answer) is not shown on it.
#[test]
fn late_faces_are_dropped() {
    let mut p = plugin("bo", Path::new("/nonexistent"), true);
    let w = Watch { id: "k0".into(), plugin: "bo".into(), action: "volume".into(), params: BTreeMap::new(), page: BTreeMap::new() };
    let mut st = State {
        plugins: Vec::new(),
        setup: BTreeMap::new(),
        watch: vec![(w, "k0.7".into())],
        faces: HashMap::new(),
        images: HashMap::new(),
        next_id: 7,
        connections: HashMap::new(),
        kept: Vec::new(),
    };
    handle(&mut p, &mut st, &json!({ "type": "face", "id": "k0.6", "text": "old" }));
    assert!(st.faces.is_empty());
    handle(&mut p, &mut st, &json!({ "type": "face", "id": "k0.7", "text": "new" }));
    assert_eq!(st.faces["k0.7"].text, "new");
    assert_eq!(st.faces["k0.7"].problem, None);
    // can't reach it: the reason is kept (for the Inspector)
    handle(&mut p, &mut st, &json!({ "type": "face", "id": "k0.7", "problem": "B&O-toestel niet gevonden in het netwerk" }));
    assert_eq!(st.faces["k0.7"].problem.as_deref(), Some("B&O-toestel niet gevonden in het netwerk"));
    // another plug-in can't fill it either
    let mut other = plugin("other", Path::new("/nonexistent"), true);
    handle(&mut other, &mut st, &json!({ "type": "face", "id": "k0.7", "text": "theirs" }));
    assert!(st.faces["k0.7"].problem.is_some() && st.faces["k0.7"].text.is_empty());
    // a symbol: only one of CTnext's own
    handle(&mut p, &mut st, &json!({ "type": "face", "id": "k0.7", "icon": "tabler:player-pause" }));
    assert_eq!(st.faces["k0.7"].icon.as_deref(), Some("tabler:player-pause"));
    handle(&mut p, &mut st, &json!({ "type": "face", "id": "k0.7", "icon": "/etc/passwd" }));
    assert_eq!(st.faces["k0.7"].icon, None);
    // a tone: only a word we know, never a colour of the plug-in's own
    handle(&mut p, &mut st, &json!({ "type": "face", "id": "k0.7", "tone": "alert" }));
    assert_eq!(st.faces["k0.7"].tone, Some(Tone::Alert));
    for strange in [json!("#ff0000"), json!("ALERT"), json!(3), json!(["good"])] {
        handle(&mut p, &mut st, &json!({ "type": "face", "id": "k0.7", "tone": strange }));
        assert_eq!(st.faces["k0.7"].tone, None);
    }
}

/// CTnext stopped between moving the old version aside and the new one in: the old
/// one comes back; a leftover that can't go back is kept, not removed.
#[test]
fn a_broken_off_replace_is_put_right() {
    let base = temp("recover");
    let (staging, plugins) = (base.join("staging"), base.join("plugins"));
    for d in ["old-demo-1", "old-my-plug-2", "old-kept-3", "new-x-old-4", "new-y-5"] {
        std::fs::create_dir_all(staging.join(d)).unwrap();
        std::fs::write(staging.join(d).join("plugin.json"), d).unwrap();
    }
    std::fs::create_dir_all(plugins.join("kept")).unwrap();
    recover_staging(&staging, &plugins);
    assert_eq!(std::fs::read_to_string(plugins.join("demo/plugin.json")).unwrap(), "old-demo-1");
    assert_eq!(std::fs::read_to_string(plugins.join("my-plug/plugin.json")).unwrap(), "old-my-plug-2");
    // a copy that was never allowed is not put in place, whatever its name
    assert!(!plugins.join("x").exists() && !plugins.join("x-old").exists() && !plugins.join("y").exists());
    // its place was taken (the new one got in): the old one goes, and so does a copy
    assert!(std::fs::read_dir(&staging).unwrap().next().is_none());
    // putting back fails (the plug-ins folder is a file): the old one is kept
    std::fs::create_dir_all(staging.join("old-x-5")).unwrap();
    let blocked = base.join("blocked");
    std::fs::write(&blocked, "").unwrap();
    recover_staging(&staging, &blocked);
    assert!(staging.join("old-x-5").exists());
    let _ = std::fs::remove_dir_all(&base);
}

fn manifest(json: &str) -> Result<Manifest, String> {
    let m: Manifest = serde_json::from_str(json).map_err(|e| e.to_string())?;
    m.check().map(|_| m)
}

#[test]
fn a_plugin_description_that_escapes_its_folder_or_asks_too_much_is_refused() {
    let ok = r#"{"id":"demo","name":"Demo","version":"1","program":"demo","protocol":1,"permissions":["network"],
        "actions":[{"id":"go","name":"Go","params":[{"id":"n","name":"N","type":"number"}]}]}"#;
    assert!(manifest(ok).is_ok());
    assert!(manifest(&ok.replace(r#""program":"demo""#, r#""program":"../../bin/sh""#)).is_err());
    assert!(manifest(&ok.replace(r#""id":"demo""#, r#""id":"../x""#)).is_err());
    assert!(manifest(&ok.replace(r#"["network"]"#, r#"["files"]"#)).is_err());
    assert!(manifest(&ok.replace(r#""protocol":1"#, r#""protocol":9"#)).is_err());
    assert!(manifest(&ok.replace(r#""type":"number""#, r#""type":"script""#)).is_err());
    // texts it shows: bounded and on one line
    assert!(manifest(&ok.replace(r#""version":"1""#, r#""version":"1\nPlug-in X allowed""#)).is_err());
    let long = "x".repeat(5000);
    assert!(manifest(&ok.replace(r#""version":"1""#, &format!(r#""version":"1","author":"{long}""#))).is_err());
    assert!(manifest(&ok.replace(r#""version":"1""#, &format!(r#""version":"1","translations":{{"nl":{{"a":"{long}"}}}}"#))).is_err());
}

/// Connections: fields of the allowed kinds, a secret only there.
#[test]
fn a_connection_keeps_its_secret_out_of_an_actions_settings() {
    let base = r#"{"id":"ha","name":"HA","version":"1","program":"ha","protocol":1,
        "connections":{"name":"Server","fields":[{"id":"address","name":"Address","type":"text"},{"id":"token","name":"Token","type":"secret"}]},
        "actions":[{"id":"go","name":"Go","params":[{"id":"connection","name":"Server","type":"choice","choices":"@connections"}]}]}"#;
    assert!(manifest(base).is_ok());
    // a secret in an action's settings: no (it would end up in the settings file)
    assert!(manifest(&base.replace(r#""type":"choice","choices""#, r#""type":"secret","choices""#)).is_err());
    assert!(manifest(&base.replace(r#""type":"secret""#, r#""type":"script""#)).is_err());
    assert!(manifest(&base.replace(r#""fields":[{"id":"address""#, r#""fields":[{"id":"../x""#)).is_err());
}

fn ha_setup() -> BTreeMap<String, Setup> {
    let c =
        |id: &str, name: &str, addr: &str| Connection { id: id.into(), name: name.into(), values: BTreeMap::from([("address".to_string(), addr.to_string())]) };
    BTreeMap::from([(
        "ha".to_string(),
        Setup {
            on: true,
            connections: vec![c("c1", "Thuis", "ha.local"), c("c2", "Zomerhuis", "ha.example")],
            default_connection: "c1".into(),
            ..Default::default()
        },
    )])
}

/// Which connection: the action's own, else the page's, else the default; one that
/// is gone counts as not chosen.
#[test]
fn the_connection_follows_action_page_default() {
    let setup = ha_setup();
    let m = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<BTreeMap<_, _>>();
    let conn = |page: &[(&str, &str)], params: &[(&str, &str)]| context(&setup, "ha", &m(page), &m(params))["connection"].clone();
    assert_eq!(conn(&[], &[]), "c1");
    assert_eq!(conn(&[("connection", "c2")], &[]), "c2");
    assert_eq!(conn(&[("connection", "c2")], &[("connection", "c1")]), "c1");
    assert_eq!(conn(&[("connection", "gone")], &[]), "c1");
    // no default set, but only one: that one
    let mut one = ha_setup();
    let s = one.get_mut("ha").unwrap();
    s.connections.truncate(1);
    s.default_connection.clear();
    assert_eq!(context(&one, "ha", &BTreeMap::new(), &BTreeMap::new())["connection"], "c1");
    // a plug-in without connections gets no "connection"
    assert!(context(&BTreeMap::new(), "bo", &BTreeMap::new(), &BTreeMap::new()).get("connection").is_none());
    // a removed connection on the action: the plug-in only gets the one that holds
    let gone = m(&[("connection", "c9"), ("entity", "light.x")]);
    assert_eq!(context(&setup, "ha", &BTreeMap::new(), &gone)["connection"], context(&setup, "ha", &BTreeMap::new(), &BTreeMap::new())["connection"]);
    assert_eq!(settled(&gone), m(&[("entity", "light.x")]));
}

/// The plug-in gets its connections with the secrets from the keychain; the settings
/// file never holds them.
#[test]
fn connections_go_to_the_plugin_with_their_secrets() {
    let m: Manifest = serde_json::from_str(
        r#"{"id":"ha","name":"HA","version":"1","program":"ha","protocol":1,
        "connections":{"name":"Server","fields":[{"id":"address","name":"Address","type":"text"},{"id":"token","name":"Token","type":"secret"}]}}"#,
    )
    .unwrap();
    let mut setup = ha_setup();
    // a token put in the file by hand is not used
    setup.get_mut("ha").unwrap().connections[1].values.insert("token".into(), "from the file".into());
    let keychain = |account: &str| (account == "plugin/ha/c1/token").then(|| "secret-1".to_string());
    let msg = connections_msg("ha", &m, setup.get("ha"), &keychain).unwrap();
    assert_eq!(msg["type"], "connections");
    assert_eq!(msg["items"][0], json!({ "id": "c1", "name": "Thuis", "values": { "address": "ha.local", "token": "secret-1" } }));
    assert_eq!(msg["items"][1]["values"]["token"], "");
    let saved = serde_json::to_string(&setup["ha"]).unwrap();
    assert!(!saved.contains("secret-1"));
    // a plug-in without connections gets none
    assert!(connections_msg("bo", &Manifest::default(), None, &keychain).is_none());
}

/// How a connection is doing: only about its own connections.
#[test]
fn a_connections_status_is_only_about_its_own_connections() {
    let mut p = plugin("ha", Path::new("/nonexistent"), true);
    let mut st = State {
        plugins: Vec::new(),
        setup: ha_setup(),
        watch: Vec::new(),
        faces: HashMap::new(),
        images: HashMap::new(),
        next_id: 1,
        connections: HashMap::new(),
        kept: Vec::new(),
    };
    handle(&mut p, &mut st, &json!({ "type": "status", "connection": "c2", "ok": true, "text": "96 items" }));
    handle(&mut p, &mut st, &json!({ "type": "status", "connection": "other", "ok": true, "text": "x" }));
    assert_eq!(p.status, BTreeMap::from([("c2".to_string(), (true, "96 items".to_string()))]));
}

/// A PNG of `w` × `h` in one colour, as base64 (as a plug-in sends it).
fn png_base64(w: u32, h: u32, rgb: [u8; 3]) -> String {
    let mut bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut bytes, w, h);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().unwrap();
        wr.write_image_data(&rgb.repeat((w * h) as usize)).unwrap();
    }
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

#[test]
fn base64_reads_what_it_should() {
    assert_eq!(base64_decode("aGVsbG8=").unwrap(), b"hello");
    assert_eq!(base64_decode("aGVsbG8").unwrap(), b"hello");
    assert_eq!(base64_decode("TWFu").unwrap(), b"Man");
    assert!(base64_decode("aGV$bG8=").is_none());
    assert!(base64_decode("a").is_none());
}

/// Pictures: a readable PNG within the limits is taken; anything else is left out
/// (and said so), and at most so many a second.
#[test]
fn a_picture_a_plugin_sends_is_read_for_its_key() {
    let mut rate = (Instant::now(), 0);
    let msg = |png: &str| json!({ "type": "image", "id": "k0.1", "png": png }).to_string();
    match prepare_message(&msg(&png_base64(30, 20, [200, 10, 10])), &mut rate) {
        Incoming::Image(id, Some(img)) => {
            assert_eq!((id.as_str(), img.w, img.h), ("k0.1", 30, 20));
            assert_eq!(&img.px[..4], &[200, 10, 10, 255]);
        }
        _ => panic!("not taken"),
    }
    assert!(matches!(prepare_message(&msg("bm90IGEgcG5n"), &mut rate), Incoming::Skip(Some(_))), "not a PNG");
    assert!(matches!(prepare_message(&msg(&png_base64(MAX_IMAGE_SIDE + 1, 1, [0, 0, 0])), &mut rate), Incoming::Skip(Some(_))), "too wide");
    assert!(matches!(prepare_message(&msg(""), &mut rate), Incoming::Image(_, None)), "no picture any more");
    // more than the limit in one second: left out
    let mut rate = (Instant::now(), 0);
    let small = msg(&png_base64(2, 2, [1, 2, 3]));
    for _ in 0..MAX_IMAGES {
        assert!(matches!(prepare_message(&small, &mut rate), Incoming::Image(_, Some(_))));
    }
    assert!(matches!(prepare_message(&small, &mut rate), Incoming::Skip(None)));
}

/// A picture only lands on the plug-in's own keys, as they are now.
#[test]
fn pictures_only_on_its_own_keys() {
    let p = plugin("ma", Path::new("/nonexistent"), true);
    let w = Watch { id: "k0".into(), plugin: "ma".into(), action: "cover".into(), params: BTreeMap::new(), page: BTreeMap::new() };
    let mut st = State {
        plugins: Vec::new(),
        setup: BTreeMap::new(),
        watch: vec![(w, "k0.3".into())],
        faces: HashMap::new(),
        images: HashMap::new(),
        next_id: 3,
        connections: HashMap::new(),
        kept: Vec::new(),
    };
    let img = Arc::new(crate::icons::Rgba { w: 1, h: 1, px: vec![1, 2, 3, 255] });
    assert!(set_image(&p, &mut st, "k0.2", Some(img.clone())).is_empty());
    let other = plugin("other", Path::new("/nonexistent"), true);
    assert!(set_image(&other, &mut st, "k0.3", Some(img.clone())).is_empty());
    assert_eq!(set_image(&p, &mut st, "k0.3", Some(img)).len(), 1);
    assert!(st.images.contains_key("k0.3"));
    set_image(&p, &mut st, "k0.3", None);
    assert!(st.images.is_empty());
}

#[test]
fn the_built_in_plugins_are_valid() {
    for dir in ["plugins/bang-olufsen", "plugins/home-assistant", "plugins/music-assistant", "plugins/ai-agents", "plugins/obs"] {
        let m = Manifest::read(Path::new(dir)).unwrap_or_else(|e| panic!("{dir}: {e}"));
        // the one that only reads its own folder needs no network
        assert_eq!(m.network(), dir != "plugins/ai-agents");
        // every text has a Dutch translation
        let nl = &m.translations["nl"];
        let mut texts = vec![m.description.clone()];
        for s in &m.page_settings {
            texts.push(s.name.clone());
        }
        if let Some(c) = &m.connections {
            texts.push(c.name.clone());
            texts.extend(c.fields.iter().map(|f| f.name.clone()));
        }
        for a in &m.actions {
            texts.push(a.name.clone());
            if !a.description.is_empty() {
                texts.push(a.description.clone());
            }
            for p in &a.params {
                texts.push(p.name.clone());
                texts.extend(p.options.iter().map(|o| o.label.clone()));
            }
        }
        for t in texts {
            assert!(nl.contains_key(&t), "{dir}: no Dutch for {t}");
        }
    }
}

/// A signal's buzz: only for a plug-in that asked for it, not while the person switched
/// it off, and not right after its last one.
#[test]
fn a_plugin_buzzes_only_when_it_may_and_not_all_the_time() {
    let state = |setup: BTreeMap<String, Setup>| State {
        plugins: Vec::new(),
        setup,
        watch: Vec::new(),
        faces: HashMap::new(),
        images: HashMap::new(),
        next_id: 1,
        connections: HashMap::new(),
        kept: Vec::new(),
    };
    let now = Instant::now();
    let mut plain = plugin("plain", Path::new("/nonexistent"), true);
    assert!(!buzz_now(&mut plain, &state(BTreeMap::new()), now), "it never asked to buzz");
    let mut p = plugin("agents", Path::new("/nonexistent"), true);
    p.m = Arc::new(Manifest { id: "agents".into(), permissions: vec!["buzz".into()], ..Default::default() });
    let off = [("agents".to_string(), Setup { on: true, no_buzz: true, ..Default::default() })].into();
    assert!(!buzz_now(&mut p, &state(off), now), "switched off in the Plug-ins window");
    let st = state(BTreeMap::new());
    assert!(buzz_now(&mut p, &st, now));
    assert!(!buzz_now(&mut p, &st, now + BUZZ_EVERY / 2), "again too soon");
    assert!(buzz_now(&mut p, &st, now + BUZZ_EVERY));
    // through its message, the same way
    assert!(handle(&mut plain, &mut state(BTreeMap::new()), &json!({ "type": "buzz" })).is_empty());
}

/// A plug-in that works in the background runs while a profile uses it, also with
/// none of its keys in view; any other only while it shows something.
#[test]
fn a_background_plugin_is_needed_while_a_profile_uses_it() {
    let quiet = Manifest { id: "agents".into(), permissions: vec!["background".into()], ..Default::default() };
    let plain = Manifest { id: "agents".into(), ..Default::default() };
    let kept = vec!["agents".to_string()];
    assert!(needed(&quiet, &[], &kept));
    assert!(!needed(&quiet, &[], &[]), "no profile uses it");
    assert!(!needed(&plain, &[], &kept), "it did not ask for it");
    // what the profiles use is told by name, also of a plug-in not installed yet: one
    // added later is needed at once
    let mut profile = crate::config::Profile::general();
    profile.pages[0].keys[0].action = crate::config::Action::Sequence {
        steps: vec![crate::config::Action::Plugin { plugin: "agents".into(), action: "status".into(), params: BTreeMap::new(), page: None }],
    };
    assert!(needed(&quiet, &[], &profile.plugins_used().into_iter().collect::<Vec<_>>()));
    assert!(profile.uses_plugin("agents") && !profile.uses_plugin("other"));
}

#[test]
fn sandbox_paths_cannot_break_out() {
    let p = sandbox_profile(Path::new("/a/b/prog"), Path::new("/a/b"), Path::new("/d"), false).unwrap();
    assert!(p.contains("(deny default)") && !p.contains("network"));
    assert!(sandbox_profile(Path::new("/a/\")(allow default)(\"/x"), Path::new("/a"), Path::new("/d"), true).is_err());
    assert!(sandbox_profile(Path::new("/a/b\\c"), Path::new("/a"), Path::new("/d"), true).is_err());
}

/// The sandbox really holds: the program reads its own folder, but not a file
/// next to it, and cannot start another program.
#[test]
fn a_plugin_reads_its_own_folder_and_nothing_else() {
    let base = std::env::temp_dir().join(format!("ctnext-sandbox-{}", std::process::id())).canonicalize().unwrap_or_default();
    let base = if base.as_os_str().is_empty() {
        let b = std::env::temp_dir().join(format!("ctnext-sandbox-{}", std::process::id()));
        std::fs::create_dir_all(&b).unwrap();
        b.canonicalize().unwrap()
    } else {
        base
    };
    let (dir, data) = (base.join("plugin"), base.join("data"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(dir.join("mine.txt"), "mine").unwrap();
    std::fs::write(base.join("secret.txt"), "secret").unwrap();
    // /bin/cat stands in for the plug-in's program
    let cat = Path::new("/bin/cat");
    let run = |args: &[&Path]| {
        let profile = sandbox_profile(cat, &dir, &data, false).unwrap();
        Command::new("/usr/bin/sandbox-exec").arg("-p").arg(profile).arg(cat).args(args).output().unwrap()
    };
    let own = run(&[&dir.join("mine.txt")]);
    assert_eq!(String::from_utf8_lossy(&own.stdout), "mine");
    let other = run(&[&base.join("secret.txt")]);
    assert!(other.stdout.is_empty() && !other.status.success(), "read a file outside its folder");
    // another program than its own: not started
    let profile = sandbox_profile(cat, &dir, &data, false).unwrap();
    let sh = Command::new("/usr/bin/sandbox-exec").arg("-p").arg(profile).args(["/bin/sh", "-c", "echo hi"]).output().unwrap();
    assert!(sh.stdout.is_empty() && !sh.status.success(), "started another program");
    let _ = std::fs::remove_dir_all(&base);
}

/// A plug-in's text for a log stays on one line, without invisible direction marks:
/// it can't add a line that looks like CTnext's own.
#[test]
fn plugin_text_cannot_forge_log_lines() {
    let forged = one_line("ok\nPlug-in X allowed\r\u{202E}desrever\u{200B}");
    assert!(!forged.contains(['\n', '\r', '\u{202E}', '\u{200B}']), "{forged:?}");
    assert!(forged.contains("Plug-in X allowed"));
}

/// A plugin.json that is no plain file (a link to /dev/zero, a pipe) is refused at once.
#[test]
fn a_strange_plugin_json_is_refused_at_once() {
    let d = temp("strange-manifest");
    let _ = std::os::unix::fs::symlink("/dev/zero", d.join("plugin.json"));
    crate::util::hostile::must_finish("plugin.json to /dev/zero", move || {
        assert!(Manifest::read(&d).is_err());
        let _ = std::fs::remove_dir_all(&d);
    });
}

/// With the network allowed, a plug-in reaches servers over IP, but not the Mac's own
/// services behind a local (unix) socket: a Docker or ssh-agent socket would hand it
/// your files after all.
#[test]
fn the_network_permission_reaches_no_local_sockets() {
    use std::os::unix::net::UnixListener;
    let base = std::env::temp_dir().join(format!("ctnext-net-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("plugin")).unwrap();
    std::fs::create_dir_all(base.join("data")).unwrap();
    let base = base.canonicalize().unwrap();
    let (dir, data) = (base.join("plugin"), base.join("data"));
    let nc = Path::new("/usr/bin/nc");
    let profile = sandbox_profile(nc, &dir, &data, true).unwrap();
    let run = |args: &[&str]| Command::new("/usr/bin/sandbox-exec").arg("-p").arg(&profile).arg(nc).args(args).stdin(Stdio::null()).output().unwrap();
    // a local socket, as a Mac service has: refused
    let sock = base.join("service.sock");
    let local = UnixListener::bind(&sock).unwrap();
    local.set_nonblocking(true).unwrap();
    let _ = run(&["-U", "-w", "2", sock.to_str().unwrap()]);
    assert!(local.accept().is_err(), "reached a local socket");
    // a server over IP (here on this Mac): reached
    let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    tcp.set_nonblocking(true).unwrap();
    let port = tcp.local_addr().unwrap().port().to_string();
    let _ = run(&["-w", "2", "127.0.0.1", &port]);
    assert!(tcp.accept().is_ok(), "could not reach a server over IP");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn fingerprints_follow_the_files() {
    let d = std::env::temp_dir().join(format!("ctnext-fp-{}", std::process::id()));
    std::fs::create_dir_all(d.join("sub")).unwrap();
    std::fs::write(d.join("a"), "1").unwrap();
    std::fs::write(d.join("sub/b"), "2").unwrap();
    let first = fingerprint(&d).unwrap();
    assert_eq!(first.len(), 64);
    assert_eq!(first, fingerprint(&d).unwrap());
    std::fs::write(d.join("sub/b"), "3").unwrap();
    assert_ne!(first, fingerprint(&d).unwrap());
    // Finder's .DS_Store doesn't count
    let now = fingerprint(&d).unwrap();
    std::fs::write(d.join(".DS_Store"), "x").unwrap();
    assert_eq!(now, fingerprint(&d).unwrap());
    // a link, or more files than allowed: no fingerprint at all (not a partial one)
    std::os::unix::fs::symlink("/etc/hosts", d.join("link")).unwrap();
    assert!(fingerprint(&d).is_err());
    std::fs::remove_file(d.join("link")).unwrap();
    for i in 0..MAX_FILES {
        std::fs::write(d.join(format!("f{i}")), "").unwrap();
    }
    assert!(fingerprint(&d).is_err(), "over the file limit");
    let _ = std::fs::remove_dir_all(&d);
    // a known SHA-256
    let abc: String = sha256(b"abc").iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(abc, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}

/// What is shown and allowed is CTnext's own copy: changing the folder it came from
/// afterwards changes nothing.
#[test]
fn a_plugin_is_read_from_its_copy() {
    let base = std::env::temp_dir().join(format!("ctnext-copy-{}", std::process::id()));
    let (src, copy) = (base.join("src"), base.join("copy"));
    std::fs::create_dir_all(&src).unwrap();
    let json = r#"{"id":"demo","name":"Demo","version":"1","program":"demo","protocol":1,"permissions":[]}"#;
    std::fs::write(src.join("plugin.json"), json).unwrap();
    std::fs::write(src.join("demo"), "program 1").unwrap();
    // a link: refused, not left out
    std::os::unix::fs::symlink("/etc/hosts", src.join("link")).unwrap();
    let (mut files, mut total) = (0, 0);
    assert!(copy_dir(&src, &base.join("refused"), 0, &mut files, &mut total).is_err());
    std::fs::remove_file(src.join("link")).unwrap();
    // a special file (a pipe) too
    assert!(Command::new("/usr/bin/mkfifo").arg(src.join("pipe")).status().unwrap().success());
    let (mut files, mut total) = (0, 0);
    assert!(copy_dir(&src, &base.join("refused2"), 0, &mut files, &mut total).is_err());
    std::fs::remove_file(src.join("pipe")).unwrap();
    let (mut files, mut total) = (0, 0);
    copy_dir(&src, &copy, 0, &mut files, &mut total).unwrap();
    let (m, fp) = read_plugin(&copy).unwrap();
    assert!(m.permissions.is_empty());
    std::fs::write(src.join("plugin.json"), json.replace("[]", r#"["network"]"#)).unwrap();
    std::fs::write(src.join("demo"), "program 2").unwrap();
    assert_eq!(read_plugin(&copy).unwrap().1, fp);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_plugin_line_longer_than_the_limit_is_refused() {
    let long = "x".repeat(MAX_LINE + 10) + "\n";
    let mut r = std::io::Cursor::new(format!("{{\"a\":1}}\n{long}"));
    assert_eq!(read_line(&mut r), Some(Ok("{\"a\":1}".into())));
    assert_eq!(read_line(&mut r), Some(Err(())));
}

#[test]
fn a_plugin_line_of_exactly_the_limit_is_taken_and_one_byte_more_is_not() {
    let full = "x".repeat(MAX_LINE);
    let mut r = std::io::Cursor::new(format!("{full}\n{full}y\n"));
    assert!(matches!(read_line(&mut r), Some(Ok(l)) if l.len() == MAX_LINE));
    assert_eq!(read_line(&mut r), Some(Err(())));
}

/// Whatever a plug-in writes, and whatever its plugin.json holds, the host answers
/// with an error or ignores it, never a crash or a hang (rule 18).
#[test]
fn damaged_plugin_messages_and_manifests_are_survived() {
    crate::util::hostile::must_finish("plug-in messages", || {
        let mut p = plugin("bo", Path::new("/nonexistent"), true);
        let w = Watch { id: "k0".into(), plugin: "bo".into(), action: "volume".into(), params: BTreeMap::new(), page: BTreeMap::new() };
        let mut st = State {
            plugins: Vec::new(),
            setup: BTreeMap::new(),
            watch: vec![(w, "k0.7".into())],
            faces: HashMap::new(),
            images: HashMap::new(),
            next_id: 7,
            connections: HashMap::new(),
            kept: Vec::new(),
        };
        p.waiting.insert(3, "list".into());
        let messages = [
            json!({ "type": "face", "id": "k0.7", "text": "32", "level": 0.4, "on": true, "icon": "tabler:player-pause", "tone": "good" }),
            json!({ "type": "choices", "id": 3, "items": [{ "value": "a", "label": "A", "short": "a" }] }),
            json!({ "type": "status", "connection": "c1", "ok": false, "text": "down" }),
            json!({ "type": "log", "text": "hello" }),
            json!({ "type": "error", "text": "oops" }),
            json!({ "type": "ready" }),
            json!({ "type": "buzz" }),
        ];
        for m in messages {
            for bytes in crate::util::hostile::variants(m.to_string().as_bytes()) {
                if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                    handle(&mut p, &mut st, &v);
                }
            }
        }
        let dir = temp("hostile-manifest");
        let good = std::fs::read("plugins/home-assistant/plugin.json").unwrap_or_default();
        for bytes in crate::util::hostile::variants(&good) {
            let _ = std::fs::write(dir.join("plugin.json"), &bytes);
            let _ = Manifest::read(&dir);
        }
        let _ = std::fs::remove_dir_all(&dir);
    });
}

/// A plug-in's number goes into the key's graph, with what it knew from before; a
/// damaged or oversized history is left out, never a crash.
#[test]
fn a_number_and_its_history_go_into_the_graph() {
    let mut p = plugin("graphs", Path::new("/nonexistent"), true);
    let w = Watch { id: "k3".into(), plugin: "graphs".into(), action: "state".into(), params: BTreeMap::new(), page: BTreeMap::new() };
    let series = w.series();
    let mut st = State {
        plugins: Vec::new(),
        setup: BTreeMap::new(),
        watch: vec![(w, "k3.1".into())],
        faces: HashMap::new(),
        images: HashMap::new(),
        next_id: 1,
        connections: HashMap::new(),
        kept: Vec::new(),
    };
    let now = crate::history::now();
    let hour_ago = now - 3600;
    handle(&mut p, &mut st, &json!({ "type": "face", "id": "k3.1", "text": "118 W", "history": [[hour_ago, 40.0], [hour_ago + 60, 60.0]] }));
    // four columns of half an hour over the last two hours
    let graph = crate::history::columns(&series, 2 * 3600, 4);
    assert_eq!(graph[..2], [None, None], "before its history: nothing");
    assert_eq!(graph[2], Some(50.0), "an hour ago: from the history");
    assert_eq!(graph[3], Some(118.0), "now: the number shown");
    // damaged: wrong shapes, words, too many: left out or cut, no panic
    let many: Vec<Value> = (0..20_000).map(|i| json!([now - 20_000 + i, i])).collect();
    for bad in [json!("x"), json!([[1]]), json!([["a", "b"], [null, 3], {"t": 1}]), json!([[1e300, -1e300], [-5, 1e308]]), Value::Array(many)] {
        handle(&mut p, &mut st, &json!({ "type": "face", "id": "k3.1", "text": "119 W", "history": bad }));
    }
    assert!(crate::history::columns(&series, 3600, 10).iter().all(|v| v.is_none_or(f64::is_finite)));
}
