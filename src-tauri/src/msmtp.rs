use lettre::message::{Attachment, Message, MultiPart, SinglePart};
use serde::Deserialize;
use std::fs;
use std::path::Path;
use std::process::Command;

// --- RAW NOTMUCH MODELS ---

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentPayload {
    pub path: String,              // Chemin absolu vers le fichier
    pub mime_type: Option<String>, // Optionnel: ex "application/pdf"
    pub is_part: bool,
    pub part_id: i16,
    pub message_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailPayload {
    pub from: String, // Adresse d'expédition
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: String,
    pub body: String,
    pub is_html: bool,
    pub attachments: Vec<AttachmentPayload>,
    pub account: Option<String>, // Optionnel: pour passer `-a <compte>` à msmtp
    pub sent_folder: String,
}

pub struct MSMTPWrapper;

impl MSMTPWrapper {
    /// Builds the message and sends it, or queues it in the outbox when msmtp
    /// cannot reach the server.
    pub async fn send_email(payload: EmailPayload) -> Result<crate::outbox::Delivery, String> {
        // 1. Initialisation du constructeur de mail
        let subject = payload.subject.clone();
        let mut builder = Message::builder().subject(payload.subject);

        if !payload.from.is_empty() {
            builder = builder.from(
                payload
                    .from
                    .parse()
                    .map_err(|e| format!("'From' invalide: {}", e))?,
            )
        }

        for addr in payload.to {
            builder = builder.to(addr.parse().map_err(|e| format!("'To' invalide: {}", e))?);
        }
        for addr in payload.cc {
            builder = builder.cc(addr.parse().map_err(|e| format!("'Cc' invalide: {}", e))?);
        }
        for addr in payload.bcc {
            builder = builder.bcc(addr.parse().map_err(|e| format!("'Bcc' invalide: {}", e))?);
        }

        // 2. Construction du corps (HTML ou texte brut)
        let body_part = if payload.is_html {
            SinglePart::html(payload.body)
        } else {
            SinglePart::plain(payload.body)
        };

        let mut multipart = MultiPart::mixed().singlepart(body_part);

        // 3. Ajout des pièces jointes
        for att in payload.attachments {
            let path = Path::new(&att.path);
            let file_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("fichier_joint")
                .to_string();

            // On utilise std::fs directement en Rust. Cela contourne les restrictions
            // de sécurité du frontend (Tauri fs scope), ce qui est idéal ici.
            if !att.is_part {
                let content = fs::read(path)
                    .map_err(|e| format!("Erreur de lecture de la PJ ({}): {}", file_name, e))?;

                let mime_type = att
                    .mime_type
                    .unwrap_or_else(|| "application/octet-stream".to_string())
                    .parse()
                    .map_err(|_| format!("Type MIME invalide pour {}", file_name))?;

                let attachment = Attachment::new(file_name).body(content, mime_type);
                multipart = multipart.singlepart(attachment);
            } else {
                let output = Command::new("notmuch")
                    .args([
                        "show",
                        "--format=raw",
                        &format!("--part={}", att.part_id),
                        &format!("id:{}", att.message_id),
                    ])
                    .output()
                    .map_err(|e| format!("Erreur lors de l'appel à notmuch: {}", e))?;

                if output.status.success() {
                    let content = output.stdout;
                    let mime_type = att
                        .mime_type
                        .unwrap_or_else(|| "application/octet-stream".to_string())
                        .parse()
                        .map_err(|_| format!("Type MIME invalide pour {}", file_name))?;

                    let attachment = Attachment::new(file_name).body(content, mime_type);
                    multipart = multipart.singlepart(attachment);
                }
            }
        }

        // 4. Génération du message MIME brut
        let email = builder
            .multipart(multipart)
            .map_err(|e| format!("Erreur de construction du mail: {}", e))?;

        let recipients = crate::outbox::envelope_of(&email);
        crate::outbox::deliver(
            &email.formatted(),
            payload.account.as_deref(),
            &recipients,
            &payload.sent_folder,
            &subject,
        )
    }

    /// iTIP reply to an invitation: multipart/alternative with a short text and an
    /// inline `text/calendar; method=REPLY` part (what Zimbra and Outlook send).
    // Every argument is a distinct part of the reply (headers, texts, account):
    // a struct would only rename them.
    #[allow(clippy::too_many_arguments)]
    pub fn send_ics_reply(
        from: &str,
        to: &str,
        in_reply_to: &str,
        subject: &str,
        body: &str,
        ics: &str,
        account: Option<String>,
        sent_folder: &str,
    ) -> Result<bool, String> {
        use lettre::message::header::ContentType;
        let email = Message::builder()
            .from(from.parse().map_err(|e| format!("'From' invalide ({from}): {e}"))?)
            .to(to.parse().map_err(|e| format!("Organisateur invalide ({to}): {e}"))?)
            .in_reply_to(format!("<{in_reply_to}>"))
            .subject(subject)
            .multipart(
                MultiPart::alternative()
                    .singlepart(SinglePart::plain(body.to_string()))
                    .singlepart(
                        SinglePart::builder()
                            .header(
                                ContentType::parse("text/calendar; method=REPLY; charset=UTF-8")
                                    .map_err(|e| e.to_string())?,
                            )
                            .body(ics.to_string()),
                    ),
            )
            .map_err(|e| format!("Erreur de construction de la réponse: {e}"))?;
        let recipients = crate::outbox::envelope_of(&email);
        let delivery = crate::outbox::deliver(&email.formatted(), account.as_deref(), &recipients, sent_folder, subject)?;
        Ok(delivery == crate::outbox::Delivery::Sent)
    }

    pub async fn send_ics_email(
        to_addresses: Vec<String>,
        subject: &str,
        body: &str,
        ics_content: &str,
        from: &str,
        account: Option<String>,
        sentfolder: &str,
    ) -> Result<(), String> {
        // 1. Démarrer la construction de l'e-mail
        let mut builder = Message::builder()
            .from(from.parse().map_err(|e| format!("'From' invalide ({from}): {e}"))?)
            .subject(subject);

        // Ajouter tous les destinataires (lettre gère "Nom <email@domaine.com>" ou juste "email@domaine.com")
        for addr in to_addresses {
            let parsed_addr = addr
                .parse()
                .map_err(|_| format!("Adresse invalide: {}", addr))?;
            builder = builder.to(parsed_addr);
        }

        // 2. Créer l'e-mail Multipart (Texte + Fichier ICS)
        // Le Content-Type text/calendar; method=REQUEST permet aux clients mail (Outlook/Gmail)
        // d'afficher directement les boutons "Accepter" ou "Refuser".
        let email = builder
            .multipart(
                MultiPart::mixed()
                    .singlepart(SinglePart::plain(body.to_string()))
                    .singlepart(Attachment::new(String::from("invite.ics")).body(
                        ics_content.to_string(),
                        "text/calendar; method=REQUEST".parse().unwrap(),
                    )),
            )
            .map_err(|e| format!("Erreur de construction de l'email: {}", e))?;

        let recipients = crate::outbox::envelope_of(&email);
        crate::outbox::deliver(&email.formatted(), account.as_deref(), &recipients, sentfolder, subject)?;
        Ok(())
    }
}
