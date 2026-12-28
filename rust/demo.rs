//! Offline walkthrough. Serve only embedded public examples, with no profile,
//! dashboard API, network client, analyst, or notification channel.
use crate::{movements, now, research};
use anyhow::{Context, Result};
use serde_json::{Value, json};
use tiny_http::{Header, Method, Response, Server};

// Use the real scanner with a synthetic Polymarket book. Offer sizes are in
// millionths of a share, so 300 NO shares at 53 cents provide $159 of depth.
fn alert(cents: i64, no_shares: i64) -> Result<Value> {
    let clock = now();
    let prices = json!({"P:1":[cents * 10_000, clock, "June rate cut", "", "1:2"]});
    let mut base = movements::Baseline::default();
    base.prices.insert("P:1".into(), (400_000, clock - 600));
    let mut stats = movements::compare(&mut base, &prices, clock, 600)?;
    let side =
        |ask, shares: i64| json!({"ts": clock, "min_size": 0, "ask": [ask, shares * 1_000_000]});
    movements::screen_depth(&mut stats, &prices, 600, |_| {
        Ok(json!({"books":{"P:1:2":{"yes":side(480_000,500),"no":side(530_000,no_shares)}}}))
    });
    Ok(json!({
        "cents": cents,
        "no": no_shares * 53 / 100,
        "move": stats["price_moves"] == 1,
        "alert": stats["triggered"] == 1,
    }))
}

// Keep the signal's original 0.07 WETH route for every later observation.
fn replay() -> Result<Vec<Value>> {
    let first = serde_json::from_str(include_str!("../config/replay/quotes.jsonl"))?;
    let initial = research::snapshot(&first, 0.07, None)?;
    let route = (
        initial["route"]["buy_pool"]
            .as_str()
            .context("Missing buy pool")?,
        initial["route"]["sell_pool"]
            .as_str()
            .context("Missing sell pool")?,
    );
    let start = initial["timestamp"]
        .as_i64()
        .context("Missing signal time")?;
    let summarize = |quote: &Value| -> Result<Value> {
        let leg = &quote["sizes"]["0.07"];
        let time = quote["timestamp"].as_i64().context("Missing quote time")?;
        Ok(json!({
            "block": quote["block"],
            "seconds": time - start,
            "gross": leg["before_gas_usdc"],
            "gas": leg["gas_usdc"],
            "net": leg["net_usdc"],
        }))
    };
    let mut observations = vec![summarize(&initial)?];
    for line in include_str!("../config/replay/follow.jsonl").lines() {
        let quote = research::snapshot(&serde_json::from_str(line)?, 0.07, Some(route))?;
        observations.push(summarize(&quote)?);
    }
    Ok(observations)
}

fn page() -> Result<String> {
    let examples = json!({
        "alerts": [alert(47, 300)?, alert(46, 300)?, alert(47, 100)?],
        "replay": replay()?
    });
    Ok(include_str!("demo/index.html").replace(
        "{{examples}}",
        &html_escape::encode_double_quoted_attribute(&examples.to_string()),
    ))
}

fn asset<'a>(path: &str, page: &'a [u8]) -> Option<(&'static str, &'a [u8])> {
    Some(match path {
        "/" => ("text/html; charset=utf-8", page),
        "/demo.css" => ("text/css", include_bytes!("demo/demo.css")),
        "/demo.js" => ("text/javascript", include_bytes!("demo/demo.js")),
        "/style.css" => ("text/css", include_bytes!("web/style.css")),
        "/Inter.woff2" => ("font/woff2", include_bytes!("web/Inter.woff2")),
        "/Mono.woff2" => ("font/woff2", include_bytes!("web/Mono.woff2")),
        "/Source.woff2" => ("font/woff2", include_bytes!("web/Source.woff2")),
        "/favicon.svg" => ("image/svg+xml", include_bytes!("../src/assets/favicon.svg")),
        "/logo.svg" => (
            "image/svg+xml",
            include_bytes!("../src/assets/logo-dark.svg"),
        ),
        "/mo.png" => ("image/png", include_bytes!("../src/assets/mo.png")),
        _ => return None,
    })
}

pub fn run(port: u16) -> Result<()> {
    let page = page()?;
    let server = Server::http(("127.0.0.1", port)).map_err(|e| {
        anyhow::anyhow!("Cannot start demo on port {port}. Try edgeforager demo --port 0. {e}")
    })?;
    let host = server.server_addr().to_string();
    println!("Open http://{host}/ for the offline EdgeForager demo.");
    println!("Examples only. No live data, profile changes or alerts. Press Ctrl+C to stop.");
    for request in server.incoming_requests() {
        let local = request
            .headers()
            .iter()
            .any(|h| h.field.equiv("Host") && h.value.as_str() == host);
        let (status, mime, bytes): (_, _, &[u8]) = if !local {
            (403, "text/plain", b"Local requests only")
        } else if !matches!(request.method(), Method::Get | Method::Head) {
            (405, "text/plain", b"Read only")
        } else if let Some((mime, data)) = asset(request.url(), page.as_bytes()) {
            (200, mime, data)
        } else {
            (404, "text/plain", b"Not found")
        };
        let mut response = Response::new(status.into(), vec![], bytes, Some(bytes.len()), None);
        for (name, value) in [
            ("Content-Type", mime),
            ("Cache-Control", "no-store"),
            ("X-Content-Type-Options", "nosniff"),
            (
                "Content-Security-Policy",
                "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; font-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
            ),
        ] {
            response.add_header(Header::from_bytes(name, value).unwrap());
        }
        let _ = request.respond(response);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_sample_scenarios() -> Result<()> {
        assert_eq!(alert(47, 300)?["alert"], true);
        assert_eq!(alert(46, 300)?["move"], false);
        assert_eq!(alert(47, 100)?["alert"], false);
        let quotes = replay()?;
        assert_eq!(quotes[0]["net"], 0.058577);
        assert_eq!(quotes[1]["net"], -0.089846);
        assert_eq!(quotes.last().unwrap()["seconds"], 60);
        assert_eq!(quotes.last().unwrap()["net"], -0.120816);
        Ok(())
    }
}
