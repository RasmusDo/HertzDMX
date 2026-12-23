//! Most apps start an MCP server as a program and talk to it over its input and output. For them,
//! Hertz starts a second time without a window and passes the calls on to the Hertz that is open.

use crate::server::Handler;
use crate::{Remote, Settings};
use rmcp::ServiceExt;
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;

const CLOSED: &str = "Hertz is not open, or it does not let AI agents in. Ask the user to open Hertz, choose File > AI agents, and turn it on. Then try again.";
const LONGEST: Duration = Duration::from_secs(120);

/// Runs until the app that started it closes the input. `settings` is the file of the open Hertz.
pub fn run(settings: PathBuf) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    // Hertz can be closed and opened again in the meantime, so every call looks for it.
    let handler = Handler::new(move |tool, args, agent| {
        let remote = Remote {
            tool: tool.into(),
            args,
            agent,
        };
        pass_on(&settings, &remote)
    });
    let result = runtime.block_on(async {
        let running = handler.serve(rmcp::transport::stdio()).await;
        let running = running.map_err(|e| e.to_string())?;
        running.waiting().await.map_err(|e| e.to_string())?;
        Ok(())
    });
    // Reading the input cannot be interrupted.
    runtime.shutdown_background();
    result
}

pub(crate) fn pass_on(settings: &std::path::Path, remote: &Remote) -> Result<Value, String> {
    let settings = std::fs::read(settings).map_err(|_| CLOSED)?;
    let settings: Settings = serde_json::from_slice(&settings).map_err(|_| CLOSED)?;
    if !settings.on {
        return Err(CLOSED.into());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .proxy(None)
        .timeout_global(Some(LONGEST))
        .build()
        .into();
    let answer = agent
        .post(format!("http://127.0.0.1:{}/tool", settings.port))
        .header("Authorization", format!("Bearer {}", settings.key))
        .send_json(remote);
    let mut answer = match answer {
        Ok(answer) => answer,
        Err(ureq::Error::Timeout(_)) => return Err("Hertz took too long to answer.".into()),
        Err(_) => return Err(CLOSED.into()),
    };
    let body = answer.body_mut().with_config().limit(u64::MAX);
    body.read_json::<Result<Value, String>>()
        .map_err(|e| format!("Hertz did not answer: {e}"))?
}
