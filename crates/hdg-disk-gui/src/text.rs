//! Textes affichés par la fenêtre.

/// Texte sur une ligne, sans caractère qui en changerait la lecture.
///
/// Un nom de fichier ou une étiquette de volume peut contenir un saut de ligne, une séquence
/// d'échappement, ou une marque de sens d'écriture qui ferait passer un nom pour un autre.
pub fn clean(text: &str) -> String {
    let is_misleading = |c: char| {
        c.is_control()
            || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    text.replace(is_misleading, "\u{fffd}")
}

/// Comme [`clean`], en gardant les sauts de ligne d'un message de hdg-disk.
pub fn clean_lines(text: &str) -> String {
    text.lines().map(clean).collect::<Vec<_>>().join("\n")
}

/// Date et heure locales.
pub fn local_time(seconds: i64) -> String {
    jiff::Timestamp::from_second(seconds)
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .strftime("%d/%m/%Y %H:%M")
        .to_string()
}

pub fn percent(part: u64, total: u64) -> f64 {
    part as f64 / total.max(1) as f64 * 100.0
}

/// Les deux derniers éléments d'un chemin : son début est souvent commun à toute la liste.
pub fn path_end(path: &str) -> &str {
    let mut separators = path.rmatch_indices('/').map(|(index, _)| index);
    match separators.nth(1) {
        Some(index) if index > 0 => &path[index + 1..],
        _ => path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn misleading_characters_are_visible() {
        assert_eq!(clean("a\nb\u{1b}[31m"), "a\u{fffd}b\u{fffd}[31m");
        assert_eq!(clean("facture\u{202e}gpj.exe"), "facture\u{fffd}gpj.exe");
        assert_eq!(clean("été <b>gras</b>"), "été <b>gras</b>");
        assert_eq!(clean_lines("un\u{7}\ndeux"), "un\u{fffd}\ndeux");
    }

    #[test]
    fn long_paths_keep_their_end() {
        assert_eq!(path_end("/home/a/projet/target"), "projet/target");
        assert_eq!(path_end("/home/a"), "/home/a");
        assert_eq!(path_end("/usr"), "/usr");
        assert_eq!(path_end("relatif"), "relatif");
    }
}
