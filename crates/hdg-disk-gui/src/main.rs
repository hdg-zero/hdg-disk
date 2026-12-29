//! Fenêtre de hdg-disk : son lancement, et le pont qui la relie au reste du code.

mod bridge;
mod launch;
mod marks;
mod protocol;
mod secret;
mod session;
mod text;
mod treemap;
mod unlock;

use std::ffi::{OsStr, OsString};
use std::process::ExitCode;

use launch::Start;

const HELP: &str = "Fenêtre de hdg-disk

Usage: hdg-disk-gui [CHEMIN]

Arguments:
  [CHEMIN]  Dossier à analyser, par défaut le dossier personnel

Options:
      --unlock <VOLUME>  Ouvre la vue Volumes et demande la phrase secrète de ce volume
      --toggle           Ferme la fenêtre si elle est ouverte, l'ouvre sinon
  -h, --help             Affiche cette aide
  -V, --version          Affiche la version";

enum Action {
    Print(String),
    Open {
        start: Start,
        toggle: bool,
    },
    /// Lancé par la fenêtre.
    Bridge(Start),
    /// Lancé par le pont.
    Unlock(String),
}

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();
    let result = match parse(std::env::args_os().skip(1)) {
        Err(message) => {
            eprintln!("Erreur : {message}");
            return ExitCode::from(2);
        }
        Ok(Action::Unlock(object)) => return unlock::work(&object),
        Ok(Action::Print(text)) => {
            println!("{text}");
            Ok(())
        }
        Ok(Action::Bridge(start)) => bridge::serve(start),
        Ok(Action::Open { start, toggle }) => launch::open(start, toggle),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Erreur : {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn parse(mut args: impl Iterator<Item = OsString>) -> Result<Action, String> {
    let mut start = Start::Show;
    let mut toggle = false;
    while let Some(arg) = args.next() {
        let mut value = |message: &str| {
            let value = args.next().ok_or(message)?;
            value.into_string().map_err(|_| message.to_owned())
        };
        match arg.to_str() {
            Some("--help" | "-h") => return Ok(Action::Print(HELP.into())),
            Some("--version" | "-V") => {
                let version = env!("CARGO_PKG_VERSION");
                return Ok(Action::Print(format!("hdg-disk-gui {version}")));
            }
            Some("--toggle") => toggle = true,
            Some("--unlock") => start = Start::Unlock(value("--unlock attend un volume")?),
            Some("--bridge") => {
                let start = Start::decode(&value("--bridge attend une demande")?);
                return start.map(Action::Bridge).ok_or("demande illisible".into());
            }
            Some(unlock::WORKER) => return value("volume attendu").map(Action::Unlock),
            Some("--") => {
                let path = args.next().ok_or("un chemin est attendu après --")?;
                start = Start::Scan(path.into());
            }
            _ if is_option(&arg) => {
                return Err(format!("option inconnue : {}", arg.to_string_lossy()));
            }
            _ => start = Start::Scan(arg.into()),
        }
    }
    Ok(Action::Open { start, toggle })
}

fn is_option(arg: &OsStr) -> bool {
    arg.as_encoded_bytes().starts_with(b"-")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(args: &[&str]) -> Option<(Start, bool)> {
        match parse(args.iter().map(OsString::from)) {
            Ok(Action::Open { start, toggle }) => Some((start, toggle)),
            _ => None,
        }
    }

    #[test]
    fn known_command_lines_keep_their_meaning() {
        assert_eq!(open(&[]), Some((Start::Show, false)));
        assert_eq!(open(&["/srv"]), Some((Start::Scan("/srv".into()), false)));
        let unlock = Start::Unlock("/dev/sdb2".into());
        assert_eq!(open(&["--unlock", "/dev/sdb2"]), Some((unlock, false)));
        assert_eq!(open(&["--toggle"]), Some((Start::Show, true)));
        assert_eq!(open(&["--", "-x"]), Some((Start::Scan("-x".into()), false)));
        assert_eq!(open(&["--unlock"]), None);
        assert_eq!(open(&["--inconnu"]), None);
    }
}
