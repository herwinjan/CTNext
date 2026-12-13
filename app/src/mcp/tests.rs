use super::server::{Server, ask, read_line};
use super::*;
use crate::plugins::ActionSpec;
use std::io::Read;
use std::time::Duration;

fn profiles() -> Vec<Profile> {
    vec![Profile::general()]
}

fn request(tool: &str, args: Value) -> Request {
    Request { tool: tool.into(), args }
}

fn run(profiles: &[Profile], tool: &str, args: Value) -> Result<Outcome, String> {
    call(profiles, (0, 0), Model::Ct, &[], &request(tool, args))
}

/// A change that needs no question, done.
fn changed(profiles: &[Profile], tool: &str, args: Value) -> Vec<Profile> {
    match run(profiles, tool, args) {
        Ok(Outcome::Change { profiles, review, .. }) => {
            assert!(review.is_empty(), "nothing to ask about: {review:?}");
            profiles
        }
        other => panic!("not a change: {other:?}"),
    }
}

fn read(profiles: &[Profile], tool: &str, args: Value) -> Value {
    match run(profiles, tool, args) {
        Ok(Outcome::Read(text)) => serde_json::from_str(&text).unwrap(),
        other => panic!("nothing to read: {other:?}"),
    }
}

fn name(p: &[Profile]) -> String {
    p[0].name.clone()
}

#[test]
fn what_an_agent_sets_on_a_key_is_what_it_reads_back_and_the_rest_stays() {
    let before = profiles();
    let key = json!({ "control": "key", "page": 1, "number": 3, "label": "Paste", "color": "#ff8800", "icon": "tabler:star",
        "style": "filled", "action": { "type": "Shortcut", "keys": "cmd+v" } });
    let after = changed(&before, "set_controls", json!({ "profile": name(&before), "changes": [key] }));
    let page = read(&after, "get_page", json!({ "profile": name(&before), "page": 1 }));
    let k = &page["keys"][2];
    assert_eq!(
        (k["label"].as_str(), k["color"].as_str(), k["icon"].as_str(), k["style"].as_str()),
        (Some("Paste"), Some("#ff8800"), Some("tabler:star"), Some("filled"))
    );
    assert_eq!(k["action"], json!({ "type": "Shortcut", "keys": "cmd+v" }));
    // only that key changed
    let same = |a: &Profile, b: &Profile| serde_json::to_value(a).unwrap() == serde_json::to_value(b).unwrap();
    let mut put_back = after.clone();
    put_back[0].pages[0].keys[2] = before[0].pages[0].keys[2].clone();
    assert!(same(&put_back[0], &before[0]));
    // a field that is not sent stays as it was
    let relabelled =
        changed(&after, "set_controls", json!({ "profile": name(&before), "changes": [{ "control": "key", "page": 1, "number": 3, "label": "Plak" }] }));
    assert_eq!(relabelled[0].pages[0].keys[2].action, after[0].pages[0].keys[2].action);
    assert_eq!(relabelled[0].pages[0].keys[2].label, "Plak");
}

#[test]
fn a_knob_takes_left_right_and_press_and_a_key_does_not() {
    let before = profiles();
    let knob = json!({ "control": "knob", "page": 1, "number": 4, "label": "Vol", "left": { "type": "Volume", "step": -5 },
        "right": { "type": "Volume", "step": 5 }, "press": { "type": "Mute" } });
    let after = changed(&before, "set_controls", json!({ "profile": name(&before), "changes": [knob] }));
    let k = &after[0].knob_pages()[0].knobs[3];
    assert_eq!((&k.left, &k.right, &k.press), (&Action::Volume { step: -5 }, &Action::Volume { step: 5 }, &Action::Mute));
    for wrong in [
        json!({ "control": "key", "page": 1, "number": 1, "left": { "type": "Mute" } }),
        json!({ "control": "knob", "page": 1, "number": 1, "action": { "type": "Mute" } }),
        json!({ "control": "round", "number": 1, "style": "filled" }),
    ] {
        assert!(run(&before, "set_controls", json!({ "profile": name(&before), "changes": [wrong] })).is_err());
    }
}

#[test]
fn one_wrong_change_refuses_the_whole_call_and_says_which() {
    let before = profiles();
    let good = json!({ "control": "key", "page": 1, "number": 1, "label": "Fine" });
    let bad = json!({ "control": "key", "page": 1, "number": 13, "label": "No such key" });
    let e = run(&before, "set_controls", json!({ "profile": name(&before), "changes": [good, bad] })).unwrap_err();
    assert!(e.contains("Change 2"), "{e}");
}

#[test]
fn page_numbers_count_from_one_for_the_agent_and_from_zero_inside() {
    let mut before = profiles();
    before[0].pages.truncate(1);
    before[0].normalise();
    let two = changed(&before, "add_page", json!({ "profile": name(&before), "name": "Second" }));
    assert_eq!(two[0].pages.len(), 2);
    let go = |page: u64| json!({ "profile": name(&before), "changes": [{ "control": "round", "number": 2, "action": { "type": "GotoPage", "page": page } }] });
    let after = changed(&two, "set_controls", go(2));
    assert_eq!(after[0].round[1].action, Action::GotoPage { page: 1 });
    let buttons = read(&after, "get_buttons", json!({ "profile": name(&before) }));
    assert_eq!(buttons["round"][1]["action"]["page"], 2);
    // no page 0, none beyond the last
    assert!(run(&two, "set_controls", go(0)).is_err());
    assert!(run(&two, "set_controls", go(3)).is_err());
}

#[test]
fn an_action_that_starts_something_is_asked_about_once_not_again_when_it_stays() {
    let before = profiles();
    let open = json!({ "profile": name(&before), "changes": [
        { "control": "key", "page": 1, "number": 5, "label": "Safari", "action": { "type": "OpenApp", "name": "Safari" } },
        { "control": "key", "page": 1, "number": 6, "label": "Copy", "action": { "type": "Shortcut", "keys": "cmd+c" } }
    ] });
    let Ok(Outcome::Change { profiles: after, review, .. }) = run(&before, "set_controls", open) else { panic!("not a change") };
    assert_eq!(review.len(), 1, "only the app that is opened: {review:?}");
    assert!(review[0].what.contains("Safari"));
    // the owner said yes; another name on that key is nothing new to ask
    changed(&after, "set_controls", json!({ "profile": name(&before), "changes": [{ "control": "key", "page": 1, "number": 5, "label": "Web" }] }));
    // a macro that types text can start things too
    let typed = json!({ "profile": name(&before), "changes": [{ "control": "key", "page": 1, "number": 7, "action":
        { "type": "Sequence", "steps": [{ "type": "Shortcut", "keys": "cmd+space" }, { "type": "Text", "text": "Terminal" }] } }] });
    let Ok(Outcome::Change { review, .. }) = run(&after, "set_controls", typed) else { panic!("not a change") };
    assert_eq!(review.len(), 1);
}

/// What the owner is asked to approve looks like what it does: a command or link with a
/// line break, a direction override or an invisible character is refused. Text to type
/// keeps its lines.
#[test]
fn what_an_agent_sets_to_start_cannot_hide_part_of_itself_in_the_question() {
    let before = profiles();
    let set = |action: Value| {
        let args = json!({ "profile": name(&before), "changes": [{ "control": "key", "page": 1, "number": 1, "action": action }] });
        run(&before, "set_controls", args)
    };
    assert!(set(json!({ "type": "Shell", "command": "say hi" })).is_ok());
    assert!(set(json!({ "type": "Shell", "command": "say hi\nrm -rf ~/Documents" })).is_err(), "a line break");
    assert!(set(json!({ "type": "OpenUrl", "url": "https://example.org/\u{202E}gpj.exe" })).is_err(), "turned around");
    assert!(set(json!({ "type": "OpenApp", "name": "Safari\u{200B}" })).is_err(), "invisible");
    assert!(set(json!({ "type": "Text", "text": "Dear all,\n\nthanks" })).is_ok(), "typed lines");
}

/// A macro's waits together stay within minutes, also spread over macros inside it.
#[test]
fn the_waits_of_an_agents_macro_stay_within_minutes_together() {
    let before = profiles();
    let set = |n: usize| {
        let inner = json!({ "type": "Sequence", "steps": vec![json!({ "type": "Wait", "ms": 60_000 }); n] });
        let args = json!({ "profile": name(&before), "changes": [{ "control": "key", "page": 1, "number": 1,
            "action": { "type": "Sequence", "steps": [inner.clone(), inner] } }] });
        run(&before, "set_controls", args)
    };
    assert!(set(5).is_ok(), "ten minutes");
    assert!(set(6).is_err(), "twelve");
}

#[test]
fn a_plugin_action_is_only_set_for_a_plugin_that_may_run_and_an_action_it_has() {
    let before = profiles();
    let lights = Arc::new(Manifest { id: "lights".into(), actions: vec![ActionSpec { id: "toggle".into(), ..Default::default() }], ..Default::default() });
    let set = |plugin: &str, action: &str, plugins: &[Arc<Manifest>]| {
        let args = json!({ "profile": name(&before), "changes": [{ "control": "key", "page": 1, "number": 1,
            "action": { "type": "Plugin", "plugin": plugin, "action": action, "params": {} } }] });
        call(&before, (0, 0), Model::Ct, plugins, &request("set_controls", args))
    };
    assert!(set("lights", "toggle", &[]).is_err(), "not installed or not allowed");
    assert!(set("lights", "explode", std::slice::from_ref(&lights)).is_err(), "no such action");
    let Ok(Outcome::Change { review, .. }) = set("lights", "toggle", std::slice::from_ref(&lights)) else { panic!("not a change") };
    assert_eq!(review.len(), 1, "a plug-in acts outside CTnext: asked about");
}

#[test]
fn a_new_profile_gets_a_name_no_other_has_and_never_replaces_one() {
    let before = profiles();
    let after = changed(&before, "add_profile", json!({ "name": name(&before), "app": "Photoshop" }));
    assert_eq!(after.len(), before.len() + 1);
    assert_ne!(after[1].name, after[0].name);
    assert_eq!(after[1].app, "Photoshop");
    assert!(run(&before, "add_profile", json!({ "name": "LrC", "app": "Lightroom Classic" })).is_err(), "CTnext makes that one itself");
}

#[test]
fn a_picture_of_the_owner_is_not_named_to_the_agent_and_no_file_can_be_set_as_one() {
    let mut before = profiles();
    before[0].pages[0].keys[0].icon = "/Users/someone/Library/Application Support/CTnext/icons/abc.png".into();
    let page = read(&before, "get_page", json!({ "profile": name(&before), "page": 1 }));
    assert!(!page.to_string().contains("someone"));
    for icon in ["/etc/hosts", "tabler:no-such-icon", "tabler:../../x", "file:///etc/hosts"] {
        let args = json!({ "profile": name(&before), "changes": [{ "control": "key", "page": 1, "number": 2, "icon": icon }] });
        assert!(run(&before, "set_controls", args).is_err(), "{icon}");
    }
}

#[test]
fn every_tool_in_the_list_is_one_that_is_done() {
    let before = profiles();
    for tool in tools().as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        // (without arguments most refuse; none may say it does not exist)
        if let Err(e) = run(&before, name, json!({})) {
            assert!(!e.contains("There is no tool"), "{name}: {e}");
        }
    }
    assert!(run(&before, "delete_everything", json!({})).unwrap_err().contains("There is no tool"));
}

/// Damaged, wrong and oversized arguments: an error, never a crash, a hang or a change.
#[test]
fn hostile_arguments_are_refused() {
    let before = profiles();
    let p = name(&before);
    let set = |change: Value| run(&before, "set_controls", json!({ "profile": p, "changes": [change] }));
    let deep = (0..40).fold(json!({ "type": "Mute" }), |inner, _| json!({ "type": "Sequence", "steps": [inner] }));
    let many: Vec<Value> = (0..201).map(|_| json!({ "type": "Mute" })).collect();
    for bad in [
        json!({ "control": "key", "page": 1, "number": 1, "label": "x".repeat(41) }),
        json!({ "control": "key", "page": 1, "number": 1, "label": "two\nlines" }),
        json!({ "control": "key", "page": 1, "number": 1, "color": "red" }),
        json!({ "control": "key", "page": 1, "number": 1, "colour": "#ffffff" }),
        json!({ "control": "key", "page": 1, "number": 0 }),
        json!({ "control": "key", "page": -1, "number": 1 }),
        json!({ "control": "key", "page": 1e30, "number": 1 }),
        json!({ "control": "key", "number": 1 }),
        json!({ "control": "lamp", "number": 1 }),
        json!({ "control": "key", "page": 1, "number": 1, "action": deep }),
        json!({ "control": "key", "page": 1, "number": 1, "action": { "type": "Sequence", "steps": many } }),
        json!({ "control": "key", "page": 1, "number": 1, "action": { "type": "Sequence", "steps": [] } }),
        json!({ "control": "key", "page": 1, "number": 1, "action": { "type": "Shell", "command": "x".repeat(2001) } }),
        json!({ "control": "key", "page": 1, "number": 1, "action": { "type": "Shortcut", "keys": "cmd+nosuchkey" } }),
        json!({ "control": "key", "page": 1, "number": 1, "action": { "type": "Shortcut", "keys": "hyper+a" } }),
        json!({ "control": "key", "page": 1, "number": 1, "action": { "type": "OpenUrl", "url": "file:///etc/passwd" } }),
        json!({ "control": "key", "page": 1, "number": 1, "action": { "type": "Lightroom", "parameter": "NoSuchSlider", "direction": 1 } }),
        json!({ "control": "key", "page": 1, "number": 1, "action": { "type": "GotoProfile", "name": "nowhere" } }),
        json!({ "control": "key", "page": 1, "number": 1, "action": { "type": "Unavailable", "command": "x" } }),
        json!({ "control": "key", "page": 1, "number": 1, "action": { "type": "NoSuchAction" } }),
        json!({ "control": "key", "page": 1, "number": 1, "action": "press it" }),
        json!({ "control": "knob", "page": 1, "number": 7 }),
        json!("a key"),
        json!(null),
    ] {
        assert!(set(bad.clone()).is_err(), "{bad}");
    }
    for args in [json!([]), json!("x"), json!(7), json!({ "profile": 7 }), json!({ "profile": p, "changes": {} }), json!({ "profile": p, "changes": [] })] {
        assert!(run(&before, "set_controls", args.clone()).is_err(), "{args}");
    }
    let too_many: Vec<Value> = (0..=MAX_CHANGES).map(|_| json!({ "control": "key", "page": 1, "number": 1, "label": "x" })).collect();
    assert!(run(&before, "set_controls", json!({ "profile": p, "changes": too_many })).is_err());
    assert!(run(&before, "add_page", json!({ "profile": p, "name": "  " })).is_err());
    assert!(run(&before, "rename_page", json!({ "profile": p, "page": 999, "name": "x" })).is_err());
    assert!(run(&before, "get_page", json!({ "profile": "x".repeat(100_000), "page": 1 })).unwrap_err().len() < 10_000, "a long name is not echoed whole");
    // a profile that is full takes no more pages
    let mut full = before.clone();
    while full[0].pages.len() < MAX_PAGES {
        full[0].pages.push(Page::empty("p", [0, 0, 0]));
    }
    assert!(run(&full, "add_page", json!({ "profile": p, "name": "one more" })).is_err());
}

/// What the agent's side sends and gets, line by line.
fn talk(input: &str, mut call: impl FnMut(&Value) -> (bool, String)) -> Vec<Value> {
    let mut out = Vec::new();
    stdio::serve(input.as_bytes(), &mut out, &mut call);
    String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

#[test]
fn the_mcp_program_shakes_hands_lists_the_tools_and_passes_a_call_on() {
    let input = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        r#"{"jsonrpc":"2.0","id":"three","method":"tools/call","params":{"name":"get_page","arguments":{"profile":"General","page":1}}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"no_such_tool","arguments":{}}}"#,
        r#"{"jsonrpc":"2.0","id":5,"method":"resources/list"}"#,
    ]
    .join("\n");
    let mut seen = Vec::new();
    let answers = talk(&input, |call| {
        seen.push(call.clone());
        (false, "said by CTnext".into())
    });
    // (the notification gets no answer)
    assert_eq!(answers.iter().map(|a| a["id"].clone()).collect::<Vec<_>>(), vec![json!(1), json!(2), json!("three"), json!(4), json!(5)]);
    assert_eq!(answers[0]["result"]["protocolVersion"], "2025-03-26");
    assert!(answers[0]["result"]["capabilities"]["tools"].is_object());
    assert_eq!(answers[1]["result"]["tools"], tools());
    assert_eq!(seen, vec![json!({ "tool": "get_page", "args": { "profile": "General", "page": 1 } })], "only the tool that exists reaches CTnext");
    assert_eq!(answers[2]["result"]["content"][0]["text"], "said by CTnext");
    assert_eq!(answers[2]["result"]["isError"], true);
    assert!(answers[3]["error"].is_object() && answers[4]["error"].is_object());
}

/// Damaged, cut-off and oversized messages: an error each, and the next one is answered.
#[test]
fn damaged_messages_are_answered_with_an_error_and_do_not_stop_the_talk() {
    let ping = r#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#;
    let long = format!(r#"{{"jsonrpc":"2.0","id":1,"method":"ping","x":"{}"}}"#, "y".repeat(2 * 1024 * 1024));
    let deep = "[".repeat(100_000);
    for bad in ["{not json", "[]", "7", "\u{0}", &long, &deep, r#"{"id":1}"#, r#"{"jsonrpc":"2.0","id":1,"method":7}"#] {
        let answers = talk(&format!("{bad}\n\n{ping}\n"), |_| (true, String::new()));
        assert_eq!(answers.last().unwrap()["id"], 9, "{}", &bad[..bad.len().min(30)]);
        assert!(answers.len() <= 2);
    }
    for cut in 0..ping.len() {
        talk(&ping[..cut], |_| (true, String::new()));
    }
    // a line that never ends is not kept
    let mut endless = std::io::repeat(b'x').take(8 * 1024 * 1024);
    let mut reader = std::io::BufReader::new(&mut endless);
    assert!(read_line(&mut reader, 1024).unwrap().is_err());
}

/// The time a caller has is for its whole line: one that is past it is cut off, even
/// while it still sends (a byte now and then would otherwise hold the door for ever).
#[test]
fn a_caller_past_its_time_is_cut_off_even_while_it_still_sends() {
    use super::server::Deadline;
    let (mut caller, door) = std::os::unix::net::UnixStream::pair().unwrap();
    std::io::Write::write_all(&mut caller, b"{\"tool\":\"get_overview\"}\n").unwrap();
    // within its time: the line
    let now = std::time::Instant::now();
    let mut input = std::io::BufReader::new(Deadline { stream: &door, until: now + Duration::from_secs(60) });
    assert!(read_line(&mut input, 1024).unwrap().is_ok());
    // past it: the line that is there is not waited for, nor read
    std::io::Write::write_all(&mut caller, b"{\"tool\"").unwrap();
    let mut input = std::io::BufReader::new(Deadline { stream: &door, until: now });
    assert!(read_line(&mut input, 1024).unwrap().is_err());
}

fn socket(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ctnext-mcp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(format!("{name}.sock"))
}

#[test]
fn a_call_goes_through_the_door_to_the_app_and_its_answer_comes_back() {
    let path = socket("door");
    let (woke, waiting) = std::sync::mpsc::channel();
    let server = Server::start(path.clone(), move || {
        let _ = woke.send(());
    })
    .unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0, "for this user alone");
    }
    let from = path.clone();
    let caller = std::thread::spawn(move || ask(&from, &json!({ "tool": "get_overview", "args": { "a": 1 } })));
    // (a limit only so a broken door fails the test instead of hanging it)
    waiting.recv_timeout(Duration::from_secs(60)).unwrap();
    let job = server.next().unwrap();
    assert_eq!(job.request, request("get_overview", json!({ "a": 1 })));
    job.answer(true, "two profiles".into());
    assert_eq!(caller.join().unwrap(), (true, "two profiles".to_string()));

    // something that is no call is told so, without reaching the app
    let (ok, text) = ask(&path, &json!("open up"));
    assert!(!ok && text.contains("not understood"), "{text}");
    let (ok, _) = ask(&path, &json!({ "tool": "x", "args": "y".repeat(MAX_REQUEST) }));
    assert!(!ok);
    assert!(server.next().is_none());

    // switched off: the door is gone, and the agent hears why
    drop(server);
    assert!(!path.exists());
    let (ok, text) = ask(&path, &json!({ "tool": "get_overview" }));
    assert!(!ok && text.contains("Settings"), "{text}");
    if let Some(dir) = path.parent() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn on_a_live_the_wheel_and_the_square_buttons_are_not_there_to_set() {
    let before = profiles();
    let set =
        |console: Model, change: Value| call(&before, (0, 0), console, &[], &request("set_controls", json!({ "profile": name(&before), "changes": [change] })));
    for change in [json!({ "control": "square", "number": 1, "label": "x" }), json!({ "control": "wheel", "label": "x" })] {
        assert!(set(Model::Ct, change.clone()).is_ok());
        assert!(set(Model::Live, change).is_err());
    }
    assert!(set(Model::Live, json!({ "control": "round", "number": 1, "label": "x" })).is_ok());
}

#[test]
fn an_agent_sets_a_second_state_and_a_knob_text_and_reads_them_back() {
    let before = profiles();
    let after = changed(
        &before,
        "set_controls",
        json!({ "profile": name(&before), "changes": [
        { "control": "key", "page": 1, "number": 4, "label": "Mute", "action": { "type": "Mute" },
          "second": { "label": "Unmute", "action": { "type": "Mute" } } },
        { "control": "knob", "page": 1, "number": 1, "hint": "Fit" }
    ] }),
    );
    let key = &after[0].pages[0].keys[3];
    assert_eq!(key.second.as_ref().map(|s| s.label.as_str()), Some("Unmute"));
    assert_eq!(after[0].knob_pages()[0].knobs[0].hint, "Fit");
    let page = read(&after, "get_page", json!({ "profile": name(&before), "page": 1 }));
    assert!(page.to_string().contains("Unmute") && page.to_string().contains("\"hint\":\"Fit\""), "{page}");
    // an app opened by the second state is asked about, as any
    let open = json!({ "profile": name(&before), "changes": [{ "control": "key", "page": 1, "number": 4,
        "second": { "action": { "type": "OpenApp", "name": "Safari" } } }] });
    let Ok(Outcome::Change { review, .. }) = run(&after, "set_controls", open) else { panic!("not a change") };
    assert_eq!(review.len(), 1);
    // taken away again; and only a touch key has one
    let gone = changed(
        &after,
        "set_controls",
        json!({ "profile": name(&before), "changes": [{ "control": "key", "page": 1, "number": 4, "second": { "remove": true } }] }),
    );
    assert!(gone[0].pages[0].keys[3].second.is_none());
    assert!(
        run(&before, "set_controls", json!({ "profile": name(&before), "changes": [{ "control": "round", "number": 1, "second": { "label": "x" } }] }))
            .is_err()
    );
}

#[test]
fn an_agent_gives_a_key_more_states_within_the_limit_and_reads_them_back() {
    let before = profiles();
    let key = |extra: Value| {
        json!({ "profile": name(&before), "changes": [{ "control": "key", "page": 1, "number": 4, "label": "Low",
        "second": { "label": "Mid" }, "more": extra }] })
    };
    let after = changed(&before, "set_controls", key(json!([{ "label": "High", "action": { "type": "Mute" } }])));
    let k = &after[0].pages[0].keys[3];
    assert_eq!(k.state_count(), 3);
    assert_eq!(k.in_state(2).label, "High");
    let page = read(&after, "get_page", json!({ "profile": name(&before), "page": 1 }));
    assert!(page.to_string().contains("\"more\"") && page.to_string().contains("High"), "{page}");
    // as many as a key can have, and not one more
    let most: Vec<Value> = (0..crate::config::MAX_STATES - 2).map(|n| json!({ "label": format!("S{n}") })).collect();
    assert!(run(&before, "set_controls", key(Value::Array(most))).is_ok());
    let too_many: Vec<Value> = (0..crate::config::MAX_STATES - 1).map(|n| json!({ "label": format!("S{n}") })).collect();
    assert!(run(&before, "set_controls", key(Value::Array(too_many))).is_err());
    // further states need a second; an app opened by one of them is asked about
    let alone = json!({ "profile": name(&before), "changes": [{ "control": "key", "page": 1, "number": 5, "more": [{ "label": "x" }] }] });
    assert!(run(&before, "set_controls", alone).is_err());
    let open = json!({ "profile": name(&before), "changes": [{ "control": "key", "page": 1, "number": 4,
        "more": [{ "action": { "type": "OpenApp", "name": "Safari" } }] }] });
    let Ok(Outcome::Change { review, .. }) = run(&after, "set_controls", open) else { panic!("not a change") };
    assert_eq!(review.len(), 1);
    // [] leaves two states
    let two = changed(&after, "set_controls", json!({ "profile": name(&before), "changes": [{ "control": "key", "page": 1, "number": 4, "more": [] }] }));
    assert_eq!(two[0].pages[0].keys[3].state_count(), 2);
}

#[test]
fn an_agent_adds_and_names_knob_pages_and_workspaces_and_reads_them_back() {
    let mut before = profiles();
    // a profile without knob pages of its own: nothing to add there
    before[0].knob_pages.clear();
    assert!(run(&before, "add_knob_page", json!({ "profile": name(&before), "name": "Zoom" })).is_err());
    // with own knob pages (as an imported one)
    before[0].knob_pages = vec![Page::empty("One", [0, 0, 0]), Page::empty("Two", [0, 0, 0])];
    let after = changed(&before, "add_knob_page", json!({ "profile": name(&before), "name": "Zoom", "after": 1 }));
    assert_eq!(after[0].knob_pages.iter().map(|k| k.name.as_str()).collect::<Vec<_>>(), ["One", "Zoom", "Two"]);
    let after = changed(&after, "rename_knob_page", json!({ "profile": name(&before), "knob_page": 2, "name": "Zoom in" }));
    assert_eq!(after[0].knob_pages[1].name, "Zoom in");
    // workspaces: set, seen in the overview, renamed, and taken away again
    let after = changed(&after, "set_workspace", json!({ "profile": name(&before), "page": 1, "workspace": "Edit" }));
    assert!(read(&after, "get_overview", json!({})).to_string().contains("\"workspace\":\"Edit\""));
    let after = changed(&after, "rename_workspace", json!({ "profile": name(&before), "workspace": "Edit", "name": "Cut" }));
    assert_eq!(after[0].pages[0].group, "Cut");
    assert!(run(&after, "rename_workspace", json!({ "profile": name(&before), "workspace": "Nope", "name": "X" })).is_err());
    let after = changed(&after, "set_workspace", json!({ "profile": name(&before), "page": 1, "workspace": "" }));
    assert!(after[0].pages[0].group.is_empty());
    // hostile: a name with a line break, a page that is not there
    assert!(run(&after, "set_workspace", json!({ "profile": name(&before), "page": 1, "workspace": "a\nb" })).is_err());
    assert!(run(&after, "rename_knob_page", json!({ "profile": name(&before), "knob_page": 99, "name": "x" })).is_err());
}
