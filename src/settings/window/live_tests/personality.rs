//! The Personality page in the window's live check: unpaired, it says so and asks lmgw nothing;
//! paired, the kit's profile editor lists the dev lmgw's profiles, creates one, saves a change and
//! deletes it, every request through the scheme handler with the device key added by the stand-in
//! core (as Kai's core adds it); each step is read back from the dev lmgw itself. What else is
//! under `/lmgw/` stays unreachable, and the key is nowhere in the page.

use serde_json::Value;

use super::{Run, sleep};

const NAME: &str = "Kai live check";
const PERSONA: &str = "You are Kai, a calm desktop assistant.";
const RULE: &str = "One sentence, details on request.";

/// lmgw's profile list, read over the pairing outside the page.
async fn listed(r: &Run) -> Vec<Value> {
    let Some(creds) = r.lmgw.creds.clone() else {
        return Vec::new();
    };
    let got = r
        .lmgw
        .rt
        .spawn(async move {
            let url = format!("{}/chat/api/profiles", creds.url().trim_end_matches('/'));
            let resp = creds.http().get(url).send().await.ok()?;
            resp.json::<Value>().await.ok()
        })
        .await
        .ok()
        .flatten();
    got.and_then(|v| v["profiles"].as_array().cloned())
        .unwrap_or_default()
}

async fn ours(r: &Run) -> Option<Value> {
    listed(r).await.into_iter().find(|p| p["name"] == NAME)
}

/// The status a fetch of the page gets for `path` (`blocked` when it was not let out at all).
async fn status(r: &Run, method: &str, path: &str) -> String {
    let js = format!(
        "window.__st = 'pending'; fetch('{path}', {{method: '{method}', \
         body: '{method}' === 'POST' ? '{{}}' : undefined}}).then(x => window.__st = String(x.status)) \
         .catch(() => window.__st = 'blocked'); 'started'"
    );
    r.js(&js).await;
    for _ in 0..40 {
        let s = r.js("window.__st").await;
        if s != "pending" {
            return s;
        }
        sleep(100).await;
    }
    "no answer".into()
}

/// Sets a text control's value as typing would (`input` event).
fn typed(selector: &str, text: &str) -> String {
    format!(
        "(() => {{ const e = document.querySelector('{selector}'); if (!e) return 'no {selector}'; \
         e.value = {text:?}; e.dispatchEvent(new Event('input', {{bubbles: true}})); return 'done'; }})()"
    )
}

/// Clicks the first button under `scope` whose text is `label`.
fn click(scope: &str, label: &str) -> String {
    format!(
        "(() => {{ const b = [...document.querySelectorAll('{scope} button')]\
         .find(b => b.textContent.trim() === '{label}'); if (!b) return 'no button {label}'; \
         if (b.disabled) return 'disabled {label}'; b.click(); return 'done'; }})()"
    )
}

pub(super) async fn drive(r: &mut Run) {
    if r.lmgw.creds.is_none() {
        r.ok(
            "KAI_LIVE_LMGW names the dev lmgw",
            false,
            "scripts/live-check-window.sh starts one",
        );
        return;
    }
    // Leftovers of an earlier run would make the list's count wrong.
    if ours(r).await.is_some() {
        r.ok("the dev lmgw has no profile of an earlier run", false, NAME);
        return;
    }

    // Unpaired: the page says so, mounts no editor, and the proxy refuses.
    r.page("Personality").await;
    let said = r
        .until(
            "(document.querySelector('.unpaired')?.textContent ?? '').includes('not paired')",
            8,
        )
        .await;
    let text = r
        .js("document.querySelector('.unpaired')?.textContent ?? document.body.innerText.slice(0, 300)")
        .await;
    r.ok("unpaired, the Personality page says so", said, text);
    r.ok(
        "and mounts no editor",
        r.js("document.querySelector('.pf-panel') === null").await == "true",
        "",
    );
    let st = status(r, "GET", "/lmgw/chat/api/profiles").await;
    r.ok("unpaired, a request for lmgw is refused", st == "503", st);

    // Paired: the header and the editor with lmgw's list.
    r.lmgw.paired.set(true);
    r.page("General").await;
    r.page("Personality").await;
    let up = r
        .until(
            "document.querySelector('.conv') !== null && document.querySelector('.pf-panel') !== null",
            10,
        )
        .await;
    let header = r
        .js("document.querySelector('.conv')?.innerText ?? ''")
        .await;
    r.ok(
        "paired, the header says what the conversation talks with",
        up && header.contains("talks with") && header.contains("Default"),
        header.replace('\n', " | "),
    );
    let want = listed(r).await.len();
    let shown = r
        .until(
            &format!("document.querySelectorAll('.pf-item').length === {want} && document.querySelector('.pf-list .field-err') === null"),
            10,
        )
        .await;
    let names = r
        .js("[...document.querySelectorAll('.pf-item-name')].map(e => e.textContent).join(', ')")
        .await;
    r.ok(
        "the editor lists lmgw's profiles through Kai",
        shown,
        format!("{want} on lmgw; shown: {names}"),
    );
    let models = r.js("document.querySelectorAll('.pf-panel').length").await;
    r.ok("one panel", models == "1", models);

    // Create.
    r.js(&click(".pf-list-head", "New profile")).await;
    r.until("document.querySelector('.pf-editor') !== null", 5)
        .await;
    // As wide as a maximised window on a large screen, the fields still go one below the other.
    // The kit's editor is boxed rows now (its prefs widgets): every row starts at the same left.
    let lefts = r
        .js("(() => { const app = document.querySelector('.app'); app.style.width = '2400px'; \
             const x = new Set([...document.querySelectorAll('.pf-editor .prow')] \
                 .filter(e => e.offsetParent).map(e => Math.round(e.getBoundingClientRect().left))); \
             app.style.width = ''; return [...x].join(','); })()")
        .await;
    r.ok(
        "a wide window keeps the editor's fields in one column",
        !lefts.is_empty() && lefts.chars().all(|c| c.is_ascii_digit()),
        &lefts,
    );
    // And with every section of the editor open, no field's control runs out of its cell, not even a
    // picker showing a long model name (the dev lmgw's are short: one is lent for the look).
    r.js("document.querySelector('.app').style.width = '2400px'; \
          document.querySelectorAll('.pf-editor .sec.closed .sec-toggle').forEach(b => b.click()); 0")
        .await;
    sleep(300).await;
    r.js("document.querySelectorAll('.pf-editor .mp-val, .pf-editor .select-btn > span:first-child').forEach(s => { \
            s.dataset.was = s.textContent; s.textContent = 'provider/vendor/a-rather-long-model-name-5.5 ' + 'x'.repeat(40); }); 0")
        .await;
    sleep(300).await;
    let over = r
        .js("(() => { const out = [...document.querySelectorAll('.pf-editor .prow')] \
               .filter(f => f.offsetParent).filter(f => { const r = f.getBoundingClientRect(); \
                 return [...f.querySelectorAll('*')].some(c => c.getBoundingClientRect().right > r.right + 1); }) \
               .map(f => f.querySelector('.prow-title')?.textContent ?? '?'); \
             document.querySelectorAll('.pf-editor [data-was]').forEach(s => { \
               s.textContent = s.dataset.was; delete s.dataset.was; }); \
             document.querySelectorAll('.pf-editor .sec:not(.closed) .sec-toggle').forEach(b => b.click()); \
             document.querySelector('.app').style.width = ''; \
             return out.length + ':' + out.join(','); })()")
        .await;
    r.ok(
        "a wide window lets no editor control run out of its cell",
        over == "0:",
        &over,
    );
    let a = r.js(&typed(".pf-editor .prow-entry", NAME)).await;
    let b = r.js(&typed(".pf-editor textarea", PERSONA)).await;
    sleep(300).await;
    let c = r.js(&click(".save-toast", "Create profile")).await;
    let created = r
        .until(
            &format!("[...document.querySelectorAll('.pf-item-name')].some(e => e.textContent === '{NAME}')"),
            10,
        )
        .await;
    let stored = ours(r).await;
    r.ok(
        "a new profile is created on lmgw and listed",
        created && stored.as_ref().is_some_and(|p| p["persona"] == PERSONA),
        format!("{a}/{b}/{c}; lmgw: {:?}", stored.as_ref().map(|p| &p["id"])),
    );
    let id = stored.as_ref().and_then(|p| p["id"].as_i64()).unwrap_or(0);

    // Save a change: the Length rule, found by its row's name (the kit's boxed text rows).
    let a = r
        .js(&format!(
            "(() => {{ const row = [...document.querySelectorAll('.pf-editor .prow')] \
               .find(p => p.querySelector('.prow-title')?.textContent.startsWith('Length rule')); \
             if (!row) return 'no Length rule row'; const e = row.querySelector('textarea'); \
             if (!e) return 'no textarea'; e.value = {RULE:?}; \
             e.dispatchEvent(new Event('input', {{bubbles: true}})); return 'done'; }})()"
        ))
        .await;
    sleep(300).await;
    let b = r.js(&click(".save-toast", "Save")).await;
    let mut saved = false;
    for _ in 0..30 {
        if ours(r).await.is_some_and(|p| p["length_rule"] == RULE) {
            saved = true;
            break;
        }
        sleep(200).await;
    }
    // The kit's editor says what is unsaved in its toast; saved, the toast goes.
    let clean = r
        .until(
            "!(document.querySelector('.save-toast')?.classList.contains('show') ?? false)",
            5,
        )
        .await;
    r.ok(
        "a saved change is on lmgw and the editor is clean",
        saved && clean,
        format!("{a}/{b}"),
    );
    // The page from its top (the header, the list, the editor's head), then the editor's foot.
    r.js("document.querySelector('.page-body').scrollTop = 0; 'done'")
        .await;
    sleep(400).await;
    r.shot("personality").await;
    r.js("const b = document.querySelector('.page-body'); b.scrollTop = b.scrollHeight; 'done'")
        .await;
    sleep(400).await;
    r.shot("personality-foot").await;

    // The kit's other requests reach lmgw too (the model catalog; a refusal reads as lmgw's).
    let st = status(r, "GET", "/lmgw/v1/models").await;
    r.ok("the model catalog comes through", st == "200", st);

    // Delete: the editor's own row asks in a dialog, and the dialog's Delete does it.
    let a = r
        .js(
            "(() => { const row = [...document.querySelectorAll('.pf-editor .prow.action')] \
             .find(p => p.querySelector('.prow-title')?.textContent.startsWith('Delete profile')); \
             if (!row) return 'no Delete row'; row.click(); return 'done'; })()",
        )
        .await;
    sleep(700).await;
    let b = r
        .js("(() => { const d = [...document.querySelectorAll('dialog.modal')].find(d => d.open); \
             if (!d) return 'no dialog'; \
             const b = [...d.querySelectorAll('button')].find(b => b.textContent.trim() === 'Delete'); \
             if (!b) return 'no Delete button'; b.click(); return 'done'; })()")
        .await;
    let gone = r
        .until(
            &format!("![...document.querySelectorAll('.pf-item-name')].some(e => e.textContent === '{NAME}')"),
            10,
        )
        .await;
    let on_lmgw = ours(r).await;
    r.ok(
        "a deleted profile is gone from lmgw and the list",
        gone && on_lmgw.is_none(),
        format!("{a}; armed: {b}"),
    );

    // Nothing else under the prefix; no credential is in the page.
    for (method, path) in [
        ("GET", format!("/lmgw/chat/api/profiles/{id}")),
        ("GET", "/lmgw/chat/api/threads".to_owned()),
        ("POST", "/lmgw/api/op/key_create".to_owned()),
        ("POST", "/lmgw/v1/chat/completions".to_owned()),
    ] {
        let st = status(r, method, &path).await;
        r.ok(
            &format!("{method} {path} is not forwarded"),
            st == "404",
            st,
        );
    }
    let seen = r
        .js(
            "document.documentElement.outerHTML.includes('PRIVATE KEY') || \
             performance.getEntries().some(e => e.name.includes('PRIVATE KEY'))",
        )
        .await;
    r.ok(
        "the device's key is nowhere in the page",
        seen == "false",
        seen,
    );
}
