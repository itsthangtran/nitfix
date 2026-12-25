//! Hands slow answers to callers that wait for them. `run` returns at once; the caller passes a
//! name in `args.ticket` and asks again with that name in `args.poll` until the output has text.
//! The capture actions use the same convention.

use anyhow::{Result, anyhow};
use nitfix_core::Output;
use serde_json::Value;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Callers that stop asking must not fill the memory.
const KEPT: usize = 32;

type Answer = Result<String, String>;

static OPEN: Mutex<Vec<(String, Option<Answer>)>> = Mutex::new(Vec::new());

fn open() -> MutexGuard<'static, Vec<(String, Option<Answer>)>> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Answers a caller that asks again. `None` when this is a new request.
pub fn poll(args: &Value) -> Option<Result<Output>> {
    let name = args.get("poll")?.as_str()?;
    let mut open = open();
    let Some(at) = open.iter().position(|(other, _)| other == name) else {
        return Some(Err(anyhow!("There is no such request")));
    };
    if open[at].1.is_none() {
        return Some(Ok(Output::default()));
    }
    let answer = open.remove(at).1.unwrap_or_else(|| Ok(String::new()));
    Some(answer.map(crate::support::text).map_err(|error| anyhow!(error)))
}

pub struct Ticket(Option<String>);

impl Ticket {
    pub fn open(args: &Value) -> Self {
        let name = args.get("ticket").and_then(Value::as_str).map(str::to_owned);
        if let Some(name) = &name {
            let mut open = open();
            open.retain(|(other, _)| other != name);
            if open.len() >= KEPT {
                open.remove(0);
            }
            open.push((name.clone(), None));
        }
        Self(name)
    }

    /// Delivers the answer. An error nobody waits for is returned, so it can be reported.
    pub fn close(self, answer: Result<String>) -> Result<()> {
        let Some(name) = self.0 else { return answer.map(drop) };
        if let Some(entry) = open().iter_mut().find(|(other, _)| *other == name) {
            entry.1 = Some(answer.map_err(|error| format!("{error:#}")));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_answer_arrives_once_and_lost_errors_come_back() -> Result<()> {
        let ask = || poll(&json!({"poll": "links"})).expect("a poll");
        let ticket = Ticket::open(&json!({"ticket": "links"}));
        assert_eq!(ask()?, Output::default());
        ticket.close(Ok("a".into()))?;
        assert_eq!(ask()?.text.as_deref(), Some("a"));
        assert!(ask().is_err());

        Ticket::open(&json!({"ticket": "links"})).close(Err(anyhow!("Select a note")))?;
        assert_eq!(ask().expect_err("must fail").to_string(), "Select a note");
        assert!(Ticket::open(&Value::Null).close(Err(anyhow!("lost"))).is_err());
        assert!(poll(&json!({"mode": "get"})).is_none());
        Ok(())
    }
}
