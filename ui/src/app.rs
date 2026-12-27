//! The page: a rail (General, Tools, Desktop, Personality) and one page at a time, General first.
//! General is `crate::settings_page`: every setting in the words of Kai's settings catalog, each
//! help line behind its ⓘ. Every control sends one operation (`api::apply`) the moment it changes
//! and shows Kai's answer beside it: saved, waiting for a restart, or the loader's refusal in
//! words. Personality is lmgw's profile editor (`crate::personality`); leaving it with unsaved
//! edits asks first. The page reads in `ui.language` (`crate::i18n`).

use leptos::prelude::*;
use leptos::task::spawn_local;
use lmgw_ui_kit::widgets::{Ico, Icon, Modal, ModalFooter, Section};

use crate::api;
use crate::i18n::{self, t, tf};
use crate::model;
use crate::personality::PersonalityPage;
use crate::settings_page::SettingsPage;
use crate::wire::{self, Effect as Applies, Entry, Request, Response, ToolInfo};

/// What the page holds, shared by every component.
#[derive(Clone, Copy)]
pub(crate) struct Ctx {
    pub(crate) entries: RwSignal<Vec<Entry>>,
    tools: RwSignal<Vec<ToolInfo>>,
    /// The settings changed since the page opened that apply only when Kai restarts.
    waiting: RwSignal<Vec<model::Waiting>>,
    /// The microphones, speakers and screens Kai lists, read once for the pickers.
    pub(crate) devices: RwSignal<Option<wire::Devices>>,
    /// The explanation open now ([`InfoButton`]'s number): one at a time, closed by a click
    /// elsewhere or Esc.
    info: RwSignal<Option<u32>>,
    /// What the owner unfolded (a section, its Advanced part, a tool group), by a name that says
    /// where: kept above the page, so building it again in another language (`ui.language`) or
    /// coming back to it leaves open what was open. Only the owner's click folds a section.
    opened: StoredValue<std::collections::HashSet<String>>,
}

/// An open state that [`Ctx::opened`] remembers under `id`: `default` the first time, what the
/// owner left it at since.
pub(crate) fn remembered(ctx: Ctx, id: String, default: bool) -> RwSignal<bool> {
    let open = RwSignal::new(
        ctx.opened
            .with_value(|o| o.contains(&id) || default && !o.contains(&format!("-{id}"))),
    );
    Effect::new(move |_| {
        let now = open.get();
        ctx.opened.update_value(|o| {
            o.remove(&id);
            o.remove(&format!("-{id}"));
            // A default-open section the owner folded is remembered folded.
            o.insert(if now { id.clone() } else { format!("-{id}") });
        });
    });
    open
}

/// The next [`InfoButton`]'s number.
static NEXT_INFO: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// What a control says about its last operation.
#[derive(Clone, PartialEq)]
pub(crate) enum Note {
    Ok(String),
    Err(String),
}

pub(crate) type NoteSignal = RwSignal<Option<Note>>;

/// How long a "Saved" stays beside its control.
const SAVED_FOR: std::time::Duration = std::time::Duration::from_millis(2500);

/// Sends `request` and folds Kai's answer into the page.
pub(crate) fn run(ctx: Ctx, request: Request, note: NoteSignal) {
    run_saying(ctx, request, note, None);
}

/// [`run`], with `said` as the line for a change that took hold at once (instead of "Saved"); it
/// stays until the next change.
pub(crate) fn run_saying(ctx: Ctx, request: Request, note: NoteSignal, said: Option<String>) {
    note.set(None);
    spawn_local(async move {
        match api::apply(&request).await {
            Ok(Response::Changed { entry, effect }) => {
                let before = ctx.entries.with_untracked(|e| {
                    e.iter()
                        .find(|x| x.key == entry.key)
                        .map(|x| x.value.clone())
                        .unwrap_or_default()
                });
                fold(ctx, &entry);
                if effect == Applies::Restart {
                    ctx.waiting
                        .update(|w| *w = model::waiting_after(std::mem::take(w), &entry, &before));
                }
                match (effect, said) {
                    (Applies::Now, Some(text)) => note.set(Some(Note::Ok(text))),
                    _ => {
                        let text = Note::Ok(model::effect_note(effect).to_owned());
                        note.set(Some(text.clone()));
                        if effect == Applies::Now {
                            set_timeout(
                                move || {
                                    if note.get_untracked().as_ref() == Some(&text) {
                                        note.set(None);
                                    }
                                },
                                SAVED_FOR,
                            );
                        }
                    }
                }
            }
            Ok(Response::Unchanged { entry }) | Ok(Response::Entry { entry }) => fold(ctx, &entry),
            Ok(Response::Entries { .. }) => {}
            Err(why) => note.set(Some(Note::Err(why))),
        }
    });
}

fn fold(ctx: Ctx, entry: &Entry) {
    ctx.entries
        .update(|e| *e = model::replaced(std::mem::take(e), entry));
}

#[component]
pub(crate) fn NoteView(#[prop(into)] note: Signal<Option<Note>>) -> impl IntoView {
    move || {
        note.get().map(|n| match n {
            Note::Ok(t) => view! { <span class="note ok">{t}</span> }.into_any(),
            Note::Err(t) => view! { <span class="note err" role="alert">{t}</span> }.into_any(),
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    /// The basic settings and, folded, every other: where a first look starts.
    General,
    Tools,
    Desktop,
    Personality,
}

#[component]
pub fn App() -> impl IntoView {
    let ctx = Ctx {
        entries: RwSignal::new(Vec::new()),
        tools: RwSignal::new(Vec::new()),
        waiting: RwSignal::new(Vec::new()),
        devices: RwSignal::new(None),
        info: RwSignal::new(None),
        opened: StoredValue::new(std::collections::HashSet::new()),
    };
    provide_context(ctx);
    // An open explanation closes on a click outside any ⓘ and its window, and on Esc; the page
    // lives as long as the window, so the two listeners do too.
    let _ = window_event_listener(leptos::ev::click, move |ev| {
        if ctx.info.get_untracked().is_none() {
            return;
        }
        let inside = ev
            .target()
            .and_then(|t| wasm_bindgen::JsCast::dyn_into::<web_sys::Element>(t).ok())
            .and_then(|e| e.closest(".info-wrap").ok().flatten())
            .is_some();
        if !inside {
            ctx.info.set(None);
        }
    });
    let _ = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" && ctx.info.get_untracked().is_some() {
            ctx.info.set(None);
        }
    });
    spawn_local(async move {
        // The pickers' lists; without them a picker offers only its unset choice and the current
        // value.
        if let Ok(d) = api::devices().await {
            ctx.devices.set(Some(d));
        }
    });
    // Lines Kai wants shown above every page (Firefox and lmgw's admin tools, kai-firefox §8.3),
    // read at the start and again whenever Kai says they changed (its `kai-notices` event: a
    // Firefox linked or gone, lmgw's admin level moved, the pairing ended).
    let notices = RwSignal::new(Vec::<String>::new());
    let read_notices = move || {
        spawn_local(async move {
            if let Ok(n) = api::notices().await {
                notices.set(n.lines);
            }
        })
    };
    let changed = window_event_listener_untyped(wire::NOTICES_EVENT, move |_| read_notices());
    on_cleanup(move || changed.remove());
    read_notices();
    // The window opens on General: for a newcomer the language, the microphone and talking are
    // the natural start, not the 62 tools (the owner's wish of 2026-10-19).
    let page = RwSignal::new(Page::General);
    let loaded = RwSignal::new(false);
    let load_error = RwSignal::new(None::<String>);
    spawn_local(async move {
        let tools = api::tools().await;
        let entries = api::apply(&Request::List { section: None }).await;
        match (tools, entries) {
            (Ok(t), Ok(Response::Entries { entries })) => {
                ctx.tools.set(t);
                ctx.entries.set(entries);
                loaded.set(true);
            }
            (Err(e), _) | (_, Err(e)) => load_error.set(Some(e)),
            _ => load_error.set(Some(
                t("Kai's answer to the list was not a list").to_owned(),
            )),
        }
    });
    // The profile editor's unsaved edits: the rail asks before it leaves the page.
    let dirty = RwSignal::new(false);
    let held = RwSignal::new(None::<Page>);
    let asking = RwSignal::new(false);
    let go = move |p: Page| {
        if page.get_untracked() == Page::Personality
            && p != Page::Personality
            && dirty.get_untracked()
        {
            held.set(Some(p));
            asking.set(true);
        } else {
            page.set(p);
        }
    };
    let discard_and_go = move |_| {
        if let Some(p) = held.get_untracked() {
            dirty.set(false);
            page.set(p);
        }
        asking.set(false);
    };
    // A page in the rail, with its symbol before its name, as lmgw's navigation reads.
    let nav = move |p: Page, label: &'static str, ico: Ico| {
        view! {
            <button class="rail-item" class:active=move || page.get() == p
                on:click=move |_| go(p)>
                <Icon ico=ico/>
                <span>{t(label)}</span>
            </button>
        }
    };
    // The page is built again when `ui.language` changes: each text is read once, as it is shown
    // (`crate::i18n`). The page shown, the entries and the editor's state are held above it.
    let language = Memo::new(move |_| ctx.entries.with(|e| model::language(e)));
    move || {
        i18n::set(&language.get());
        // The window's title follows the page's (`settings::window` reads it from the view).
        document().set_title(t("Kai Settings"));
        view! {
        <div class="app density-dense">
            <nav class="rail" aria-label="Sections">
                <div class="rail-head">"Kai"</div>
                {nav(Page::General, "General", Ico::Sliders)}
                {nav(Page::Tools, "Tools", Ico::Wrench)}
                {nav(Page::Desktop, "Desktop", Ico::Panel)}
                {nav(Page::Personality, "Personality", Ico::Palette)}
            </nav>
            <main class="content">
                <WindowBar/>
                {move || load_error.get().map(|e| view! {
                    <div class="banner err" role="alert">
                        {t("Kai's settings could not be read: ")} {e}
                    </div>
                })}
                {move || notices.get().into_iter().map(|line| view! {
                    <div class="banner warn" role="status">{line}</div>
                }).collect::<Vec<_>>()}
                <Show when=move || loaded.get()>
                    // lmgw's reading column (kit.css `.detail-flow`): one column of 660px, two in
                    // a wide window. The editor of Personality keeps one, it lays itself out.
                    <div class="page-body detail-scroll">
                        <div class="detail-flow"
                            class:one-col=move || page.get() == Page::Personality>
                            {move || match page.get() {
                                Page::Tools => view! { <ToolsPage/> }.into_any(),
                                Page::Desktop => view! { <DesktopPage/> }.into_any(),
                                Page::General => view! { <SettingsPage/> }.into_any(),
                                Page::Personality => {
                                    view! { <PersonalityPage dirty=dirty/> }.into_any()
                                }
                            }}
                        </div>
                    </div>
                    <RestartFooter/>
                </Show>
            </main>
            <Modal open=asking title=t("Unsaved changes")>
                <p class="dirty-q">{t("The profile has unsaved changes. Leaving the page discards them.")}</p>
                <ModalFooter>
                    <span class="foot-danger">
                        <button type="button" class="btn danger" on:click=discard_and_go>
                            {t("Discard and leave")}
                        </button>
                    </span>
                    <button type="button" class="btn primary" on:click=move |_| asking.set(false)>
                        {t("Stay")}
                    </button>
                </ModalFooter>
            </Modal>
        </div>
        }
    }
}

/// The footer: which settings still wait for a restart, and the button that restarts Kai.
#[component]
fn RestartFooter() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let why = RwSignal::new(None::<String>);
    let restarting = RwSignal::new(false);
    let restart = move |_| {
        restarting.set(true);
        why.set(None);
        spawn_local(async move {
            if let Err(e) = api::restart().await {
                restarting.set(false);
                why.set(Some(e));
            }
        });
    };
    view! {
        <Show when=move || !ctx.waiting.with(|w| w.is_empty())>
            <div class="page-foot">
                <span class="foot-text">
                    {move || ctx.waiting.with(|w| model::waiting_line(w))}
                </span>
                {move || why.get().map(|e| view! { <span class="note err" role="alert">{e}</span> })}
                <button type="button" class="btn sm" prop:disabled=move || restarting.get()
                    on:click=restart>
                    {move || if restarting.get() { t("Restarting…") } else { t("Restart Kai now") }}
                </button>
            </div>
        </Show>
    }
}

#[component]
pub(crate) fn PageHead(
    title: &'static str,
    sub: &'static str,
    /// The page's symbol in the hero's tile; the rail shows the same one.
    #[prop(optional)]
    ico: Option<Ico>,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    // lmgw's page head (kit.css `.detail-hero`): the symbol in an accent tile, the name, the
    // sentence under it, and what the page offers below them.
    view! {
        <header class="detail-hero">
            <div class="glyph"><Icon ico=ico.unwrap_or(Ico::Sliders)/></div>
            <div class="hero-text">
                <h1>{title}</h1>
                <div class="sub">{sub}</div>
                {children.map(|c| view! { <div class="hero-actions">{c()}</div> })}
            </div>
        </header>
    }
}

/// A `<select>` over `words`, the first option being "no entry in the file".
#[component]
fn WordSelect(
    #[prop(into)] current: Signal<Option<String>>,
    words: &'static [&'static str],
    #[prop(into)] default_label: String,
    #[prop(into)] label: String,
    on_pick: Callback<Option<String>>,
) -> impl IntoView {
    view! {
        <select class="select" aria-label=label on:change=move |ev| {
            let v = event_target_value(&ev);
            on_pick.run((!v.is_empty()).then_some(v));
        }>
            <option value="" prop:selected=move || current.get().is_none()>{default_label}</option>
            {words.iter().map(|w| {
                let w = *w;
                view! {
                    <option value=w prop:selected=move || current.get().as_deref() == Some(w)>
                        {model::word_label(w)}
                    </option>
                }
            }).collect_view()}
        </select>
    }
}

// ---------------------------------------------------------------- Tools

#[component]
fn ToolsPage() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let filter = RwSignal::new(String::new());
    let groups = Memo::new(move |_| {
        let rows = ctx
            .entries
            .with(|e| ctx.tools.with(|t| model::tool_rows(t, e)));
        model::by_area(rows, &filter.get())
    });
    // Rows are keyed by the group and tool names, so a change of one row's setting does not build
    // the table again (the open select and the scroll stay).
    let areas = Memo::new(move |_| groups.get().into_iter().map(|(a, _)| a).collect::<Vec<_>>());
    let config_on = Memo::new(move |_| ctx.entries.with(|e| model::config_tools_on(e)));
    let config_note = RwSignal::new(None);
    view! {
        <PageHead title=t("Tools") ico=Ico::Wrench sub=t("What Kai may do on this computer, and who may ask it to. The defaults are safe; change a tool only when it asks too often or should not run at all.")>
            <input class="input search" type="search" placeholder=t("Filter tools")
                prop:value=move || filter.get()
                on:input=move |ev| filter.set(event_target_value(&ev))/>
        </PageHead>
        <ToolsLegend/>
        <div class="check-line">
        <label class="check-label">
            <input type="checkbox" prop:checked=move || config_on.get()
                on:change=move |ev| run(ctx, Request::Set {
                    key: "policy.config_tools".into(),
                    value: event_target_checked(&ev).to_string(),
                }, config_note)/>
            <span>{t("Offer Kai's configuration tools")}</span>
        </label>
            <InfoButton>
                <span class="info-line">{t("(policy.config_tools) The owner and Kai's own key may then read and change this configuration by tool call.")}</span>
                <span class="info-line">{t("Off by default: then nobody can change Kai's settings or these rules by asking, only you here or in the file.")}</span>
            </InfoButton>
            <NoteView note=config_note/>
        </div>
        <For each=move || areas.get() key=|a| a.clone() let:area>
            {
                let a = area.clone();
                let names = Memo::new(move |_| {
                    groups.get().into_iter().find(|(g, _)| *g == a).map(|(_, rows)| {
                        rows.into_iter().map(|r| r.info).collect::<Vec<_>>()
                    }).unwrap_or_default()
                });
                let count = Signal::derive(move || names.get().len().to_string());
                // Folded at first: twelve headings are an overview, sixty rows are not. A filter
                // holds what it found open.
                let filtering = Signal::derive(move || !filter.get().trim().is_empty());
                let (heading, line) = model::area_text(&area);
                let summary = Signal::derive(move || line.unwrap_or_default().to_owned());
                view! {
                    <Section title=heading count=count open=remembered(ctx, format!("tools:{area}"), false)
                        force_open=filtering summary=summary>
                        // One card per area, a row per tool (lmgw's boxed lists, kit.css `.boxed`).
                        <div class="boxed">
                            <For each=move || names.get() key=|i| i.name.clone() let:info>
                                <ToolRowView info=info/>
                            </For>
                        </div>
                    </Section>
                }
            }
        </For>
        <Show when=move || areas.get().is_empty()>
            <p class="empty">{t("No tool matches.")}</p>
        </Show>
    }
}

/// What the two choices of a tool and its marks mean, over the Tools page's groups: the words as
/// the selects show them.
#[component]
fn ToolsLegend() -> impl IntoView {
    let item = |word: &str, text: &'static str| {
        view! { <li><b>{model::word_label(word)}</b>{t(text)}</li> }
    };
    view! {
        <details class="legend-box">
            <summary><span class="info-btn" aria-hidden="true">"i"</span>{t("What do the choices mean?")}</summary>
        <div class="tools-legend">
            <div>
                <h3>{t("Who may call")}</h3>
                <ul>
                    {item("own", ": only Kai's own voice conversation.")}
                    {item("owner", ": you (in lmgw's chat or dashboard) and Kai itself.")}
                    {item("trusted", ": those, and the callers in policy.trusted_callers.")}
                    {item("any", ": every device, key or agent lmgw lets reach Kai.")}
                </ul>
            </div>
            <div>
                <h3>{t("When called")}</h3>
                <ul>
                    {item("allow", ": runs without asking.")}
                    {item("allow_trusted", ": runs for you, Kai and trusted callers; anyone else is asked about.")}
                    {item("confirm", ": Kai asks you every time, in a dialog.")}
                    {item("deny", ": refused.")}
                    {item("off", ": not offered; the model does not see the tool.")}
                </ul>
            </div>
            <p class="hint">
                {t("Default (…) is Kai's own choice for that tool. A tool marked careful can change a lot; Kai asks about it every time unless you allow it here. \"may widen this tool\": Kai's configuration tools, when offered, may loosen this tool's rules too; tightening always works.")}
            </p>
        </div>
        </details>
    }
}

#[component]
fn ToolRowView(info: ToolInfo) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let note: NoteSignal = RwSignal::new(None);
    let state_key = format!("policy.tools.{}", info.name);
    let level_key = format!("policy.levels.{}", info.name);
    let widen_key = format!("policy.widen_by_tools.{}", info.name);
    let widen_key2 = widen_key.clone();
    let widen = Memo::new(move |_| ctx.entries.with(|e| model::flag_on(e, &widen_key)));
    let state = Memo::new(move |_| ctx.entries.with(|e| model::set_word(e, &state_key)));
    let level = Memo::new(move |_| ctx.entries.with(|e| model::set_word(e, &level_key)));
    let config_tool = info.config_tool;
    let unlisted = Memo::new(move |_| {
        config_tool && !ctx.entries.with(|e| model::config_tools_on(e))
            || state.get().as_deref() == Some("off")
    });
    let tool = info.name.clone();
    let tool2 = info.name.clone();
    let pick_state = Callback::new(move |state: Option<String>| {
        run(
            ctx,
            Request::ToolState {
                tool: tool.clone(),
                state,
            },
            note,
        )
    });
    let pick_level = Callback::new(move |level: Option<String>| {
        run(
            ctx,
            Request::ToolLevel {
                tool: tool2.clone(),
                level,
            },
            note,
        )
    });
    let why = if config_tool {
        t("Listed only while the configuration tools are offered")
    } else {
        ""
    };
    let (name, line) = model::tool_text(&info);
    let word = info.name.clone();
    // Firefox's hands-and-eyes switch changes the default of the tools it covers (read as the row
    // is built: the switch is on the Settings page, and the Tools page is built again on return).
    let default_state = if info.by_switch
        && ctx
            .entries
            .with_untracked(|e| model::flag_on(e, "browser.hands_and_eyes"))
    {
        t("allow if trusted, as Firefox's hands-and-eyes switch makes it").to_owned()
    } else {
        model::word_label(&info.default_state)
    };
    view! {
        <div class="prow stack tool-row" class:muted=move || unlisted.get() title=why>
            <div class="prow-text" title=info.description.clone()>
                <span class="prow-title tool-title">
                    {name}
                    {info.asks_always.then(|| view! {
                        <span class="chip careful" title=t("Can change a lot on this computer. By default Kai asks every time, even you; think twice before allowing it without asking.")>
                            {t("careful")}
                        </span>
                    })}
                    // What it does, and its own word.
                    <InfoButton>
                        <span class="tool-desc">{line}</span>
                        <code class="tool-name tool-key">{word}</code>
                    </InfoButton>
                </span>
                <NoteView note=note/>
            </div>
            <div class="prow-block policy">
                <div class="pol">
                    <span class="cap">{t("Who may call")}</span>
                    <WordSelect current=level words=&wire::LEVELS[..]
                        default_label=tf("Default ({})", &[&model::word_label(&info.default_level)])
                        label=tf("Who may call {}", &[&info.name]) on_pick=pick_level/>
                    <span class="cap">{t("When called")}</span>
                    <WordSelect current=state words=&wire::STATES[..]
                        default_label=tf("Default ({})", &[&default_state])
                        label=tf("What happens when {} is called", &[&info.name]) on_pick=pick_state/>
                    <span class="cap">{t("Config tools")}</span>
                    <label class="check-line" title=t("Off: tool_state_set, tool_level_set, config_set and config_unset refuse to widen this tool's state or level (toward allow, toward a wider caller); for run_command also a change of launch.terminal. Narrowing always works. Only this window or the file sets it.")>
                        <input type="checkbox" prop:checked=move || widen.get()
                            on:change=move |ev| {
                                let key = widen_key2.clone();
                                let request = if event_target_checked(&ev) {
                                    Request::Set { key, value: "true".into() }
                                } else {
                                    Request::Unset { key }
                                };
                                run(ctx, request, note)
                            }/>
                        <span class="hint">{t("may widen this tool")}</span>
                    </label>
                </div>
            </div>
        </div>
    }
}

// -------------------------------------------------------------- Desktop

#[component]
fn DesktopPage() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let caps = Memo::new(move |_| {
        ctx.entries
            .with(|e| model::provider_rows(e))
            .into_iter()
            .map(|(c, _)| c)
            .collect::<Vec<_>>()
    });
    view! {
        <PageHead title=t("Desktop") ico=Ico::Panel
            sub=t("How Kai reaches your desktop. Automatic fits almost always; change a row only when something does not work or should be off entirely.")/>
        <details class="legend-box">
            <summary><span class="info-btn" aria-hidden="true">"i"</span>{t("What do the choices mean?")}</summary>
            <p class="providers-legend">
                <span><b>{t("Automatic")}</b>{t(": Kai tries at start which way works here and takes it.")}</span>
                <span><b>{t("Plasma")}</b>{t(": KDE's own interfaces; can usually do more, only under Plasma.")}</span>
                <span><b>{t("freedesktop")}</b>{t(": the common Linux standards; works elsewhere too, sometimes can do less.")}</span>
                <span><b>{t("None (off)")}</b>{t(": switched off; the model does not see these tools.")}</span>
            </p>
        </details>
        <div class="boxed">
            <For each=move || caps.get() key=|c| c.clone() let:cap>
                <ProviderRow cap=cap/>
            </For>
        </div>
        <RemoteControlView/>
    }
}

/// The RemoteDesktop portal's stored permission (WP16c, the owner's decision of 2026-10-09): Kai
/// keeps it, and this is where the owner ends it (as `kai --forget-remote-control`), after a
/// confirmation.
#[component]
fn RemoteControlView() -> impl IntoView {
    // `None` until Kai answered the first look.
    let stored = RwSignal::new(None::<bool>);
    let note: NoteSignal = RwSignal::new(None);
    let asking = RwSignal::new(false);
    spawn_local(async move {
        match api::remote_control(false).await {
            Ok(r) => stored.set(Some(r.stored)),
            Err(why) => note.set(Some(Note::Err(why))),
        }
    });
    let forget = move |_| {
        asking.set(false);
        note.set(None);
        spawn_local(async move {
            match api::remote_control(true).await {
                Ok(r) => {
                    stored.set(Some(r.stored));
                    note.set(Some(Note::Ok(model::forgot_note(r.forgot).to_owned())));
                }
                Err(why) => note.set(Some(Note::Err(why))),
            }
        });
    };
    view! {
        <Section title=t("Remote control")>
            <div class="remote-control boxed">
                <div class="prow">
                    <div class="prow-text">
                        <span class="prow-title remote-status">
                            {move || model::remote_status(stored.get())}
                            <InfoButton>
                                {t("Kai types and presses keys through the desktop's RemoteDesktop portal where KWin's fake input is not granted. The permission lasts until it is forgotten here; revoking Kai in System Settings does not end it.")}
                            </InfoButton>
                        </span>
                        <NoteView note=note/>
                    </div>
                    <div class="prow-end">
                        <button type="button" class="btn danger"
                            prop:disabled=move || stored.get() != Some(true)
                            on:click=move |_| asking.set(true)>
                            {t("Forget remote-control permission")}
                        </button>
                    </div>
                </div>
            </div>
        </Section>
        <Modal open=asking title=t("Forget the remote-control permission?")>
            <p class="dirty-q">
                {t("Kai deletes the portal's stored permission. The next time it types or presses keys through the portal, the desktop asks you again.")}
            </p>
            <ModalFooter>
                <span class="foot-danger">
                    <button type="button" class="btn danger" on:click=forget>{t("Forget")}</button>
                </span>
                <button type="button" class="btn primary" on:click=move |_| asking.set(false)>
                    {t("Keep it")}
                </button>
            </ModalFooter>
        </Modal>
    }
}

#[component]
fn ProviderRow(cap: String) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let note: NoteSignal = RwSignal::new(None);
    let key = format!("desktop.{cap}");
    let current = Memo::new(move |_| ctx.entries.with(|e| model::set_word(e, &key)));
    let capability = cap.clone();
    let pick = Callback::new(move |provider: Option<String>| {
        run(
            ctx,
            Request::Provider {
                capability: capability.clone(),
                provider,
            },
            note,
        )
    });
    let (name, line) = model::capability_text(&cap);
    let label = tf("Provider for {}", &[&name]);
    view! {
        <div class="prow provider-row">
            <div class="prow-text">
                <span class="prow-title tool-title">
                    <span class="tool-name">{name}</span>
                    {line.map(|l| view! {
                        <InfoButton><span class="tool-desc">{l}</span></InfoButton>
                    })}
                </span>
                <NoteView note=note/>
            </div>
            <div class="prow-end">
                <WordSelect current=current words=&wire::PROVIDERS[..]
                    default_label=t("Automatic") label=label on_pick=pick/>
            </div>
        </div>
    }
}

/// An ⓘ that opens its explanation (`children`) in a small window beside it, over the page: a
/// page shows names, and says more when asked. One is open at a time; a click elsewhere or Esc
/// closes it, and so does the ⓘ again.
#[component]
pub(crate) fn InfoButton(children: Children) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let me = NEXT_INFO.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let open = move || ctx.info.get() == Some(me);
    view! {
        <span class="info-wrap">
            <button type="button" class="info-btn" class:on=open
                aria-expanded=move || open().to_string()
                aria-label=t("Explanation") title=t("Explanation")
                on:click=move |_| ctx.info.update(|i| *i = if *i == Some(me) { None } else { Some(me) })>
                "i"
            </button>
            <span class="info-pop" role="note" hidden=move || !open()>{children()}</span>
        </span>
    }
}

/// The window's own bar: the desktop draws no frame for this window (`settings::window`), so the
/// page carries the buttons, in the kit's shapes (lmgw's `.wctl`/`.wbtn`). The strip beside them
/// moves the window, and a double click there maximizes it; the window itself does that part.
#[component]
fn WindowBar() -> impl IntoView {
    let act = move |what: &'static str| {
        move |_| {
            spawn_local(async move {
                // A refused window button means the window is already going: there is nothing to
                // tell the owner, and the window itself is the answer.
                let _ = api::window(what).await;
            });
        }
    };
    view! {
        <div class="wbar">
            <div class="wctl end">
                <button type="button" class="wbtn" title=t("Minimize") aria-label=t("Minimize")
                    data-window-button="minimize" on:click=act("minimize")>
                    <Icon ico=Ico::WinMin/>
                </button>
                <button type="button" class="wbtn" title=t("Maximize") aria-label=t("Maximize")
                    data-window-button="maximize" on:click=act("maximize")>
                    <Icon ico=Ico::WinMax/>
                </button>
                <button type="button" class="wbtn" title=t("Close") aria-label=t("Close")
                    data-window-button="close" on:click=act("close")>
                    <Icon ico=Ico::Close/>
                </button>
            </div>
        </div>
    }
}
