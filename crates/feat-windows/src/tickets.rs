//! Answers of jobs that outlive `run`. A caller starts the job with `args.ticket` and asks again
//! with `args.poll` set to the same name. The output is empty until the job ends.

use anyhow::{Result, anyhow};
use nitfix_core::Output;
use serde_json::Value;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Forgotten answers must not pile up.
const KEPT: usize = 16;

type Answer = Result<Output, String>;
static TICKETS: Mutex<Vec<(String, Option<Answer>)>> = Mutex::new(Vec::new());

fn tickets() -> MutexGuard<'static, Vec<(String, Option<Answer>)>> {
    TICKETS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Answers a poll. `None` when the caller wants to start a job.
pub fn poll(args: &Value) -> Option<Result<Output>> {
    let name = args.get("poll")?.as_str()?;
    let mut tickets = tickets();
    let Some(index) = tickets.iter().position(|(other, _)| other == name) else {
        return Some(Err(anyhow!("There is no such request")));
    };
    if tickets[index].1.is_none() {
        return Some(Ok(Output::default()));
    }
    tickets.remove(index).1.map(|answer| answer.map_err(|message| anyhow!(message)))
}

/// Where the answer of one job goes. Dropped without one, it reports a failure.
pub struct Ticket(String);

impl Ticket {
    pub fn open(args: &Value) -> Option<Self> {
        let name = args.get("ticket")?.as_str()?.to_owned();
        let mut tickets = tickets();
        tickets.retain(|(other, _)| *other != name);
        if tickets.len() >= KEPT {
            tickets.remove(0);
        }
        tickets.push((name.clone(), None));
        Some(Self(name))
    }

    /// An empty output would look unfinished, so it is reported as `Done`.
    pub fn close(self, answer: &Result<Output>) {
        self.fill(match answer {
            Ok(output) if *output == Output::default() => Ok(Output { text: Some("Done".into()), ..Output::default() }),
            Ok(output) => Ok(output.clone()),
            Err(error) => Err(format!("{error:#}")),
        });
    }

    fn fill(&self, answer: Answer) {
        if let Some((_, slot @ None)) = tickets().iter_mut().find(|(name, _)| *name == self.0) {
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
    use serde_json::json;

    #[test]
    fn a_ticket_is_pending_then_answers_once() -> Result<()> {
        let poll = || poll(&json!({"poll": "a"})).expect("a poll");
        let ticket = Ticket::open(&json!({"ticket": "a"})).expect("a ticket");
        assert_eq!(poll()?, Output::default());
        ticket.close(&Ok(Output::default()));
        assert_eq!(poll()?.text.as_deref(), Some("Done"));
        assert!(poll().is_err());
        drop(Ticket::open(&json!({"ticket": "a"})));
        assert!(poll().is_err());
        Ok(())
    }
}
