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
        Self::chat(
            "Tu es un assistant expert pour aider à la rédaction et l'analyse d'e-mails. Réponds de manière concise, professionnelle, et respecte la langue demandée.",
            &format!("Contexte de l'e-mail original :\n---\n{}\n---\n\nMa demande : {}", context, prompt),
            &api_url,
            &api_key,
            model,
            0.7,
        )
        .await
    }

    /// One chat completion (OpenAI-compatible API): system + user message.
    pub async fn chat(
        system: &str,
        user: &str,
        api_url: &str,
        api_key: &str,
        model: String,
        temperature: f32,
    ) -> Result<String, String> {
        let api_url = api_url.to_string();
        let api_key = api_key.to_string();
        let client = Client::new();
        let messages = vec![
            ChatMessage { role: "system".to_string(), content: system.to_string() },
            ChatMessage { role: "user".to_string(), content: user.to_string() },
        ];

        let request_body = ChatRequest {
            model,
            messages,
            temperature,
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

/// The JSON value in a model answer: bare, in a ```json fence, or surrounded by text.
pub fn extract_json(answer: &str) -> Result<serde_json::Value, String> {
    let text = answer.trim();
    if let Ok(v) = serde_json::from_str(text) {
        return Ok(v);
    }
    // First '{' or '[' to the matching last '}' or ']'.
    let start = text.find(|c| c == '{' || c == '[');
    let end = text.rfind(|c| c == '}' || c == ']');
    if let (Some(start), Some(end)) = (start, end) {
        if start < end {
            if let Ok(v) = serde_json::from_str(&text[start..=end]) {
                return Ok(v);
            }
        }
    }
    let excerpt: String = text.chars().take(EXCERPT_LEN).collect();
    Err(format!("La réponse de l'IA n'est pas du JSON valide : {excerpt}"))
}

/// Strings of `answer[key]` (or of the answer itself when it is an array):
/// trimmed, non-empty, without duplicates, at most `max`.
pub fn string_list(answer: &serde_json::Value, key: &str, max: usize) -> Result<Vec<String>, String> {
    let list = answer
        .get(key)
        .or(Some(answer))
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("La réponse de l'IA ne contient pas de liste « {key} »."))?;
    let mut out: Vec<String> = Vec::new();
    for item in list {
        let text = item
            .as_str()
            .map(str::to_string)
            .or_else(|| item.get("text").and_then(|t| t.as_str()).map(str::to_string))
            .unwrap_or_default();
        let text = text.trim().to_string();
        if !text.is_empty() && !out.contains(&text) && out.len() < max {
            out.push(text);
        }
    }
    if out.is_empty() {
        return Err("L'IA n'a proposé aucune réponse.".to_string());
    }
    Ok(out)
}

pub const QUICK_REPLIES_SYSTEM: &str = "Tu proposes des réponses courtes à un e-mail. \
Réponds UNIQUEMENT avec un objet JSON de la forme {\"replies\": [\"…\", \"…\", \"…\"]}, sans texte autour. \
Exactement 3 réponses, chacune d'une à deux phrases, prêtes à envoyer, dans la langue de l'e-mail, \
au ton adapté (tutoiement ou vouvoiement comme l'expéditeur). Varie-les : une acceptation ou un accord, \
une demande de précision, un report ou un refus poli. Pas de formule de politesse finale ni de signature.";

/// Tags managed by notmuch, the sync or this app: never suggested.
const SYSTEM_TAGS: &[&str] = &[
    "inbox", "unread", "new", "sent", "replied", "passed", "draft", "flagged", "attachment",
    "signed", "encrypted", "deleted", "spam", "outbox", "lists", "todo",
];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagSuggestion {
    pub tag: String,
    /// Already used in the database (otherwise it will be created).
    pub existing: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskSuggestion {
    pub title: String,
    /// Free text understood by Remember The Milk, e.g. "vendredi 18:00".
    pub due: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventSuggestion {
    pub summary: String,
    /// Local `YYYY-MM-DDTHH:MM`.
    pub start: String,
    pub end: Option<String>,
    pub location: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadSuggestions {
    pub tags: Vec<TagSuggestion>,
    pub task: Option<TaskSuggestion>,
    pub event: Option<EventSuggestion>,
}

/// Lowercase, spaces to '-', only letters, digits, '-', '_', '/', '.'.
fn normalize_tag(raw: &str) -> Option<String> {
    let tag: String = raw
        .trim()
        .trim_start_matches(['+', '#'])
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-");
    let valid = !tag.is_empty()
        && tag.chars().count() <= 30
        && tag.chars().all(|c| c.is_alphanumeric() || "-_/.".contains(c));
    valid.then_some(tag)
}

/// `YYYY-MM-DDTHH:MM` (seconds dropped), as a datetime-local input expects.
fn local_datetime(raw: &str) -> Option<String> {
    let s = raw.trim().replace(' ', "T");
    let b = s.as_bytes();
    let ok = s.len() >= 16
        && b[4] == b'-' && b[7] == b'-' && b[10] == b'T' && b[13] == b':'
        && s[..16].chars().enumerate().all(|(i, c)| [4, 7, 10, 13].contains(&i) || c.is_ascii_digit());
    ok.then(|| s[..16].to_string())
}

fn text_field(v: &serde_json::Value, key: &str) -> Option<String> {
    v.get(key).and_then(|x| x.as_str()).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

/// Validates the model's answer: unknown shapes are dropped rather than failing.
pub fn parse_thread_suggestions(
    answer: &serde_json::Value,
    known_tags: &[String],
    current_tags: &[String],
) -> ThreadSuggestions {
    let mut tags: Vec<TagSuggestion> = Vec::new();
    for raw in answer.get("tags").and_then(|t| t.as_array()).into_iter().flatten() {
        let Some(tag) = raw.as_str().and_then(normalize_tag) else { continue };
        let skip = SYSTEM_TAGS.contains(&tag.as_str())
            || tag.starts_with("lists/")
            || tag.starts_with("invitation-")
            || current_tags.contains(&tag)
            || tags.iter().any(|t| t.tag == tag);
        if !skip && tags.len() < 5 {
            tags.push(TagSuggestion { existing: known_tags.contains(&tag), tag });
        }
    }
    let task = answer.get("task").filter(|t| t.is_object()).and_then(|t| {
        Some(TaskSuggestion { title: text_field(t, "title")?, due: text_field(t, "due") })
    });
    let event = answer.get("event").filter(|e| e.is_object()).and_then(|e| {
        let start = local_datetime(&text_field(e, "start")?)?;
        let end = text_field(e, "end").and_then(|x| local_datetime(&x)).filter(|x| *x > start);
        Some(EventSuggestion { summary: text_field(e, "summary")?, start, end, location: text_field(e, "location") })
    });
    ThreadSuggestions { tags, task, event }
}

pub fn thread_suggestions_system(today: &str, known_tags: &[String]) -> String {
    format!(
        "Tu aides à trier des e-mails. Nous sommes le {today}. À partir du fil ci-dessous, réponds UNIQUEMENT avec un objet JSON :\n\
{{\"tags\": [\"…\"], \"task\": {{\"title\": \"…\", \"due\": \"…\"}} ou null, \"event\": {{\"summary\": \"…\", \"start\": \"AAAA-MM-JJTHH:MM\", \"end\": \"AAAA-MM-JJTHH:MM\", \"location\": \"…\"}} ou null}}\n\
- tags : 0 à 3 tags courts en minuscules, sans espaces ; réutilise en priorité ces tags existants : {}.\n\
- task : seulement si le fil me demande clairement une action ; titre à l'infinitif, court ; due en texte libre (ex. « vendredi 18:00 ») ou null.\n\
- event : seulement si le fil propose une réunion ou un rendez-vous avec une date précise ; heures locales.\n\
N'invente rien : en cas de doute, null ou liste vide.",
        if known_tags.is_empty() { "(aucun)".to_string() } else { known_tags.join(", ") }
    )
}

/// One unread thread as sent to the model.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadDigest {
    pub id: String,
    pub subject: String,
    pub from: String,
    pub date: String,
    pub excerpt: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadSummary {
    pub id: String,
    pub summary: String,
    /// high, normal or low.
    pub priority: String,
}

/// Rough text of an HTML body for the prompt: tags, styles and scripts dropped,
/// common entities decoded, whitespace collapsed.
pub fn html_to_text(html: &str) -> String {
    let lower = html.to_lowercase();
    let mut out = String::with_capacity(html.len() / 2);
    let mut i = 0;
    while i < html.len() {
        if lower[i..].starts_with("<style") || lower[i..].starts_with("<script") {
            let close = if lower[i..].starts_with("<style") { "</style>" } else { "</script>" };
            i = lower[i..].find(close).map(|p| i + p + close.len()).unwrap_or(html.len());
            continue;
        }
        let c = html[i..].chars().next().unwrap();
        if c == '<' {
            i = html[i..].find('>').map(|p| i + p + 1).unwrap_or(html.len());
            out.push(' ');
            continue;
        }
        out.push(c);
        i += c.len_utf8();
    }
    let decoded = out
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn shorten(text: &str, max_chars: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max_chars {
        flat
    } else {
        flat.chars().take(max_chars).collect::<String>() + "…"
    }
}

pub const INBOX_SUMMARY_SYSTEM: &str = "Tu fais le point sur des e-mails non lus. Pour chaque fil, \
écris UNE phrase courte (20 mots max) qui dit de quoi il s'agit et ce qui est attendu de moi, dans la langue du fil, \
et une priorité : \"high\" (action ou réponse attendue rapidement, personne qui m'écrit directement, échéance proche), \
\"normal\", ou \"low\" (newsletter, notification automatique, information sans action). \
Réponds UNIQUEMENT avec un objet JSON {\"items\": [{\"id\": \"…\", \"summary\": \"…\", \"priority\": \"high|normal|low\"}]} \
reprenant exactement les id fournis.";

pub fn inbox_summary_prompt(today: &str, threads: &[ThreadDigest]) -> String {
    let mut out = format!("Nous sommes le {today}.\n");
    for t in threads {
        out.push_str(&format!(
            "\n[id: {}]\nDe : {}\nDate : {}\nObjet : {}\nExtrait : {}\n",
            t.id, t.from, t.date, t.subject, t.excerpt
        ));
    }
    out
}

/// Keeps known ids only (once), normalizes priorities, and sorts high → low,
/// then in the order the threads were given.
pub fn parse_inbox_summary(answer: &serde_json::Value, ids: &[String]) -> Result<Vec<ThreadSummary>, String> {
    let items = answer
        .get("items")
        .or(Some(answer))
        .and_then(|v| v.as_array())
        .ok_or("La réponse de l'IA ne contient pas de liste « items ».")?;
    let mut out: Vec<ThreadSummary> = Vec::new();
    for item in items {
        let id = item.get("id").and_then(|v| v.as_str()).map(|s| s.trim().trim_start_matches("thread:").to_string());
        let Some(id) = id.filter(|id| ids.contains(id) && !out.iter().any(|o| &o.id == id)) else { continue };
        let Some(summary) = text_field(item, "summary") else { continue };
        let priority = match text_field(item, "priority").unwrap_or_default().to_lowercase().as_str() {
            "high" | "haute" | "élevée" | "urgent" => "high",
            "low" | "basse" | "faible" => "low",
            _ => "normal",
        };
        out.push(ThreadSummary { id, summary: shorten(&summary, 300), priority: priority.to_string() });
    }
    if out.is_empty() {
        return Err("L'IA n'a résumé aucun des fils demandés.".to_string());
    }
    let rank = |p: &str| match p { "high" => 0, "normal" => 1, _ => 2 };
    let pos = |id: &str| ids.iter().position(|x| x == id).unwrap_or(usize::MAX);
    out.sort_by_key(|s| (rank(&s.priority), pos(&s.id)));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_json_accepts_bare_fenced_and_wrapped_answers() {
        let v = extract_json(r#"{"replies": ["Oui"]}"#).unwrap();
        assert_eq!(v["replies"][0], "Oui");
        let fenced = "```json\n{\"replies\": [\"Merci\"]}\n```";
        assert_eq!(extract_json(fenced).unwrap()["replies"][0], "Merci");
        let chatty = "Voici mes propositions : [\"A\", \"B\"] J'espère que cela aide.";
        assert_eq!(extract_json(chatty).unwrap()[1], "B");
        let err = extract_json("Désolé, je ne peux pas.").unwrap_err();
        assert!(err.contains("pas du JSON valide") && err.contains("Désolé"), "{err}");
    }

    #[test]
    fn thread_suggestions_are_validated_and_normalized() {
        let known = vec!["projet-x".to_string(), "admin".to_string()];
        let current = vec!["admin".to_string()];
        let answer = serde_json::json!({
            "tags": ["Projet X", "inbox", "#admin", "lists/foo", "Budget 2027", "projet-x", "a b c d e f g h i j k l m n o p", "x<y"],
            "task": {"title": "  Relire le rapport ", "due": "vendredi 18:00"},
            "event": {"summary": "Point projet", "start": "2026-12-18 16:00:00", "end": "2026-12-18T15:00", "location": ""}
        });
        let s = parse_thread_suggestions(&answer, &known, &current);
        assert_eq!(
            s.tags,
            vec![
                TagSuggestion { tag: "projet-x".into(), existing: true },
                TagSuggestion { tag: "budget-2027".into(), existing: false },
            ]
        );
        assert_eq!(s.task, Some(TaskSuggestion { title: "Relire le rapport".into(), due: Some("vendredi 18:00".into()) }));
        // End before start is dropped; empty location becomes None.
        assert_eq!(
            s.event,
            Some(EventSuggestion { summary: "Point projet".into(), start: "2026-12-18T16:00".into(), end: None, location: None })
        );

        let empty = parse_thread_suggestions(&serde_json::json!({"tags": "x", "task": null, "event": {"summary": "R", "start": "demain"}}), &known, &[]);
        assert_eq!(empty, ThreadSuggestions { tags: vec![], task: None, event: None });
    }

    #[test]
    fn html_to_text_drops_markup_styles_and_decodes_entities() {
        let html = "<html><style>p{color:red}</style><p>Bonjour&nbsp;<b>Bob</b>,</p><script>x()</script><p>A &amp; B &lt;ok&gt;</p></html>";
        assert_eq!(html_to_text(html), "Bonjour Bob , A & B <ok>");
        assert_eq!(shorten("un  deux\ntrois", 50), "un deux trois");
        assert_eq!(shorten("abcdef", 3), "abc…");
    }

    #[test]
    fn inbox_summary_keeps_known_ids_and_sorts_by_priority_then_order() {
        let ids: Vec<String> = ["t1", "t2", "t3", "t4"].iter().map(|s| s.to_string()).collect();
        let answer = serde_json::json!({"items": [
            {"id": "t1", "summary": "Newsletter du labo.", "priority": "low"},
            {"id": "thread:t2", "summary": "Alice attend ta relecture vendredi.", "priority": "HIGH"},
            {"id": "t9", "summary": "Inventé", "priority": "high"},
            {"id": "t3", "summary": "Point d'info.", "priority": "medium"},
            {"id": "t2", "summary": "Doublon", "priority": "low"},
            {"id": "t4", "summary": "  ", "priority": "high"}
        ]});
        let out = parse_inbox_summary(&answer, &ids).unwrap();
        let got: Vec<_> = out.iter().map(|s| (s.id.as_str(), s.priority.as_str())).collect();
        assert_eq!(got, [("t2", "high"), ("t3", "normal"), ("t1", "low")]);
        assert_eq!(out[0].summary, "Alice attend ta relecture vendredi.");
        assert!(parse_inbox_summary(&serde_json::json!({"items": []}), &ids).is_err());

        let digest = ThreadDigest { id: "t1".into(), subject: "S".into(), from: "A".into(), date: "d".into(), excerpt: "E".into() };
        let prompt = inbox_summary_prompt("lundi", &[digest]);
        assert!(prompt.contains("[id: t1]") && prompt.contains("Extrait : E"));
    }

    #[test]
    fn string_list_cleans_dedupes_and_caps() {
        let v = serde_json::json!({"replies": ["  Oui, merci. ", "", "Oui, merci.", {"text": "Pouvez-vous préciser ?"}, 3, "Plus tard", "En trop"]});
        assert_eq!(string_list(&v, "replies", 3).unwrap(), ["Oui, merci.", "Pouvez-vous préciser ?", "Plus tard"]);
        let bare = serde_json::json!(["Un"]);
        assert_eq!(string_list(&bare, "replies", 3).unwrap(), ["Un"]);
        assert!(string_list(&serde_json::json!({"replies": []}), "replies", 3).is_err());
        assert!(string_list(&serde_json::json!({"other": 1}), "replies", 3).is_err());
    }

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

/// System prompt turning a request in plain words into a notmuch query.
pub fn natural_search_system(today: &str, known_tags: &[String]) -> String {
    format!(
        "Tu traduis une demande de recherche d'e-mails en requête notmuch. Nous sommes le {today}.\n\
Syntaxe disponible :\n\
- from:alice, to:bob@x.org, subject:\"mot ou phrase\", body:mot, mot (texte libre)\n\
- tag:unread, tag:inbox, tag:flagged, tag:sent, tag:attachment, tag:<étiquette>\n\
- attachment:*.pdf (pièce jointe nommée), mimetype:application/pdf\n\
- date:2026-11.. (depuis), date:..2026-11-30 (jusqu'à), date:2026-11-01..2026-11-30, date:7d.., date:1M.., date:1y.., date:yesterday.., date:this_week, date:last_month, date:today\n\
- and, or, not, parenthèses.\n\
Étiquettes existantes : {tags}.\n\
N'invente pas d'étiquette absente de la liste ; préfère from:, subject: et le texte libre.\n\
Réponds uniquement en JSON : {{\"query\": \"…\", \"explanation\": \"une phrase en français\"}}.",
        tags = if known_tags.is_empty() { "(aucune)".to_string() } else { known_tags.join(", ") }
    )
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct NaturalSearch {
    pub query: String,
    pub explanation: String,
}

/// The query of a model answer, checked before it is shown: one line, at most
/// 500 characters, balanced quotes and parentheses.
pub fn parse_natural_search(answer: &serde_json::Value) -> Result<NaturalSearch, String> {
    let raw = answer.get("query").and_then(|q| q.as_str()).unwrap_or("").trim();
    let query = raw
        .strip_prefix("notmuch search")
        .unwrap_or(raw)
        .trim()
        .trim_matches('`')
        .trim()
        .to_string();
    if query.is_empty() {
        return Err("L'IA n'a proposé aucune requête.".into());
    }
    if query.chars().count() > 500 || query.chars().any(char::is_control) {
        return Err("La requête proposée par l'IA est invalide.".into());
    }
    if query.matches('"').count() % 2 != 0 {
        return Err(format!("Guillemets non fermés dans la requête proposée : {query}"));
    }
    let mut depth = 0i32;
    for c in query.chars() {
        depth += match c { '(' => 1, ')' => -1, _ => 0 };
        if depth < 0 {
            break;
        }
    }
    if depth != 0 {
        return Err(format!("Parenthèses déséquilibrées dans la requête proposée : {query}"));
    }
    let explanation = answer.get("explanation").and_then(|e| e.as_str()).unwrap_or("").trim().to_string();
    Ok(NaturalSearch { query, explanation })
}

#[cfg(test)]
mod natural_search_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn queries_are_checked() {
        let ok = parse_natural_search(&json!({"query": "notmuch search `from:alice and attachment:*.pdf and date:last_month`", "explanation": "PDF d'Alice"})).unwrap();
        assert_eq!(ok, NaturalSearch { query: "from:alice and attachment:*.pdf and date:last_month".into(), explanation: "PDF d'Alice".into() });
        assert!(parse_natural_search(&json!({"query": " "})).is_err());
        assert!(parse_natural_search(&json!({"query": "subject:\"budget"})).is_err());
        assert!(parse_natural_search(&json!({"query": "(from:a or from:b"})).is_err());
        assert!(parse_natural_search(&json!({"query": ")from:a("})).is_err());
        assert!(parse_natural_search(&json!({"query": "from:a\nrm"})).is_err());
        assert!(parse_natural_search(&json!({"query": "x".repeat(501)})).is_err());
        assert_eq!(parse_natural_search(&json!({"query": "tag:unread"})).unwrap().explanation, "");
        let system = natural_search_system("2026-12-16", &["rba".into()]);
        assert!(system.contains("2026-12-16") && system.contains("Étiquettes existantes : rba."));
    }
}

/// Text of an HTML body for a translation: tags dropped but paragraphs, line
/// breaks and list items kept, entities decoded.
pub fn html_to_paragraphs(html: &str) -> String {
    const BLOCKS: [&str; 11] = ["br", "p", "/p", "div", "/div", "li", "tr", "/tr", "blockquote", "/blockquote", "hr"];
    let lower = html.to_lowercase();
    let mut out = String::with_capacity(html.len() / 2);
    let mut i = 0;
    while i < html.len() {
        if lower[i..].starts_with("<style") || lower[i..].starts_with("<script") {
            let close = if lower[i..].starts_with("<style") { "</style>" } else { "</script>" };
            i = lower[i..].find(close).map(|p| i + p + close.len()).unwrap_or(html.len());
            continue;
        }
        let c = html[i..].chars().next().unwrap();
        if c == '<' {
            let end = html[i..].find('>').map(|p| i + p + 1).unwrap_or(html.len());
            let name: String = lower[i + 1..end]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '/')
                .collect();
            let heading = name.trim_start_matches('/').len() == 2 && name.trim_start_matches('/').starts_with('h')
                && name.ends_with(|c: char| c.is_ascii_digit());
            out.push(if BLOCKS.contains(&name.as_str()) || heading { '\n' } else { ' ' });
            if name == "li" {
                out.push_str("- ");
            }
            i = end;
            continue;
        }
        out.push(c);
        i += c.len_utf8();
    }
    let decoded = out
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    tidy_lines(&decoded)
}

/// Spaces collapsed in each line, at most one empty line in a row, trimmed.
fn tidy_lines(text: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() && lines.last().map_or(true, |l| l.is_empty()) {
            continue;
        }
        lines.push(line);
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

/// Splits a text into pieces of at most `max_chars`, between paragraphs when
/// possible, else between lines, else between words.
pub fn split_chunks(text: &str, max_chars: usize) -> Vec<String> {
    fn pieces(text: &str, max: usize, seps: &[&str]) -> Vec<String> {
        if text.chars().count() <= max {
            return vec![text.to_string()];
        }
        let Some((sep, rest)) = seps.split_first() else {
            // A single word longer than `max`: cut it.
            let chars: Vec<char> = text.chars().collect();
            return chars.chunks(max).map(|c| c.iter().collect()).collect();
        };
        let mut out: Vec<String> = Vec::new();
        let mut current = String::new();
        for part in text.split(sep) {
            for part in pieces(part, max, rest) {
                let joined = current.chars().count() + sep.chars().count() + part.chars().count();
                if !current.is_empty() && joined > max {
                    out.push(std::mem::take(&mut current));
                }
                if !current.is_empty() {
                    current.push_str(sep);
                }
                current.push_str(&part);
            }
        }
        if !current.is_empty() {
            out.push(current);
        }
        out
    }
    pieces(text.trim(), max_chars.max(1), &["\n\n", "\n", " "])
        .into_iter()
        .filter(|c| !c.trim().is_empty())
        .collect()
}

pub fn translate_system(language: &str) -> String {
    format!(
        "Tu traduis des e-mails en {language}. Traduis fidèlement le texte fourni, qui peut être \
un morceau d'un message plus long. Garde les paragraphes, les listes, les noms propres, les \
adresses, les liens et les nombres. Un passage déjà en {language} est recopié tel quel. \
Réponds uniquement par la traduction, sans introduction ni commentaire."
    )
}

/// The translation in a model answer, without a surrounding ``` fence.
pub fn clean_translation(answer: &str) -> String {
    let text = answer.trim();
    let text = match text.strip_prefix("```") {
        Some(rest) => {
            let body = rest.split_once('\n').map_or("", |(_, b)| b);
            body.strip_suffix("```").unwrap_or(body)
        }
        None => text,
    };
    text.trim().to_string()
}

#[cfg(test)]
mod translate_tests {
    use super::*;

    #[test]
    fn html_keeps_paragraphs() {
        let html = "<style>p{}</style><h2>Ordre&nbsp;du jour</h2><p>Bonjour,</p><ul><li>Budget</li><li>Planning</li></ul><div>Cordialement<br>Alice &amp; Bob</div>";
        assert_eq!(html_to_paragraphs(html), "Ordre du jour\n\nBonjour,\n\n- Budget\n- Planning\nCordialement\nAlice & Bob");
        assert_eq!(tidy_lines("a  b\n\n\n\nc\n\n"), "a b\n\nc");
    }

    #[test]
    fn chunks_split_on_boundaries() {
        assert_eq!(split_chunks("  court  ", 100), ["court"]);
        let text = format!("{}\n\n{}\n\n{}", "a".repeat(40), "b".repeat(40), "c".repeat(40));
        let chunks = split_chunks(&text, 90);
        assert_eq!(chunks, [format!("{}\n\n{}", "a".repeat(40), "b".repeat(40)), "c".repeat(40)]);
        // A long paragraph: split between lines, then words, then inside a word.
        let long = (0..30).map(|i| format!("mot{i}")).collect::<Vec<_>>().join(" ");
        let chunks = split_chunks(&long, 20);
        assert!(chunks.iter().all(|c| c.chars().count() <= 20), "{chunks:?}");
        assert_eq!(chunks.join(" "), long);
        assert_eq!(split_chunks(&"é".repeat(25), 10).len(), 3);
        assert!(split_chunks("\n\n  \n", 10).is_empty());
    }

    #[test]
    fn translation_answers_are_cleaned() {
        assert_eq!(clean_translation("```text\nBonjour\n```"), "Bonjour");
        assert_eq!(clean_translation("  Bonjour  "), "Bonjour");
        assert!(translate_system("anglais").contains("en anglais"));
    }
}
