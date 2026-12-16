use serde::{Deserialize, Serialize};
use std::time::Duration;
use tauri_plugin_http::reqwest::Client;

// Structures pour formater la requête
#[derive(Serialize)]
struct ChatMessage {
    role: String,
    content: String,
}

#[derive(Serialize)]
struct ChatRequest {
    model: String,
    messages: Vec<ChatMessage>,
    temperature: f32,
}

// Structures pour parser la réponse
#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatMessageResponse,
}

#[derive(Deserialize)]
struct ChatMessageResponse {
    content: String,
}

pub struct LLMWrapper;

impl LLMWrapper {
    pub async fn ask_llm(
        prompt: String,
        context: String,
        api_url: String,
        api_key: String,
        model: String,
    ) -> Result<String, String> {
        // Utilisation du Client de tauri_plugin_http
        let client = Client::new();

        let messages = vec![
        ChatMessage {
            role: "system".to_string(),
            content: "Tu es un assistant expert pour aider à la rédaction et l'analyse d'e-mails. Réponds de manière concise, professionnelle, et respecte la langue demandée.".to_string(),
        },
        ChatMessage {
            role: "user".to_string(),
            content: format!("Contexte de l'e-mail original :\n---\n{}\n---\n\nMa demande : {}", context, prompt),
        },
    ];

        let request_body = ChatRequest {
            model,
            messages,
            temperature: 0.7,
        };

        let resp = client
            .post(&api_url)
            .header("Authorization", format!("Bearer {}", api_key))
            .header("Content-Type", "application/json")
            .timeout(REQUEST_TIMEOUT)
            .body(serde_json::to_string(&request_body).map_err(|e| e.to_string())?)
            .send()
            .await
            .map_err(|e| {
                if e.is_timeout() {
                    format!("L'API n'a pas répondu en {} s.", REQUEST_TIMEOUT.as_secs())
                } else {
                    format!("Erreur de réseau : {}", e)
                }
            })?;

        let status = resp.status().as_u16();
        let content_type = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let final_url = resp.url().to_string();
        let body = resp
            .text()
            .await
            .map_err(|e| format!("Impossible de lire la réponse de l'API : {}", e))?;

        // Compare normalized URLs so encoding differences are not taken for a redirect.
        let requested = tauri_plugin_http::reqwest::Url::parse(&api_url)
            .map(|u| u.to_string())
            .unwrap_or_else(|_| api_url.clone());
        let redirected_to = (final_url != requested).then_some(final_url.as_str());
        parse_chat_response(status, &content_type, redirected_to, &body)
            // Never echo the key back, even if a proxy reflects the request headers.
            .map_err(|e| if api_key.is_empty() { e } else { e.replace(&api_key, "***") })
    }
}

const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
const EXCERPT_LEN: usize = 300;

#[derive(Deserialize)]
struct ApiErrorBody {
    error: ApiError,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ApiError {
    Detailed { message: String },
    Text(String),
}

fn excerpt(body: &str) -> String {
    let one_line: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() > EXCERPT_LEN {
        format!("{}…", one_line.chars().take(EXCERPT_LEN).collect::<String>())
    } else {
        one_line
    }
}

/// Turns an HTTP response of an OpenAI-compatible endpoint into the answer text,
/// or into an error message that says what the server actually sent.
pub(crate) fn parse_chat_response(
    status: u16,
    content_type: &str,
    redirected_to: Option<&str>,
    body: &str,
) -> Result<String, String> {
    let trimmed = body.trim_start();
    let redirect = redirected_to
        .map(|u| format!(" (redirigé vers {})", u))
        .unwrap_or_default();

    let looks_html = content_type.contains("text/html")
        || trimmed.starts_with('<');
    if looks_html {
        return Err(format!(
            "L'API a renvoyé une page HTML au lieu de JSON (HTTP {}){} : authentification SSO ? clé API expirée ou révoquée ?",
            status, redirect
        ));
    }
    if trimmed.is_empty() {
        return Err(format!("L'API a renvoyé une réponse vide (HTTP {}){}.", status, redirect));
    }

    // Error payloads ({"error": {...}} or {"error": "..."}) whatever the status.
    if let Ok(ApiErrorBody { error }) = serde_json::from_str::<ApiErrorBody>(trimmed) {
        let message = match error {
            ApiError::Detailed { message } => message,
            ApiError::Text(text) => text,
        };
        return Err(format!("Erreur de l'API (HTTP {}) : {}", status, message));
    }

    if !(200..300).contains(&status) {
        return Err(format!("Erreur de l'API (HTTP {}) : {}", status, excerpt(trimmed)));
    }

    let response: ChatResponse = serde_json::from_str(trimmed).map_err(|e| {
        format!(
            "Réponse de l'API illisible (HTTP {}, {}) : {} — début de la réponse : {}",
            status,
            if content_type.is_empty() { "type inconnu" } else { content_type },
            e,
            excerpt(trimmed)
        )
    })?;

    response
        .choices
        .into_iter()
        .next()
        .map(|c| c.message.content)
        .ok_or_else(|| "L'API n'a renvoyé aucune réponse (choices vide).".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = r#"{"id":"x","choices":[{"index":0,"message":{"role":"assistant","content":"Résumé du fil"}}]}"#;

    #[test]
    fn returns_first_choice_content() {
        assert_eq!(parse_chat_response(200, "application/json", None, OK).unwrap(), "Résumé du fil");
    }

    #[test]
    fn html_login_page_is_reported_with_redirect() {
        let err = parse_chat_response(
            200,
            "text/html; charset=utf-8",
            Some("https://sso.example.org/login"),
            "<!DOCTYPE html><html><body>Login</body></html>",
        )
        .unwrap_err();
        assert!(err.contains("page HTML") && err.contains("sso.example.org/login"), "{err}");
    }

    #[test]
    fn html_without_content_type_is_detected() {
        let err = parse_chat_response(200, "", None, "\n  <html>").unwrap_err();
        assert!(err.contains("page HTML"), "{err}");
    }

    #[test]
    fn empty_body_is_reported() {
        let err = parse_chat_response(200, "application/json", None, "  ").unwrap_err();
        assert!(err.contains("vide"), "{err}");
    }

    #[test]
    fn api_error_message_is_surfaced() {
        let err = parse_chat_response(401, "application/json", None, r#"{"error":{"message":"Invalid API key","type":"auth"}}"#).unwrap_err();
        assert_eq!(err, "Erreur de l'API (HTTP 401) : Invalid API key");
        let err = parse_chat_response(200, "application/json", None, r#"{"error":"quota exceeded"}"#).unwrap_err();
        assert!(err.contains("quota exceeded"), "{err}");
    }

    #[test]
    fn invalid_json_shows_status_type_and_excerpt() {
        let body = format!("data: {}", "x".repeat(500));
        let err = parse_chat_response(200, "text/event-stream", None, &body).unwrap_err();
        assert!(err.contains("HTTP 200") && err.contains("text/event-stream") && err.contains("data: xxx"), "{err}");
        assert!(err.ends_with('…'), "excerpt should be truncated: {err}");
    }

    #[test]
    fn empty_choices_is_an_error() {
        let err = parse_chat_response(200, "application/json", None, r#"{"choices":[]}"#).unwrap_err();
        assert!(err.contains("choices vide"), "{err}");
    }
}
