//! A backstop against real NHL teams in front of friends. Our games report
//! only their own league's teams, but a modded client could send anything, so
//! a scoreboard side that looks like an NHL club is shown as plain Home or
//! Away instead.

/// The 32 current clubs, their common short forms, and relocated or defunct ones.
const CODES: &[&str] = &[
    "ANA", "ARI", "BOS", "BUF", "CAR", "CBJ", "CGY", "CHI", "COL", "DAL", "DET", "EDM", "FLA",
    "LAK", "MIN", "MTL", "NJD", "NSH", "NYI", "NYR", "OTT", "PHI", "PIT", "SEA", "SJS", "STL",
    "TBL", "TOR", "UTA", "VAN", "VGK", "WPG", "WSH", "LA", "NJ", "SJ", "TB", "MON", "WAS", "CLB",
    "CLS", "NAS", "LV", "VEG", "UTAH", "ATL", "PHX", "HFD", "QUE", "WIN", "MNS", "CLR", "KCS",
    "AFM", "CLE", "OAK", "CGS", "CSE", "PHA", "PIR",
];

/// Club nicknames, matched as whole words.
const NAMES: &[&str] = &[
    "ducks",
    "bruins",
    "sabres",
    "hurricanes",
    "blue jackets",
    "flames",
    "blackhawks",
    "avalanche",
    "stars",
    "red wings",
    "oilers",
    "panthers",
    "kings",
    "wild",
    "canadiens",
    "habs",
    "devils",
    "predators",
    "islanders",
    "rangers",
    "senators",
    "flyers",
    "penguins",
    "kraken",
    "sharks",
    "blues",
    "lightning",
    "maple leafs",
    "leafs",
    "mammoth",
    "utah hockey club",
    "canucks",
    "golden knights",
    "jets",
    "capitals",
    "coyotes",
    "thrashers",
    "whalers",
    "nordiques",
    "north stars",
    "rockies",
    "scouts",
    "seals",
    "barons",
];

pub fn is_nhl_code(abbr: &str) -> bool {
    CODES
        .iter()
        .any(|code| code.eq_ignore_ascii_case(abbr.trim()))
}

pub fn has_nhl_name(name: &str) -> bool {
    let words: Vec<String> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    NAMES.iter().any(|nickname| {
        let parts: Vec<&str> = nickname.split(' ').collect();
        words
            .windows(parts.len())
            .any(|window| window == parts.as_slice())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_and_nicknames() {
        assert!(
            is_nhl_code("tor") && is_nhl_code("BOS") && is_nhl_code("HFD") && is_nhl_code("KCS")
        );
        assert!(!is_nhl_code("ASH") && !is_nhl_code("LMK") && !is_nhl_code("HOME"));
        assert!(has_nhl_name("Toronto Maple Leafs") && has_nhl_name("the BRUINS"));
        assert!(!has_nhl_name("Ashmere Harriers") && !has_nhl_name("Lake Marlow Kodiaks"));
    }

    #[test]
    fn no_puck_lab_league_team_is_caught() {
        for abbr in [
            "ASH", "CSR", "ECF", "FDG", "HRN", "IRV", "LBC", "LMK", "MST", "RDG", "SVS", "WWK",
        ] {
            assert!(!is_nhl_code(abbr), "{abbr}");
        }
    }
}
