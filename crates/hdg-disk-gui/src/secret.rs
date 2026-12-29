//! Phrase secrète : saisie caractère par caractère, effacée dès qu'elle ne sert plus.
//!
//! La fenêtre ne la connaît jamais en entier. Elle transmet chaque frappe et n'affiche que des
//! points : QML ne sait pas effacer une chaîne, dont les copies resteraient en mémoire.

use std::io::Read;

use zeroize::{Zeroize, Zeroizing};

/// Réservé d'avance : une chaîne qui s'agrandit laisserait une copie partielle derrière elle.
const CAPACITY: usize = 1024;

pub struct Secret(Zeroizing<String>);

impl Default for Secret {
    fn default() -> Self {
        Self(Zeroizing::new(String::with_capacity(CAPACITY)))
    }
}

impl Secret {
    pub fn push(&mut self, text: &str) {
        let needed = self.0.len() + text.len();
        if needed > self.0.capacity() {
            let mut larger = Zeroizing::new(String::with_capacity(needed.next_power_of_two()));
            larger.push_str(&self.0);
            self.0 = larger;
        }
        self.0.push_str(text);
    }

    pub fn pop(&mut self) {
        self.0.pop();
    }

    pub fn clear(&mut self) {
        self.0.zeroize();
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Nombre de points à afficher.
    pub fn length(&self) -> usize {
        self.0.chars().count()
    }

    pub fn into_inner(self) -> Zeroizing<String> {
        self.0
    }
}

/// Une ligne reçue de la fenêtre. Elle peut porter un caractère de la phrase secrète.
pub type Line = Zeroizing<Vec<u8>>;

/// Transmet chaque ligne de `input` jusqu'à sa fermeture, ou jusqu'au refus de `send`.
///
/// `BufRead::lines` garderait des copies : ici, le tampon est effacé après chaque lecture.
pub fn read_lines(mut input: impl Read, mut send: impl FnMut(Line) -> bool) {
    let mut buffer = Zeroizing::new([0u8; 4096]);
    let mut line = Line::default();
    loop {
        let count = match input.read(&mut buffer[..]) {
            Ok(0) | Err(_) => return,
            Ok(count) => count,
        };
        let mut chunks = buffer[..count].split(|&byte| byte == b'\n').peekable();
        while let Some(chunk) = chunks.next() {
            append(&mut line, chunk);
            if chunks.peek().is_some() && !send(std::mem::take(&mut line)) {
                return;
            }
        }
        buffer.zeroize();
    }
}

fn append(line: &mut Line, chunk: &[u8]) {
    let needed = line.len() + chunk.len();
    if needed > line.capacity() {
        let mut larger = Zeroizing::new(Vec::with_capacity(needed.next_power_of_two()));
        larger.extend_from_slice(line);
        *line = larger;
    }
    line.extend_from_slice(chunk);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_edits_the_end_and_growing_keeps_the_text() {
        let mut secret = Secret::default();
        for key in ["é", "a", "b"] {
            secret.push(key);
        }
        secret.pop();
        assert_eq!(secret.length(), 2);
        let long = "x".repeat(CAPACITY);
        secret.push(&long);
        assert_eq!(secret.into_inner().as_str(), format!("éa{long}"));

        let mut secret = Secret::default();
        secret.push("abc");
        secret.clear();
        assert!(secret.is_empty());
    }

    #[test]
    fn lines_split_across_reads_are_whole() {
        struct Slow<'a>(&'a [u8]);
        impl Read for Slow<'_> {
            fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
                let count = self.0.len().min(3).min(buffer.len());
                buffer[..count].copy_from_slice(&self.0[..count]);
                self.0 = &self.0[count..];
                Ok(count)
            }
        }
        let mut lines = Vec::new();
        read_lines(Slow(b"premiere\n\ndeux\ninachevee"), |line| {
            lines.push(String::from_utf8(line.to_vec()).unwrap());
            true
        });
        assert_eq!(lines, ["premiere", "", "deux"]);
    }
}
