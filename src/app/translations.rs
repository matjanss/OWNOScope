//! Every text the interface can show has a translation in every language.

use std::collections::BTreeSet;

use crate::lang::{self, Language};

/// The text of the string literal starting just after its opening quote.
fn literal(code: &str) -> String {
    let mut out = String::new();
    let mut chars = code.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => return out,
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                // A line continuation takes the white space after it along.
                Some('\n') => while chars.next_if(|c| c.is_whitespace()).is_some() {},
                Some('u') => {
                    let hex: String = chars.by_ref().skip(1).take_while(|&c| c != '}').collect();
                    out.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
                }
                Some(other) => out.push(other),
                None => break,
            },
            c => out.push(c),
        }
    }
    panic!("a literal without an end")
}

/// The literals handed to `tr` in the window's code, and the windows' titles.
fn in_code(found: &mut BTreeSet<String>) {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app");
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.ends_with("translations.rs") {
            continue;
        }
        let code = std::fs::read_to_string(path).unwrap();
        // A tool window's title is handed to `tr` when it is shown.
        let calls = code.match_indices("tr(").chain(code.match_indices("tool_window("));
        for (at, call) in calls {
            // Not the end of a longer name.
            if code[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            if let Some(rest) = code[at + call.len()..].trim_start().strip_prefix('"') {
                found.insert(literal(rest));
            }
        }
    }
}

/// The texts handed to `tr` as values: names from lists.
fn from_lists(found: &mut BTreeSet<String>) {
    use super::{controls, keys, theme};
    use crate::settings::{Acquire, Filter, MultiOut, VideoStandard, VideoSync};
    use crate::{jitter, measure, search, softtrig, spectrum, stimulus};
    let mut add = |text: &str| {
        found.insert(text.into());
    };
    measure::Metric::ALL.into_iter().for_each(|m| add(m.label()));
    crate::decode::stack::ReadAs::ALL.into_iter().for_each(|v| add(v.label()));
    crate::declog::Format::ALL.into_iter().for_each(|v| add(v.label()));
    super::decoding::LabelAs::ALL.into_iter().for_each(|v| add(v.label()));
    crate::decode::stack::LIST_HEADS.into_iter().for_each(&mut add);
    VideoStandard::ALL.into_iter().for_each(|v| add(v.label()));
    VideoSync::ALL.into_iter().for_each(|v| add(v.label()));
    Filter::ALL.into_iter().for_each(|v| add(v.label()));
    Acquire::ALL.into_iter().for_each(|v| add(v.label()));
    jitter::Quantity::ALL.into_iter().for_each(|v| add(v.label()));
    jitter::breakdown::PROBLEMS.into_iter().for_each(&mut add);
    search::What::ALL.into_iter().for_each(|v| add(v.label()));
    search::Wanted::of(crate::decode::Protocol::Uart).into_iter().for_each(|v| add(v.label()));
    spectrum::Window::ALL.into_iter().for_each(|v| add(v.label()));
    spectrum::DbUnit::ALL.into_iter().for_each(|v| add(v.label()));
    spectrum::TraceMode::ALL.into_iter().for_each(|v| add(v.label()));
    for kind in softtrig::Kind::ALL {
        add(kind.label());
        add(kind.hint());
    }
    for field in [softtrig::Field::Data, softtrig::Field::Address, softtrig::Field::Identifier] {
        add(field.label());
    }
    for kind in stimulus::Kind::ALL {
        add(kind.label());
        add(kind.port_help().0);
        add(kind.port_help().1);
    }
    crate::tones::Kind::ALL.into_iter().for_each(|k| add(k.label()));
    super::digital::Scheme::ALL.into_iter().for_each(|a| add(a.label()));
    super::panes::Split::ALL.into_iter().for_each(|a| add(a.label()));
    super::panes::MathPane::ALL.into_iter().for_each(|a| add(a.label()));
    crate::spectrogram::Scheme::ALL.into_iter().for_each(|a| add(a.label()));
    theme::Appearance::ALL.into_iter().for_each(|a| add(a.label()));
    theme::Accent::ALL.into_iter().for_each(|a| add(a.label()));
    theme::Density::ALL.into_iter().for_each(|a| add(a.label()));
    theme::SliderFeel::ALL.into_iter().for_each(|a| add(a.label()));
    theme::Section::ALL.into_iter().for_each(|a| add(a.label()));
    super::probe_window::texts().into_iter().for_each(&mut add);
    crate::stimulus::Kind::ALL.iter().flat_map(|k| k.shapes()).for_each(|s| add(s.label()));
    {
        use crate::stimulus::pattern::Fault;
        [Fault::None, Fault::Parity, Fault::Stop, Fault::Nack, Fault::Crc, Fault::Checksum]
            .into_iter()
            .for_each(|f| add(f.label()));
    }
    crate::stimulus::BurstKind::ALL.into_iter().for_each(|k| add(k.label()));
    crate::stimulus::ModKind::ALL.into_iter().for_each(|k| add(k.label()));
    super::generator_card::Mode::ALL.into_iter().for_each(|m| add(m.label()));
    [MultiOut::Trigger, MultiOut::PassFail, MultiOut::Level].map(controls::multi_label).into_iter().for_each(&mut add);
    controls::FORMULAS.iter().for_each(|f| add(f.0));
    add(super::softtrig_pane::FEWER);
    add(super::decoding::SPLIT_HINT);
    add(super::decoding::CARD_HINT);
    add(super::decoding::INFRARED_HINT);
    add(super::decoding::PN532_HINT);
    add(crate::decode::Protocol::MagStripe.label());
    add(crate::decode::Protocol::Quadrature.label());
    add(crate::decode::Protocol::Wiegand.label());
    add(crate::decode::Protocol::Infrared.label());
    add(crate::decode::Protocol::Smartcard.label());
    super::views::CLOSABLE.into_iter().for_each(&mut add);
    for (key, what) in keys::HELP {
        add(key);
        add(what);
    }
}

fn keys_wanted() -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    in_code(&mut found);
    from_lists(&mut found);
    // Names that are the same everywhere need no entry.
    found.retain(|t| t.chars().filter(|c| c.is_lowercase()).count() > 0);
    found
}

fn table(language: Language) -> Vec<(String, String)> {
    let file = match language {
        Language::German => include_str!("../../assets/lang/de.txt"),
        Language::French => include_str!("../../assets/lang/fr.txt"),
        Language::English => "",
    };
    let plain = |l: &str| l.replace("\\n", "\n");
    let lines: Vec<&str> = file.lines().filter(|l| !l.is_empty() && !l.starts_with("# ")).collect();
    assert!(lines.len().is_multiple_of(2), "{language:?}: a text without its translation");
    lines.chunks(2).map(|p| (plain(p[0]), plain(p[1]))).collect()
}

#[test]
fn every_language_has_every_text_and_no_other() {
    let wanted = keys_wanted();
    for language in [Language::German, Language::French] {
        let table = table(language);
        let have: BTreeSet<String> = table.iter().map(|e| e.0.clone()).collect();
        assert_eq!(have.len(), table.len(), "{language:?}: a text is there twice");
        let missing: Vec<_> = wanted.difference(&have).map(|t| t.replace('\n', "\\n")).collect();
        assert!(missing.is_empty(), "{language:?} lacks {} texts:\n{}", missing.len(), missing.join("\n"));
        let unused: Vec<_> = have.difference(&wanted).collect();
        assert!(unused.is_empty(), "{language:?} has texts the program lacks: {unused:#?}");
    }
}

#[test]
fn translations_keep_the_places_and_the_marks() {
    for language in [Language::German, Language::French] {
        for (english, other) in table(language) {
            let places = |t: &str| t.matches("{}").count();
            assert_eq!(places(&english), places(&other), "{language:?}: {english}");
            // Marks such as ● and ▶, and spaces that join a text to another.
            let ends = |t: &str| {
                let first = t.chars().next().filter(|c| !c.is_alphanumeric() && !c.is_ascii_punctuation());
                (first, t.starts_with(' '), t.ends_with(' '), t.ends_with('…'))
            };
            assert_eq!(ends(&english), ends(&other), "{language:?}: {english}");
        }
    }
}

#[test]
fn the_chosen_language_is_that_of_this_thread_only() {
    assert_eq!(lang::tr("Auto set"), "Auto set");
    lang::choose(Language::German);
    assert_ne!(lang::tr("Auto set"), "Auto set");
    assert_eq!(lang::tr("no such text"), "no such text");
    std::thread::spawn(|| assert_eq!(lang::tr("Auto set"), "Auto set")).join().unwrap();
    lang::choose(Language::English);
    assert_eq!(lang::fill("{} of {}", &[&1, &"two"]), "1 of two");
}
