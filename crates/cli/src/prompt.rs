//! Asking the user a yes/no question in the terminal.

use std::io::{BufRead, IsTerminal, Write};

/// Prints `question [y/N]` and reads the answer. Anything but yes (`y`,
/// `yes`, or the French `o`, `oui`) means no.
///
/// Without a terminal (a script, a scheduled task) nobody can answer: it
/// prints `without_terminal` and answers no, so nothing happens by accident.
pub fn confirm(question: &str, without_terminal: &str) -> anyhow::Result<bool> {
    if !std::io::stdin().is_terminal() {
        println!("{without_terminal}");
        return Ok(false);
    }
    print!("{question} [y/N] ");
    std::io::stdout().flush()?;
    let mut answer = String::new();
    std::io::stdin().lock().read_line(&mut answer)?;
    Ok(is_yes(&answer))
}

fn is_yes(answer: &str) -> bool {
    matches!(
        answer.trim().to_lowercase().as_str(),
        "y" | "yes" | "o" | "oui"
    )
}

#[cfg(test)]
mod tests {
    use super::is_yes;

    #[test]
    fn only_yes_means_yes() {
        for yes in ["y", "Y", "yes", "oui", "O\n"] {
            assert!(is_yes(yes), "{yes:?}");
        }
        for no in ["", "n", "no", "non", "yolo"] {
            assert!(!is_yes(no), "{no:?}");
        }
    }
}
