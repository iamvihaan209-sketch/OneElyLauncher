//! Ely.by's Yggdrasil authentication implementation.
//!
//! The user's password is sent only to Ely.by over HTTPS. Only the returned
//! access token and client token are persisted by the account store.

use chrono::{TimeDelta, Utc};
use reqwest::Client;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::data::{AccountKind, MinecraftAccount};
use crate::error::{MinecraftAuthError, MinecraftAuthStep};

const AUTH_SERVER: &str = "https://authserver.ely.by";
/// Ely.by's Yggdrasil response does not expose an expiry timestamp. Refresh
/// conservatively every twelve hours so launches do not rely on an assumed TTL.
const TOKEN_REFRESH_AFTER_SECONDS: i64 = 12 * 60 * 60;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    id: String,
    name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuthResponse {
    access_token: String,
    #[serde(default)]
    client_token: String,
    #[serde(default)]
    selected_profile: Option<Profile>,
    #[serde(default)]
    available_profiles: Vec<Profile>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiError {
    error_message: Option<String>,
    error: Option<String>,
}

fn profile(
    response: &mut AuthResponse,
    previous: Option<&MinecraftAccount>,
) -> Result<Profile, MinecraftAuthError> {
    response.selected_profile.take()
        .or_else(|| response.available_profiles.first().map(|p| Profile {
            id: p.id.clone(),
            name: p.name.clone(),
        }))
        .or_else(|| previous.map(|account| Profile {
            id: account.id.simple().to_string(),
            name: account.username.clone(),
        }))
        .ok_or_else(|| MinecraftAuthError::ElyByAuthenticationFailed {
            message: "Ely.by did not return a Minecraft profile for this account.".into(),
        })
}

fn account_from_response(
    response: &mut AuthResponse,
    previous: Option<&MinecraftAccount>,
) -> Result<MinecraftAccount, MinecraftAuthError> {
    let selected = profile(response, previous)?;
    let id = Uuid::parse_str(&selected.id).map_err(|_| {
        MinecraftAuthError::ElyByAuthenticationFailed {
            message: "Ely.by returned an invalid Minecraft profile ID.".into(),
        }
    })?;
    let client_token = if response.client_token.is_empty() {
        previous.map(|account| account.refresh_token.clone()).unwrap_or_default()
    } else {
        response.client_token.clone()
    };

    Ok(MinecraftAccount {
        id: previous.map_or(id, |account| account.id),
        username: selected.name,
        access_token: response.access_token.clone(),
        // Ely.by's refresh endpoint requires the client token. This field is
        // deliberately not a password or a Microsoft refresh token.
        refresh_token: client_token,
        expires: Utc::now() + TimeDelta::seconds(TOKEN_REFRESH_AFTER_SECONDS),
        kind: AccountKind::ElyBy,
        signed_out: false,
    })
}

async fn send(
    step: MinecraftAuthStep,
    request: reqwest::RequestBuilder,
) -> Result<AuthResponse, MinecraftAuthError> {
    let response = request.send().await.map_err(|source| {
        MinecraftAuthError::RequestError { step, source }
    })?;
    let status = response.status();
    let raw = response.text().await.map_err(|source| {
        MinecraftAuthError::RequestError { step, source }
    })?;

    if !status.is_success() {
        let api_error = serde_json::from_str::<ApiError>(&raw).ok();
        let message = api_error
            .and_then(|error| error.error_message.or(error.error))
            .unwrap_or_else(|| format!("Ely.by returned HTTP {status}. Check your credentials and try again."));
        return Err(MinecraftAuthError::ElyByAuthenticationFailed { message });
    }

    serde_json::from_str(&raw).map_err(|source| {
        MinecraftAuthError::DeserializeError {
            step,
            raw,
            source,
            status_code: status,
        }
    })
}

fn password_with_two_factor(password: &str, two_factor_code: Option<&str>) -> String {
    match two_factor_code.filter(|code| !code.trim().is_empty()) {
        Some(code) => format!("{password}:{}", code.trim()),
        None => password.to_owned(),
    }
}

pub async fn authenticate(
    client: &Client,
    username: &str,
    password: &str,
    two_factor_code: Option<&str>,
) -> Result<MinecraftAccount, MinecraftAuthError> {
    let client_token = Uuid::new_v4().simple().to_string();
    let password = password_with_two_factor(password, two_factor_code);
    let mut response = send(
        MinecraftAuthStep::ElyByAuthenticate,
        client.post(format!("{AUTH_SERVER}/auth/authenticate")).json(&json!({
            "agent": { "name": "Minecraft", "version": 1 },
            "username": username,
            "password": password,
            "clientToken": client_token.clone(),
            "requestUser": true
        })),
    ).await?;
    if response.client_token.is_empty() {
        response.client_token = client_token;
    }
    account_from_response(&mut response, None)
}

pub async fn refresh(
    client: &Client,
    account: &MinecraftAccount,
) -> Result<MinecraftAccount, MinecraftAuthError> {
    let mut response = send(
        MinecraftAuthStep::ElyByRefresh,
        client.post(format!("{AUTH_SERVER}/auth/refresh")).json(&json!({
            "accessToken": account.access_token,
            "clientToken": account.refresh_token,
            "requestUser": true
        })),
    ).await?;
    account_from_response(&mut response, Some(account))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_factor_code_is_appended_in_elyby_format() {
        assert_eq!(
            password_with_two_factor("secret", Some(" 123456 ")),
            "secret:123456"
        );
        assert_eq!(password_with_two_factor("secret", None), "secret");
        assert_eq!(password_with_two_factor("secret", Some("  ")), "secret");
    }

    #[test]
    fn refresh_without_profile_fields_keeps_the_saved_profile_and_client_token() {
        let original = MinecraftAccount {
            id: Uuid::parse_str("12345678-1234-1234-1234-123456789012").unwrap(),
            username: "Player".into(),
            access_token: "old-access".into(),
            refresh_token: "stable-client".into(),
            expires: Utc::now(),
            kind: AccountKind::ElyBy,
            signed_out: false,
        };
        let mut response = AuthResponse {
            access_token: "new-access".into(),
            client_token: String::new(),
            selected_profile: None,
            available_profiles: Vec::new(),
        };

        let refreshed = account_from_response(&mut response, Some(&original)).expect("refresh");
        assert_eq!(refreshed.id, original.id);
        assert_eq!(refreshed.username, original.username);
        assert_eq!(refreshed.access_token, "new-access");
        assert_eq!(refreshed.refresh_token, "stable-client");
    }

    #[test]
    fn account_kind_is_elyby_and_client_token_is_kept_for_refresh() {
        let mut response = AuthResponse {
            access_token: "access".into(),
            client_token: "client".into(),
            selected_profile: Some(Profile {
                id: "12345678123412341234123456789012".into(),
                name: "Player".into(),
            }),
            available_profiles: Vec::new(),
        };
        let account = account_from_response(&mut response, None).expect("profile");
        assert_eq!(account.kind, AccountKind::ElyBy);
        assert_eq!(account.username, "Player");
        assert_eq!(account.access_token, "access");
        assert_eq!(account.refresh_token, "client");
    }
}
