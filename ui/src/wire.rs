//! What the page and Kai say to each other, over `kai://settings/api/…` (WP21b). These are the
//! frontend's copies of `src/settings`'s serde types (`Request`, `Response`, `Entry`, the
//! catalog's `Meta`) and of the scheme handler's `ToolInfo` and `Conversation`, with words for the
//! enums; Kai's side compiles this very file in its tests (`src/settings/window/tests.rs`) and
//! reads its real answers with it, so a change of shape on either side fails there.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One setting as the owner sees it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Entry {
    pub key: String,
    /// The effective value; `null` for an optional setting that is not set.
    pub value: Value,
    /// The file has the key; otherwise the value is the default.
    pub set: bool,
    /// What the page shows of it, from Kai's settings catalog: never the key as its label.
    pub meta: Meta,
}

/// A setting's words and control (`src/settings/catalog.rs`'s `Meta`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Meta {
    /// The section's id (`voice`) and heading (`Voice`).
    pub section: String,
    pub section_label: String,
    /// A heading inside the section ("Text overlay").
    #[serde(default)]
    pub group: Option<String>,
    pub label: String,
    pub help: String,
    /// "s", "ms", "MB", "px", "dBFS", after the control.
    #[serde(default)]
    pub unit: Option<String>,
    pub control: Control,
    /// Rare tuning, under the section's "Advanced" heading.
    pub advanced: bool,
    /// The catalog's order.
    pub order: u32,
    /// What the setting is when the file does not set it (`null` for an optional one).
    #[serde(default)]
    pub default: Value,
}

/// How a setting is edited.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Control {
    Switch,
    /// Fixed words with their names; `unset` names the state without a value ("Automatic").
    Choice {
        options: Vec<Opt>,
        #[serde(default)]
        unset: Option<String>,
    },
    Number {
        #[serde(default)]
        min: Option<i64>,
        #[serde(default)]
        max: Option<i64>,
    },
    /// One line; `unset` says what an empty field means.
    Text {
        #[serde(default)]
        unset: Option<String>,
    },
    /// Texts, one per line.
    List,
    /// Kai's own flows write it: shown, not edited.
    ReadOnly,
    /// Kai's own bookkeeping: not shown.
    Hidden,
    /// One of the things Kai lists (`GET /api/devices`); `unset` names none picked.
    Pick {
        from: Source,
        unset: String,
    },
    /// The name every Kai client shares, or this computer's own (the conversation).
    SharedName {
        shared: String,
        own: String,
    },
}

/// What a [`Control::Pick`] lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Microphones,
    Speakers,
    Screens,
}

/// A thing to pick: the identifier the configuration stores, and the name it is shown under.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Choice {
    pub name: String,
    pub label: String,
}

/// `GET /api/devices`: the microphones, speakers and screens Kai can list. A list Kai could not
/// read is empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Devices {
    pub microphones: Vec<Choice>,
    pub speakers: Vec<Choice>,
    pub screens: Vec<Choice>,
}

impl Devices {
    pub fn of(&self, from: Source) -> &[Choice] {
        match from {
            Source::Microphones => &self.microphones,
            Source::Speakers => &self.speakers,
            Source::Screens => &self.screens,
        }
    }
}

/// One word of a choice and its name.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Opt {
    pub word: String,
    pub name: String,
}

/// The sections that have pages of their own (the policy table, the providers): the Settings page
/// leaves them out.
pub const OWN_PAGE_SECTIONS: [&str; 2] = ["tools", "desktop"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    Now,
    Restart,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Response {
    Entries { entries: Vec<Entry> },
    Entry { entry: Entry },
    Changed { entry: Entry, effect: Effect },
    Unchanged { entry: Entry },
}

/// The operations the page asks for (`POST /api/apply`). `None` as a word removes the key.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    List {
        section: Option<String>,
    },
    Set {
        key: String,
        value: String,
    },
    Unset {
        key: String,
    },
    ToolState {
        tool: String,
        state: Option<String>,
    },
    ToolLevel {
        tool: String,
        level: Option<String>,
    },
    Provider {
        capability: String,
        provider: Option<String>,
    },
}

/// The refusal's body (HTTP 422).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Refused {
    pub refused: String,
}

/// One tool Kai could offer (`GET /api/tools`): the contract's facts, which no setting changes.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ToolInfo {
    pub name: String,
    /// The contract file the tool is in (`windows`, `read`, `config`, …).
    pub area: String,
    pub description: String,
    pub read_only: bool,
    /// What happens with no `policy.tools` entry, in a few words (`confirm`, `allow if trusted`:
    /// the trusted callers are let through, every other caller is asked about).
    pub default_state: String,
    /// The contract's level word (`own`, `owner`, `trusted`, `any`).
    pub default_level: String,
    /// Only listed while `policy.config_tools` is on (K30).
    pub config_tool: bool,
    /// Confirmed for every caller by default, the owner included (K24: `Ask::Always`); the page
    /// marks it as one to be careful with.
    #[serde(default)]
    pub asks_always: bool,
    /// Firefox's hands-and-eyes switch (`browser.hands_and_eyes`) makes its default "allow if
    /// trusted" while it is on.
    #[serde(default)]
    pub by_switch: bool,
}

/// `GET /api/notices`: lines the window shows above its pages.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Notices {
    pub lines: Vec<String>,
}

/// The window event Kai sends the page when the notices changed (`SettingsWindow::notices_changed`):
/// the page reads them again.
pub const NOTICES_EVENT: &str = "kai-notices";

/// The window event Kai sends the page when the Firefox extensions linked to it changed
/// (`SettingsWindow::browser_changed`): the page reads `GET /api/browser` again.
pub const BROWSER_EVENT: &str = "kai-browser";

/// The Firefox section's facts (`GET /api/browser`, and `POST /api/browser/install`, which opens
/// the link): whether this build has a link to Kai for Firefox's signed extension (never the link,
/// which may carry a token), why it is of no use when it is set but unreadable, how many Firefox
/// extensions are linked to Kai now, and after the click whether the link was handed to the desktop.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Browser {
    pub install: bool,
    pub problem: Option<String>,
    pub linked: usize,
    pub opened: Option<bool>,
}

/// The states and levels a tool may be given, and the capability providers, as the page offers
/// them (the words of `ToolState`, `LevelSetting` and `Choice`).
pub const STATES: [&str; 5] = ["allow", "allow_trusted", "confirm", "deny", "off"];
pub const LEVELS: [&str; 4] = ["own", "owner", "trusted", "any"];
pub const PROVIDERS: [&str; 3] = ["plasma", "fdo", "none"];

/// The name every page shows for a state, level or provider word: the catalog's (a test in Kai
/// compares them with the catalog's choices, so there is one set of names).
pub fn word_name(word: &str) -> &str {
    match word {
        "allow" => "Allow",
        "allow_trusted" => "Allow if trusted",
        "confirm" => "Confirm",
        "deny" => "Deny",
        "off" => "Off",
        "own" => "Kai's own key",
        "owner" => "You",
        "trusted" => "Trusted callers",
        "any" => "Any caller",
        "plasma" => "Plasma",
        "fdo" => "freedesktop",
        "none" => "None (off)",
        other => other,
    }
}

/// The Desktop page's capabilities, in the order Kai lists them (`kai_desktop::caps::Capability`):
/// each with the name the page gives it and the line under it, what Kai does through it, so an
/// owner who does not know the word sees what a provider choice touches. Kai's side checks that
/// they are its capabilities (`src/settings/window/tests.rs`).
pub const CAPABILITIES: [(&str, &str, &str); 11] = [
    (
        "windows",
        "Windows",
        "List, switch, move, tile and close windows.",
    ),
    (
        "capture",
        "Screenshots",
        "See a window or the whole screen.",
    ),
    (
        "accessibility",
        "Window contents",
        "Read a window's text and selection, press its buttons.",
    ),
    (
        "launch",
        "Starting",
        "Start applications, open files and links, run commands.",
    ),
    (
        "search",
        "File search",
        "Find files and recently used ones.",
    ),
    (
        "clipboard",
        "Clipboard",
        "Read and set the clipboard and its history.",
    ),
    (
        "media",
        "Media",
        "Play, pause and skip in the media player.",
    ),
    ("audio", "Volume", "Set the volume, mute."),
    (
        "session",
        "Session",
        "Lock the screen, suspend, brightness, night light.",
    ),
    (
        "notify",
        "Notifications",
        "Show notifications and questions, do not disturb.",
    ),
    ("input", "Typing", "Type text and press keys."),
];
/// The Tools page's groups, in Kai's order (`kai_desktop::contract::areas`): each with the name the
/// page gives it and the line under its heading. A group the list lacks (the live checks' own) is
/// shown by its word. Kai's side checks that every area is here (`src/settings/window/tests.rs`).
pub const TOOL_AREAS: [(&str, &str, &str); 13] = [
    (
        "conversation",
        "Conversation",
        "Keep listening without the talk key, and stop again.",
    ),
    (
        "overlay",
        "Overlays",
        "Show texts, images, emotes, the weather and app views over the desktop.",
    ),
    (
        "windows",
        "Windows",
        "See what is open, and switch, move, tile and close windows.",
    ),
    (
        "session",
        "System",
        "Media, volume, notifications and questions, clipboard, screen lock, brightness, suspend.",
    ),
    (
        "read",
        "Reading",
        "Screenshots, a window's text, the selection, files and the clipboard.",
    ),
    (
        "launch",
        "Starting",
        "Open files and links, start applications, run commands.",
    ),
    (
        "config",
        "Kai's configuration",
        "Read and change Kai's settings and these rules; only while offered above.",
    ),
    (
        "delegate",
        "Helpers",
        "Helper models that look at the screen or search the computer and answer in words.",
    ),
    (
        "input",
        "Typing and clicking",
        "Type text, press keys and press a window's buttons, as you would.",
    ),
    (
        "personality",
        "Personality",
        "Switch how the conversation talks.",
    ),
    (
        "routines",
        "Routines",
        "Write routines and switch them on or off.",
    ),
    (
        "jobs",
        "Jobs",
        "Work Kai does in the background: list it, cancel it, have its result spoken.",
    ),
    (
        "browser",
        "Firefox",
        "Tabs, reading a page, filling it in, reading aloud, and Firefox's own windows.",
    ),
];

/// The Tools page's rows: each tool with the name the page gives it and what it does, in plain
/// words. The tool's own word stays under the name, and the description the model reads is its
/// tooltip. A tool the list lacks is shown by its word and that description. Kai's side checks
/// that every tool is here (`src/settings/window/tests.rs`).
pub const TOOLS: [(&str, &str, &str); 119] = [
    // conversation
    (
        "conversation_start",
        "Start a conversation",
        "Keep listening without the talk key.",
    ),
    (
        "conversation_end",
        "End the conversation",
        "Stop listening; the talk key works as before.",
    ),
    // overlay
    (
        "overlay_text",
        "Show a text",
        "Show a text over the desktop.",
    ),
    (
        "overlay_html",
        "Show a page",
        "Show a small web page over the desktop, without network.",
    ),
    (
        "overlay_image",
        "Show an image",
        "Show an image from the web over the desktop.",
    ),
    (
        "overlay_emote",
        "Show an emote",
        "Show a smiley, heart, check mark or the like.",
    ),
    (
        "overlay_weather",
        "Show the weather",
        "Show the current weather and today's range.",
    ),
    (
        "overlay_app",
        "Show an app view",
        "Show the view of a tool server's app over the desktop.",
    ),
    (
        "overlay_hide",
        "Hide overlays",
        "Hide one overlay, or all of them.",
    ),
    (
        "overlay_list",
        "List overlays",
        "Tell which overlays are shown now.",
    ),
    // windows
    (
        "desktop_context",
        "Look at the desktop",
        "Active window, screens, lock, do not disturb, media, battery.",
    ),
    ("window_list", "List windows", "List the open windows."),
    (
        "window_activate",
        "Switch to a window",
        "Bring a window to the front.",
    ),
    (
        "window_close",
        "Close a window",
        "As its close button does; the app may ask to save.",
    ),
    ("window_minimize", "Minimize a window", "Minimize a window."),
    (
        "window_maximize",
        "Maximize a window",
        "Maximize a window, or restore it.",
    ),
    (
        "window_fullscreen",
        "Fullscreen",
        "Put a window into fullscreen, or take it out.",
    ),
    (
        "window_to_desktop",
        "To another desktop",
        "Move a window to another virtual desktop.",
    ),
    (
        "window_to_output",
        "To another screen",
        "Move a window to another monitor.",
    ),
    (
        "window_tile",
        "Tile a window",
        "Snap a window to a side or corner, or release it.",
    ),
    // session
    (
        "media_play_pause",
        "Play or pause",
        "Play the media player, or pause it.",
    ),
    ("media_next", "Next track", "Skip to the next track."),
    (
        "media_previous",
        "Previous track",
        "Go back to the previous track.",
    ),
    (
        "volume_set",
        "Set the volume",
        "Set the volume, 0 to 100 percent.",
    ),
    ("mute", "Mute", "Mute the sound, or unmute it."),
    (
        "notify",
        "Show a notification",
        "Show you a desktop notification.",
    ),
    (
        "ask",
        "Ask you",
        "Ask you a question with buttons and wait for the answer.",
    ),
    (
        "clipboard_set",
        "Fill the clipboard",
        "Put text on the clipboard, replacing what it holds.",
    ),
    ("lock_screen", "Lock the screen", "Lock the screen."),
    ("dnd", "Do not disturb", "Switch do not disturb on or off."),
    (
        "night_light",
        "Night light",
        "Resume or pause the night light.",
    ),
    (
        "brightness_set",
        "Set the brightness",
        "Set the screen brightness (never fully dark).",
    ),
    ("suspend", "Suspend", "Put the computer to sleep."),
    // read
    (
        "see_window",
        "Screenshot of a window",
        "See a window's content as an image.",
    ),
    (
        "see_screen",
        "Screenshot of the screen",
        "See a whole monitor as an image.",
    ),
    (
        "read_window",
        "Read a window",
        "Read a window's text and controls.",
    ),
    (
        "read_selection",
        "Read the selection",
        "Read the text selected in the active window.",
    ),
    ("find_files", "Find files", "Find files by name or content."),
    (
        "recent_files",
        "Recent files",
        "List the recently used files.",
    ),
    (
        "clipboard_get",
        "Read the clipboard",
        "Read the text on the clipboard.",
    ),
    (
        "clipboard_history",
        "Clipboard history",
        "List what was on the clipboard before.",
    ),
    // launch
    (
        "open",
        "Open",
        "Open a file, folder or link with its usual application.",
    ),
    (
        "app_launch",
        "Start an application",
        "Start an installed application.",
    ),
    (
        "run_command",
        "Run a command",
        "Run a program on this computer and read its output.",
    ),
    // config
    (
        "config_list",
        "List settings",
        "List Kai's settings and their values.",
    ),
    (
        "config_get",
        "Read a setting",
        "Read one of Kai's settings.",
    ),
    (
        "config_set",
        "Change a setting",
        "Change one of Kai's settings.",
    ),
    (
        "config_unset",
        "Reset a setting",
        "Remove a setting, so its default applies.",
    ),
    (
        "tool_state_set",
        "Change what happens",
        "Change a tool's \"When called\" on this page.",
    ),
    (
        "tool_level_set",
        "Change who may call",
        "Change a tool's \"Who may call\" on this page.",
    ),
    (
        "provider_set",
        "Change a desktop provider",
        "Change a row of the Desktop page.",
    ),
    // delegate
    (
        "look",
        "Look and describe",
        "A helper model looks at a window or the screen and answers.",
    ),
    (
        "find",
        "Search the computer",
        "A helper model searches files and windows for what you describe.",
    ),
    // input
    (
        "ui_press",
        "Press a button",
        "Press a button, link or menu item of a window.",
    ),
    (
        "type_text",
        "Type text",
        "Type text where the keyboard focus is.",
    ),
    (
        "key_press",
        "Press keys",
        "Press keys or shortcuts such as ctrl+a.",
    ),
    // personality
    (
        "personality_set",
        "Switch the personality",
        "Switch the conversation to another profile.",
    ),
    // routines
    (
        "routine_create",
        "Write a routine",
        "Write a new routine as a draft; it stays off until you switch it on.",
    ),
    (
        "routine_enable",
        "Switch a routine",
        "Switch a routine on or off; on is always shown to you first.",
    ),
    // jobs
    (
        "jobs",
        "List jobs",
        "List the running and the finished jobs.",
    ),
    ("job_cancel", "Cancel a job", "Cancel a running job."),
    (
        "job_announce",
        "Speak a job's result",
        "Choose whether a job's result is spoken or only notified.",
    ),
    // browser
    (
        "browser_context",
        "Where you are in Firefox",
        "Your tab, what has the focus, the selection, how far down the page you are, and what was just announced.",
    ),
    (
        "tab_list",
        "List the tabs",
        "Every open tab with its title and address.",
    ),
    (
        "tab_open",
        "Open a tab",
        "Opens an address in a new tab, or searches for text that is no address.",
    ),
    (
        "tab_go",
        "Go to an address",
        "Loads an address in a tab, or searches there.",
    ),
    (
        "tab_switch",
        "Switch to a tab",
        "Brings a tab to the front.",
    ),
    (
        "tab_close",
        "Close a tab",
        "Closes a tab; what a form held can be lost.",
    ),
    ("tab_back", "Go back", "Back to the tab's previous page."),
    (
        "tab_forward",
        "Go forward",
        "Forward to the tab's next page.",
    ),
    (
        "tab_reload",
        "Reload the page",
        "Loads the tab's page again.",
    ),
    (
        "tab_mute",
        "Mute a tab",
        "Mutes a tab's sound, or unmutes it.",
    ),
    (
        "page_outline",
        "Outline of the page",
        "The page's headings and its main parts, in order.",
    ),
    (
        "page_controls",
        "Controls in view",
        "The links, buttons and fields you can see, with their names and values.",
    ),
    ("page_links", "All links", "Every link of the page."),
    (
        "page_fields",
        "All form fields",
        "Every form field of the page.",
    ),
    (
        "page_text",
        "Read the page",
        "The page's article, or a PDF's text page by page.",
    ),
    (
        "page_text_all",
        "Read everything",
        "All of the page's text in reading order.",
    ),
    (
        "page_text_visible",
        "Read what is in view",
        "The text you can see, in reading order.",
    ),
    (
        "element_text",
        "Read one element",
        "One element's text; for a heading, its whole section.",
    ),
    (
        "table_read",
        "Read a table",
        "A table as lines, each cell with its row and column headers.",
    ),
    (
        "page_selection",
        "Read the selection",
        "The text selected in the page; never a password field's.",
    ),
    (
        "page_find",
        "Find in the page",
        "Finds text and says where it is; Firefox highlights it.",
    ),
    (
        "page_see",
        "See the page",
        "A screenshot of the part of the page you can see.",
    ),
    (
        "element_see",
        "See one element",
        "A screenshot of one image, chart or control.",
    ),
    (
        "element_press",
        "Press something",
        "Presses a link, button or other control.",
    ),
    (
        "element_fill",
        "Fill in a field",
        "Replaces a field's text.",
    ),
    (
        "element_choose",
        "Choose an option",
        "Picks an option of a list or radio group by its label.",
    ),
    (
        "element_check",
        "Tick a box",
        "Ticks a checkbox or switch, or unticks it.",
    ),
    (
        "element_file",
        "Attach a file",
        "Hands a file of this computer to a file field, without a file picker.",
    ),
    (
        "element_focus",
        "Focus something",
        "Moves the keyboard focus to an element.",
    ),
    (
        "element_hover",
        "Point at something",
        "Moves the pointer over an element, for menus that open that way.",
    ),
    (
        "element_drag",
        "Drag something",
        "Drags an element onto another.",
    ),
    (
        "element_show",
        "Scroll it into view",
        "Brings an element into view.",
    ),
    (
        "element_scroll",
        "Scroll inside a part",
        "Scrolls inside a scrolling part of the page.",
    ),
    (
        "page_scroll",
        "Scroll the page",
        "Scrolls the page up or down.",
    ),
    (
        "page_key",
        "Send keys to the page",
        "Sends key presses to whatever has the focus in the page.",
    ),
    (
        "hints_show",
        "Number the controls",
        "Puts numbered labels over the controls in view.",
    ),
    (
        "hints_hide",
        "Remove the numbers",
        "Removes the numbered labels again.",
    ),
    (
        "element_point",
        "Point at it and ask",
        "Rings an element for a moment, to ask: this one?",
    ),
    (
        "page_zoom",
        "Zoom the page",
        "Sets the tab's zoom; Firefox zooms the whole site alike.",
    ),
    (
        "reader_view",
        "Reader view",
        "Turns Firefox's Reader view on or off.",
    ),
    (
        "bookmarks_find",
        "Find a bookmark",
        "Searches your bookmarks.",
    ),
    (
        "history_find",
        "Find in the history",
        "Searches the pages you visited.",
    ),
    (
        "downloads_list",
        "List the downloads",
        "Firefox's downloads with file, size and state.",
    ),
    (
        "page_source",
        "The page's source",
        "The HTML the server sent for the page, fetched again.",
    ),
    (
        "page_dom",
        "The live page as HTML",
        "The document as it is right now, frames included.",
    ),
    (
        "element_dom",
        "One element as HTML",
        "One element's live HTML.",
    ),
    (
        "page_css",
        "Add a style sheet",
        "Styles the page until it is left.",
    ),
    (
        "page_css_remove",
        "Remove the style sheet",
        "Removes a style sheet Kai added.",
    ),
    (
        "page_script",
        "Run a script beside the page",
        "Runs JavaScript on the page, without the page's own variables.",
    ),
    (
        "page_script_main",
        "Run a script in the page",
        "Runs JavaScript where the page's own scripts and variables live.",
    ),
    (
        "read_aloud",
        "Read aloud",
        "Reads the page aloud in Kai's voice.",
    ),
    (
        "read_aloud_from",
        "Read aloud from here",
        "Reads the page aloud from one element on.",
    ),
    ("read_pause", "Pause reading", "Pauses the reading aloud."),
    (
        "read_resume",
        "Go on reading",
        "Reads on from the paragraph it paused in.",
    ),
    (
        "read_skip",
        "Skip paragraphs",
        "Skips paragraphs and reads on from there.",
    ),
    (
        "firefox_ui",
        "Firefox's own windows",
        "What Firefox shows around the page: dialogs, prompts, bars and menus.",
    ),
    (
        "firefox_press",
        "Press in Firefox itself",
        "Presses a control of Firefox's own, such as a permission prompt's Allow.",
    ),
];

/// `ui.language`: the page is built again in the language it names (`crate::i18n`).
pub const LANGUAGE_KEY: &str = "ui.language";
/// Kai's conversation as the core knows it (`GET /api/conversation`, the Personality page's
/// header and the editor's thread and model).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Conversation {
    /// Kai holds a working pairing; otherwise `why` says what the owner can do.
    pub paired: bool,
    pub why: Option<String>,
    pub gateway: Option<String>,
    pub folder: Option<String>,
    pub thread_id: Option<i64>,
    /// The folder's model, which a thread of it talks with.
    pub model: Option<String>,
    /// The profile the tray's Personality radio checks; `None` while Kai knows no profile.
    pub profile: Option<String>,
}

/// The RemoteDesktop portal's stored permission (`GET /api/remote-control`, `POST
/// /api/remote-control/forget`; the Desktop page, WP16c): whether Kai holds a restore token now,
/// and after a forget whether it held one.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RemoteControl {
    pub stored: bool,
    pub forgot: Option<bool>,
}
