//! Compte Unison (e-mail et mot de passe, via Supabase Auth), comme dans l'app Android.
//! Le mot de passe n'est jamais gardé : seuls les jetons le sont, dans un fichier lisible par l'utilisateur seul.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;

/// Le serveur des comptes. La clé « publishable » est faite pour être distribuée : ce sont les règles de la base
/// qui protègent les données.
pub const URL: &str = "https://oyoweptpwkgniigkcdbh.supabase.co";
pub const KEY: &str = "sb_publishable_u46OHm0s-qYBXXLep1ih-g_TJ1EPFyc";

const REFRESH_MARGIN_MS: u64 = 60_000;
/// Page the confirmation email lands on (the `site/` directory of this repository).
const EMAIL_REDIRECT: &str = "https://unison.lthb.fr/auth/confirm/";
/// Privacy policy shown before sign-up.
pub const PRIVACY_URL: &str = "https://unison.lthb.fr/confidentialite/";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub user_id: String,
    pub email: String,
    pub access_token: String,
    pub refresh_token: String,
    /// Fin de validité du jeton d'accès, en millisecondes.
    pub expires_at: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    SignedIn,
    /// Compte créé : il faut cliquer sur le lien reçu par e-mail avant de se connecter.
    ConfirmEmail,
}

pub struct Account {
    path: PathBuf,
    base: String,
    key: String,
    http: reqwest::Client,
    session: Mutex<Option<Session>>,
}

impl Account {
    pub fn new(path: PathBuf) -> Self {
        Self::with_server(path, URL, KEY)
    }

    pub fn with_server(path: PathBuf, base: &str, key: &str) -> Self {
        let session = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok());
        let http = reqwest::Client::builder().timeout(Duration::from_secs(20)).build().unwrap_or_default();
        Self { path, base: base.into(), key: key.into(), http, session: Mutex::new(session) }
    }

    /// L'identifiant du compte connecté, ou None.
    pub async fn user_id(&self) -> Option<String> {
        self.session.lock().await.as_ref().map(|s| s.user_id.clone())
    }

    /// L'adresse du compte connecté, ou None.
    pub async fn email(&self) -> Option<String> {
        self.session.lock().await.as_ref().map(|s| s.email.clone())
    }

    pub async fn sign_in(&self, email: &str, password: &str) -> Result<Outcome, String> {
        self.authenticate("token?grant_type=password", email, password).await
    }

    pub async fn sign_up(&self, email: &str, password: &str) -> Result<Outcome, String> {
        let route = format!("signup?redirect_to={}", urlencoding::encode(EMAIL_REDIRECT));
        self.authenticate(&route, email, password).await
    }

    async fn authenticate(&self, route: &str, email: &str, password: &str) -> Result<Outcome, String> {
        let mut session = self.session.lock().await;
        let (code, body) = self
            .post(route, json!({ "email": email.trim(), "password": password }), None)
            .await
            .map_err(|_| "Serveur injoignable. Vérifie ta connexion.".to_string())?;
        if !(200..300).contains(&code) {
            return Err(explain(code, &body));
        }
        match to_session(&body) {
            Some(s) => {
                save(&self.path, Some(&s));
                *session = Some(s);
                Ok(Outcome::SignedIn)
            }
            None => Ok(Outcome::ConfirmEmail),
        }
    }

    /// Un jeton d'accès valide pour parler à la base, renouvelé s'il expire bientôt. None si l'on n'est pas
    /// connecté, ou si le renouvellement est impossible pour l'instant.
    pub async fn access_token(&self) -> Option<String> {
        let mut session = self.session.lock().await;
        let current = session.clone()?;
        if current.expires_at > now_ms() + REFRESH_MARGIN_MS {
            return Some(current.access_token);
        }
        let (code, body) = self.post("token?grant_type=refresh_token", json!({ "refresh_token": current.refresh_token }), None).await.ok()?;
        if (200..300).contains(&code) {
            let renewed = to_session(&body)?;
            save(&self.path, Some(&renewed));
            let token = renewed.access_token.clone();
            *session = Some(renewed);
            return Some(token);
        }
        // Jeton refusé (compte supprimé, session révoquée) : il faudra se reconnecter.
        if matches!(code, 400 | 401 | 403) {
            save(&self.path, None);
            *session = None;
        }
        None
    }

    /// Déconnecte cet ordinateur. La session est oubliée ici même si le serveur est injoignable.
    pub async fn sign_out(&self) {
        let Some(old) = self.session.lock().await.take() else { return };
        save(&self.path, None);
        let _ = self.post("logout?scope=local", json!({}), Some(&old.access_token)).await;
    }

    /// Deletes the account and everything synced with it (GDPR right to erasure), then forgets it here.
    /// The server function only ever deletes the signed-in account.
    pub async fn delete(&self) -> Result<(), String> {
        let token = self.access_token().await.ok_or("Reconnecte-toi pour supprimer ton compte.")?;
        let mut session = self.session.lock().await;
        let (code, body) = self
            .post("/rest/v1/rpc/delete_my_account", json!({}), Some(&token))
            .await
            .map_err(|_| "Serveur injoignable. Vérifie ta connexion.".to_string())?;
        if !(200..300).contains(&code) {
            return Err(explain(code, &body));
        }
        save(&self.path, None);
        *session = None;
        Ok(())
    }

    /// `route` is relative to the Auth API (`/auth/v1/`), or to the server root when it starts with `/`.
    async fn post(&self, route: &str, body: Value, token: Option<&str>) -> Result<(u16, Value), reqwest::Error> {
        let url = if route.starts_with('/') { format!("{}{route}", self.base) } else { format!("{}/auth/v1/{route}", self.base) };
        let mut req = self.http.post(url).header("apikey", &self.key).json(&body);
        if let Some(t) = token {
            req = req.bearer_auth(t);
        }
        let res = req.send().await?;
        let code = res.status().as_u16();
        Ok((code, res.json().await.unwrap_or(Value::Null)))
    }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// La réponse contient une session seulement si l'adresse est déjà confirmée.
fn to_session(body: &Value) -> Option<Session> {
    let text = |v: &Value| v.as_str().map(str::to_owned);
    Some(Session {
        user_id: text(&body["user"]["id"])?,
        email: text(&body["user"]["email"]).unwrap_or_default(),
        access_token: text(&body["access_token"])?,
        refresh_token: text(&body["refresh_token"])?,
        expires_at: now_ms() + body["expires_in"].as_u64().unwrap_or(3600) * 1000,
    })
}

fn explain(code: u16, body: &Value) -> String {
    match body["error_code"].as_str() {
        Some("invalid_credentials") => "E-mail ou mot de passe incorrect".into(),
        Some("email_not_confirmed") => "Confirme d'abord ton adresse avec le lien reçu par e-mail".into(),
        Some("user_already_exists" | "email_exists") => "Un compte existe déjà avec cet e-mail".into(),
        Some("weak_password") => "Mot de passe trop faible : prends-en un plus long".into(),
        Some("email_address_invalid" | "validation_failed") => "Adresse e-mail ou mot de passe invalide".into(),
        Some("over_email_send_rate_limit" | "over_request_rate_limit") => "Trop d'essais. Réessaie dans quelques minutes.".into(),
        _ => format!("Le serveur a refusé la demande (erreur {code})"),
    }
}

fn save(path: &Path, session: Option<&Session>) {
    let Some(s) = session else {
        let _ = std::fs::remove_file(path);
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let Ok(text) = serde_json::to_string(s) else { return };
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    if let Ok(mut f) = options.open(path) {
        let _ = std::io::Write::write_all(&mut f, text.as_bytes());
    }
}
