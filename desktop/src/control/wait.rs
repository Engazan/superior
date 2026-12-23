//! Waiting for agents: their prompt, the end of a turn, or several at once.

use super::cli::{call, Error};
use super::Failure;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// States in which an agent takes no more action without input.
pub(super) const SETTLED: &[&str] = &["idle", "done", "waiting", "exited"];

fn deadline(timeout: Option<Duration>) -> Option<Instant> {
    timeout.map(|t| Instant::now() + t)
}

fn timed_out(deadline: Option<Instant>) -> bool {
    deadline.is_some_and(|d| Instant::now() >= d)
}

/// Poll the agent until its state is one of `states`.
pub(super) fn wait_for(id: &str, states: &[&str], timeout: Option<Duration>) -> Result<Value, Error> {
    let end = deadline(timeout);
    loop {
        let agent = call("get", json!({ "id": id }))?;
        if states.contains(&agent["state"].as_str().unwrap_or("")) {
            return Ok(agent);
        }
        if timed_out(end) {
            return Err(Failure::new("timeout", format!("The agent is still {}.", agent["state"].as_str().unwrap_or("busy"))).into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Poll several agents until all (or, with `any`, one) reach `states`.
pub(super) fn wait_all(ids: &[String], states: &[&str], any: bool, timeout: Option<Duration>) -> Result<Value, Error> {
    let end = deadline(timeout);
    loop {
        let agents = ids.iter().map(|id| call("get", json!({ "id": id }))).collect::<Result<Vec<_>, _>>()?;
        let settled = |agent: &Value| states.contains(&agent["state"].as_str().unwrap_or(""));
        let done = if any { agents.iter().any(settled) } else { agents.iter().all(settled) };
        if done {
            return Ok(json!({ "agents": agents }));
        }
        if timed_out(end) {
            let busy: Vec<&str> = agents.iter().filter(|a| !settled(a)).filter_map(|a| a["id"].as_str()).collect();
            return Err(Failure::new("timeout", format!("Still busy: {}.", busy.join(", "))).into());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Add the agent's last answer to a `get` result, when the app has one.
pub(super) fn with_result(mut agent: Value) -> Value {
    let id = agent["id"].as_str().unwrap_or_default().to_string();
    if let Ok(answer) = call("result", json!({ "id": id })) {
        agent["result"] = answer["result"].clone();
    }
    agent
}

/// After a prompt: the agent must start work within 5 s of the text going
/// in, then settle. The user's unfinished draft can hold the text up to 60 s.
pub(super) fn wait_turn(id: &str, timeout_ms: Option<u64>) -> Result<Value, Error> {
    let started = Instant::now();
    let timeout = timeout_ms.map(Duration::from_millis);
    let hold = crate::terminal::input_gate::DRAFT_WAIT + Duration::from_secs(1);
    loop {
        let agent = call("get", json!({ "id": id }))?;
        if agent["queued"] != json!(true) || started.elapsed() > hold || timeout.is_some_and(|t| started.elapsed() >= t) {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    let gate = Duration::from_secs(5).min(timeout.map_or(Duration::MAX, |t| t.saturating_sub(started.elapsed())));
    match wait_for(id, &["working", "waiting", "done"], Some(gate)) {
        Ok(_) => {}
        Err(Error::Server(f)) if f.code == "timeout" => {
            return Err(Failure::new("prompt_stalled", "The agent did not start work after the prompt.").into());
        }
        Err(e) => return Err(e),
    }
    wait_for(id, SETTLED, timeout.map(|t| t.saturating_sub(started.elapsed())))
}

/// A new agent is ready when its CLI shows the prompt (at most 30 s).
pub(super) fn wait_ready(id: &str, timeout_ms: Option<u64>) -> Result<(), Error> {
    let end = deadline(Some(Duration::from_millis(timeout_ms.unwrap_or(30_000))));
    loop {
        let agent = call("get", json!({ "id": id }))?;
        match agent["state"].as_str().unwrap_or("") {
            "idle" | "done" if agent["ready"] == json!(true) => return Ok(()),
            "waiting" => {
                return Err(Failure::new("agent_waiting", "The agent waits for an answer. Read its screen with agent read.").into())
            }
            _ => {}
        }
        if agent["state"] == "exited" {
            return Err(Failure::new("exited", "The agent exited before it was ready.").into());
        }
        if timed_out(end) {
            return Err(Failure::new("agent_not_ready", "The agent did not show its prompt.").into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

