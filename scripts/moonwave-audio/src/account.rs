// SPDX-License-Identifier: GPL-3.0-or-later
use crate::catalog::address;
use anyhow::{Context as _, Result, ensure};
use music::{MusicProvider, ProviderSession, SignIn};
use std::sync::Arc;
use tokio::sync::mpsc;

pub type Provider = Arc<dyn MusicProvider>;
pub fn provider(name: &str) -> Option<Provider> {
    Some(match name {
        "Spotify" => Arc::new(
            spotify::SpotifyProvider::from_env()
                .with_browser_confirmation(|| "Connected. Return to Moonwave.".into()),
        ),
        "Jellyfin" => Arc::new(jellyfin::JellyfinProvider::new()),
        "Subsonic" => Arc::new(subsonic::SubsonicProvider::new()),
        "Apple Music" => Arc::new(apple::AppleProvider::new()),
        "YouTube Music" => Arc::new(youtube::YouTubeProvider::new()),
        _ => return None,
    })
}
pub async fn session(provider: Provider, login: Option<SignIn>) -> Result<Option<ProviderSession>> {
    let mut method = login;
    if method.is_none() {
        if provider.stored()
            && let Some(session) = provider.restore().await?
        {
            return Ok(Some(session));
        }
        if provider.slug() == "youtube" {
            method = Some(SignIn::Anonymous);
        }
    }
    let Some(method) = method else {
        return Ok(None);
    };
    if let SignIn::Credentials {
        server, username, ..
    } = &method
    {
        ensure!(
            address(server)?.query().is_none() && !username.trim().is_empty(),
            "Enter a server and username."
        );
    }
    if method == SignIn::Secret {
        let result = tokio::process::Command::new(std::env::current_exe()?)
            .arg("--sign-in")
            .arg(provider.name())
            .kill_on_drop(true)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .status()
            .await?;
        ensure!(result.success(), "Sign-in cancelled");
        return provider.restore().await;
    }
    let (_, rx) = mpsc::unbounded_channel();
    provider
        .sign_in(method, Arc::new(|_| {}), rx)
        .await
        .map(Some)
}

// Only an explicit sign-in launches this process. Sonora's temporary authorization
// window and the provider share a process, so session data never travels over IPC.
#[cfg(target_os = "macos")]
pub async fn authorize(name: &str) -> Result<()> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSEventMask};
    use objc2_foundation::{NSDate, NSDefaultRunLoopMode};
    let provider = provider(name).context("Unknown service")?;
    let auth = provider.web_sign_in().context("Missing login window")?;
    let app = NSApplication::sharedApplication(
        MainThreadMarker::new().context("Login requires the main thread")?,
    );
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.finishLaunching();
    let mut page = webview::Page::open(webview::Target {
        url: auth.url.into(),
        landing: auth.landing.into(),
        domain: auth.domain.into(),
        proof: auth.proof.iter().map(|s| (*s).to_owned()).collect(),
        title: format!("Sign in to {name}"),
        agent: auth.agent.map(String::from),
        style: auth.style.map(String::from),
        script: None,
        shown: true,
        sign_in: true,
    })?;
    app.activate();
    let (input, rx) = mpsc::unbounded_channel();
    loop {
        // SAFETY: AppKit provides this immutable constant for the process lifetime.
        let mode = unsafe { NSDefaultRunLoopMode };
        objc2::rc::autoreleasepool(|_| {
            let until = NSDate::dateWithTimeIntervalSinceNow(0.1);
            if let Some(event) = app.nextEventMatchingMask_untilDate_inMode_dequeue(
                NSEventMask::all(),
                Some(&until),
                mode,
                true,
            ) {
                app.sendEvent(&event);
            }
        });
        match page.poll() {
            webview::Poll::Pending => continue,
            webview::Poll::Closed => anyhow::bail!("Closed"),
            webview::Poll::Cookies(grant) => {
                input
                    .send(grant)
                    .map_err(|_| anyhow::anyhow!("Cancelled"))?;
                break;
            }
        }
    }
    drop(page);
    // For accounts with more than one channel choose the first profile.
    provider
        .sign_in(
            SignIn::Secret,
            Arc::new(move |prompt| {
                if let music::SignInPrompt::Accounts(items) = prompt
                    && let Some(first) = items.accounts.first()
                {
                    let _ = input.send(first.id.clone());
                }
            }),
            rx,
        )
        .await?;
    Ok(())
}
