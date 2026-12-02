// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! What a Go executable's bytes say of where each copy comes from (spec
//! 0509): its build info, read by its sentinels; each copy's registering
//! package, from the hints (0492's `proto_init` for a clear copy, 0508's
//! hashed descriptor variable for a gzip one); the module that package
//! belongs to; and the pin, the distribution and version the build used.
//! Only exact evidence: a copy it is silent on gets no registrant.

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};

use git_seriate::format::Registrant;
use sha2::{Digest, Sha256};

/// The module information's sentinels, as Go's linker writes them around
/// it (runtime/debug's `modinfo`).
const INFO_START: [u8; 16] = [
    0x30, 0x77, 0xaf, 0x0c, 0x92, 0x74, 0x08, 0x02, 0x41, 0xe1, 0xc1, 0x07, 0xe6, 0xd6, 0x18, 0xe6,
];
const INFO_END: [u8; 16] = [
    0xf9, 0x32, 0x43, 0x31, 0x86, 0x18, 0x20, 0x72, 0x00, 0x82, 0x42, 0x10, 0x41, 0x16, 0xd8, 0xf2,
];

/// The build info's header (Go's `debug/buildinfo`): this magic, then the
/// pointer size and a flags byte; with the inline flag (Go 1.18 on), the
/// Go release and the module information follow at offset 32, each a
/// uvarint length and its bytes (spec 0514 S1).
const HEADER_MAGIC: &[u8] = b"\xff Go buildinf:";
const HEADER_INLINE: u8 = 0x2;

/// A Go build's module information (spec 0509 S1).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct BuildInfo {
    /// The `path` line: the main package's import path.
    pub path: Option<String>,
    /// The `mod` line: the main module's path and version.
    pub main: Option<(String, String)>,
    pub deps: Vec<Dep>,
    /// `build vcs.revision=…`.
    pub revision: Option<String>,
    /// Every `build` line, its key and value as written, in order (spec
    /// 0514 S1).
    pub settings: Vec<(String, String)>,
}

/// A `dep` line, with the `=>` line after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dep {
    pub path: String,
    pub version: String,
    pub replace: Option<Replace>,
    /// The `=>` line's two fields as written, before 0509 S1's reading
    /// (spec 0514 S1).
    pub written: Option<(String, String)>,
}

/// A replacement's right-hand side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Replace {
    Module {
        path: String,
        version: String,
    },
    /// A directory, as written (`./sdk`, `../x`, `/abs`).
    Directory(String),
}

/// At memory speed: a Go build without a build info is searched to its
/// end (spec 0509 S10).
fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    memchr::memmem::find(haystack, needle)
}

/// The Go release from the build info's header, when its strings are
/// inline (Go 1.18 on); `None` for a pointer header (N5) or none.
pub fn go_release(bytes: &[u8]) -> Option<String> {
    let at = memchr::memmem::find(bytes, HEADER_MAGIC)?;
    let header = bytes.get(at..at + 32)?;
    if header[15] & HEADER_INLINE == 0 {
        return None;
    }
    let (len, n) = uvarint(bytes.get(at + 32..)?)?;
    let start = at + 32 + n;
    let text = bytes.get(start..start.checked_add(usize::try_from(len).ok()?)?)?;
    std::str::from_utf8(text).ok().map(str::to_string)
}

/// A uvarint, and how many bytes it took.
fn uvarint(b: &[u8]) -> Option<(u64, usize)> {
    let mut value = 0u64;
    for (i, &byte) in b.iter().enumerate().take(10) {
        value |= u64::from(byte & 0x7f) << (7 * i);
        if byte & 0x80 == 0 {
            return Some((value, i + 1));
        }
    }
    None
}

/// The module information between the first start sentinel and the end
/// sentinel after it, or `None`: a byte search, no section table read.
pub fn build_info(bytes: &[u8]) -> Option<BuildInfo> {
    let start = find(bytes, &INFO_START)? + INFO_START.len();
    let end = start + find(&bytes[start..], &INFO_END)?;
    let text = std::str::from_utf8(&bytes[start..end]).ok()?;
    let mut info = BuildInfo::default();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.as_slice() {
            ["mod", path, version, ..] => info.main = Some((path.to_string(), version.to_string())),
            ["path", path, ..] => info.path = Some(path.to_string()),
            ["dep", path, version, ..] => info.deps.push(Dep {
                path: path.to_string(),
                version: version.to_string(),
                replace: None,
                written: None,
            }),
            ["=>", path, rest @ ..] => {
                let version = rest.first().copied().unwrap_or("");
                // A directory by its form, as Go tells one, whatever the
                // version field says: real builds write `(devel)` there.
                let replace = if is_directory(path) {
                    Replace::Directory(path.to_string())
                } else {
                    Replace::Module {
                        path: path.to_string(),
                        version: version.to_string(),
                    }
                };
                if let Some(dep) = info.deps.last_mut() {
                    dep.replace = Some(replace);
                    dep.written = Some((path.to_string(), version.to_string()));
                }
            }
            ["build", setting] => {
                let (key, value) = setting.split_once('=').unwrap_or((setting, ""));
                if key == "vcs.revision" {
                    info.revision = Some(value.to_string());
                }
                info.settings.push((key.to_string(), value.to_string()));
            }
            _ => {}
        }
    }
    Some(info)
}

/// Whether a replacement's right-hand side is a directory: a file path,
/// relative (`.`, `..`, `./…`, `../…`) or absolute, as Go's module files
/// tell one from a module path.
fn is_directory(path: &str) -> bool {
    path == "."
        || path == ".."
        || path.starts_with("./")
        || path.starts_with("../")
        || path.starts_with('/')
}

/// protoc-gen-go's sanitizing of a `.proto` name, `.proto` left out: what
/// its `file_<…>_proto_init` holds. Every byte but an ASCII letter or digit
/// is `_`; a leading digit is prefixed `_`.
pub fn sanitized(name: &str) -> String {
    let stem = name.strip_suffix(".proto").unwrap_or(name);
    let s: String = stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if s.starts_with(|c: char| c.is_ascii_digit()) {
        format!("_{s}")
    } else {
        s
    }
}

/// The old generators' variable suffix for a file: `_` and the first 8
/// bytes of SHA-256 of its name, in lowercase hex.
pub fn name_hash(name: &str) -> String {
    let digest = Sha256::digest(name.as_bytes());
    let hex: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
    format!("_{hex}")
}

/// What one input's bytes say, for its copies (spec 0509 S2, S3).
pub struct Go {
    /// Sanitized name → the packages whose `proto_init` has it.
    inits: HashMap<String, BTreeSet<String>>,
    /// `_<16 hex>` suffix → the packages whose variable has it.
    vars: HashMap<String, BTreeSet<String>>,
    info: Option<BuildInfo>,
    /// The Go release, from an inline header (spec 0514 S1).
    release: Option<String>,
}

impl Go {
    /// The input's Go evidence, or `None` when it has no Go hints (no
    /// `pclntab`): a C++ executable or a set (S7).
    pub fn read(bytes: &[u8]) -> Option<Go> {
        let hints = crate::hints::go_hints(bytes)?;
        let pairs = |key: &str| -> Vec<(String, String)> {
            hints[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| Some((e[0].as_str()?.to_string(), e[1].as_str()?.to_string())))
                .collect()
        };
        let mut inits: HashMap<String, BTreeSet<String>> = HashMap::new();
        for (package, name) in pairs("proto_init") {
            inits.entry(name).or_default().insert(package);
        }
        let mut vars: HashMap<String, BTreeSet<String>> = HashMap::new();
        for (package, suffix) in pairs("descriptor_vars") {
            vars.entry(suffix).or_default().insert(package);
        }
        Some(Go {
            inits,
            vars,
            info: build_info(bytes),
            release: go_release(bytes),
        })
    }

    /// What the snapshot records of this input's build (spec 0514 S1, S2):
    /// its build info as written, or `none` when it has none.
    pub fn record(&self) -> serde_yaml::Value {
        use serde_yaml::{Mapping, Value};
        let Some(info) = &self.info else {
            return Value::String("none".into());
        };
        let s = |t: &str| Value::String(t.to_string());
        let pair = |a: &str, b: &str| {
            let mut m = Mapping::new();
            m.insert(s("path"), s(a));
            m.insert(s("version"), s(b));
            Value::Mapping(m)
        };
        let mut m = Mapping::new();
        if let Some(path) = &info.path {
            m.insert(s("path"), s(path));
        }
        if let Some((path, version)) = &info.main {
            m.insert(s("main"), pair(path, version));
        }
        if let Some(release) = &self.release {
            m.insert(s("go"), s(release));
        }
        let build: Vec<Value> = info
            .settings
            .iter()
            .map(|(k, v)| Value::Sequence(vec![s(k), s(v)]))
            .collect();
        m.insert(s("build"), Value::Sequence(build));
        let deps: Vec<Value> = info
            .deps
            .iter()
            .map(|d| {
                let Value::Mapping(mut dep) = pair(&d.path, &d.version) else {
                    unreachable!()
                };
                if let Some((path, version)) = &d.written {
                    dep.insert(s("replace"), pair(path, version));
                }
                Value::Mapping(dep)
            })
            .collect();
        m.insert(s("deps"), Value::Sequence(deps));
        Value::Mapping(m)
    }

    /// The registrant of the copy named `name`, clear or gzip (S2): the one
    /// package its pairing gives, with its module and pin (S3).
    pub fn registrant(&self, name: &str, gzip: bool) -> Option<Registrant> {
        let packages = if gzip {
            self.vars.get(&name_hash(name))?
        } else {
            self.inits.get(&sanitized(name))?
        };
        if packages.len() != 1 {
            return None;
        }
        let package = packages.iter().next()?;
        let (module, pin) = match &self.info {
            Some(info) => match module_of(info, unvendored(package)) {
                Some((module, pin)) => (Some(module), pin),
                None => (None, None),
            },
            None => (None, None),
        };
        Some(Registrant {
            by: format!("go:{package}"),
            module,
            pin,
        })
    }
}

/// A package after its last `/vendor/`, if it has one.
fn unvendored(package: &str) -> &str {
    package.rsplit_once("/vendor/").map_or(package, |(_, p)| p)
}

/// The build info's longest module path equal to `package` or prefixing
/// it at a `/`, and the pin it gives (S3).
fn module_of(info: &BuildInfo, package: &str) -> Option<(String, Option<String>)> {
    let covers =
        |m: &str| package == m || package.strip_prefix(m).is_some_and(|r| r.starts_with('/'));
    let main = info
        .main
        .as_ref()
        .map(|(p, _)| p.as_str())
        .filter(|m| covers(m));
    let dep = info
        .deps
        .iter()
        .filter(|d| covers(&d.path))
        .max_by_key(|d| d.path.len());
    match (main, dep) {
        (Some(m), Some(d)) if d.path.len() > m.len() => Some((d.path.clone(), dep_pin(info, d))),
        (Some(m), _) => Some((m.to_string(), main_pin(info))),
        (None, Some(d)) => Some((d.path.clone(), dep_pin(info, d))),
        (None, None) => None,
    }
}

fn dep_pin(info: &BuildInfo, dep: &Dep) -> Option<String> {
    match &dep.replace {
        None => Some(format!("{}@{}", dep.path, dep.version)),
        Some(Replace::Module { path, version }) => Some(format!("{path}@{version}")),
        Some(Replace::Directory(d)) if d == "." || d.starts_with("./") => main_pin(info),
        Some(Replace::Directory(_)) => None,
    }
}

/// The main module at its revision; else at its version when it isn't
/// `(devel)`; else none.
fn main_pin(info: &BuildInfo) -> Option<String> {
    let (path, version) = info.main.as_ref()?;
    match &info.revision {
        Some(r) => Some(format!("{path}@{r}")),
        None if version != "(devel)" && !version.is_empty() => Some(format!("{path}@{version}")),
        None => None,
    }
}

/// A build record's `dep` states (spec 0517 S1), as `record` writes it:
/// each `deps` entry keyed by its distribution, the replacement's
/// right-hand side when there is one; a directory replacement, and a
/// version Go's order doesn't know (`(devel)`), left out. `none` and
/// anything unexpected give none.
pub fn dep_states(record: &serde_yaml::Value) -> Vec<(String, String)> {
    let text = |v: &serde_yaml::Value, key: &str| v.get(key)?.as_str().map(str::to_string);
    let Some(deps) = record.get("deps").and_then(serde_yaml::Value::as_sequence) else {
        return Vec::new();
    };
    deps.iter()
        .filter_map(|dep| {
            let (path, version) = match dep.get("replace") {
                Some(r) => (text(r, "path")?, text(r, "version").unwrap_or_default()),
                None => (text(dep, "path")?, text(dep, "version")?),
            };
            if is_directory(&path) || compare_versions(&version, &version).is_none() {
                return None;
            }
            Some((path, version))
        })
        .collect()
}

/// Two versions of one Go distribution in Go's order (spec 0509 S6):
/// semver precedence, a pseudo-version being the pre-release it is, build
/// metadata (`+incompatible`) ignored. `None` when either isn't a version
/// (a revision), whose order needs the commit graph or the time.
pub fn compare_versions(a: &str, b: &str) -> Option<Ordering> {
    let (a, b) = (Semver::parse(a)?, Semver::parse(b)?);
    Some(a.cmp(&b))
}

#[derive(Debug, PartialEq, Eq)]
struct Semver<'a> {
    core: [u64; 3],
    pre: Vec<&'a str>,
}

impl<'a> Semver<'a> {
    fn parse(v: &'a str) -> Option<Self> {
        let v = v.strip_prefix('v')?;
        let v = v.split_once('+').map_or(v, |(v, _)| v);
        let (core, pre) = match v.split_once('-') {
            Some((c, p)) => (c, p.split('.').collect()),
            None => (v, Vec::new()),
        };
        let mut parts = core.split('.');
        let mut n = || -> Option<u64> {
            let p = parts.next()?;
            (!p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())).then(|| p.parse().ok())?
        };
        let core = [n()?, n()?, n()?];
        if parts.next().is_some() || pre.iter().any(|p: &&str| p.is_empty()) {
            return None;
        }
        Some(Semver { core, pre })
    }
}

impl Ord for Semver<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.core
            .cmp(&other.core)
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => {
                    for (x, y) in self.pre.iter().zip(&other.pre) {
                        let numeric = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
                        let o = match (numeric(x), numeric(y)) {
                            (true, true) => x.len().cmp(&y.len()).then_with(|| x.cmp(y)),
                            (true, false) => Ordering::Less,
                            (false, true) => Ordering::Greater,
                            (false, false) => x.cmp(y),
                        };
                        if o != Ordering::Equal {
                            return o;
                        }
                    }
                    self.pre.len().cmp(&other.pre.len())
                }
            })
    }
}

impl PartialOrd for Semver<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A module information block, between its sentinels.
    pub(crate) fn modinfo(lines: &str) -> Vec<u8> {
        let mut v = vec![0x55; 5];
        v.extend_from_slice(&INFO_START);
        v.extend_from_slice(lines.as_bytes());
        v.extend_from_slice(&INFO_END);
        v.push(0);
        v
    }

    #[test]
    fn the_build_info_is_read_by_its_sentinels() {
        let info = build_info(&modinfo(
            "path\texample.com/m/cmd\nmod\texample.com/m\t(devel)\t\n\
             dep\ta/b\tv1.2.3\th1:x=\n\
             dep\tc/d\tv0.1.0\th1:y=\n=>\tother/mod\tv1.2.3\th1:z=\n\
             dep\te/f\tv0.0.0-00010101000000-000000000000\n=>\t./sdk\t(devel)\t\n\
             dep\tg/h\tv1.0.0\n=>\t../elsewhere\t\t\n\
             dep\ti/j\tv1.0.0\n=>\t/abs/path\t(devel)\t\n\
             build\tvcs.revision=0123abcd\nbuild\tvcs.time=2026-01-01T00:00:00Z\n",
        ))
        .unwrap();
        assert_eq!(info.main, Some(("example.com/m".into(), "(devel)".into())));
        assert_eq!(info.revision.as_deref(), Some("0123abcd"));
        assert_eq!(info.deps.len(), 5);
        assert_eq!(info.deps[0].replace, None);
        assert_eq!(
            info.deps[1].replace,
            Some(Replace::Module {
                path: "other/mod".into(),
                version: "v1.2.3".into()
            })
        );
        // A directory, though the real line's version field says
        // `(devel)` (seriate-tuto 0008 S28: vault's `=> ./sdk`).
        assert_eq!(
            info.deps[2].replace,
            Some(Replace::Directory("./sdk".into()))
        );
        assert_eq!(
            info.deps[3].replace,
            Some(Replace::Directory("../elsewhere".into()))
        );
        assert_eq!(
            info.deps[4].replace,
            Some(Replace::Directory("/abs/path".into()))
        );
        assert_eq!(build_info(b"no sentinels here"), None);
        // Spec 0509 S10: a start without an end; an end only before the
        // start.
        let mut start_only = vec![0x55; 5];
        start_only.extend_from_slice(&INFO_START);
        start_only.extend_from_slice(b"mod\texample.com/m\tv1.0.0\t\n");
        assert_eq!(build_info(&start_only), None);
        let mut end_first = INFO_END.to_vec();
        end_first.extend_from_slice(&start_only);
        assert_eq!(build_info(&end_first), None);
        // The first start, then the first end after it.
        let mut twice = INFO_END.to_vec();
        twice.extend_from_slice(&modinfo("mod\texample.com/m\tv1.0.0\t\n"));
        twice.extend_from_slice(&modinfo("mod\texample.com/n\tv2.0.0\t\n"));
        let info = build_info(&twice).unwrap();
        assert_eq!(info.main, Some(("example.com/m".into(), "v1.0.0".into())));
    }

    #[test]
    fn names_sanitize_and_hash_as_the_generators_do() {
        assert_eq!(
            sanitized("google/pubsub/v1/pubsub.proto"),
            "google_pubsub_v1_pubsub"
        );
        assert_eq!(sanitized("a-b.c/d.proto"), "a_b_c_d");
        assert_eq!(sanitized("3d/x.proto"), "_3d_x");
        // The hashed form's suffix: SHA-256("google/protobuf/any.proto"),
        // its first 8 bytes.
        let h = name_hash("google/protobuf/any.proto");
        assert_eq!(h.len(), 17);
        assert!(h.starts_with('_'));
        assert_eq!(h, name_hash("google/protobuf/any.proto"));
        assert_ne!(h, name_hash("google/protobuf/empty.proto"));
    }

    /// Spec 0509 tests 3, 4, 5, 5a.
    #[test]
    fn modules_and_pins() {
        let info = |main: (&str, &str), revision: Option<&str>, deps: Vec<Dep>| BuildInfo {
            main: Some((main.0.into(), main.1.into())),
            deps,
            revision: revision.map(str::to_string),
            ..BuildInfo::default()
        };
        let dep = |path: &str, version: &str, replace: Option<Replace>| Dep {
            path: path.into(),
            version: version.into(),
            replace,
            written: None,
        };
        let i = info(
            ("m", "(devel)"),
            Some("rev"),
            vec![
                dep("a/b", "v1.0.0", None),
                dep("a/b/c", "v2.0.0", None),
                dep(
                    "r/s",
                    "v1.0.0",
                    Some(Replace::Module {
                        path: "other/mod".into(),
                        version: "v1.2.3".into(),
                    }),
                ),
                dep("l/sdk", "v0.0.0", Some(Replace::Directory("./sdk".into()))),
                dep(
                    "o/x",
                    "v0.0.0",
                    Some(Replace::Directory("../elsewhere".into())),
                ),
            ],
        );
        let at = |p: &str| module_of(&i, p);
        // The longest module wins.
        assert_eq!(
            at("a/b/c/d"),
            Some(("a/b/c".into(), Some("a/b/c@v2.0.0".into())))
        );
        assert_eq!(at("a/b/x"), Some(("a/b".into(), Some("a/b@v1.0.0".into()))));
        // A prefix only at a `/`.
        assert_eq!(at("a/bc"), None);
        // Replacements: the right-hand side; a directory inside the
        // checkout, the main module's revision; outside, no pin.
        assert_eq!(
            at("r/s/t"),
            Some(("r/s".into(), Some("other/mod@v1.2.3".into())))
        );
        assert_eq!(at("l/sdk/p"), Some(("l/sdk".into(), Some("m@rev".into()))));
        assert_eq!(at("o/x"), Some(("o/x".into(), None)));
        // The main module: its revision; else a tagged version; else none.
        assert_eq!(at("m/internal/p"), Some(("m".into(), Some("m@rev".into()))));
        let tagged = info(("m", "v1.4.0"), None, Vec::new());
        assert_eq!(
            module_of(&tagged, "m/p"),
            Some(("m".into(), Some("m@v1.4.0".into())))
        );
        let devel = info(("m", "(devel)"), None, Vec::new());
        assert_eq!(module_of(&devel, "m/p"), Some(("m".into(), None)));
        // After `/vendor/`.
        assert_eq!(unvendored("x/vendor/a/b/c"), "a/b/c");
        assert_eq!(unvendored("a/b"), "a/b");
    }

    /// Spec 0509 test 11.
    #[test]
    fn versions_order_as_go_orders_them() {
        let lt = |a: &str, b: &str| {
            assert_eq!(compare_versions(a, b), Some(Ordering::Less), "{a} < {b}");
            assert_eq!(compare_versions(b, a), Some(Ordering::Greater), "{b} > {a}");
        };
        lt("v1.2.3", "v1.10.0");
        lt("v1.2.3-rc.1", "v1.2.3");
        lt("v1.2.3-alpha", "v1.2.3-alpha.1");
        lt("v1.2.3-alpha.2", "v1.2.3-alpha.10");
        lt("v1.2.3-1", "v1.2.3-alpha");
        // Pseudo-versions on one base: by their time.
        lt(
            "v0.0.0-20200101000000-abcdefabcdef",
            "v0.0.0-20210101000000-000000000000",
        );
        lt("v1.2.4-0.20200101000000-abcdefabcdef", "v1.2.4");
        lt("v1.2.3", "v1.2.4-0.20200101000000-abcdefabcdef");
        // `+incompatible` ignored.
        assert_eq!(
            compare_versions("v2.0.0+incompatible", "v2.0.0"),
            Some(Ordering::Equal)
        );
        // The renumbered tags: newer by semver, though older in time.
        lt("v0.39.1", "v1.8.2-0.20200101000000-abcdefabcdef");
        // A revision is no version.
        assert_eq!(compare_versions("0123abcd", "v1.0.0"), None);
        assert_eq!(compare_versions("v1.2", "v1.2.0"), None);
    }

    /// Spec 0517 S1: a record's `dep` states.
    #[test]
    fn dep_states_from_a_record() {
        let record: serde_yaml::Value = serde_yaml::from_str(
            "path: example.com/app\n\
             deps:\n\
             - {path: example.com/a, version: v1.2.0}\n\
             - {path: example.com/b, version: v0.1.0, replace: {path: example.com/fork, version: v0.2.0}}\n\
             - {path: example.com/c, version: v1.0.0, replace: {path: ../local, version: ''}}\n\
             - {path: example.com/d, version: (devel)}\n",
        )
        .unwrap();
        assert_eq!(
            dep_states(&record),
            [
                ("example.com/a".to_string(), "v1.2.0".to_string()),
                ("example.com/fork".to_string(), "v0.2.0".to_string()),
            ]
        );
        assert!(dep_states(&serde_yaml::Value::String("none".into())).is_empty());
    }
}
