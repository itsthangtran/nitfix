//! Answers of actions that wait for the user. `run` returns at once, so a caller that needs the
//! answer starts the action with `args.ticket` and asks again with `args.poll` set to the same
//! ticket until the output has text.

use anyhow::{Result, anyhow};
use nitfix_core::Output;
use serde_json::Value;
use std::sync::{Mutex, PoisonError};

const KEPT: usize = 32;

type Answer = Result<String, String>;

#[derive(Default)]
struct Tickets(Vec<(String, Option<Answer>)>);

static TICKETS: Mutex<Tickets> = Mutex::new(Tickets(Vec::new()));

impl Tickets {
    fn open(&mut self, name: &str) {
        self.0.retain(|(other, _)| other != name);
        if self.0.len() >= KEPT {
            self.0.remove(0);
        }
        self.0.push((name.to_owned(), None));
    }

    fn close(&mut self, name: &str, answer: Answer) {
        if let Some(entry) = self.0.iter_mut().find(|(other, _)| other == name) {
            entry.1 = Some(answer);
        }
    }

    fn poll(&mut self, name: &str) -> Result<Output> {
        let at =
            self.0.iter().position(|(other, _)| other == name).ok_or_else(|| anyhow!("There is no such request"))?;
        if self.0[at].1.is_none() {
            return Ok(Output::default());
        }
        let text = self.0.remove(at).1.unwrap_or(Ok(String::new())).map_err(|error| anyhow!(error))?;
        Ok(Output { text: Some(text), ..Output::default() })
    }
}

fn with<R>(work: impl FnOnce(&mut Tickets) -> R) -> R {
    work(&mut TICKETS.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Answers a poll. `None` when the caller wants to start the action.
pub fn poll(args: &Value) -> Option<Result<Output>> {
    let name = args.get("poll")?.as_str()?;
    Some(with(|tickets| tickets.poll(name)))
}

/// Where the answer of one started action goes.
pub struct Ticket(Option<String>);

impl Ticket {
    pub fn open(args: &Value) -> Self {
        let name = args.get("ticket").and_then(Value::as_str).map(str::to_owned);
        if let Some(name) = &name {
            with(|tickets| tickets.open(name));
        }
        Self(name)
    }

    pub fn close(mut self, answer: Result<String>) {
        self.send(answer.map_err(|error| format!("{error:#}")));
    }

    fn send(&mut self, answer: Answer) {
        if let Some(name) = self.0.take() {
            with(|tickets| tickets.close(&name, answer));
        }
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.send(Err("Cancelled".into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_answer_is_delivered_once_and_a_dropped_ticket_is_cancelled() {
        let ticket = Ticket::open(&json!({"ticket": "answered"}));
        let poll_answer = |name: &str| poll(&json!({ "poll": name })).expect("a poll");
        assert_eq!(poll_answer("answered").expect("pending"), Output::default());
        ticket.close(Ok("42".into()));
        assert_eq!(poll_answer("answered").expect("answer").text.as_deref(), Some("42"));
        assert!(poll_answer("answered").is_err());
        drop(Ticket::open(&json!({"ticket": "dropped"})));
        assert_eq!(poll_answer("dropped").expect_err("cancelled").to_string(), "Cancelled");
        assert!(poll(&json!({"ticket": "x"})).is_none());
    }
}
