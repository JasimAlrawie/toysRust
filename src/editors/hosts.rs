//! The hosts file as PowerToys' editor reads and writes it: entries it understands are rewritten in
//! columns, every other line is kept as it was, above or below them.
use crate::settings::Props;
use std::{
    collections::{HashMap, HashSet},
    fs, io::{self, Seek, Write},
    net::Ipv6Addr,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

/// More names than this on one line and Windows ignores them, so lines are split.
pub const MAX_HOSTS: usize = 9;
const BACKUP: &str = "_PowerToysBackup_";
const LOOPBACK: [&str; 7] = ["0.0.0.0", "::", "::0", "0:0:0:0:0:0:0:0", "127.0.0.1", "::1", "0:0:0:0:0:0:0:1"];

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub warning: bool,
    pub loopback_duplicates: bool,
    pub additional_at_bottom: bool,
    pub bom: bool,
    pub no_leading_spaces: bool,
    pub backup: bool,
    pub backup_path: PathBuf,
    /// 0 never, 1 keep a number of them, 2 by age.
    pub delete_mode: i32,
    pub days: i32,
    pub count: i32,
}

impl Settings {
    pub fn read(p: &Props) -> Settings {
        let folder = p.str("BackupPath").filter(|s| !s.is_empty()).map_or_else(|| system_folder().join("etc"), PathBuf::from);
        Settings {
            warning: p.bool("ShowStartupWarning", true),
            loopback_duplicates: p.bool("LoopbackDuplicates", false),
            additional_at_bottom: p.int("AdditionalLinesPosition", 0, 0..=1) == 1,
            bom: p.int("Encoding", 0, 0..=1) == 1,
            no_leading_spaces: p.bool("NoLeadingSpaces", false),
            backup: p.bool("BackupHosts", true),
            backup_path: folder,
            delete_mode: p.int("DeleteBackupsMode", 2, 0..=2),
            days: p.int("DeleteBackupsDays", 15, i32::MIN..=i32::MAX),
            count: p.int("DeleteBackupsCount", 5, i32::MIN..=i32::MAX),
        }
    }
}

fn system_folder() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32").join("drivers")
}

pub fn file() -> PathBuf {
    system_folder().join("etc").join("hosts")
}

pub fn valid_ipv4(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() == 4 && parts.iter().all(|p| (1..=3).contains(&p.len()) && p.bytes().all(|c| c.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|n| n <= 255))
}

pub fn valid_ipv6(s: &str) -> bool {
    match s.split_once('%') {
        // Only link-local addresses may name their interface.
        Some((a, zone)) => a.starts_with("fe80:") && !zone.is_empty() && zone.bytes().all(|c| c.is_ascii_alphanumeric()) && a.parse::<Ipv6Addr>().is_ok(),
        None => s.parse::<Ipv6Addr>().is_ok(),
    }
}

/// What .NET's `Uri.CheckHostName` accepts (see tests/data/hostnames.txt).
pub fn valid_host(s: &str) -> bool {
    let literal = s.strip_prefix('[').and_then(|s| s.strip_suffix(']')).unwrap_or(s);
    if literal.contains(':') {
        return valid_ipv6(literal) || literal.split_once('%').is_some_and(|(a, _)| a.parse::<Ipv6Addr>().is_ok());
    }
    let label = |l: &str| l.chars().next().is_some_and(char::is_alphanumeric) && l.chars().count() <= 63 && l.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_');
    s.strip_suffix('.').unwrap_or(s).split('.').all(label)
}

/// Names separated by single spaces.
pub fn valid_hosts(hosts: &str, limit: bool) -> bool {
    !hosts.trim().is_empty() && !(limit && hosts.split(' ').count() > MAX_HOSTS) && hosts.split(' ').all(valid_host)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub address: String,
    pub hosts: String,
    pub comment: String,
    pub active: bool,
}

impl Entry {
    pub fn new(address: &str, hosts: &str, comment: &str, active: bool) -> Entry {
        Entry { address: address.trim().into(), hosts: hosts.trim().into(), comment: comment.trim().into(), active }
    }

    pub fn parse(line: &str) -> Entry {
        let line = line.trim();
        let mut parts = line.trim_start_matches([' ', '#']).split('#');
        let mut words = parts.next().unwrap_or("").split([' ', '\t']).map(str::trim).filter(|w| !w.is_empty()).peekable();
        let address = words.next_if(|w| valid_ipv4(w) || valid_ipv6(w)).unwrap_or("");
        let hosts = words.collect::<Vec<_>>().join(" ");
        Entry { address: address.into(), hosts, comment: parts.collect::<Vec<_>>().join("#").trim().into(), active: !line.starts_with('#') }
    }

    pub fn is_ipv6(&self) -> bool {
        valid_ipv6(&self.address)
    }

    /// The two examples in the file Windows ships are comments, not entries.
    fn example(&self) -> bool {
        let is = |a, h, c| self.address == a && self.hosts == h && self.comment == c;
        is("102.54.94.97", "rhino.acme.com", "source server") || is("38.25.63.10", "x.acme.com", "x client host")
    }

    fn check(&self, limit: bool) -> bool {
        !self.example() && (valid_ipv4(&self.address) || self.is_ipv6()) && valid_hosts(&self.hosts, limit)
    }

    pub fn valid(&self) -> bool {
        self.check(true)
    }
}

/// The entries of the file and the lines that are not one.
pub fn read(text: &str) -> (Vec<Entry>, String) {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text).replace("\r\n", "\n").replace('\r', "\n");
    let (mut entries, mut other) = (vec![], vec![]);
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let entry = Entry::parse(line);
        if entry.valid() {
            entries.push(entry);
        } else if entry.check(false) {
            let names: Vec<&str> = entry.hosts.split(' ').collect();
            entries.extend(names.chunks(MAX_HOSTS).map(|c| Entry { hosts: c.join(" "), ..entry.clone() }));
        } else {
            other.push(line);
        }
    }
    (entries, other.join("\r\n"))
}

/// The new contents of the file.
pub fn write_text(additional: &str, entries: &[Entry], s: &Settings) -> String {
    let widest = |f: fn(&Entry) -> &str| entries.iter().map(|e| f(e).len()).max().unwrap_or(0) + 1;
    let (addresses, names) = (widest(|e| &e.address), widest(|e| &e.hosts));
    let indent = !s.no_leading_spaces && entries.iter().any(|e| !e.active);
    let mut lines: Vec<String> = entries.iter().filter(|e| e.valid()).map(|e| {
        let start = if !e.active { "# " } else if indent { "  " } else { "" };
        let mut line = format!("{start}{:addresses$}{:names$}", e.address, e.hosts);
        if !e.comment.is_empty() {
            line = format!("{line}# {}", e.comment);
        }
        line.trim_end().to_string()
    }).collect();
    if !additional.trim().is_empty() {
        lines.insert(if s.additional_at_bottom { lines.len() } else { 0 }, additional.replace("\r\n", "\n").replace('\r', "\n").replace('\n', "\r\n"));
    }
    lines.iter().map(|l| format!("{l}\r\n")).collect()
}

/// Which entries repeat another: same kind of address and a name in common, or the same address on
/// several lines that could have been one.
pub fn duplicates(entries: &[Entry], loopback: bool) -> Vec<bool> {
    let names: Vec<HashSet<String>> = entries.iter().map(|e| e.hosts.split(' ').map(str::to_lowercase).collect()).collect();
    let keys: Vec<(bool, String)> = entries.iter().map(|e| (e.is_ipv6(), e.address.to_lowercase())).collect();
    let short: Vec<bool> = entries.iter().map(|e| e.hosts.split(' ').count() < MAX_HOSTS).collect();
    // Counted once, so that the long lists that block advertisements stay quick.
    let mut with_name = HashMap::new();
    let mut at_address: HashMap<&(bool, String), (usize, usize)> = HashMap::new();
    for i in 0..entries.len() {
        names[i].iter().for_each(|n| *with_name.entry((keys[i].0, n.as_str())).or_insert(0) += 1);
        let at = at_address.entry(&keys[i]).or_default();
        *at = (at.0 + 1, at.1 + short[i] as usize);
    }
    (0..entries.len()).map(|i| {
        if !loopback && LOOPBACK.contains(&entries[i].address.as_str()) {
            return false;
        }
        let (all, few) = at_address[&keys[i]];
        names[i].iter().any(|n| with_name[&(keys[i].0, n.as_str())] > 1) || all > 1 && short[i] && few > 1
    }).collect()
}

/// Copies the file aside. `stamp` is the local time as yyyyMMddHHmmss.
pub fn back_up(hosts: &Path, s: &Settings, stamp: &str) -> io::Result<bool> {
    if !s.backup || !hosts.exists() {
        return Ok(false);
    }
    fs::create_dir_all(&s.backup_path)?;
    fs::copy(hosts, s.backup_path.join(format!("hosts{BACKUP}{stamp}")))?;
    Ok(true)
}

/// Removes the backups that the settings no longer want.
pub fn delete_backups(s: &Settings, now: SystemTime) {
    let keep = match s.delete_mode {
        1 if s.count >= 1 => s.count as usize,
        2 if s.days >= 1 => s.count.max(0) as usize,
        _ => return,
    };
    let Ok(folder) = fs::read_dir(&s.backup_path) else { return };
    let mut found: Vec<(SystemTime, PathBuf)> = folder.flatten()
        .filter(|f| f.file_name().to_string_lossy().contains(BACKUP))
        .filter_map(|f| Some((f.metadata().ok()?.created().ok()?, f.path())))
        .collect();
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    let oldest = now.checked_sub(Duration::from_secs(s.days.max(0) as u64 * 86400)).unwrap_or(SystemTime::UNIX_EPOCH);
    for (made, path) in found.into_iter().skip(keep) {
        if s.delete_mode == 1 || made < oldest {
            let _ = fs::remove_file(path);
        }
    }
}

/// Writes over the file in place, which keeps its attributes and rights.
pub fn save(hosts: &Path, text: &str, bom: bool) -> io::Result<()> {
    let mut file = fs::OpenOptions::new().write(true).create(true).truncate(false).open(hosts)?;
    let mark: &[u8] = if bom { &[0xEF, 0xBB, 0xBF] } else { &[] };
    file.write_all(&[mark, text.as_bytes()].concat())?;
    let end = file.stream_position()?;
    file.set_len(end)
}

pub fn read_only(hosts: &Path) -> bool {
    fs::metadata(hosts).is_ok_and(|m| m.permissions().readonly())
}

pub fn make_writable(hosts: &Path) -> io::Result<()> {
    let mut p = fs::metadata(hosts)?.permissions();
    // Only meant for Windows, where it clears the read-only attribute and nothing else.
    #[allow(clippy::permissions_set_readonly_false)]
    p.set_readonly(false);
    fs::set_permissions(hosts, p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::{FileTimesExt, MetadataExt, OpenOptionsExt};

    fn defaults() -> Settings {
        Settings::read(&Props(&serde_json::Value::Null))
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("toysrust-hosts-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn lines(l: &[&str]) -> String {
        l.iter().map(|l| format!("{l}\r\n")).collect()
    }

    #[test]
    fn entries_with_one_or_more_names_parse() {
        for hosts in ["host", "host host.local"] {
            let spaced = hosts.replace(' ', "\t\t");
            for (line, comment, active) in [
                (format!("\t\t10.1.1.1\t\t{spaced}\t\t"), "", true),
                (format!("  10.1.1.1  {hosts}  "), "", true),
                (format!("10.1.1.1 {hosts}"), "", true),
                (format!("\t\t#\t\t10.1.1.1\t{spaced}\t\t"), "", false),
                (format!("#10.1.1.1 {hosts}"), "", false),
                (format!("\t\t10.1.1.1\t\t{spaced}\t\t#\t\tcomment\t\t"), "comment", true),
                (format!("10.1.1.1 {hosts}#comment"), "comment", true),
                (format!("  #  10.1.1.1  {hosts}  #  comment  "), "comment", false),
                (format!("# #10.1.1.1 {hosts}#comment"), "comment", false),
                (format!("# # \t10.1.1.1 {hosts}#comment"), "comment", false),
            ] {
                let e = Entry::parse(&line);
                assert_eq!(e, Entry::new("10.1.1.1", hosts, comment, active), "{line:?}");
                assert!(e.valid(), "{line:?}");
            }
        }
    }

    #[test]
    fn other_lines_are_not_entries() {
        for line in [
            "\t\t10.1.1.1\t\t", "10.1.1.1", "host", "10 host", "host 10.1.1.1", "# comment 10.1.1.1 host # comment",
            "10.1.1.1 host01 host02 host03 host04 host05 host06 host07 host08 host09 host10",
            "102.54.94.97 rhino.acme.com # source server", "38.25.63.10 x.acme.com # x client host",
        ] {
            assert!(!Entry::parse(line).valid(), "{line:?}");
        }
    }

    #[test]
    fn addresses() {
        for a in ["0.0.0.0", "127.0.0.1", "255.255.255.255", "01.01.01.01"] {
            assert!(valid_ipv4(a), "{a}");
        }
        for a in ["256.0.0.0", "0.0.0.256", "999.999.999.999", "1.2.3", "1.2.3.4.5", "1.2.3.", ".1.2.3", "1..2.3", "a.b.c.d", "192.168.1.1/24", "192.168.1.1:80", "-1.0.0.0", "", "  "] {
            assert!(!valid_ipv4(a), "{a}");
        }
        for a in ["::1", "::", "2001:0db8:85a3:0000:0000:8a2e:0370:7334", "2001:db8:85a3::8a2e:370:7334", "fe80::1", "ff02::1", "::ffff:192.168.1.1", "fe80::1%eth0"] {
            assert!(valid_ipv6(a), "{a}");
        }
        for a in ["2001:db8:85a3:0:0:8a2e:370:7334:extra", "gggg::1", "12345::1", "192.168.1.1", "::ffff:999.999.999.999", "hello", "", "\t"] {
            assert!(!valid_ipv6(a), "{a}");
        }
    }

    #[test]
    fn host_names_as_dotnet_checks_them() {
        for line in include_str!("../../tests/data/hostnames.txt").lines() {
            let (answer, name) = line.split_once('\t').unwrap();
            assert_eq!(valid_host(name), answer == "1", "{name:?}");
        }
        assert!(valid_hosts("example.com www.example.com api.example.com", true));
        assert!(!valid_hosts("host_with!invalid@chars", false) && !valid_hosts("", false) && !valid_hosts("\t", false));
        let ten = (1..=10).map(|i| format!("h{i}")).collect::<Vec<_>>();
        assert!(!valid_hosts(&ten.join(" "), true) && valid_hosts(&ten.join(" "), false) && valid_hosts(&ten[..9].join(" "), true));
    }

    /// Reads `before`, lets `change` edit, and returns what would be written.
    fn rewrite(before: &[&str], s: &Settings, change: impl FnOnce(&mut Vec<Entry>)) -> String {
        let (mut entries, other) = read(&lines(before));
        change(&mut entries);
        write_text(&other, &entries, s)
    }

    const TWO: [&str; 2] = ["10.1.1.1 host host.local # comment", "10.1.1.2 host2 host2.local # another comment"];
    const NEW: fn(&mut Vec<Entry>) = |e| e.push(Entry::new("10.1.1.30", "host30 host30.local", "new entry", false));

    #[test]
    fn writes_columns_as_the_original() {
        let added = rewrite(&TWO, &defaults(), NEW);
        assert_eq!(added, lines(&["  10.1.1.1  host host.local     # comment", "  10.1.1.2  host2 host2.local   # another comment", "# 10.1.1.30 host30 host30.local # new entry"]));
        let tight = rewrite(&TWO, &Settings { no_leading_spaces: true, ..defaults() }, NEW);
        assert_eq!(tight, lines(&["10.1.1.1  host host.local     # comment", "10.1.1.2  host2 host2.local   # another comment", "# 10.1.1.30 host30 host30.local # new entry"]));
        assert_eq!(rewrite(&TWO, &defaults(), |e| _ = e.remove(0)), lines(&TWO[1..]));
        let updated = rewrite(&TWO, &defaults(), |e| e[0] = Entry::new("10.1.1.10", "host host.local host1.local", "updated comment", false));
        assert_eq!(updated, lines(&["# 10.1.1.10 host host.local host1.local # updated comment", "  10.1.1.2  host2 host2.local           # another comment"]));
        assert_eq!(write_text("", &[], &defaults()), "");
    }

    #[test]
    fn other_lines_stay_above_or_below() {
        let before = ["# header", "10.1.1.1 host host.local   # comment", "# comment", "", "10.1.1.2 host2 host2.local # another comment", "# footer"];
        let entries = ["10.1.1.1 host host.local   # comment", "10.1.1.2 host2 host2.local # another comment"];
        let other = ["# header", "# comment", "# footer"];
        assert_eq!(rewrite(&before, &defaults(), |_| {}), lines(&[&other[..], &entries].concat()));
        assert_eq!(rewrite(&before, &Settings { additional_at_bottom: true, ..defaults() }, |_| {}), lines(&[&entries[..], &other].concat()));
    }

    #[test]
    fn long_lines_are_split_in_nines() {
        let names: Vec<String> = (1..=19).map(|i| format!("host{i:02}")).collect();
        let line = format!("10.1.1.1 {} # comment", names.join(" "));
        let expected = lines(&[
            &format!("10.1.1.1 {} # comment", names[..9].join(" ")),
            &format!("10.1.1.1 {} # comment", names[9..18].join(" ")),
            "10.1.1.1 host19                                                         # comment",
        ]);
        assert_eq!(rewrite(&[&line], &defaults(), |_| {}), expected);
    }

    #[test]
    fn repeated_names_and_addresses() {
        let of = |l: &[&str], loopback| duplicates(&l.iter().map(|l| Entry::parse(l)).collect::<Vec<_>>(), loopback);
        let local = ["127.0.0.1 a.example", "127.0.0.1 b.example"];
        assert_eq!((of(&local, true), of(&local, false)), (vec![true, true], vec![false, false]));
        assert_eq!(of(&["10.0.0.1 a", "10.0.0.2 A", "::1 a", "10.0.0.3 b"], false), [true, true, false, false]);
        // A full line and a short one with the same address could not have been one.
        let full = format!("10.0.0.9 {}", (1..=9).map(|i| format!("h{i}")).collect::<Vec<_>>().join(" "));
        assert_eq!(of(&[&full, "10.0.0.9 z"], false), [false, false]);
    }

    #[test]
    fn saving_keeps_attributes_and_backs_up_once_asked() {
        let dir = temp("save");
        let hosts = dir.join("hosts");
        let s = Settings { backup_path: dir.join("backups"), ..defaults() };
        assert!(!back_up(&hosts, &s, "1").unwrap());
        // Hidden files can be written over too.
        fs::OpenOptions::new().write(true).create_new(true).attributes(2).open(&hosts).unwrap().write_all(b"a much longer old content").unwrap();
        assert!(back_up(&hosts, &s, "20260101000000").unwrap());
        save(&hosts, "new\r\n", true).unwrap();
        assert_eq!(fs::read(&hosts).unwrap(), b"\xEF\xBB\xBFnew\r\n");
        assert_eq!(fs::metadata(&hosts).unwrap().file_attributes() & 2, 2);
        assert_eq!(fs::read(s.backup_path.join("hosts_PowerToysBackup_20260101000000")).unwrap(), b"a much longer old content");
        assert!(!back_up(&hosts, &Settings { backup: false, ..s }, "2").unwrap());
        let mut p = fs::metadata(&hosts).unwrap().permissions();
        p.set_readonly(true);
        fs::set_permissions(&hosts, p).unwrap();
        assert!(read_only(&hosts) && save(&hosts, "x", false).is_err());
        make_writable(&hosts).unwrap();
        assert!(!read_only(&hosts));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn old_backups_are_deleted_as_configured() {
        let dir = temp("delete");
        let now = SystemTime::now();
        // Mode, count, days, how many of 30 made 5 to 34 days ago remain.
        for (mode, count, days, left) in [
            (0, 10, 10, 30), (1, -10, 0, 30), (1, 0, 0, 30), (1, 10, 0, 10),
            (2, -10, -10, 30), (2, -10, 10, 5), (2, 0, 10, 5), (2, 10, 0, 30), (2, 5, 1, 5), (2, 1, 15, 10), (2, 2, 2, 2),
        ] {
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            for i in 0..30u64 {
                let f = fs::File::create(dir.join(format!("hosts_PowerToysBackup_{i}"))).unwrap();
                let made = now - Duration::from_secs((i + 5) * 86400 + 3600);
                f.set_times(fs::FileTimes::new().set_created(made)).unwrap();
            }
            fs::write(dir.join("hosts_not_a_backup"), b"").unwrap();
            delete_backups(&Settings { backup_path: dir.clone(), delete_mode: mode, count, days, ..defaults() }, now);
            assert_eq!(fs::read_dir(&dir).unwrap().count(), left + 1, "mode {mode} count {count} days {days}");
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
