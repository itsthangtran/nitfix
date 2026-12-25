//! Answers of jobs that outlive `run`. A caller starts the job with `args.ticket` and asks again
//! with `args.poll` set to the same name. The output is empty until the job ends; then the
//! answer is given once.

use anyhow::{Result, anyhow};
use nitfix_core::Output;
use serde_json::Value;
use std::sync::{Mutex, PoisonError};

/// Forgotten answers must not pile up.
const KEPT: usize = 32;

type Answer = Result<Output, String>;

static TICKETS: Mutex<Vec<(String, Option<Answer>)>> = Mutex::new(Vec::new());

/// Answers a poll. `None` when the caller wants to start a job.
pub fn poll(args: &Value) -> Option<Result<Output>> {
    let name = args.get("poll")?.as_str()?;
    let mut tickets = TICKETS.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(at) = tickets.iter().position(|(other, _)| other == name) else {
        return Some(Err(anyhow!("There is no such request")));
    };
    if tickets[at].1.is_none() {
        return Some(Ok(Output::default()));
    }
    tickets.remove(at).1.map(|answer| answer.map_err(|message| anyhow!(message)))
}

/// Where the answer of one job goes. Dropped without one, it reports a failure.
pub struct Ticket(String);

impl Ticket {
    pub fn open(args: &Value) -> Option<Self> {
        let name = args.get("ticket")?.as_str()?;
        let mut tickets = TICKETS.lock().unwrap_or_else(PoisonError::into_inner);
        tickets.retain(|(other, _)| other != name);
        if tickets.len() >= KEPT {
            tickets.remove(0);
        }
        tickets.push((name.to_owned(), None));
        Some(Self(name.to_owned()))
    }

    pub fn close(self, answer: Result<Output>) {
        let done = |output| if output == Output::default() { crate::tool::said("Done") } else { output };
        self.fill(answer.map(done).map_err(|error| format!("{error:#}")));
    }

    fn fill(&self, answer: Answer) {
        let mut tickets = TICKETS.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, slot @ None)) = tickets.iter_mut().find(|(other, _)| *other == self.0) {
            *slot = Some(answer);
        }
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.fill(Err("The action stopped after an internal error".into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{jobs, tool::made};
    use serde_json::json;
    use std::{sync::mpsc, time::Duration};

    fn answer(name: &str) -> Result<Output> {
        for _ in 0..500 {
            let output = poll(&json!({ "poll": name })).expect("a poll")?;
            if output != Output::default() {
                return Ok(output);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("no answer for {name}")
    }

    #[test]
    fn a_job_with_a_ticket_answers_once_with_its_paths() -> Result<()> {
        let (go, wait) = mpsc::channel::<()>();
        let started = jobs::run("Test", &json!({ "ticket": "paths" }), move || {
            wait.recv()?;
            Ok(made(vec!["/new".into()]))
        })?;
        assert_eq!(started, Output::default());
        assert_eq!(poll(&json!({ "poll": "paths" })).expect("a poll")?, Output::default());
        go.send(())?;
        assert_eq!(answer("paths")?, made(vec!["/new".into()]));
        assert!(answer("paths").is_err());
        Ok(())
    }

    #[test]
    fn every_way_to_end_is_told_from_pending() -> Result<()> {
        jobs::run("Test", &json!({ "ticket": "empty" }), || Ok(Output::default()))?;
        assert_eq!(answer("empty")?.text.as_deref(), Some("Done"));
        jobs::run("Test", &json!({ "ticket": "cancelled" }), || Err(jobs::Cancelled.into()))?;
        assert_eq!(answer("cancelled").expect_err("cancelled").to_string(), "Cancelled");
        drop(Ticket::open(&json!({ "ticket": "dropped" })));
        assert!(answer("dropped").is_err());
        assert!(poll(&json!({ "ticket": "x" })).is_none());
        Ok(())
    }
}
