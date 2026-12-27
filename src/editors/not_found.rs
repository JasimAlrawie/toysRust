//! Command Not Found is a PowerShell 7 module that the user's profile imports. This is what the
//! scripts of PowerToys do to that profile, as pure functions.

const MARK: &str = "f45873b3-b655-43a6-b217-97c00aa0db58";
/// Profiles written by older PowerToys import a copy of the module that came with them.
const OLD_MARK: &str = "34de4b3d-13a8-4540-b76d-b9e8d3851756";
const IMPORT: &str = "Import-Module -Name Microsoft.WinGet.CommandNotFound";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State { Absent, Installed, Outdated }

pub fn state(profile: &str) -> State {
    if profile.contains(OLD_MARK) {
        State::Outdated
    } else if profile.contains(MARK) {
        State::Installed
    } else {
        State::Absent
    }
}

fn marked(line: &str) -> bool {
    line.contains(MARK) || line.contains(OLD_MARK)
}

fn old_import(line: &str) -> bool {
    let l = line.trim();
    l.starts_with("Import-Module \"") && l.ends_with("WinGetCommandNotFound.psd1\"")
}

/// The profile that imports the module; None if it already does.
pub fn install(profile: &str) -> Option<String> {
    match state(profile) {
        State::Installed => None,
        State::Outdated => Some(profile.split_inclusive('\n').map(|l| {
            let text = l.trim_end_matches(['\r', '\n']);
            let new = if old_import(text) { IMPORT.into() } else { text.replace(OLD_MARK, MARK) };
            format!("{new}{}", &l[text.len()..])
        }).collect()),
        State::Absent => Some(format!("{profile}\r\n#{MARK} PowerToys CommandNotFound module\r\n\r\n{IMPORT}\r\n#{MARK}\r\n")),
    }
}

/// The profile without the lines between the two marks; None if there are none.
pub fn uninstall(profile: &str) -> Option<String> {
    let lines: Vec<&str> = profile.lines().collect();
    let marks = lines.iter().filter(|l| marked(l)).count();
    if marks == 0 {
        return None;
    }
    let mut inside = false;
    let kept = lines.iter().filter(|line| {
        // With a mark missing, PowerToys drops the rest of the file: only drop what is surely ours.
        if marks % 2 == 1 {
            return !marked(line) && !old_import(line) && line.trim() != IMPORT;
        }
        if marked(line) {
            inside = !inside;
            return false;
        }
        !inside
    });
    Some(kept.map(|l| format!("{l}\r\n")).collect())
}

/// What the requirement check printed: (PowerShell 7.4 or newer, its WinGet client is recent
/// enough, the module itself is there).
pub fn checks(output: &str) -> (bool, bool, bool) {
    let has = |word| output.lines().any(|l| l.trim() == word);
    (has("ps:ok"), has("client:ok"), has("module:ok"))
}

pub const CHECK: &str = "if ($PSVersionTable.PSVersion -ge 7.4) { 'ps:ok' }; if (Get-Module -ListAvailable -Name Microsoft.WinGet.Client | Where-Object Version -ge '1.29.380') { 'client:ok' }; if (Get-Module -ListAvailable -Name Microsoft.WinGet.CommandNotFound) { 'module:ok' }";

pub const ENABLE: &str = "$features = (Get-ExperimentalFeature).Name; 'PSFeedbackProvider', 'PSCommandNotFoundSuggestion' | Where-Object { $features -contains $_ } | ForEach-Object { Enable-ExperimentalFeature $_ }; if (-not (Get-Module -ListAvailable -Name Microsoft.WinGet.CommandNotFound)) { Install-Module -Name Microsoft.WinGet.CommandNotFound -Force }; if (Get-Module -ListAvailable -Name Microsoft.WinGet.CommandNotFound) { 'module:ok' }";

pub const CLIENT: &str = "if (Get-Module -ListAvailable -Name Microsoft.WinGet.Client) { Update-Module -Name Microsoft.WinGet.Client -Force } else { Install-Module -Name Microsoft.WinGet.Client }; pause";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_and_removes_only_its_own_lines() {
        let mine = "Set-Alias g git\r\n";
        let with = install(mine).unwrap();
        assert_eq!(with, format!("{mine}\r\n#{MARK} PowerToys CommandNotFound module\r\n\r\n{IMPORT}\r\n#{MARK}\r\n"));
        assert_eq!((state(mine), state(&with), install(&with)), (State::Absent, State::Installed, None));
        assert_eq!(uninstall(&format!("{with}# after\r\n")).unwrap(), format!("{mine}\r\n# after\r\n"));
        assert_eq!(uninstall(mine), None);
        assert!(install("").unwrap().contains(IMPORT));
    }

    #[test]
    fn upgrades_what_older_powertoys_wrote() {
        let old = format!("a\n#{OLD_MARK} PowerToys CommandNotFound module\nImport-Module \"C:\\Apps\\WinGetCommandNotFound.psd1\"\n#{OLD_MARK}\n");
        assert_eq!(state(&old), State::Outdated);
        let new = install(&old).unwrap();
        assert_eq!(new, format!("a\n#{MARK} PowerToys CommandNotFound module\n{IMPORT}\n#{MARK}\n"));
        assert_eq!(uninstall(&old).unwrap(), "a\r\n");
    }

    #[test]
    fn a_missing_mark_does_not_lose_the_rest() {
        let broken = format!("a\n#{MARK}\n{IMPORT}\nb\n");
        assert_eq!(uninstall(&broken).unwrap(), "a\r\nb\r\n");
    }

    #[test]
    fn reads_the_requirement_check() {
        assert_eq!(checks("ps:ok\r\nmodule:ok\r\n"), (true, false, true));
        assert_eq!(checks("The term 'ps:ok' is not recognized"), (false, false, false));
    }
}
