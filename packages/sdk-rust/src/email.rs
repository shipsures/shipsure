//! `email`: send from a template. Locally the rendered message is appended
//! to `PLATFORM_LOCAL_DIR/outbox/email.jsonl` instead of being sent, so a
//! developer (or a test) can open the link in a verification email.

use std::{collections::HashMap, path::PathBuf};

use serde::Serialize;

use crate::{Error, Settings, local::append_outbox};

/// A message template. `{name}` placeholders are filled from the values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailTemplate {
    /// Subject line.
    pub subject: &'static str,
    /// Plain-text body.
    pub text: &'static str,
}

/// A rendered message, as the outbox records it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct EmailMessage {
    /// Sender (`EMAIL_FROM`).
    pub from: String,
    /// Recipient.
    pub to: String,
    /// Subject.
    pub subject: String,
    /// Body.
    pub text: String,
}

/// Fill `{name}` placeholders; unknown placeholders stay as written.
fn render(template: &str, values: &HashMap<&str, &str>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end) if values.contains_key(&after[..end]) => {
                out.push_str(values[&after[..end]]);
                rest = &after[end + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Email sending.
#[derive(Debug, Clone)]
pub struct Email {
    dir: PathBuf,
    from: Option<String>,
}

impl Email {
    pub(crate) fn local(settings: &Settings) -> Self {
        Self {
            dir: settings.local_dir.clone(),
            from: settings.email_from.clone(),
        }
    }

    /// Render `template` with `values` and send it to `to`.
    ///
    /// # Errors
    /// [`Error::Config`] without `EMAIL_FROM`; [`Error::Invalid`] for an
    /// address with a line break or no `@`; [`Error::Io`] if the outbox
    /// cannot be written.
    pub async fn send(
        &self,
        to: &str,
        template: &EmailTemplate,
        values: &HashMap<&str, &str>,
    ) -> Result<EmailMessage, Error> {
        let from = self
            .from
            .clone()
            .ok_or_else(|| Error::Config("EMAIL_FROM".to_owned()))?;
        if !to.contains('@')
            || to.len() > 320
            || to.chars().any(|c| c.is_control() || c.is_whitespace())
        {
            return Err(Error::Invalid("recipient"));
        }
        let message = EmailMessage {
            from,
            to: to.to_owned(),
            subject: render(template.subject, values).replace(['\r', '\n'], " "),
            text: render(template.text, values),
        };
        append_outbox(&self.dir, "email.jsonl", &message).await?;
        Ok(message)
    }

    /// Every message in the local outbox, oldest first (development and
    /// tests).
    ///
    /// # Errors
    /// [`Error::Io`] if the outbox cannot be read.
    pub async fn outbox(&self) -> Result<Vec<EmailMessage>, Error> {
        match tokio::fs::read_to_string(self.dir.join("outbox/email.jsonl")).await {
            Ok(text) => Ok(text
                .lines()
                .filter_map(|l| serde_json::from_str(l).ok())
                .collect()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(Error::Io("outbox", e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WELCOME: EmailTemplate = EmailTemplate {
        subject: "Welcome, {name}",
        text: "Open {link} to continue. {unknown} stays.",
    };

    fn email(dir: &std::path::Path, from: Option<&str>) -> Email {
        Email {
            dir: dir.to_owned(),
            from: from.map(str::to_owned),
        }
    }

    #[test]
    fn renders_placeholders() {
        let values = HashMap::from([("name", "Ada"), ("link", "https://x")]);
        assert_eq!(render(WELCOME.subject, &values), "Welcome, Ada");
        assert_eq!(
            render(WELCOME.text, &values),
            "Open https://x to continue. {unknown} stays."
        );
        assert_eq!(render("{ {name} }", &values), "{ Ada }");
        assert_eq!(render("no close {name", &values), "no close {name");
    }

    #[tokio::test]
    async fn writes_the_rendered_message_to_the_outbox() {
        let dir = tempfile::tempdir().expect("dir");
        let at = '@';
        let from = format!("app{at}example.test");
        let to = format!("ada{at}example.test");
        let e = email(dir.path(), Some(&from));
        let values = HashMap::from([("name", "Ada\r\nBcc: x"), ("link", "https://x")]);
        let sent = e.send(&to, &WELCOME, &values).await.expect("send");
        assert_eq!(sent.subject, "Welcome, Ada  Bcc: x", "no header injection");
        assert_eq!(e.outbox().await.expect("outbox"), vec![sent]);
        for bad in [
            "no-at".to_owned(),
            format!("a{at}b\nc"),
            format!("a b{at}c"),
        ] {
            assert!(e.send(&bad, &WELCOME, &values).await.is_err(), "{bad:?}");
        }
        assert!(matches!(
            email(dir.path(), None).send(&to, &WELCOME, &values).await,
            Err(Error::Config(_))
        ));
        assert!(
            email(&dir.path().join("empty"), None)
                .outbox()
                .await
                .expect("none")
                .is_empty()
        );
    }
}
