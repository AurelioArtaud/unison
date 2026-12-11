//! Le compte face à un faux serveur d'authentification qui répond comme Supabase.
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use unison_net::account::{Account, Outcome};

type Reply = Arc<Mutex<(u16, String)>>;

fn server() -> (String, Reply) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let reply: Reply = Arc::new(Mutex::new((200, String::new())));
    let shared = reply.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            // Lit toute la requête (en-têtes puis corps) avant de répondre.
            let mut request = Vec::new();
            let mut buf = [0u8; 1024];
            loop {
                let n = stream.read(&mut buf).unwrap_or(0);
                request.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&request).to_lowercase();
                if let Some((head, body)) = text.split_once("\r\n\r\n") {
                    let length = head.lines().find_map(|l| l.strip_prefix("content-length: ")).and_then(|v| v.parse().ok()).unwrap_or(0);
                    if body.len() >= length {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            let (code, body) = shared.lock().unwrap().clone();
            let _ = write!(stream, "HTTP/1.1 {code} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
        }
    });
    (url, reply)
}

fn temp(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("unison-account-{}-{name}.json", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

fn tokens(access: &str, expires_in: u64) -> String {
    format!(r#"{{"access_token":"{access}","refresh_token":"r","expires_in":{expires_in},"user":{{"id":"u1","email":"a@b.fr"}}}}"#)
}

#[tokio::test]
async fn sign_in_keeps_the_session_across_restarts_without_the_password() {
    let (url, reply) = server();
    let path = temp("restart");
    *reply.lock().unwrap() = (200, tokens("one", 3600));
    assert_eq!(Account::with_server(path.clone(), &url, "k").sign_in("a@b.fr", "secret123").await, Ok(Outcome::SignedIn));
    assert_eq!(Account::with_server(path.clone(), &url, "k").email().await.as_deref(), Some("a@b.fr"));
    assert!(!std::fs::read_to_string(&path).unwrap().contains("secret123"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    }
}

#[tokio::test]
async fn sign_up_without_a_session_asks_to_confirm_the_email() {
    let (url, reply) = server();
    *reply.lock().unwrap() = (200, r#"{"id":"u1","email":"a@b.fr"}"#.into());
    let account = Account::with_server(temp("confirm"), &url, "k");
    assert_eq!(account.sign_up("a@b.fr", "secret123").await, Ok(Outcome::ConfirmEmail));
    assert_eq!(account.email().await, None);
}

#[tokio::test]
async fn a_wrong_password_is_explained() {
    let (url, reply) = server();
    *reply.lock().unwrap() = (400, r#"{"error_code":"invalid_credentials"}"#.into());
    let account = Account::with_server(temp("wrong"), &url, "k");
    assert_eq!(account.sign_in("a@b.fr", "nope").await, Err("E-mail ou mot de passe incorrect".into()));
}

#[tokio::test]
async fn an_expired_token_is_renewed_and_a_revoked_one_signs_out() {
    let (url, reply) = server();
    let account = Account::with_server(temp("renew"), &url, "k");
    // Un jeton qui expire dans 10 s est déjà à renouveler.
    *reply.lock().unwrap() = (200, tokens("one", 10));
    account.sign_in("a@b.fr", "secret123").await.unwrap();
    *reply.lock().unwrap() = (500, String::new());
    assert_eq!(account.access_token().await, None);
    assert!(account.email().await.is_some());
    *reply.lock().unwrap() = (200, tokens("two", 10));
    assert_eq!(account.access_token().await.as_deref(), Some("two"));
    *reply.lock().unwrap() = (400, r#"{"error_code":"refresh_token_not_found"}"#.into());
    assert_eq!(account.access_token().await, None);
    assert_eq!(account.email().await, None);
}

#[tokio::test]
async fn deleting_the_account_forgets_it_here_and_a_refusal_keeps_it() {
    let (url, reply) = server();
    let path = temp("delete");
    *reply.lock().unwrap() = (200, tokens("one", 3600));
    let account = Account::with_server(path.clone(), &url, "k");
    account.sign_in("a@b.fr", "secret123").await.unwrap();

    *reply.lock().unwrap() = (500, r#"{"code":"XX000","message":"boom"}"#.into());
    assert!(account.delete().await.is_err());
    assert_eq!(account.email().await.as_deref(), Some("a@b.fr"));

    *reply.lock().unwrap() = (204, String::new());
    assert_eq!(account.delete().await, Ok(()));
    assert_eq!(account.email().await, None);
    assert!(!path.exists());
}
