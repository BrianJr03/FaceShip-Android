//! Host-time event scheduling: one thread that sleeps until the earliest deadline and then tells
//! the machine which event fired.

use std::sync::{Condvar, Mutex};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Decrementer,
    VideoField,
    AudioFrame,
}

const EVENTS: [Event; 3] = [Event::Decrementer, Event::VideoField, Event::AudioFrame];

#[derive(Default)]
pub struct Timers {
    deadlines: Mutex<[Option<Instant>; 3]>,
    changed: Condvar,
}

impl Timers {
    fn slot(event: Event) -> usize {
        EVENTS.iter().position(|&e| e == event).unwrap()
    }

    /// Schedules (or reschedules) an event.
    pub fn schedule(&self, event: Event, at: Instant) {
        self.deadlines.lock().unwrap()[Timers::slot(event)] = Some(at);
        self.changed.notify_all();
    }

    pub fn cancel(&self, event: Event) {
        self.deadlines.lock().unwrap()[Timers::slot(event)] = None;
    }

    /// Runs forever on the timer thread, calling `fire` for each event as it comes due.
    pub fn run(&self, fire: impl Fn(Event, Instant)) -> ! {
        let mut deadlines = self.deadlines.lock().unwrap();
        loop {
            let next = deadlines
                .iter()
                .enumerate()
                .filter_map(|(i, d)| d.map(|at| (at, i)))
                .min();
            match next {
                None => deadlines = self.changed.wait(deadlines).unwrap(),
                Some((at, i)) => {
                    let now = Instant::now();
                    if at <= now {
                        deadlines[i] = None;
                        drop(deadlines);
                        fire(EVENTS[i], at);
                        deadlines = self.deadlines.lock().unwrap();
                    } else {
                        deadlines = self.changed.wait_timeout(deadlines, at - now).unwrap().0;
                    }
                }
            }
        }
    }
}
