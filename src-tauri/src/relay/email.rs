//! Signing in by a code the relay emails, inside the app instead of the browser (`relay/README.md`, "Email code"),
//! and the pages a new account agrees to.

use std::sync::Arc;

use serde::Deserialize;
use serde_json::{json, Value};

use super::oauth::{self, HttpError};
use super::{blocking, client, Failure, Relay, State};
use crate::i18n::mark;

const INVALID_EMAIL: &str = mark("Enter a valid email address.");
const NO_EMAIL_SIGN_IN: &str = mark("This online server does not offer sign-in with an email code.");

impl Relay {
    /// Asks the relay to email a sign-in code to `email`, in the app's language.
    pub async fn email_start(&self, email: &str) -> Result<(), String> {
        let email = email.trim();
        if !email.contains('@') {
            return Err(INVALID_EMAIL.into());
        }
        let endpoints = self.endpoints().await.map_err(sign_in_failed)?;
        let url = endpoints.discovery.email_start.ok_or(NO_EMAIL_SIGN_IN)?;
        let (agent, body, language) = (self.http.clone(), json!({ "email": email }), self.app.language());
        blocking(move || oauth::post_anonymous(&agent, &url, &body, &language)).await.map(|_| ()).map_err(email_failure)
    }

    /// Signs in with the code the relay emailed to `email`, then connects as `login` does; the progress shows in the
    /// status. No browser is involved.
    pub async fn email_verify(self: &Arc<Self>, email: &str, code: &str) -> Result<(), String> {
        self.stop();
        self.set_status(State::SigningIn, "");
        match self.sign_in_with_code(email.trim(), code).await {
            Ok(()) => {
                let relay = self.clone();
                self.replace_task(async move { client::run(relay).await });
                Ok(())
            }
            Err(e) => {
                self.set_status(State::SignedOut, "");
                Err(e)
            }
        }
    }

    /// Trades the emailed code for an authorization code (PKCE, as in the browser) and finishes signing in. A client
    /// the relay no longer knows is registered again once; the relay leaves the emailed code unspent then.
    async fn sign_in_with_code(&self, email: &str, code: &str) -> Result<(), String> {
        #[derive(Deserialize)]
        struct Granted {
            code: String,
        }
        let endpoints = self.endpoints().await.map_err(sign_in_failed)?;
        let url = endpoints.discovery.email_verify.clone().ok_or(NO_EMAIL_SIGN_IN)?;
        let mut registered_again = false;
        loop {
            let client = self.oauth_client(&endpoints).await?;
            let pkce = oauth::pkce();
            let body = json!({
                "email": email,
                "code": code,
                "client_id": client.client_id,
                "redirect_uri": client.redirect_uri(),
                "code_challenge": pkce.challenge,
                "code_challenge_method": "S256",
            });
            let (agent, url, language) = (self.http.clone(), url.clone(), self.app.language());
            match blocking(move || oauth::post_anonymous(&agent, &url, &body, &language)).await {
                Ok(text) => {
                    let granted: Granted = oauth::parse(&text).map_err(|e| format!("Sign-in failed: {e}"))?;
                    return self.finish_sign_in(&endpoints, client, granted.code, pkce.verifier).await;
                }
                Err(e) => {
                    let unknown_client = matches!(&e, HttpError::Status(_, body)
                        if oauth::error_code(body).as_deref() == Some("invalid_client"));
                    if unknown_client {
                        self.app.vault().set_relay_client(None).map_err(|e| e.to_string())?;
                    }
                    if !unknown_client || registered_again {
                        return Err(email_failure(e));
                    }
                    registered_again = true;
                }
            }
        }
    }

    /// Opens the relay's terms (`page` "terms") or privacy policy ("privacy") in the browser.
    pub async fn open_terms(&self, page: &str) -> Result<(), String> {
        let discovery = self.endpoints().await.map_err(Failure::message)?.discovery;
        let url = match page {
            "terms" => discovery.terms_url,
            "privacy" => discovery.privacy_url,
            _ => return Err(format!("unknown page {page:?}")),
        };
        (self.browser)(&url.ok_or_else(|| format!("This online server names no {page} page."))?)
    }
}

/// A relay that cannot be reached or read, as the sign-in step shows it.
fn sign_in_failed(failure: Failure) -> String {
    format!("Sign-in failed: {}", failure.message())
}

/// What the window shows when an email sign-in request fails: the relay's error code as a catalog message, anything
/// else as a failed sign-in. A `too_many` whose `retry_after` is longer than two minutes is the address's daily cap
/// on wrong codes, not the minute between codes.
fn email_failure(error: HttpError) -> String {
    let (status, code, retry_after) = match &error {
        HttpError::Status(status, body) => {
            let retry_after = serde_json::from_str::<Value>(body).ok().and_then(|v| v["retry_after"].as_u64());
            (*status, oauth::error_code(body), retry_after)
        }
        HttpError::Transport(_) => (0, None, None),
    };
    let too_many = status == 429 || code.as_deref() == Some("too_many");
    match (status, code.as_deref()) {
        (_, Some("invalid_email")) => INVALID_EMAIL.into(),
        _ if too_many && retry_after.is_some_and(|seconds| seconds > 120) => {
            mark("Too many tries for this email address. Try again later.").into()
        }
        _ if too_many => mark("Too many codes were asked for. Wait a minute and try again.").into(),
        (_, Some("code_wrong")) => mark("That code is not right. Check the email and try again.").into(),
        (_, Some("code_expired")) => mark("This code no longer works. Ask for a new one.").into(),
        (_, Some("blocked")) => mark("This Blankey Online account is blocked. Write to hello@blankey.io.").into(),
        _ => format!("Sign-in failed: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_are_catalog_messages() {
        let refused =
            |status: u16, error: &str| email_failure(HttpError::Status(status, json!({"error": error}).to_string()));
        let too_many = "Too many codes were asked for. Wait a minute and try again.";
        assert_eq!(refused(400, "invalid_email"), "Enter a valid email address.");
        assert_eq!(refused(429, "too_many"), too_many);
        assert_eq!(email_failure(HttpError::Status(429, "Too Many Requests".into())), too_many);
        let locked = json!({"error": "too_many", "retry_after": 3600}).to_string();
        assert_eq!(
            email_failure(HttpError::Status(429, locked)),
            "Too many tries for this email address. Try again later."
        );
        let minute = json!({"error": "too_many", "retry_after": 45}).to_string();
        assert_eq!(email_failure(HttpError::Status(429, minute)), too_many);
        assert_eq!(refused(400, "code_wrong"), "That code is not right. Check the email and try again.");
        assert_eq!(refused(400, "code_expired"), "This code no longer works. Ask for a new one.");
        assert_eq!(refused(403, "blocked"), "This Blankey Online account is blocked. Write to hello@blankey.io.");
        assert!(refused(400, "invalid_client").starts_with("Sign-in failed: "));
        let offline = email_failure(HttpError::Transport("connection refused".into()));
        assert_eq!(offline, "Sign-in failed: connection refused");
    }
}
