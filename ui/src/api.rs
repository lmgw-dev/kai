//! Kai's own routes of the scheme handler (`src/settings/window.rs`), as the page calls them (the
//! profile editor's requests to lmgw are the kit's own, under `LMGW_BASE`).

use gloo_net::http::Request;

use crate::wire::{
    self, Browser, Conversation, Devices, Notices, Refused, RemoteControl, ToolInfo,
};

/// A failed call's text for the owner: the refusal's own sentence, else what went wrong.
fn failure(status: u16, body: &str) -> String {
    match serde_json::from_str::<Refused>(body) {
        Ok(r) => r.refused,
        Err(_) if body.trim().is_empty() => format!("Kai answered {status}"),
        Err(_) => format!("Kai answered {status}: {}", body.trim()),
    }
}

/// `POST /api/apply`: one operation. A refusal is the `Err` with the loader's sentence.
pub async fn apply(request: &wire::Request) -> Result<wire::Response, String> {
    let body = serde_json::to_string(request).map_err(|e| e.to_string())?;
    // text/plain: a simple request, so nothing in the page's origin needs a preflight.
    let response = Request::post("/api/apply")
        .header("Content-Type", "text/plain")
        .body(body)
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| format!("Kai did not answer: {e}"))?;
    let status = response.status();
    let text = response.text().await.map_err(|e| e.to_string())?;
    if status == 200 {
        serde_json::from_str(&text).map_err(|e| format!("an answer the page does not read: {e}"))
    } else {
        Err(failure(status, &text))
    }
}

/// `GET /api/tools`: the tools the contract has.
pub async fn tools() -> Result<Vec<ToolInfo>, String> {
    let response = Request::get("/api/tools")
        .send()
        .await
        .map_err(|e| format!("Kai did not answer: {e}"))?;
    let status = response.status();
    let text = response.text().await.map_err(|e| e.to_string())?;
    if status == 200 {
        serde_json::from_str(&text).map_err(|e| format!("an answer the page does not read: {e}"))
    } else {
        Err(failure(status, &text))
    }
}

/// `GET /api/notices`: the lines the window shows above its pages.
pub async fn notices() -> Result<Notices, String> {
    let response = Request::get("/api/notices")
        .send()
        .await
        .map_err(|e| format!("Kai did not answer: {e}"))?;
    let status = response.status();
    let text = response.text().await.map_err(|e| e.to_string())?;
    if status == 200 {
        serde_json::from_str(&text).map_err(|e| format!("an answer the page does not read: {e}"))
    } else {
        Err(failure(status, &text))
    }
}

/// `GET /api/conversation`: Kai's conversation as the core knows it.
pub async fn conversation() -> Result<Conversation, String> {
    let response = Request::get("/api/conversation")
        .send()
        .await
        .map_err(|e| format!("Kai did not answer: {e}"))?;
    let status = response.status();
    let text = response.text().await.map_err(|e| e.to_string())?;
    if status == 200 {
        serde_json::from_str(&text).map_err(|e| format!("an answer the page does not read: {e}"))
    } else {
        Err(failure(status, &text))
    }
}

/// `GET /api/remote-control`, or (`forget`) `POST /api/remote-control/forget`: the RemoteDesktop
/// portal's stored permission, looked at or forgotten.
pub async fn remote_control(forget: bool) -> Result<RemoteControl, String> {
    let request = if forget {
        // text/plain and no body: a simple request, as `apply`'s.
        Request::post("/api/remote-control/forget")
            .header("Content-Type", "text/plain")
            .body("")
            .map_err(|e| e.to_string())?
    } else {
        Request::get("/api/remote-control")
            .build()
            .map_err(|e| e.to_string())?
    };
    let response = request
        .send()
        .await
        .map_err(|e| format!("Kai did not answer: {e}"))?;
    let status = response.status();
    let text = response.text().await.map_err(|e| e.to_string())?;
    if status == 200 {
        serde_json::from_str(&text).map_err(|e| format!("an answer the page does not read: {e}"))
    } else {
        Err(failure(status, &text))
    }
}

/// `GET /api/browser`, or (`install`) `POST /api/browser/install`: what the Firefox section shows,
/// or the click that opens the extension's link in the browser.
pub async fn browser(install: bool) -> Result<Browser, String> {
    let request = if install {
        // text/plain and no body: a simple request, as `apply`'s.
        Request::post("/api/browser/install")
            .header("Content-Type", "text/plain")
            .body("")
            .map_err(|e| e.to_string())?
    } else {
        Request::get("/api/browser")
            .build()
            .map_err(|e| e.to_string())?
    };
    let response = request
        .send()
        .await
        .map_err(|e| format!("Kai did not answer: {e}"))?;
    let status = response.status();
    let text = response.text().await.map_err(|e| e.to_string())?;
    if status == 200 {
        serde_json::from_str(&text).map_err(|e| format!("an answer the page does not read: {e}"))
    } else {
        Err(failure(status, &text))
    }
}

/// `GET /api/devices`: the microphones, speakers and screens Kai can list, for the pickers.
pub async fn devices() -> Result<Devices, String> {
    let response = Request::get("/api/devices")
        .send()
        .await
        .map_err(|e| format!("Kai did not answer: {e}"))?;
    let status = response.status();
    let text = response.text().await.map_err(|e| e.to_string())?;
    if status == 200 {
        serde_json::from_str(&text).map_err(|e| format!("an answer the page does not read: {e}"))
    } else {
        Err(failure(status, &text))
    }
}

/// `POST /api/restart`: "Restart Kai now". Kai quits as at Quit and starts again; this window
/// goes with it.
pub async fn restart() -> Result<(), String> {
    let response = Request::post("/api/restart")
        .header("Content-Type", "text/plain")
        .body("")
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| format!("Kai did not answer: {e}"))?;
    let status = response.status();
    if status == 200 {
        Ok(())
    } else {
        Err(failure(status, &response.text().await.unwrap_or_default()))
    }
}

/// `POST /api/window/<what>`: the window's own buttons. The window carries no frame of the
/// desktop's, so minimizing, maximizing and closing are the page's to ask for (`minimize`,
/// `maximize`, `close`).
pub async fn window(what: &str) -> Result<(), String> {
    let response = Request::post(&format!("/api/window/{what}"))
        .header("Content-Type", "text/plain")
        .body("")
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| format!("Kai did not answer: {e}"))?;
    let status = response.status();
    if status == 200 {
        Ok(())
    } else {
        Err(failure(status, &response.text().await.unwrap_or_default()))
    }
}
