//! Befehle, die im Eingabefeld mit `/` beginnen, wie in Element.
//!
//! Reine Textverarbeitung: Die Oberfläche zeigt [`slash_suggestions`] an und
//! führt aus, was [`parse_slash`] ergibt. Ein neuer Befehl braucht einen
//! Eintrag in [`SLASH_COMMANDS`] und einen Zweig in [`parse_slash`].

use crate::{ProfileChange, RoomChange, TextKind};

/// Ein Befehl, wie ihn die Auswahl anzeigt.
#[derive(Debug, PartialEq, Eq)]
pub struct SlashCommand {
    /// Ohne `/`.
    pub name: &'static str,
    /// Weitere Schreibweise.
    pub alias: Option<&'static str>,
    /// Platzhalter für die Angaben; leer, wenn er keine nimmt.
    pub args: &'static str,
    /// Ohne die Angaben lässt er sich nicht ausführen.
    pub needs_args: bool,
    pub help: &'static str,
}

const fn entry(
    name: &'static str,
    args: &'static str,
    needs_args: bool,
    help: &'static str,
) -> SlashCommand {
    SlashCommand {
        name,
        alias: None,
        args,
        needs_args,
        help,
    }
}

/// In der Reihenfolge der Auswahl.
pub const SLASH_COMMANDS: &[SlashCommand] = &[
    entry("me", "<Aktion>", true, "Schreibt in der dritten Person"),
    entry("shrug", "[Text]", false, "Stellt ¯\\_(ツ)_/¯ voran"),
    entry("tableflip", "[Text]", false, "Stellt (╯°□°）╯︵ ┻━┻ voran"),
    entry("unflip", "[Text]", false, "Stellt ┬──┬ ノ( ゜-゜ノ) voran"),
    entry("lenny", "[Text]", false, "Stellt ( ͡° ͜ʖ ͡°) voran"),
    entry("plain", "<Text>", true, "Sendet ohne Markdown-Formatierung"),
    entry("spoiler", "<Text>", true, "Sendet den Text verdeckt"),
    entry(
        "invite",
        "<@name:server>",
        true,
        "Lädt jemanden in den Raum ein",
    ),
    SlashCommand {
        name: "remove",
        alias: Some("kick"),
        args: "<@name:server>",
        needs_args: true,
        help: "Entfernt jemanden aus dem Raum",
    },
    entry(
        "ban",
        "<@name:server>",
        true,
        "Sperrt jemanden für den Raum",
    ),
    entry("unban", "<@name:server>", true, "Hebt eine Sperre auf"),
    entry("topic", "<Thema>", true, "Setzt das Thema des Raums"),
    entry("roomname", "<Name>", true, "Benennt den Raum um"),
    entry("nick", "<Anzeigename>", true, "Ändert deinen Anzeigenamen"),
    entry("join", "<#raum:server>", true, "Tritt einem Raum bei"),
    entry("leave", "", false, "Verlässt diesen Raum"),
];

/// Was eine Eingabe bewirkt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slash {
    /// Kein Befehl: `body` geht als normale Nachricht raus.
    Markdown(String),
    /// Nachricht besonderer Art.
    Text {
        kind: TextKind,
        body: String,
    },
    Room(RoomChange),
    Profile(ProfileChange),
    /// Raum-ID oder Alias.
    Join(String),
    Leave,
}

/// Befehlsname und Rest, falls `input` überhaupt ein Befehl sein soll. Pfade
/// wie `/etc/hosts` gelten nicht als Befehl.
fn split(input: &str) -> Option<(&str, &str)> {
    let rest = input.strip_prefix('/')?;
    let (name, args) = match rest.find(char::is_whitespace) {
        Some(at) => (&rest[..at], rest[at..].trim()),
        None => (rest, ""),
    };
    name.chars()
        .all(|c| c.is_ascii_alphabetic())
        .then_some((name, args))
}

fn find(name: &str) -> Option<&'static SlashCommand> {
    SLASH_COMMANDS.iter().find(|command| {
        command.name.eq_ignore_ascii_case(name)
            || command
                .alias
                .is_some_and(|alias| alias.eq_ignore_ascii_case(name))
    })
}

/// Befehle zur Eingabe. Solange nur der Name dasteht, alle passenden; nach dem
/// Leerzeichen nur noch der gewählte als Gedächtnisstütze für seine Angaben.
pub fn slash_suggestions(input: &str) -> Vec<&'static SlashCommand> {
    let Some((name, _)) = split(input) else {
        return Vec::new();
    };
    if input.contains(char::is_whitespace) {
        // Ein Umbruch heißt: Jetzt entsteht ein längerer Text.
        return find(name)
            .filter(|_| !input.contains('\n'))
            .into_iter()
            .collect();
    }
    let prefix = name.to_ascii_lowercase();
    SLASH_COMMANDS
        .iter()
        .filter(|command| {
            command.name.starts_with(&prefix)
                || command.alias.is_some_and(|a| a.starts_with(&prefix))
        })
        .collect()
}

/// Deutet die Eingabe. `Err` nennt, warum sie nicht ausgeführt werden kann.
pub fn parse_slash(input: &str) -> Result<Slash, String> {
    // `//text` sendet `/text`.
    if input.starts_with("//") {
        return Ok(Slash::Markdown(input[1..].to_owned()));
    }
    let Some((name, args)) = split(input).filter(|(name, _)| !name.is_empty()) else {
        return Ok(Slash::Markdown(input.to_owned()));
    };
    let Some(command) = find(name) else {
        return Err(format!(
            "Unbekannter Befehl /{name}. Mit // am Anfang sendest du den Text so."
        ));
    };
    if command.needs_args && args.is_empty() {
        return Err(format!(
            "Es fehlt etwas: /{} {}",
            command.name, command.args
        ));
    }
    let text = |kind, body: String| Slash::Text { kind, body };
    let face = |face: &str| {
        let body = format!("{face} {args}");
        text(TextKind::Plain, body.trim_end().to_owned())
    };
    let user = |change: fn(String) -> RoomChange| {
        if args.starts_with('@') && args.contains(':') && !args.contains(char::is_whitespace) {
            Ok(Slash::Room(change(args.to_owned())))
        } else {
            Err(format!("„{args}“ ist keine Matrix-ID wie @name:server."))
        }
    };
    let profile = |name, topic| Slash::Room(RoomChange::Profile { name, topic });
    Ok(match command.name {
        "me" => text(TextKind::Emote, args.to_owned()),
        "shrug" => face("¯\\_(ツ)_/¯"),
        "tableflip" => face("(╯°□°）╯︵ ┻━┻"),
        "unflip" => face("┬──┬ ノ( ゜-゜ノ)"),
        "lenny" => face("( ͡° ͜ʖ ͡°)"),
        "plain" => text(TextKind::Plain, args.to_owned()),
        "spoiler" => text(TextKind::Spoiler, args.to_owned()),
        "invite" => user(RoomChange::Invite)?,
        "remove" => user(RoomChange::Remove)?,
        "ban" => user(RoomChange::Ban)?,
        "unban" => user(RoomChange::Unban)?,
        "topic" => profile(None, Some(args.to_owned())),
        "roomname" => profile(Some(args.to_owned()), None),
        "nick" => Slash::Profile(ProfileChange::Name(args.to_owned())),
        "join" => {
            if !(args.starts_with('#') || args.starts_with('!'))
                || args.contains(char::is_whitespace)
            {
                return Err(format!("„{args}“ ist kein Raum wie #raum:server."));
            }
            Slash::Join(args.to_owned())
        }
        "leave" => Slash::Leave,
        other => return Err(format!("/{other} ist noch nicht eingebaut.")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(input: &str) -> Vec<&str> {
        slash_suggestions(input).iter().map(|c| c.name).collect()
    }

    #[test]
    fn suggestions_narrow_while_typing() {
        assert_eq!(names("/").len(), SLASH_COMMANDS.len());
        assert_eq!(names("/un"), ["unflip", "unban"]);
        assert_eq!(names("/UnB"), ["unban"]);
        assert_eq!(names("/kic"), ["remove"]);
        assert_eq!(names("/invite @a"), ["invite"]);
        for none in ["", "Hallo /", "//", "/xyz", "/etc/hosts", "/me a\nb"] {
            assert!(names(none).is_empty(), "{none}");
        }
    }

    #[test]
    fn every_listed_command_is_understood() {
        for command in SLASH_COMMANDS {
            let args = match command.name {
                "join" => "#a:x",
                _ => "@a:x",
            };
            let line = format!("/{} {args}", command.name);
            assert!(parse_slash(&line).is_ok(), "{line}");
        }
    }

    #[test]
    fn ordinary_text_stays_text() {
        for (input, body) in [
            ("Hallo", "Hallo"),
            ("/etc/hosts ist leer", "/etc/hosts ist leer"),
            ("/ allein", "/ allein"),
            ("//me lacht", "/me lacht"),
        ] {
            assert_eq!(parse_slash(input), Ok(Slash::Markdown(body.into())));
        }
    }

    #[test]
    fn commands_and_their_mistakes() {
        assert_eq!(
            parse_slash("/shrug  na *gut*"),
            Ok(Slash::Text {
                kind: TextKind::Plain,
                body: "¯\\_(ツ)_/¯ na *gut*".into()
            })
        );
        assert_eq!(
            parse_slash("/KICK @a:x"),
            Ok(Slash::Room(RoomChange::Remove("@a:x".into())))
        );
        for wrong in [
            "/foo",
            "/me",
            "/invite anna",
            "/join anna",
            "/ban @a:x weil",
        ] {
            assert!(parse_slash(wrong).is_err(), "{wrong}");
        }
    }
}
