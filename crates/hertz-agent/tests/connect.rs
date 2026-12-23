//! Connects like a real app would.

use hertz_agent::{Agents, Host, Settings};
use hertz_engine::Engine;
use hertz_fixtures::Summary;
use hertz_model::{FixtureProfile, Project};
use rmcp::model::CallToolRequestParams;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::ServiceExt;
use std::sync::Arc;

struct NoHost;

impl Host for NoHost {
    fn search(&self, _: &str, _: usize) -> Vec<Summary> {
        Vec::new()
    }
    fn profile(&self, _: &str) -> Result<FixtureProfile, String> {
        Err("No lights here.".into())
    }
    fn project_name(&self) -> String {
        "Club".into()
    }
    fn back_up(&self, _: &Project) {}
    fn edited(&self, _: Option<&str>, _: &str) {}
}

fn start() -> (Agents, Settings, u16) {
    let agents = Agents::new(Engine::start(|_| {}), Arc::new(NoHost));
    let settings = Settings {
        on: true,
        port: 0,
        ..Settings::new().unwrap()
    };
    let port = agents.set(settings.clone()).unwrap().unwrap();
    (agents, settings, port)
}

fn status(port: u16, headers: &[(&str, &str)]) -> u16 {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .proxy(None)
        .http_status_as_error(false)
        .build()
        .into();
    let mut request = agent.post(format!("http://127.0.0.1:{port}/mcp"));
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let call = serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
    request.send_json(call).unwrap().status().as_u16()
}

#[tokio::test]
async fn an_agent_with_the_key_can_use_the_tools() {
    let (_agents, settings, port) = start();
    let config =
        StreamableHttpClientTransportConfig::with_uri(format!("http://127.0.0.1:{port}/mcp"))
            .auth_header(settings.key);
    let client = ().serve(StreamableHttpClientTransport::from_config(config));
    let client = client.await.unwrap();
    assert_eq!(client.list_all_tools().await.unwrap().len(), 15);
    let show = client
        .call_tool(CallToolRequestParams::new("get_show"))
        .await
        .unwrap();
    assert!(serde_json::to_string(&show).unwrap().contains("Club"));
    let wrong = client
        .call_tool(CallToolRequestParams::new("get_items"))
        .await
        .unwrap();
    assert_eq!(wrong.is_error, Some(true));
}

#[test]
fn others_are_kept_out() {
    let (agents, mut settings, port) = start();
    let key = format!("Bearer {}", settings.key);
    let accept = ("Accept", "application/json, text/event-stream");
    assert_eq!(status(port, &[accept]), 401);
    assert_eq!(
        status(port, &[accept, ("Authorization", "Bearer 1234")]),
        401
    );
    let good = ("Authorization", key.as_str());
    assert_eq!(status(port, &[accept, good]), 200);
    assert_eq!(
        status(port, &[accept, good, ("Origin", "http://localhost")]),
        403
    );
    assert_eq!(status(port, &[accept, good, ("Host", "evil.example")]), 403);

    settings.on = false;
    assert_eq!(agents.set(settings), Ok(None));
    assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());
}
