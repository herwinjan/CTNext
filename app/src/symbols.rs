//! The pictures for keys and knobs: line icons from Tabler Icons (MIT License, see
//! assets/tabler/LICENSE). Old settings named Logitech's or Apple's pictures; those
//! names are translated here to a Tabler icon, so nothing of theirs is in CTnext.

/// The icon itself (SVG), for the names below.
pub fn svg(name: &str) -> Option<&'static str> {
    Some(match name {
        "adjustments" => include_str!("../assets/tabler/adjustments.svg"),
        "adjustments-horizontal" => include_str!("../assets/tabler/adjustments-horizontal.svg"),
        "alt" => include_str!("../assets/tabler/alt.svg"),
        "app-window" => include_str!("../assets/tabler/app-window.svg"),
        "arrow-back-up" => include_str!("../assets/tabler/arrow-back-up.svg"),
        "arrow-bar-left" => include_str!("../assets/tabler/arrow-bar-left.svg"),
        "arrow-bar-right" => include_str!("../assets/tabler/arrow-bar-right.svg"),
        "arrow-big-up" => include_str!("../assets/tabler/arrow-big-up.svg"),
        "arrow-down" => include_str!("../assets/tabler/arrow-down.svg"),
        "arrow-forward-up" => include_str!("../assets/tabler/arrow-forward-up.svg"),
        "arrow-left" => include_str!("../assets/tabler/arrow-left.svg"),
        "arrow-right" => include_str!("../assets/tabler/arrow-right.svg"),
        "arrow-up" => include_str!("../assets/tabler/arrow-up.svg"),
        "arrows-exchange" => include_str!("../assets/tabler/arrows-exchange.svg"),
        "arrows-left-right" => include_str!("../assets/tabler/arrows-left-right.svg"),
        "arrows-maximize" => include_str!("../assets/tabler/arrows-maximize.svg"),
        "arrows-move" => include_str!("../assets/tabler/arrows-move.svg"),
        "arrows-up-down" => include_str!("../assets/tabler/arrows-up-down.svg"),
        "aspect-ratio" => include_str!("../assets/tabler/aspect-ratio.svg"),
        "backspace" => include_str!("../assets/tabler/backspace.svg"),
        "bandage" => include_str!("../assets/tabler/bandage.svg"),
        "bell" => include_str!("../assets/tabler/bell.svg"),
        "bolt" => include_str!("../assets/tabler/bolt.svg"),
        "bookmark" => include_str!("../assets/tabler/bookmark.svg"),
        "brightness-down" => include_str!("../assets/tabler/brightness-down.svg"),
        "brightness-up" => include_str!("../assets/tabler/brightness-up.svg"),
        "brush" => include_str!("../assets/tabler/brush.svg"),
        "bulb" => include_str!("../assets/tabler/bulb.svg"),
        "calendar" => include_str!("../assets/tabler/calendar.svg"),
        "camera" => include_str!("../assets/tabler/camera.svg"),
        "check" => include_str!("../assets/tabler/check.svg"),
        "circle" => include_str!("../assets/tabler/circle.svg"),
        "circle-dashed" => include_str!("../assets/tabler/circle-dashed.svg"),
        "circle-dot" => include_str!("../assets/tabler/circle-dot.svg"),
        "circle-dotted" => include_str!("../assets/tabler/circle-dotted.svg"),
        "circle-plus" => include_str!("../assets/tabler/circle-plus.svg"),
        "clipboard" => include_str!("../assets/tabler/clipboard.svg"),
        "clipboard-copy" => include_str!("../assets/tabler/clipboard-copy.svg"),
        "clock" => include_str!("../assets/tabler/clock.svg"),
        "cloud" => include_str!("../assets/tabler/cloud.svg"),
        "code" => include_str!("../assets/tabler/code.svg"),
        "coffee" => include_str!("../assets/tabler/coffee.svg"),
        "color-filter" => include_str!("../assets/tabler/color-filter.svg"),
        "color-picker" => include_str!("../assets/tabler/color-picker.svg"),
        "color-swatch" => include_str!("../assets/tabler/color-swatch.svg"),
        "columns-2" => include_str!("../assets/tabler/columns-2.svg"),
        "command" => include_str!("../assets/tabler/command.svg"),
        "compass" => include_str!("../assets/tabler/compass.svg"),
        "contrast" => include_str!("../assets/tabler/contrast.svg"),
        "contrast-2" => include_str!("../assets/tabler/contrast-2.svg"),
        "copy" => include_str!("../assets/tabler/copy.svg"),
        "copy-plus" => include_str!("../assets/tabler/copy-plus.svg"),
        "corner-down-left" => include_str!("../assets/tabler/corner-down-left.svg"),
        "crop" => include_str!("../assets/tabler/crop.svg"),
        "cut" => include_str!("../assets/tabler/cut.svg"),
        "deselect" => include_str!("../assets/tabler/deselect.svg"),
        "device-desktop" => include_str!("../assets/tabler/device-desktop.svg"),
        "device-floppy" => include_str!("../assets/tabler/device-floppy.svg"),
        "device-gamepad" => include_str!("../assets/tabler/device-gamepad.svg"),
        "device-speaker" => include_str!("../assets/tabler/device-speaker.svg"),
        "device-tv" => include_str!("../assets/tabler/device-tv.svg"),
        "droplet" => include_str!("../assets/tabler/droplet.svg"),
        "droplet-half" => include_str!("../assets/tabler/droplet-half.svg"),
        "droplet-plus" => include_str!("../assets/tabler/droplet-plus.svg"),
        "external-link" => include_str!("../assets/tabler/external-link.svg"),
        "eye" => include_str!("../assets/tabler/eye.svg"),
        "eye-check" => include_str!("../assets/tabler/eye-check.svg"),
        "eye-off" => include_str!("../assets/tabler/eye-off.svg"),
        "eye-x" => include_str!("../assets/tabler/eye-x.svg"),
        "feather" => include_str!("../assets/tabler/feather.svg"),
        "file" => include_str!("../assets/tabler/file.svg"),
        "file-export" => include_str!("../assets/tabler/file-export.svg"),
        "file-import" => include_str!("../assets/tabler/file-import.svg"),
        "filter" => include_str!("../assets/tabler/filter.svg"),
        "flag" => include_str!("../assets/tabler/flag.svg"),
        "flag-off" => include_str!("../assets/tabler/flag-off.svg"),
        "flag-question" => include_str!("../assets/tabler/flag-question.svg"),
        "focus-2" => include_str!("../assets/tabler/focus-2.svg"),
        "folder" => include_str!("../assets/tabler/folder.svg"),
        "grain" => include_str!("../assets/tabler/grain.svg"),
        "grid-3x3" => include_str!("../assets/tabler/grid-3x3.svg"),
        "hand-stop" => include_str!("../assets/tabler/hand-stop.svg"),
        "hdr" => include_str!("../assets/tabler/hdr.svg"),
        "headphones" => include_str!("../assets/tabler/headphones.svg"),
        "heart" => include_str!("../assets/tabler/heart.svg"),
        "home" => include_str!("../assets/tabler/home.svg"),
        "info-circle" => include_str!("../assets/tabler/info-circle.svg"),
        "keyboard" => include_str!("../assets/tabler/keyboard.svg"),
        "layout-grid" => include_str!("../assets/tabler/layout-grid.svg"),
        "layout-sidebar" => include_str!("../assets/tabler/layout-sidebar.svg"),
        "link" => include_str!("../assets/tabler/link.svg"),
        "lock" => include_str!("../assets/tabler/lock.svg"),
        "mail" => include_str!("../assets/tabler/mail.svg"),
        "maximize" => include_str!("../assets/tabler/maximize.svg"),
        "message" => include_str!("../assets/tabler/message.svg"),
        "message-plus" => include_str!("../assets/tabler/message-plus.svg"),
        "messages" => include_str!("../assets/tabler/messages.svg"),
        "microphone" => include_str!("../assets/tabler/microphone.svg"),
        "microphone-off" => include_str!("../assets/tabler/microphone-off.svg"),
        "minus" => include_str!("../assets/tabler/minus.svg"),
        "mist" => include_str!("../assets/tabler/mist.svg"),
        "moon" => include_str!("../assets/tabler/moon.svg"),
        "movie" => include_str!("../assets/tabler/movie.svg"),
        "music" => include_str!("../assets/tabler/music.svg"),
        "palette" => include_str!("../assets/tabler/palette.svg"),
        "panorama-horizontal" => include_str!("../assets/tabler/panorama-horizontal.svg"),
        "pencil" => include_str!("../assets/tabler/pencil.svg"),
        "perspective" => include_str!("../assets/tabler/perspective.svg"),
        "phone" => include_str!("../assets/tabler/phone.svg"),
        "phone-call" => include_str!("../assets/tabler/phone-call.svg"),
        "phone-incoming" => include_str!("../assets/tabler/phone-incoming.svg"),
        "phone-off" => include_str!("../assets/tabler/phone-off.svg"),
        "phone-outgoing" => include_str!("../assets/tabler/phone-outgoing.svg"),
        "phone-x" => include_str!("../assets/tabler/phone-x.svg"),
        "photo" => include_str!("../assets/tabler/photo.svg"),
        "player-pause" => include_str!("../assets/tabler/player-pause.svg"),
        "player-play" => include_str!("../assets/tabler/player-play.svg"),
        "player-skip-back" => include_str!("../assets/tabler/player-skip-back.svg"),
        "player-skip-forward" => include_str!("../assets/tabler/player-skip-forward.svg"),
        "player-stop" => include_str!("../assets/tabler/player-stop.svg"),
        "player-track-next" => include_str!("../assets/tabler/player-track-next.svg"),
        "player-track-prev" => include_str!("../assets/tabler/player-track-prev.svg"),
        "plus" => include_str!("../assets/tabler/plus.svg"),
        "power" => include_str!("../assets/tabler/power.svg"),
        "refresh" => include_str!("../assets/tabler/refresh.svg"),
        "rotate" => include_str!("../assets/tabler/rotate.svg"),
        "rotate-clockwise" => include_str!("../assets/tabler/rotate-clockwise.svg"),
        "rotate-rectangle" => include_str!("../assets/tabler/rotate-rectangle.svg"),
        "ruler-2" => include_str!("../assets/tabler/ruler-2.svg"),
        "screen-share" => include_str!("../assets/tabler/screen-share.svg"),
        "search" => include_str!("../assets/tabler/search.svg"),
        "select-all" => include_str!("../assets/tabler/select-all.svg"),
        "send" => include_str!("../assets/tabler/send.svg"),
        "settings" => include_str!("../assets/tabler/settings.svg"),
        "share" => include_str!("../assets/tabler/share.svg"),
        "sparkles" => include_str!("../assets/tabler/sparkles.svg"),
        "square-half" => include_str!("../assets/tabler/square-half.svg"),
        "stack-2" => include_str!("../assets/tabler/stack-2.svg"),
        "star" => include_str!("../assets/tabler/star.svg"),
        "star-half" => include_str!("../assets/tabler/star-half.svg"),
        "sun" => include_str!("../assets/tabler/sun.svg"),
        "sun-high" => include_str!("../assets/tabler/sun-high.svg"),
        "sun-low" => include_str!("../assets/tabler/sun-low.svg"),
        "tag" => include_str!("../assets/tabler/tag.svg"),
        "temperature" => include_str!("../assets/tabler/temperature.svg"),
        "terminal" => include_str!("../assets/tabler/terminal.svg"),
        "trash" => include_str!("../assets/tabler/trash.svg"),
        "trash-x" => include_str!("../assets/tabler/trash-x.svg"),
        "user" => include_str!("../assets/tabler/user.svg"),
        "user-check" => include_str!("../assets/tabler/user-check.svg"),
        "video" => include_str!("../assets/tabler/video.svg"),
        "video-plus" => include_str!("../assets/tabler/video-plus.svg"),
        "volume" => include_str!("../assets/tabler/volume.svg"),
        "volume-2" => include_str!("../assets/tabler/volume-2.svg"),
        "volume-off" => include_str!("../assets/tabler/volume-off.svg"),
        "wand" => include_str!("../assets/tabler/wand.svg"),
        "wifi" => include_str!("../assets/tabler/wifi.svg"),
        "world" => include_str!("../assets/tabler/world.svg"),
        "x" => include_str!("../assets/tabler/x.svg"),
        "zoom-in" => include_str!("../assets/tabler/zoom-in.svg"),
        "zoom-out" => include_str!("../assets/tabler/zoom-out.svg"),
        // drawn for CTnext itself (assets/own), in the same style
        "ct-blade" => include_str!("../assets/own/ct-blade.svg"),
        "ct-clip-height" => include_str!("../assets/own/ct-clip-height.svg"),
        "ct-clip-off" => include_str!("../assets/own/ct-clip-off.svg"),
        "ct-exposure" => include_str!("../assets/own/ct-exposure.svg"),
        "ct-gradient-mask" => include_str!("../assets/own/ct-gradient-mask.svg"),
        "ct-jog" => include_str!("../assets/own/ct-jog.svg"),
        "ct-keyframe" => include_str!("../assets/own/ct-keyframe.svg"),
        "ct-keyframe-add" => include_str!("../assets/own/ct-keyframe-add.svg"),
        "ct-levels" => include_str!("../assets/own/ct-levels.svg"),
        "ct-mask" => include_str!("../assets/own/ct-mask.svg"),
        "ct-range" => include_str!("../assets/own/ct-range.svg"),
        "ct-rating-off" => include_str!("../assets/own/ct-rating-off.svg"),
        "ct-transition" => include_str!("../assets/own/ct-transition.svg"),
        "ct-trim-end" => include_str!("../assets/own/ct-trim-end.svg"),
        "ct-trim-start" => include_str!("../assets/own/ct-trim-start.svg"),
        "ct-waveform" => include_str!("../assets/own/ct-waveform.svg"),
        _ => return None,
    })
}

/// The icons in the picker, with Dutch search words.
pub const PICKER: &[(&str, &str)] = &[
    ("ct-trim-start", "begin trimmen trim start"),
    ("ct-trim-end", "einde trimmen trim end"),
    ("ct-range", "bereik selectie range"),
    ("ct-blade", "mes knippen blade"),
    ("ct-transition", "overgang transition"),
    ("ct-keyframe", "keyframe sleutelbeeld"),
    ("ct-keyframe-add", "keyframe toevoegen"),
    ("ct-clip-off", "clip uit uitschakelen"),
    ("ct-waveform", "golfvorm audio waveform"),
    ("ct-clip-height", "cliphoogte hoogte"),
    ("ct-jog", "jog wiel"),
    ("ct-exposure", "belichting exposure"),
    ("ct-levels", "niveaus levels histogram"),
    ("ct-mask", "masker mask"),
    ("ct-gradient-mask", "verloopmasker verloop gradient"),
    ("ct-rating-off", "waardering wissen sterren uit"),
    ("player-play", "afspelen play"),
    ("player-pause", "pauze"),
    ("player-stop", "stop"),
    ("player-track-prev", "terug vorige"),
    ("player-track-next", "vooruit volgende"),
    ("player-skip-back", "vorige nummer"),
    ("player-skip-forward", "volgende nummer"),
    ("volume", "geluid volume harder"),
    ("volume-2", "geluid zachter"),
    ("volume-off", "stil mute"),
    ("device-speaker", "speaker luidspreker"),
    ("headphones", "koptelefoon"),
    ("music", "muziek"),
    ("microphone", "microfoon"),
    ("microphone-off", "microfoon uit"),
    ("video", "video camera"),
    ("camera", "camera foto"),
    ("photo", "foto afbeelding"),
    ("copy", "kopieer"),
    ("clipboard", "plak"),
    ("cut", "knip"),
    ("arrow-back-up", "ongedaan undo"),
    ("arrow-forward-up", "opnieuw redo"),
    ("device-floppy", "bewaar opslaan"),
    ("share", "deel delen"),
    ("search", "zoek"),
    ("zoom-in", "inzoomen"),
    ("zoom-out", "uitzoomen"),
    ("plus", "plus nieuw"),
    ("minus", "min"),
    ("x", "sluit kruis"),
    ("check", "vink ok"),
    ("trash", "prullenbak verwijder"),
    ("folder", "map"),
    ("file", "document"),
    ("home", "home thuis"),
    ("settings", "instellingen"),
    ("world", "web internet"),
    ("compass", "browser"),
    ("mail", "mail"),
    ("send", "verstuur"),
    ("calendar", "agenda"),
    ("clock", "klok tijd"),
    ("bell", "melding bel"),
    ("message", "bericht chat"),
    ("phone", "telefoon"),
    ("user", "persoon"),
    ("keyboard", "toetsenbord"),
    ("command", "cmd"),
    ("alt", "alt"),
    ("arrow-big-up", "shift"),
    ("corner-down-left", "enter"),
    ("backspace", "backspace wis"),
    ("arrow-up", "omhoog"),
    ("arrow-down", "omlaag"),
    ("arrow-left", "links"),
    ("arrow-right", "rechts"),
    ("arrows-up-down", "scroll scrollen op neer"),
    ("arrows-left-right", "opzij links rechts horizontaal"),
    ("arrows-move", "verplaats alle kanten"),
    ("stack-2", "tabbladen tabblad"),
    ("refresh", "vernieuw"),
    ("app-window", "venster"),
    ("device-desktop", "scherm monitor"),
    ("sun-high", "helder zon"),
    ("moon", "nacht donker"),
    ("bulb", "lamp licht"),
    ("power", "aan uit"),
    ("lock", "slot"),
    ("wifi", "wifi"),
    ("bolt", "snel bliksem"),
    ("star", "ster favoriet"),
    ("heart", "hart"),
    ("bookmark", "bladwijzer"),
    ("link", "link"),
    ("terminal", "terminal"),
    ("code", "code"),
    ("brush", "kwast tekenen"),
    ("pencil", "potlood bewerk"),
    ("crop", "bijsnijden"),
    ("wand", "toverstaf auto"),
    ("adjustments-horizontal", "regelaars"),
    ("adjustments", "draaiknop"),
    ("movie", "film"),
    ("device-tv", "tv"),
    ("device-gamepad", "spel"),
    ("coffee", "koffie pauze"),
    ("sparkles", "magie ai"),
    ("sun", "belichting zon licht"),
    ("contrast", "contrast"),
    ("temperature", "temperatuur witbalans"),
    ("droplet-half", "verzadiging kleur"),
    ("palette", "tint kleur palet"),
    ("mist", "ontnevelen nevel"),
    ("grain", "textuur korrel"),
    ("focus-2", "helderheid scherpte"),
    ("circle-dashed", "radiaal masker"),
    ("square-half", "lineair verloop masker"),
    ("bandage", "vlekken herstel"),
    ("aspect-ratio", "verhouding uitsnede"),
    ("flag", "vlag markeren"),
    ("flag-off", "afwijzen"),
    ("color-picker", "pipet witbalans"),
    ("layout-grid", "raster bibliotheek"),
    ("file-export", "exporteren"),
    ("perspective", "perspectief upright"),
    ("hand-stop", "hand opsteken"),
    ("message-plus", "nieuwe chat bericht"),
    ("messages", "chats berichten"),
    ("phone-call", "opnemen bellen gesprek"),
    ("phone-incoming", "inkomend opnemen"),
    ("phone-off", "ophangen gesprek verlaten"),
    ("phone-outgoing", "bellen uitgaand"),
    ("phone-x", "weigeren"),
    ("screen-share", "scherm delen"),
    ("user-check", "toelaten wachtruimte"),
    ("video-plus", "videobellen"),
];

/// Icon for a Lightroom command of the original software (as its imported settings
/// name it), e.g. "ResetLocalizedExposure" → "sun". None when it has no own icon.
/// One of our symbols for a control by its name ("Play/Pause", "Fast Forward"), for the
/// names an original profile's own macros have. A word of the name must be one we know,
/// as a whole word: no picture is better than a wrong one.
pub fn by_name(name: &str) -> Option<&'static str> {
    let lower = name.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).take(12).collect();
    let has = |word: &str| words.contains(&word);
    let both = |a: &str, b: &str| has(a) && has(b);
    Some(if both("fast", "forward") || has("ffwd") {
        "player-track-next"
    } else if both("fast", "reverse") || has("rewind") || both("fast", "backward") {
        "player-track-prev"
    } else if has("play") || has("pause") {
        "player-play"
    } else if has("stop") {
        "player-stop"
    } else if has("zoom") {
        "zoom-in"
    } else if has("volume") {
        "volume"
    } else if has("mute") {
        "volume-off"
    } else if has("undo") {
        "arrow-back-up"
    } else if has("redo") {
        "arrow-forward-up"
    } else if has("copy") {
        "copy"
    } else if has("paste") {
        "clipboard"
    } else if has("delete") {
        "trash"
    } else if has("save") {
        "device-floppy"
    } else if has("marker") {
        "bookmark"
    } else if has("razor") || has("blade") {
        "cut"
    } else if has("keyframe") {
        "ct-keyframe"
    } else if has("jog") {
        "ct-jog"
    } else if has("shuttle") {
        "player-track-next"
    } else if has("scroll") {
        "arrows-exchange"
    } else if has("crop") {
        "crop"
    } else if has("export") {
        "file-export"
    } else if has("import") {
        "file-import"
    // The names an editing app's commands have in an original profile ("Select All",
    // "Toggle Target Video 1", "Clip Fit To Frame"): the more telling word first.
    } else if both("select", "all") {
        "select-all"
    } else if has("deselect") {
        "deselect"
    } else if has("transition") {
        "ct-transition"
    } else if has("lock") || has("unlock") {
        "lock"
    } else if has("fullscreen") {
        "maximize"
    } else if both("fit", "frame") {
        "aspect-ratio"
    } else if both("safe", "area") {
        "grid-3x3"
    } else if has("comparison") {
        "columns-2"
    } else if has("bypass") || (has("effects") && (has("enabled") || has("off"))) {
        "eye-x"
    } else if both("dynamic", "range") || has("hdr") {
        "hdr"
    } else if has("vignette") {
        "circle-dotted"
    } else if has("curves") {
        "ct-levels"
    } else if has("hsl") {
        "color-filter"
    } else if has("lut") || has("look") {
        "color-swatch"
    } else if has("corrections") {
        "adjustments-horizontal"
    } else if has("shadows") || has("shadow") || has("midtones") || has("highlights") || has("highlight") {
        "contrast-2"
    } else if has("color") || has("colour") || has("lumetri") {
        "palette"
    } else if has("gain") {
        "volume-2"
    } else if has("bin") || has("folder") {
        "folder"
    } else if has("sequence") {
        "movie"
    } else if has("layer") || has("overlay") || has("overlays") {
        "stack-2"
    } else if has("replace") {
        "refresh"
    } else if has("reveal") {
        "search"
    } else if has("properties") {
        "info-circle"
    } else if has("speed") {
        "clock"
    } else if has("ease") || has("interpolation") {
        "ct-keyframe"
    } else if has("remove") {
        "trash-x"
    } else if has("clear") {
        "x"
    } else if has("expand") {
        "arrows-up-down"
    } else if has("ellipse") {
        "circle"
    } else if has("pen") {
        "pencil"
    } else if has("hand") {
        "hand-stop"
    } else if both("clip", "enable") {
        "ct-clip-off"
    } else if has("back") {
        "arrow-left"
    } else if has("audio") {
        "music"
    } else if has("video") {
        "video"
    } else {
        return None;
    })
}

/// One of our symbols for a command of Final Cut Pro, as an original profile names it
/// ("CopyAttributes", "MasterSaturation"). None where none fits: no picture is better
/// than a wrong one.
pub fn final_cut(command: &str) -> Option<&'static str> {
    // (the reset of a dial is the dial)
    let command = command.strip_prefix("Reset").filter(|rest| !rest.is_empty()).unwrap_or(command);
    let by_name = match command {
        "Copy" | "CopyAttributes" => "copy",
        "Paste" | "PasteAllAttributes" => "clipboard",
        "Delete" => "trash",
        "ReplaceWithGap" => "trash-x",
        "UndoChanges" => "arrow-back-up",
        "RedoChanges" => "arrow-forward-up",
        "BladeAtPlayhead" | "BladeAll" | "SelectToolBlade" => "ct-blade",
        "SelectAll" => "select-all",
        "ClearSelection" => "deselect",
        "EnableOrDisableEdit" => "ct-clip-off",
        "ToggleSelectedEffectsOff" => "eye-x",
        "RemoveEffects" => "x",
        "AddMarker" | "ChangeMarker" => "bookmark",
        "AddKeyframe" => "ct-keyframe-add",
        "ChangeKeyframe" => "ct-keyframe",
        "AddTransition" => "ct-transition",
        "Favorite" => "star",
        "Import" => "file-import",
        "ExportXML" | "ExportCaptions" => "file-export",
        "NewFolder" => "folder",
        "NewLibrary" => "stack-2",
        "InsertMedia" => "movie",
        "DetachAudio" => "music",
        "MatchAudio" => "headphones",
        "ApplyAudioFades" | "ToggleFadeInAudio" | "ToggleFadeOutAudio" => "volume-2",
        "AdjustVolume" => "volume",
        "AdjustTimelineZoom" => "zoom-in",
        "AdjustClipHeight" => "ct-clip-height",
        "NudgeVertically" => "arrows-up-down",
        "AdjustWaveformSize" => "ct-waveform",
        "Navigate1Frame" | "Navigate10Frames" | "NudgeHorizontally" | "ChangeEdit" => "arrows-left-right",
        "JumpToNextFrame" => "player-track-next",
        "JumpToPreviousFrame" => "player-track-prev",
        "JumpToStart" => "player-skip-back",
        "JumpToEnd" => "player-skip-forward",
        "Stop" => "player-stop",
        "PlayPause" | "Play" => "player-play",
        "Up" | "SelectAboveTimelineItem" => "arrow-up",
        "Down" | "SelectBelowTimelineItem" | "NextClip" => "arrow-down",
        "NudgeLeft" => "arrow-left",
        "NudgeRight" => "arrow-right",
        "TrimStart" => "ct-trim-start",
        "SetSelectionStart" => "arrow-bar-right",
        "TrimEnd" => "ct-trim-end",
        "SetSelectionEnd" => "arrow-bar-left",
        "TrimSelection" => "ct-range",
        "SelectCropTool" => "crop",
        "SelectTransformTool" => "arrows-move",
        "SelectDistortTool" => "perspective",
        "RetimeCustomSpeed" => "clock",
        "AddColorBoardEffect" | "AddColorWheelsEffect" | "AddColorCurvesEffect" | "AddHueSaturationEffect" => "color-swatch",
        "GoToColorBoard" | "ColorBoard" => "palette",
        "ToggleVideoScopes" => "adjustments",
        "ToggleInspector" | "GoToInspector" => "layout-sidebar",
        "ToggleMediaEffectsBrowser" => "sparkles",
        "EnterFullscreen" => "maximize",
        "ExitFullscreen" => "x",
        "Temperature" => "temperature",
        "Tint" => "droplet-half",
        "Mix" => "contrast-2",
        "Contrast" => "contrast",
        _ => "",
    };
    if !by_name.is_empty() {
        return Some(by_name);
    }
    // the colour wheels: "MasterSaturation", "ShadowsColorWheelR"…
    if command.ends_with("Saturation") {
        Some("droplet")
    } else if command.ends_with("Brightness") {
        Some("sun")
    } else if command.contains("ColorWheel") {
        Some("color-filter")
    } else {
        None
    }
}

/// Final Cut commands whose symbol was a stand-in before CTnext drew its own (0.44.20):
/// the command and the symbol it had. A key with that command's name that still has that
/// symbol gets the new one (see `renew`); one chosen by hand is another symbol and stays.
const RENEWED: [(&str, &str); 12] = [
    ("SelectToolBlade", "cut"),
    ("BladeAtPlayhead", "cut"),
    ("BladeAll", "cut"),
    ("EnableOrDisableEdit", "eye-off"),
    ("AddKeyframe", "circle-plus"),
    ("ChangeKeyframe", "circle-dot"),
    ("AddTransition", "arrows-exchange"),
    ("AdjustClipHeight", "arrows-up-down"),
    ("AdjustWaveformSize", "adjustments-horizontal"),
    ("TrimStart", "arrow-bar-right"),
    ("TrimEnd", "arrow-bar-left"),
    ("TrimSelection", "crop"),
];

/// The new symbol for a key or dial named `label` (as an import names a Final Cut
/// command: "Trim Start") that still has the stand-in `icon` it got then. None
/// otherwise.
pub fn renew(label: &str, icon: &str) -> Option<String> {
    let command: String = label.split_whitespace().collect();
    let (_, old) = RENEWED.iter().find(|(c, _)| *c == command)?;
    (icon.strip_prefix("tabler:") == Some(*old)).then(|| final_cut(&command).map(|n| format!("tabler:{n}"))).flatten()
}

/// One of our symbols for a command of Capture One, as an original profile names it
/// ("Exposure", "ToggleRating3"). None where none fits.
pub fn capture_one(command: &str) -> Option<&'static str> {
    // (the reset of a dial is the dial)
    let c = command.strip_prefix("Reset").filter(|rest| !rest.is_empty()).unwrap_or(command);
    Some(match c {
        "Exposure" => "ct-exposure",
        "Brightness" | "White" | "Highlights" => "sun",
        "Black" | "Shadows" => "sun-low",
        "Contrast" => "contrast",
        "Clarity" | "Structure" | "Sharpening" => "focus-2",
        "Saturation" => "droplet",
        "Temperature" => "temperature",
        "Tint" => "droplet-half",
        "PickWhiteBalance" | "CursorToolsLevelPicker" => "color-picker",
        "NoiseReduction" => "grain",
        "ToggleBlackAndWhite" => "square-half",
        "ShowMask" | "DeleteMask" | "CursorToolsMagicBrushLayer" => "ct-mask",
        "GradientMask" | "CursorToolsRadialGradientMask" => "ct-gradient-mask",
        "DrawMask"
        | "CursorToolBrushSizeAdjustment"
        | "CursorToolBrushHardnessAdjustment"
        | "CursorToolBrushFlowAdjustment"
        | "CursorToolBrushOpacityAdjustment" => "brush",
        "LayerOpacityAdjustment" | "LayerNavigationAdjustment" | "ToggleLayerVisibility" => "stack-2",
        "ClearRating" => "ct-rating-off",
        "ClearColorTag" => "tag",
        "CursorToolsCrop" => "crop",
        "CursorToolsPan" => "arrows-move",
        "KeyStone" | "CursorToolsKeyStoneCycle" => "perspective",
        "RemoveSpotTool" => "bandage",
        "ShowExposureWarning" => "flag",
        "ShowHidePanels" => "layout-sidebar",
        "FullScreen" => "maximize",
        "CopyAdjustments" => "copy",
        "ApplyAdjustments" => "clipboard",
        "CloneVariant" => "copy-plus",
        "ExportOriginal" | "ExportVariant" => "file-export",
        "Undo" => "arrow-back-up",
        "Redo" => "arrow-forward-up",
        "SelectAll" => "select-all",
        "SelectNext" => "arrow-right",
        "SelectPrev" => "arrow-left",
        "SelectUp" => "arrow-up",
        "SelectDown" => "arrow-down",
        _ if c.starts_with("Levels") => "ct-levels",
        _ if c.starts_with("Rate") || c.starts_with("ToggleRating") => "star",
        _ if c.starts_with("ColorTag") => "tag",
        _ if c.starts_with("BlackAndWhite") => "square-half",
        _ if c.starts_with("ColorBalance") => "color-filter",
        _ if c.starts_with("CursorToolKeystone") => "perspective",
        _ => return None,
    })
}

pub fn lightroom(id: &str) -> Option<&'static str> {
    let mut c = id.strip_prefix("Reset").unwrap_or(id);
    c = c.strip_prefix("Localized").unwrap_or(c);
    for p in ["QuickDevelopAdjustImage___", "QuickDevelopAdjustWhiteBalance___"] {
        c = c.strip_prefix(p).unwrap_or(c);
    }
    if let Some(rest) = c.strip_prefix("SetCropAspectRatio___") {
        let _ = rest;
        c = "SetCropAspectRatio";
    }
    // "HueAdjustmentRed" → "HueAdjustment", "RatingStar3" → "RatingStar"
    let base = |c: &str| -> String {
        let mut s = c.trim_end_matches(|ch: char| ch.is_ascii_digit()).to_string();
        for colour in ["Red", "Orange", "Yellow", "Green", "Aqua", "Blue", "Purple", "Magenta"] {
            if let Some(b) = s.strip_suffix(colour)
                && !b.is_empty()
                && !b.ends_with("Defringe")
            {
                s = b.to_string();
                break;
            }
        }
        s
    };
    let found = |k: &str| -> Option<&'static str> {
        Some(match k {
            "ActivateDevelopTool___circularGradient" => "circle-dashed",
            "ActivateDevelopTool___crop" => "crop",
            "ActivateDevelopTool___dust" => "bandage",
            "ActivateDevelopTool___gradient" => "square-half",
            "ActivateDevelopTool___localized" => "brush",
            "ActivateGuidedUpright" => "ruler-2",
            "ActivateWhiteBalanceSelector" => "color-picker",
            "AutoSettings" => "wand",
            "AutoWhiteBalance" => "temperature",
            "Blacks" => "brightness-down",
            "ChangeCropAreaSize" => "arrows-maximize",
            "ChangeThumbnailSize" => "layout-grid",
            "Clarity" => "focus-2",
            "ColorFilter" => "filter",
            "Contrast" => "contrast",
            "CopyDevelopSettings" => "copy",
            "CreateBrushMask" => "brush",
            "CreateLinearGradientMask" => "square-half",
            "CreateRadialGradientMask" => "circle-dashed",
            "CreateVirtualCopies" => "copy-plus",
            "Crop" => "crop",
            "CropApplyCrop" => "check",
            "CropAreaSize" => "arrows-maximize",
            "CropCropToPreviousRatio" => "aspect-ratio",
            "CycleCropGridOverlay" => "grid-3x3",
            "CycleCropGridOverlayOrientation" => "rotate-rectangle",
            "CycleInfoDisplay" => "info-circle",
            "CyclePerspectiveUpright" => "perspective",
            "DefringeGreenAmount" => "color-filter",
            "DefringeGreenHueHi" => "color-filter",
            "DefringeGreenHueLo" => "color-filter",
            "DefringePurpleAmount" => "color-filter",
            "DefringePurpleHueHi" => "color-filter",
            "DefringePurpleHueLo" => "color-filter",
            "Dehaze" => "mist",
            "DeleteActiveMask" => "trash",
            "DeleteActiveMaskTool" => "trash",
            "DeleteRejectedPhotos" => "trash-x",
            "DeselectOtherPhotos" => "deselect",
            "EditInOtherApplication" => "external-link",
            "EditInPhotoshop" => "external-link",
            "ExportWithPrevious" => "file-export",
            "Exposure" => "sun",
            "FlagFilter___flagged" => "flag",
            "FlagFilter___rejected" => "flag-off",
            "FlagFilter___unflagged" => "flag-question",
            "FullScreen" => "maximize",
            "GrayMixer" => "contrast-2",
            "Highlights" => "sun-high",
            "HueAdjustment" => "color-swatch",
            "ImportPhotos" => "file-import",
            "InvertMask" => "arrows-exchange",
            "LibraryGridView" => "layout-grid",
            "LibraryLoupeView" => "photo",
            "LuminanceAdjustment" => "sun",
            "MergeToHdr" => "hdr",
            "MergeToPanorama" => "panorama-horizontal",
            "MoveToNextPhoto" => "arrow-right",
            "MoveToPreviousPhoto" => "arrow-left",
            "OpenExportDialog" => "file-export",
            "PasteDevelopSettings" => "clipboard",
            "PasteFromPrevious" => "clipboard-copy",
            "RatingColor" => "tag",
            "RatingFilter" => "star-half",
            "RatingStar" => "star",
            "Red-EyeApplyEyeAreaValues" => "eye-check",
            "Red-EyeRemoveActiveEyeArea" => "eye-x",
            "Red-EyeShowHideEyeAreas" => "eye",
            "Redo" => "arrow-forward-up",
            "RotateCropAreaSome" => "rotate",
            "RotateLeft" => "rotate",
            "RotateRight" => "rotate-clockwise",
            "Saturation" => "droplet-half",
            "SaturationAdjustment" => "droplet-half",
            "SelectAll" => "select-all",
            "SelectLeft" => "arrow-bar-left",
            "SelectRight" => "arrow-bar-right",
            "SelectSky" => "cloud",
            "SelectSubject" => "user",
            "SetCropAspectRatio" => "aspect-ratio",
            "Shadows" => "sun-low",
            "ShowInExplorer" => "folder",
            "SpotRemovalApplySpotValues" => "check",
            "SpotRemovalFeatherSize" => "feather",
            "SpotRemovalRemoveActiveSpot" => "trash",
            "SpotRemovalSelectNewAutoSource" => "refresh",
            "SpotRemovalShowHideSpotOverlays" => "eye-off",
            "SpotRemovalSize" => "circle-plus",
            "SpotRemovalVisualizeSpots" => "eye",
            "Temperature" => "temperature",
            "Texture" => "grain",
            "Tint" => "palette",
            "ToggleAspectRatioLock" => "lock",
            "ToggleBeforeOnly" => "columns-2",
            "ToggleColorMode" => "contrast-2",
            "ToggleCropAspectRatio" => "aspect-ratio",
            "ToggleLensProfileCorrections" => "camera",
            "TogglePanels" => "layout-sidebar",
            "TogglePerspectiveUpright" => "perspective",
            "TogglePickFlag" => "flag",
            "ToggleQuickCollection" => "circle-plus",
            "ToggleRejectFlag" => "flag-off",
            "ToggleShowQuickCollection" => "stack-2",
            "ToggleZoomView" => "zoom-in",
            "Undo" => "arrow-back-up",
            "Vibrance" => "droplet-plus",
            "Whites" => "brightness-up",
            "Zoom" => "zoom-in",
            _ => return None,
        })
    };
    found(c).or_else(|| found(&base(c)))
}

/// Icon for an Apple SF Symbol name used by earlier versions.
pub fn from_sf(name: &str) -> Option<&'static str> {
    Some(match name {
        "arrow.clockwise" => "refresh",
        "arrow.down" => "arrow-down",
        "arrow.left" => "arrow-left",
        "arrow.left.arrow.right" => "arrows-left-right",
        "arrow.right" => "arrow-right",
        "arrow.up" => "arrow-up",
        "arrow.up.and.down.and.arrow.left.and.right" => "arrows-move",
        "arrow.up.arrow.down" => "arrows-up-down",
        "arrow.uturn.backward" => "arrow-back-up",
        "arrow.uturn.forward" => "arrow-forward-up",
        "backward.end.fill" => "player-skip-back",
        "backward.fill" => "player-track-prev",
        "bell.fill" => "bell",
        "bolt.fill" => "bolt",
        "bookmark.fill" => "bookmark",
        "calendar" => "calendar",
        "camera.fill" => "camera",
        "checkmark" => "check",
        "chevron.left.forwardslash.chevron.right" => "code",
        "circle" => "circle",
        "circle.dotted" => "circle-dotted",
        "circle.fill" => "circle-dot",
        "circle.lefthalf.filled" => "contrast",
        "clock.fill" => "clock",
        "cloud.fog" => "mist",
        "command" => "command",
        "crop" => "crop",
        "cup.and.saucer.fill" => "coffee",
        "delete.left.fill" => "backspace",
        "dial.medium.fill" => "adjustments",
        "display" => "device-desktop",
        "doc.fill" => "file",
        "doc.on.clipboard" => "clipboard",
        "doc.on.doc" => "copy",
        "drop" => "droplet-half",
        "drop.fill" => "droplet",
        "envelope.fill" => "mail",
        "eyedropper" => "color-picker",
        "film.fill" => "movie",
        "flag.fill" => "flag",
        "flag.slash" => "flag-off",
        "folder.fill" => "folder",
        "forward.end.fill" => "player-skip-forward",
        "forward.fill" => "player-track-next",
        "gamecontroller.fill" => "device-gamepad",
        "gearshape.fill" => "settings",
        "globe" => "world",
        "headphones" => "headphones",
        "heart.fill" => "heart",
        "hifispeaker.fill" => "device-speaker",
        "house.fill" => "home",
        "keyboard" => "keyboard",
        "lightbulb.fill" => "bulb",
        "link" => "link",
        "lock.fill" => "lock",
        "macwindow" => "app-window",
        "magnifyingglass" => "search",
        "message.fill" => "message",
        "mic.fill" => "microphone",
        "mic.slash.fill" => "microphone-off",
        "minus" => "minus",
        "minus.magnifyingglass" => "zoom-out",
        "moon.fill" => "moon",
        "music.note" => "music",
        "option" => "alt",
        "paintbrush.fill" => "brush",
        "paintpalette" => "palette",
        "paperplane.fill" => "send",
        "pause.fill" => "player-pause",
        "pencil" => "pencil",
        "person.fill" => "user",
        "phone.fill" => "phone",
        "photo" => "photo",
        "play.fill" => "player-play",
        "playpause.fill" => "player-play",
        "plus" => "plus",
        "plus.magnifyingglass" => "zoom-in",
        "power" => "power",
        "rectangle.on.rectangle" => "copy",
        "rectangle.stack" => "stack-2",
        "return" => "corner-down-left",
        "safari.fill" => "compass",
        "scissors" => "cut",
        "shift.fill" => "arrow-big-up",
        "slider.horizontal.3" => "adjustments-horizontal",
        "sparkles" => "sparkles",
        "speaker.slash.fill" => "volume-off",
        "speaker.wave.1.fill" => "volume-2",
        "speaker.wave.2.fill" => "volume",
        "square.and.arrow.down" => "device-floppy",
        "square.and.arrow.up" => "share",
        "square.grid.2x2" => "layout-grid",
        "star.fill" => "star",
        "stop.fill" => "player-stop",
        "sun.max" => "sun",
        "sun.max.fill" => "sun-high",
        "terminal.fill" => "terminal",
        "thermometer" => "temperature",
        "trash.fill" => "trash",
        "tv.fill" => "device-tv",
        "video.fill" => "video",
        "wand.and.stars" => "wand",
        "wifi" => "wifi",
        "xmark" => "x",
        _ => return None,
    })
}

/// What a key or knob shows when no fitting icon is known.
pub const FALLBACK: &str = "adjustments-horizontal";

/// An icon setting from an earlier version (Logitech's or Apple's picture) as a Tabler
/// icon: "original:lrc/Exposure" → "tabler:sun". Own pictures and app icons stay.
pub fn modernise(icon: &str) -> Option<String> {
    let name = if let Some(id) = icon.strip_prefix("original:lrc/") {
        lightroom(id).unwrap_or(FALLBACK)
    } else if let Some(n) = icon.strip_prefix("builtin:lrc/") {
        from_sf(n).unwrap_or(FALLBACK)
    } else {
        // symbols made by earlier versions: "sf-<name>.png" in CTnext's own icon folder
        // (a picture of your own with such a name, elsewhere, stays as it is)
        let path = std::path::Path::new(icon);
        if path.parent()? != crate::icons::icons_dir() {
            return None;
        }
        let file = path.file_name()?.to_str()?;
        from_sf(file.strip_prefix("sf-")?.strip_suffix(".png")?)?
    };
    Some(format!("tabler:{name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stand_in_symbol_of_a_final_cut_command_is_renewed_and_one_chosen_by_hand_stays() {
        assert_eq!(renew("Trim Start", "tabler:arrow-bar-right").as_deref(), Some("tabler:ct-trim-start"));
        assert_eq!(renew("Select Tool Blade", "tabler:cut").as_deref(), Some("tabler:ct-blade"));
        // chosen by hand, or another command with that stand-in: left alone
        assert_eq!(renew("Trim Start", "tabler:star"), None);
        assert_eq!(renew("Set Selection Start", "tabler:arrow-bar-right"), None);
        for (command, _) in RENEWED {
            assert!(final_cut(command).is_some_and(|n| svg(n).is_some()), "{command}");
        }
    }

    #[test]
    fn every_symbol_a_capture_one_command_gets_is_one_we_have() {
        // the commands of the original Capture One profile for the CT
        let commands = "ApplyAdjustments Black BlackAndWhiteBlueSensitivity Brightness Clarity ClearColorTag ClearRating CloneVariant \
            ColorBalanceMasterHue ColorTagBlue Contrast CopyAdjustments CursorToolBrushSizeAdjustment CursorToolKeystoneAmountAdjustment \
            CursorToolsCrop CursorToolsKeyStoneCycle CursorToolsLevelPicker CursorToolsMagicBrushLayer CursorToolsPan \
            CursorToolsRadialGradientMask DeleteMask DrawMask ExportOriginal ExportVariant Exposure FullScreen GradientMask Highlights \
            KeyStone LayerNavigationAdjustment LayerOpacityAdjustment LevelsLowLeft LevelsTopRight NoiseReduction PickWhiteBalance Rate3 \
            Redo RemoveSpotTool Saturation SelectAll SelectDown SelectNext SelectPrev SelectUp Shadows Sharpening ShowExposureWarning \
            ShowHidePanels ShowMask Structure Temperature Tint ToggleBlackAndWhite ToggleLayerVisibility ToggleRating4 Undo White ResetExposure";
        for c in commands.split_whitespace() {
            let n = capture_one(c).unwrap_or_else(|| panic!("{c} has no symbol"));
            assert!(svg(n).is_some(), "{c}: {n}");
        }
        assert_eq!(capture_one("ResetExposure"), capture_one("Exposure"));
        assert_eq!(capture_one("SomethingNew"), None);
    }

    #[test]
    fn the_commands_of_an_editing_app_get_a_symbol_we_have_by_their_telling_word() {
        // (names as an original Premiere profile gives them)
        for name in [
            "Select All",
            "Deselect All",
            "Clear In And Out",
            "Toggle Fullscreen Monitor",
            "Clip Fit To Frame",
            "Clip Audio Options Gain",
            "Monitor Monitor Toggle Safe Area",
            "Lumetri Effects On/Off",
            "Lock/Unlock Audio Tracks",
            "Toggle Target Video 1",
            "Toggle Target Audio 1",
            "File New Bin",
            "File New Sequence",
            "Color High Dynamic Range",
            "HSL Secondary",
            "Highlights Wheel",
            "Sequence Apply Default Audio Transition",
            "Back",
        ] {
            let n = by_name(name).unwrap_or_else(|| panic!("{name}"));
            assert!(svg(n).is_some(), "{name}: {n}");
        }
        assert_ne!(by_name("Select All"), by_name("Deselect All"));
        assert_ne!(by_name("Toggle Target Video 1"), by_name("Toggle Target Audio 1"));
        // the more telling word wins over the kind of track, and half a word is no word
        assert_ne!(by_name("Lock/Unlock Audio Tracks"), by_name("Toggle Target Audio 1"));
        for none in ["Mouse Wheel Up", "Background", "Penumbra", "Edit Basics"] {
            assert_eq!(by_name(none), None, "{none:?}");
        }
    }

    #[test]
    fn every_named_icon_is_there() {
        for (n, _) in PICKER {
            assert!(svg(n).is_some(), "{n}");
        }
        assert!(svg(FALLBACK).is_some());
        for id in [
            "ResetLocalizedExposure",
            "HueAdjustmentRed",
            "RatingStar3",
            "SetCropAspectRatio___16:9",
            "DefringePurpleAmount",
            "QuickDevelopAdjustImage___Clarity",
        ] {
            let n = lightroom(id).unwrap_or_else(|| panic!("{id}"));
            assert!(svg(n).is_some(), "{n}");
        }
        assert_eq!(lightroom("ResetLocalizedExposure"), Some("sun"));
        // every symbol named for a Final Cut command is one we have
        for command in [
            "CopyAttributes",
            "PasteAllAttributes",
            "Delete",
            "ReplaceWithGap",
            "UndoChanges",
            "RedoChanges",
            "BladeAll",
            "SelectAll",
            "ClearSelection",
            "EnableOrDisableEdit",
            "ToggleSelectedEffectsOff",
            "RemoveEffects",
            "AddMarker",
            "AddKeyframe",
            "ChangeKeyframe",
            "AddTransition",
            "Favorite",
            "Import",
            "ExportXML",
            "NewFolder",
            "NewLibrary",
            "InsertMedia",
            "DetachAudio",
            "MatchAudio",
            "ApplyAudioFades",
            "AdjustVolume",
            "AdjustTimelineZoom",
            "AdjustClipHeight",
            "AdjustWaveformSize",
            "Navigate1Frame",
            "JumpToNextFrame",
            "JumpToPreviousFrame",
            "JumpToStart",
            "JumpToEnd",
            "Stop",
            "PlayPause",
            "Up",
            "Down",
            "NudgeLeft",
            "NudgeRight",
            "TrimStart",
            "TrimEnd",
            "TrimSelection",
            "SelectTransformTool",
            "SelectDistortTool",
            "RetimeCustomSpeed",
            "AddColorWheelsEffect",
            "GoToColorBoard",
            "ToggleVideoScopes",
            "ToggleInspector",
            "ToggleMediaEffectsBrowser",
            "EnterFullscreen",
            "ExitFullscreen",
            "Temperature",
            "Tint",
            "Mix",
            "Contrast",
            "MasterSaturation",
            "ShadowsBrightness",
            "HighlightsColorWheelR",
        ] {
            let n = final_cut(command).unwrap_or_else(|| panic!("{command}"));
            assert!(svg(n).is_some(), "{command}: {n}");
        }
        // a symbol by a control's name: whole words only, and one we have
        for name in
            ["Play/Pause", "Stop", "Fast Forward", "Fast Reverse", "Zoom", "Volume", "Undo", "Go To Marker", "Go to Keyframe", "Jog", "Shuttle", "Scroll"]
        {
            let n = by_name(name).unwrap_or_else(|| panic!("{name}"));
            assert!(svg(n).is_some(), "{name}: {n}");
        }
        assert_ne!(by_name("Fast Forward"), by_name("Fast Reverse"));
        for none in ["", "Display", "Stopwatch settings", "Replay", "\u{1F600}", "Select Clip"] {
            assert_eq!(by_name(none), None, "{none:?}");
        }
        // the reset of a dial has the dial's symbol; what we do not know has none
        assert_eq!(final_cut("ResetTemperature"), final_cut("Temperature"));
        for none in ["", "Reset", "SomethingNew", "reset"] {
            assert_eq!(final_cut(none), None, "{none:?}");
        }
        assert_eq!(modernise("original:lrc/HueAdjustmentRed").as_deref(), Some("tabler:color-swatch"));
        assert_eq!(modernise("builtin:lrc/square.grid.2x2").as_deref(), Some("tabler:layout-grid"));
        let ours = crate::icons::icons_dir();
        assert_eq!(modernise(&ours.join("sf-doc.on.doc.png").to_string_lossy()).as_deref(), Some("tabler:copy"));
        assert_eq!(modernise(&ours.join("app-Safari-1.png").to_string_lossy()), None);
        // the same name in a folder of your own: left alone
        assert_eq!(modernise("/Users/x/Pictures/sf-doc.on.doc.png"), None);
    }
}
