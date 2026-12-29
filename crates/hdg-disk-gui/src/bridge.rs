//! Pont entre la fenêtre et le reste de hdg-disk : demandes sur l'entrée standard, état sur la sortie.

use std::io::{self, Write};
use std::sync::mpsc;
use std::time::Instant;

use anyhow::Result;
use hdg_disk_index::IndexPaths;

use crate::launch::Start;
use crate::protocol::{Request, Typed};
use crate::secret::{Line, read_lines};
use crate::session::{Event, Session, Tasks};
use crate::unlock;

/// Début des lignes qui portent une frappe de la phrase secrète.
const TYPED: &[u8] = br#"{"secret""#;

/// Sert la fenêtre jusqu'à sa fermeture. Une suppression commencée va à son terme.
pub fn serve(start: Start) -> Result<()> {
    unlock::protect_memory();
    let (sender, events) = mpsc::channel();
    let lines = sender.clone();
    std::thread::spawn(move || {
        read_lines(io::stdin().lock(), |line| {
            lines.send(Event::Line(line)).is_ok()
        });
        let _ = lines.send(Event::Closed);
    });

    let mut session = Session::new(Tasks::new(sender), IndexPaths::default_user(), start);
    let mut is_open = true;
    loop {
        session.on_tick();
        is_open = is_open && write(&session.news()).is_ok();
        if !is_open && !session.is_executing() {
            return Ok(());
        }

        let event = match session.deadline() {
            Some(deadline) => {
                events.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            }
            None => events.recv().map_err(Into::into),
        };
        // Une échéance n'apporte pas d'événement. Ceux déjà reçus sont traités ensemble : un seul état les résume.
        for event in event.into_iter().chain(events.try_iter()) {
            match event {
                Event::Line(line) => read(&mut session, &line),
                Event::Closed => is_open = false,
                event => session.on_event(event),
            }
        }
    }
}

fn read(session: &mut Session, line: &Line) {
    let error = if line.starts_with(TYPED) {
        match serde_json::from_slice::<Typed>(line) {
            Ok(typed) => return session.type_secret(&zeroize::Zeroizing::new(typed.secret)),
            Err(err) => err,
        }
    } else {
        match serde_json::from_slice::<Request>(line) {
            Ok(request) => return session.on_request(request),
            Err(err) => err,
        }
    };
    // La ligne peut porter un caractère de la phrase secrète : seule la cause est écrite.
    tracing::warn!("demande invalide ({:?})", error.classify());
}

fn write(lines: &[String]) -> io::Result<()> {
    if lines.is_empty() {
        return Ok(());
    }
    let mut output = io::stdout().lock();
    for line in lines {
        output.write_all(line.as_bytes())?;
        output.write_all(b"\n")?;
    }
    output.flush()
}
