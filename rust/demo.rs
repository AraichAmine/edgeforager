//! Embedded market dashboard. The default replay does not need a profile,
//! writable directory, JavaScript runtime on the host, or external network.
#[cfg(analyst_host)]
use anyhow::Context;
use anyhow::Result;
use std::sync::{Arc, Mutex};
use tiny_http::{Header, Method, Response, Server};

#[derive(clap::Args)]
pub struct Options {
    /// Local HTTP port. Use 0 to pick a free port
    #[arg(long, default_value_t = 18896)]
    port: u16,
    /// Fetch real quotes for personal use via the market-insights mandate (Node 24+)
    #[arg(long)]
    live: bool,
    /// Select a saved quotes mandate by name or ID and follow its interval
    #[arg(long, requires = "live")]
    installed: Option<String>,
    /// Explain verified alerts with a running local chat model
    #[arg(long, requires = "live")]
    model: Option<String>,
    /// Loopback chat completions URL (default http://127.0.0.1:18291/v1/chat/completions)
    #[arg(long, requires = "model")]
    url: Option<String>,
}

type Snapshot = Arc<Mutex<Option<Vec<u8>>>>;

#[cfg(analyst_host)]
impl Options {
    fn watch(&self, latest: Snapshot) -> Result<()> {
        use std::io::{BufRead, BufReader, Write};
        use std::process::{Command, Stdio};
        let mut command = Command::new("node");
        command
            .args(["--input-type=module", "-", "--watch"])
            .env("EDGEFORAGER_BIN", std::env::current_exe()?)
            .env("EDGEFORAGER_HOME", crate::home())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        match &self.installed {
            Some(id) => command.arg("--installed").arg(id),
            None => command.args(["--mandate", "market-insights"]),
        };
        if let Some(model) = &self.model {
            command.arg("--model").arg(model);
        }
        if let Some(url) = &self.url {
            command.arg("--url").arg(url);
        }
        let mut child = command.spawn().context(
            "Live scans need Node 24 or newer on PATH. Run edgeforager demo for the offline replay.",
        )?;
        // Pipe the embedded scanner directly. Neither its code nor the private
        // observations need a temporary file or a separate website checkout.
        let mut source = child.stdin.take().context("Missing scanner input")?;
        source.write_all(include_bytes!("demo/scanner.mjs"))?;
        writeln!(source)?;
        drop(source);
        let out = child.stdout.take().context("Missing scanner output")?;
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if let Ok(mut data) = latest.lock() {
                    *data = Some(line.into_bytes());
                }
            }
            let _ = child.wait();
            eprintln!("Market scanner stopped. Check the error above and restart the command.");
            std::process::exit(1);
        });
        Ok(())
    }
}

fn asset(path: &str) -> Option<(&'static str, &'static [u8])> {
    Some(match path {
        "/market.css" => ("text/css", include_bytes!("demo/market.css")),
        "/market.js" => ("text/javascript", include_bytes!("demo/market.js")),
        "/Inter.woff2" => ("font/woff2", include_bytes!("web/Inter.woff2")),
        "/Mono.woff2" => ("font/woff2", include_bytes!("web/Mono.woff2")),
        "/favicon.svg" => ("image/svg+xml", include_bytes!("../src/assets/favicon.svg")),
        "/mo.png" => ("image/png", include_bytes!("../src/assets/mo.png")),
        _ => return None,
    })
}

impl Options {
    pub fn run(self) -> Result<()> {
        let port = self.port;
        let server = Server::http(("127.0.0.1", port)).map_err(|e| {
            anyhow::anyhow!("Cannot start demo on port {port}. Try edgeforager demo --port 0. {e}")
        })?;
        let host = server.server_addr().to_string();
        let latest = Snapshot::default();
        let page = include_str!("demo/index.html");
        let (connect, page) = if self.live {
            #[cfg(not(analyst_host))]
            anyhow::bail!("Use a Linux or Apple silicon analyst build for live quotes.");
            #[cfg(analyst_host)]
            {
                self.watch(latest.clone())?;
                let live_page = page.replace("data-mode=\"offline\"", "data-mode=\"live\"");
                println!(
                    "Live market data for personal use. The quote provider receives symbol requests."
                );
                ("'self'", live_page)
            }
        } else {
            println!(
                "Offline demo with simulated prices and recorded AI explanations. No profile or credentials needed."
            );
            ("'none'", page.to_string())
        };
        println!("Open http://{host}/ for EdgeForager market insights. Press Ctrl+C to stop.");
        let policy = format!(
            "default-src 'none'; connect-src {connect}; script-src 'self'; style-src 'self'; img-src 'self'; font-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
        );
        for request in server.incoming_requests() {
            let local = request
                .headers()
                .iter()
                .any(|h| h.field.equiv("Host") && h.value.as_str() == host);
            let snapshot;
            let (status, mime, bytes): (_, _, &[u8]) = if !local {
                (403, "text/plain", b"Local requests only")
            } else if !matches!(request.method(), Method::Get | Method::Head) {
                (405, "text/plain", b"Read only")
            } else if request.url() == "/" {
                (200, "text/html; charset=utf-8", page.as_bytes())
            } else if self.live && request.url() == "/edgeforager/insights.local.json" {
                snapshot = latest.lock().ok().and_then(|v| v.clone());
                match snapshot.as_deref() {
                    Some(json) => (200, "application/json", json),
                    None => (202, "application/json", b"null"),
                }
            } else if let Some((mime, data)) = asset(request.url()) {
                (200, mime, data)
            } else {
                (404, "text/plain", b"Not found")
            };
            let mut response = Response::new(status.into(), vec![], bytes, Some(bytes.len()), None);
            for (name, value) in [
                ("Content-Type", mime),
                ("Cache-Control", "no-store"),
                ("Cross-Origin-Resource-Policy", "same-origin"),
                ("Referrer-Policy", "no-referrer"),
                ("X-Content-Type-Options", "nosniff"),
                ("Content-Security-Policy", policy.as_str()),
            ] {
                response.add_header(Header::from_bytes(name, value).unwrap());
            }
            let _ = request.respond(response);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    #[derive(Parser)]
    struct Demo {
        #[command(flatten)]
        options: super::Options,
    }

    #[test]
    fn requires_explicit_live_opt_in() {
        assert!(!Demo::parse_from(["demo"]).options.live);
        assert!(Demo::try_parse_from(["demo", "--installed", "watch"]).is_err());
        assert!(Demo::try_parse_from(["demo", "--model", "local"]).is_err());
        assert!(Demo::try_parse_from(["demo", "--url", "http://localhost/"]).is_err());
        assert!(Demo::try_parse_from(["demo", "--classic"]).is_err());
        assert!(Demo::try_parse_from(["demo", "--live", "--model", "local"]).is_ok());
    }
}
