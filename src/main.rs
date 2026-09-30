use std::time::Duration;

use reqwest::{Client, StatusCode};

const LOGIN_URL: &str = "http://210.31.104.56:8080/#/login";
const CHECK_INTERVAL: Duration = Duration::from_secs(30);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(REQUEST_TIMEOUT)
        .redirect(reqwest::redirect::Policy::limited(5))
        .user_agent("keep-alive/0.1")
        .build()?;

    println!("开始监测 {LOGIN_URL}，间隔 30 秒。按 Ctrl+C 退出。");

    // 先立即执行一次检查，之后每 30 秒执行一次。
    check_once(&client).await;

    let mut interval = tokio::time::interval(CHECK_INTERVAL);
    interval.tick().await; // interval 的第一次 tick 是立即完成的，跳过它。

    loop {
        tokio::select! {
            _ = interval.tick() => check_once(&client).await,
            result = tokio::signal::ctrl_c() => {
                match result {
                    Ok(()) => println!("收到退出信号，监测已停止。"),
                    Err(error) => eprintln!("监听退出信号失败: {error}"),
                }
                break;
            }
        }
    }

    Ok(())
}

async fn check_once(client: &Client) {
    let checked_at = unix_timestamp();

    match client.get(LOGIN_URL).send().await {
        Ok(response) => {
            let status = response.status();
            let content_type = response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or("未提供")
                .to_owned();

            match response.text().await {
                Ok(body) if is_valid_response(status, &content_type, &body) => {
                    println!(
                        "[{checked_at}] 响应有效: HTTP {status}, Content-Type: {content_type}, {} 字节",
                        body.len()
                    );
                }
                Ok(body) => {
                    eprintln!(
                        "[{checked_at}] 响应无效: HTTP {status}, Content-Type: {content_type}, {} 字节",
                        body.len()
                    );
                }
                Err(error) => eprintln!("[{checked_at}] 读取响应失败: {error}"),
            }
        }
        Err(error) => eprintln!("[{checked_at}] 请求失败: {error}"),
    }
}

/// A valid keep-alive response must be a successful HTML document with content.
/// The login route is a SPA hash route, so checking for HTML/root markup is more
/// useful than checking the URL path (the fragment is not sent to the server).
fn is_valid_response(status: StatusCode, content_type: &str, body: &str) -> bool {
    let is_html = content_type
        .split(';')
        .next()
        .map(str::trim)
        .is_some_and(|value| matches!(value, "text/html" | "application/xhtml+xml"));
    let has_document_markup =
        body.contains("<html") || body.contains("<body") || body.contains("<div");

    status.is_success() && is_html && !body.trim().is_empty() && has_document_markup
}

fn unix_timestamp() -> String {
    // Avoid another dependency just for log timestamps.
    let elapsed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}", elapsed.as_secs())
}

#[cfg(test)]
mod tests {
    use super::is_valid_response;
    use reqwest::StatusCode;

    #[test]
    fn accepts_successful_html_document() {
        assert!(is_valid_response(
            StatusCode::OK,
            "text/html; charset=utf-8",
            "<!doctype html><html><body><div id=app></div></body></html>"
        ));
    }

    #[test]
    fn rejects_error_status() {
        assert!(!is_valid_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "text/html",
            "<html><body>error</body></html>"
        ));
    }

    #[test]
    fn rejects_non_html_or_empty_body() {
        assert!(!is_valid_response(
            StatusCode::OK,
            "application/json",
            "{\"ok\":true}"
        ));
        assert!(!is_valid_response(StatusCode::OK, "text/html", "   "));
    }
}
