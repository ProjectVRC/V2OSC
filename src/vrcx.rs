//! Finding, checking and reading the VRCX database.
//!
//! VRCX may be running and writing, so nothing here creates, changes or checkpoints a file.
use super::*;
use rusqlite::{Connection, Error, ErrorCode, OpenFlags, config::DbConfig};
use serde_json::{Map, json};
use std::{
    collections::HashSet,
    io::{ErrorKind, Read},
    path::Path,
    time::Duration,
};

const QUERY: &str = "SELECT id,created_at,updated_at,thumbnail_image_url FROM cache_avatar";
type Rows = Map<String, Value>;

#[derive(Debug, PartialEq, Clone, Copy)]
enum Problem {
    Missing,
    Remote,
    NotDatabase,
    NotVrcx,
    Busy,
    Unreadable,
}
impl Problem {
    /// Follows the name of the file, as in "The file you chose is gone."
    fn text(self) -> &'static str {
        match self {
            Self::Missing => "is gone.",
            Self::Remote => "isn't on a local drive.",
            Self::NotDatabase => "isn't a database.",
            Self::NotVrcx => "is a database, but not VRCX's.",
            Self::Busy => "is locked by another program. Try again in a moment.",
            Self::Unreadable => "can't be read.",
        }
    }
}
impl From<Error> for Problem {
    fn from(e: Error) -> Self {
        // The query is fixed, so a complaint about it means a missing table or column.
        // rusqlite has two forms of that, with and without a position in the query.
        if matches!(e, Error::SqlInputError { .. }) {
            return Self::NotVrcx;
        }
        match e.sqlite_error_code() {
            Some(ErrorCode::Unknown) => Self::NotVrcx,
            Some(ErrorCode::NotADatabase) => Self::NotDatabase,
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Self::Busy,
            _ => Self::Unreadable,
        }
    }
}
impl From<std::io::Error> for Problem {
    fn from(e: std::io::Error) -> Self {
        match (e.kind(), e.raw_os_error()) {
            (ErrorKind::NotFound, _) => Self::Missing,
            // ERROR_SHARING_VIOLATION and ERROR_LOCK_VIOLATION
            (_, Some(32 | 33)) if cfg!(windows) => Self::Busy,
            _ => Self::Unreadable,
        }
    }
}

/// Network paths are refused: merely looking at one can send Windows credentials to its server.
fn local(path: &Path) -> bool {
    path.is_absolute() && !path.to_string_lossy().starts_with(['\\', '/'])
}
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}
fn uri(path: &Path, options: &str) -> Option<String> {
    let path = path
        .to_str()?
        .replace('\\', "/")
        .replace('%', "%25")
        .replace('?', "%3f")
        .replace('#', "%23");
    Some(format!("file:///{path}?mode=ro&{options}"))
}
/// Even a read-only connection creates missing -wal and -shm files, so a database VRCX has
/// closed is opened as immutable, and one in use with the -shm file it already has.
fn at_rest(path: &Path) -> std::result::Result<bool, Problem> {
    let mut head = Vec::new();
    fs::File::open(path)?.take(20).read_to_end(&mut head)?;
    if head.len() < 20 || !head.starts_with(b"SQLite format 3\0") {
        return Err(Problem::NotDatabase);
    }
    let pending = beside(path, "-wal").metadata().map(|m| m.len());
    Ok(head[19] == 2
        && match pending {
            Err(_) => true,
            Ok(size) => size == 0 && !beside(path, "-shm").exists(),
        })
}
fn open(path: &Path, rest: bool) -> std::result::Result<Connection, Problem> {
    let options = if rest {
        "immutable=1"
    } else {
        "readonly_shm=1"
    };
    let db = Connection::open_with_flags(
        uri(path, options).ok_or(Problem::Unreadable)?,
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    db.busy_timeout(Duration::from_millis(500))?;
    // Being the last one out must not make this connection tidy up VRCX's files.
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
    Ok(db)
}
fn with<T>(
    path: &Path,
    read: impl Fn(&Connection) -> rusqlite::Result<T>,
) -> std::result::Result<T, Problem> {
    if !local(path) {
        return Err(Problem::Remote);
    }
    if !path.metadata()?.is_file() {
        return Err(Problem::Unreadable);
    }
    let mut rest = at_rest(path)?;
    for _ in 0..3 {
        let result = open(path, rest).and_then(|db| Ok(read(&db)?));
        // VRCX may have started or closed meanwhile. An immutable read takes no locks, so it
        // only counts if VRCX didn't start; the other kind needs the -shm file to stay.
        let now = at_rest(path)?;
        if now == rest || (!rest && result.is_ok()) {
            return result;
        }
        rest = now;
    }
    Err(Problem::Busy)
}
fn check(path: &Path) -> std::result::Result<(), Problem> {
    with(path, |db| {
        db.prepare(&format!("{QUERY} LIMIT 1"))?
            .query([])?
            .next()
            .map(|_| ())
    })
}
/// One pass over the table, keeping only the avatars on this PC: VRCX remembers far more.
fn read(path: &Path, wanted: &HashSet<String>) -> std::result::Result<Rows, Problem> {
    with(path, |db| {
        let mut query = db.prepare(QUERY)?;
        let mut records = query.query([])?;
        let mut rows = Rows::new();
        while let Some(r) = records.next()? {
            let get = |i: usize| r.get::<_, String>(i).unwrap_or_default();
            let id = get(0);
            if wanted.contains(&id) {
                rows.insert(id, json!({"uploaded":get(1),"updated":get(2),"url":get(3)}));
            }
        }
        Ok(rows)
    })
}

/// VRCX hands VRCX_DatabaseLocation to SQLite as it is. A relative one therefore starts at
/// VRCX's working directory, which its shortcuts set to the install folder, and a folder
/// doesn't open.
fn configured(dir: &Path, program: Option<&Path>) -> Option<PathBuf> {
    let raw = fs::read_to_string(dir.join("VRCX.json")).ok()?;
    let config: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let path = PathBuf::from(
        config["VRCX_DatabaseLocation"]
            .as_str()
            .filter(|s| !s.is_empty())?,
    );
    if path.is_absolute() || path.has_root() {
        return Some(path);
    }
    Some(program?.join(path))
}
#[cfg(windows)]
fn program() -> Option<PathBuf> {
    use windows_sys::{
        Win32::System::Registry::{
            HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6432KEY, RegGetValueW,
        },
        w,
    };
    let mut text = [0u16; 1024];
    let mut size = size_of_val(&text) as u32;
    // VRCX's installer is a 32-bit program, so its key is in the 32-bit view.
    let code = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("Software\\VRCX"),
            w!("InstallDir"),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6432KEY,
            std::ptr::null_mut(),
            text.as_mut_ptr().cast(),
            &mut size,
        )
    };
    let end = text.iter().position(|c| *c == 0)?;
    (code == 0 && end > 0).then(|| String::from_utf16_lossy(&text[..end]).into())
}
#[cfg(not(windows))]
fn program() -> Option<PathBuf> {
    None
}

/// `dir` is VRCX's data folder, `program` its install folder.
fn status(settings: &Value, dir: &Path, program: Option<&Path>, wanted: &HashSet<String>) -> Value {
    let chosen = settings["vrcx_path"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    // Looks at names only, so the welcome window can mention VRCX before it is allowed.
    let installed = dir.exists() || chosen.as_ref().is_some_and(|p| local(p) && p.is_file());
    let answer = |path: Option<&Path>, rows: Rows, problem: String| json!({"path":path.map(Path::to_string_lossy),"rows":rows,"installed":installed,"problem":problem});
    if settings["use_vrcx"] != true {
        return answer(None, Rows::new(), String::new());
    }
    let mut problem = String::new();
    let found = [
        ("The file you chose", chosen),
        ("VRCX's database", configured(dir, program)),
        ("VRCX's database", Some(dir.join("VRCX.sqlite3"))),
    ];
    for (index, (name, path)) in found.iter().enumerate() {
        let Some(path) = path else { continue };
        match read(path, wanted) {
            Ok(rows) => {
                // Only a choice the user made is worth mentioning once another one works.
                if found[0].1.is_some() && !problem.is_empty() {
                    problem += " Using the one V2OSC found instead.";
                } else {
                    problem.clear();
                }
                return answer(Some(path), rows, problem);
            }
            // It is the right one and will be back, so don't switch to another meanwhile.
            Err(Problem::Busy) => {
                let busy = format!("{name} {}", Problem::Busy.text());
                return answer(Some(path), Rows::new(), busy);
            }
            Err(Problem::Missing) if index > 0 => {}
            Err(e) if problem.is_empty() => problem = format!("{name} {}", e.text()),
            Err(_) => {}
        }
    }
    answer(None, Rows::new(), problem)
}
fn picked(path: Option<PathBuf>) -> Result<Value> {
    let Some(path) = path else {
        return Ok(Value::Null);
    };
    check(&path).map_err(|e| format!("That file {} Nothing was changed.", e.text()))?;
    Ok(json!(path))
}

/// Choosing only returns a file that works; the caller saves it.
#[tauri::command]
pub async fn database(
    app: tauri::State<'_, App>,
    window: tauri::Window,
    choose: bool,
) -> Result<Value> {
    let wanted = app
        .catalog
        .lock()
        .unwrap()
        .iter()
        .map(|a| a.id.clone())
        .collect();
    tauri::async_runtime::spawn_blocking(move || {
        let profile = integration::profile(None).unwrap_or_default();
        let settings = &profile["settings"];
        if !choose {
            let dir = std::env::var_os("APPDATA").ok_or("No roaming profile")?;
            let dir = PathBuf::from(dir).join("VRCX");
            return Ok(status(settings, &dir, program().as_deref(), &wanted));
        }
        if settings["use_vrcx"] != true {
            return Err("Allow V2OSC to use VRCX first.".into());
        }
        picked(
            rfd::FileDialog::new()
                .set_parent(&window)
                .add_filter("VRCX", &["sqlite3", "db", "sqlite"])
                .pick_file(),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    const TABLE: &str = "CREATE TABLE cache_avatar(id TEXT PRIMARY KEY,created_at TEXT,updated_at TEXT,thumbnail_image_url TEXT);";

    fn make(path: &Path, updated: &str) {
        let db = Connection::open(path).unwrap();
        db.execute_batch(&format!(
            "PRAGMA journal_mode=WAL; {TABLE} INSERT INTO cache_avatar VALUES ('avtr_abc','first','{updated}',NULL),('avtr_def','first','other','');"
        ))
        .unwrap();
    }
    fn wanted() -> HashSet<String> {
        ["avtr_abc".into()].into()
    }
    /// Every file in the folder with its contents, except -shm: SQLite's locks make that unreadable.
    fn files(dir: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
        let mut all: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .map(|p| {
                let bytes = (!p.to_string_lossy().ends_with("-shm")).then(|| fs::read(&p).unwrap());
                (p, bytes)
            })
            .collect();
        all.sort();
        all
    }
    fn settings(path: impl serde::Serialize) -> Value {
        json!({"use_vrcx":true,"vrcx_path":path})
    }

    #[test]
    fn reads_only_the_avatars_asked_for_and_leaves_no_files() {
        let dir = tempfile::tempdir().unwrap();
        // Characters that mean something in a URI
        let path = dir.path().join("a #1 100%25 ü.sqlite3");
        make(&path, "last");
        let before = files(dir.path());
        assert_eq!(before.len(), 1);
        assert_eq!(check(&path), Ok(()));
        let rows = read(&path, &wanted()).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows["avtr_abc"],
            json!({"uploaded":"first","updated":"last","url":""})
        );
        assert_eq!(files(dir.path()), before);
    }

    #[test]
    fn problems_are_told_apart() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str| dir.path().join(name);
        assert_eq!(check(&file("none")), Err(Problem::Missing));
        assert_eq!(check(dir.path()), Err(Problem::Unreadable));
        for (name, text) in [("empty", String::new()), ("text", "hello ".repeat(9))] {
            fs::write(file(name), text).unwrap();
            assert_eq!(check(&file(name)), Err(Problem::NotDatabase));
        }
        fs::write(file("cut"), b"SQLite format 3\0").unwrap();
        assert_eq!(check(&file("cut")), Err(Problem::NotDatabase));
        for (name, sql) in [
            ("table", "CREATE TABLE other(id TEXT)"),
            ("column", "CREATE TABLE cache_avatar(id TEXT)"),
        ] {
            let db = Connection::open(file(name)).unwrap();
            db.execute_batch(sql).unwrap();
            assert_eq!(check(&file(name)), Err(Problem::NotVrcx));
        }
        let path = file("damaged");
        make(&path, "last");
        let mut bytes = fs::read(&path).unwrap();
        bytes[100..].fill(0xff);
        fs::write(&path, bytes).unwrap();
        assert_eq!(check(&path), Err(Problem::Unreadable));
        for remote in [
            r"\\server\share\VRCX.sqlite3",
            r"\VRCX.sqlite3",
            "/VRCX",
            "VRCX",
        ] {
            assert_eq!(check(Path::new(remote)), Err(Problem::Remote));
        }
    }

    #[test]
    fn a_locked_database_is_busy_and_not_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mine.sqlite3");
        let db = Connection::open(&path).unwrap();
        db.execute_batch(&format!("{TABLE} BEGIN EXCLUSIVE;"))
            .unwrap();
        make(&dir.path().join("VRCX.sqlite3"), "default");
        let start = std::time::Instant::now();
        assert_eq!(check(&path), Err(Problem::Busy));
        assert!(start.elapsed() < Duration::from_secs(5));
        let s = status(&settings(&path), dir.path(), None, &wanted());
        assert_eq!(s["path"], json!(path));
        assert_eq!(s["rows"], json!({}));
        assert!(s["problem"].as_str().unwrap().contains("locked"));
    }

    // SQLite shares its -shm handle within a process, so VRCX has to be another process here.
    #[test]
    fn reads_beside_a_running_writer() {
        if let Some(path) = std::env::var_os("V2OSC_TEST_WRITER") {
            let db = Connection::open(path).unwrap();
            db.execute_batch("PRAGMA journal_mode=WAL; UPDATE cache_avatar SET updated_at='newer'; BEGIN IMMEDIATE; UPDATE cache_avatar SET updated_at='unfinished';").unwrap();
            fs::write(std::env::var_os("V2OSC_TEST_READY").unwrap(), "").unwrap();
            // Ends when the test closes the pipe.
            std::io::stdin().read_to_end(&mut vec![]).unwrap();
            db.execute_batch("COMMIT").unwrap();
            std::process::exit(0);
        }
        let (dir, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let path = dir.path().join("VRCX.sqlite3");
        make(&path, "last");
        let ready = other.path().join("ready");
        let mut writer = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "vrcx::tests::reads_beside_a_running_writer"])
            .env("V2OSC_TEST_WRITER", &path)
            .env("V2OSC_TEST_READY", &ready)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        while !ready.exists() {
            assert!(writer.try_wait().unwrap().is_none());
            std::thread::sleep(Duration::from_millis(20));
        }
        let before = files(dir.path());
        assert_eq!(before.len(), 3);
        assert_eq!(check(&path), Ok(()));
        // Newer rows are still in the -wal file, and the open transaction stays invisible.
        let rows = read(&path, &wanted()).unwrap();
        assert_eq!(rows["avtr_abc"]["updated"], "newer");
        assert_eq!(files(dir.path()), before);
        // A reader that is still open must not stop the writer from finishing.
        let reader = open(&path, false).unwrap();
        reader
            .query_row(QUERY, [], |r| r.get::<_, String>(0))
            .unwrap();
        drop(writer.stdin.take());
        assert!(writer.wait().unwrap().success());
        drop(reader);
        let rows = read(&path, &wanted()).unwrap();
        assert_eq!(rows["avtr_abc"]["updated"], "unfinished");
    }

    #[test]
    fn reads_what_a_crash_left_behind() {
        let (dir, copy) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let path = dir.path().join("VRCX.sqlite3");
        make(&path, "last");
        let db = Connection::open(&path).unwrap();
        db.execute_batch("UPDATE cache_avatar SET updated_at='newer'")
            .unwrap();
        let left = copy.path().join("VRCX.sqlite3");
        fs::copy(&path, &left).unwrap();
        fs::copy(beside(&path, "-wal"), beside(&left, "-wal")).unwrap();
        fs::write(beside(&left, "-shm"), "").unwrap();
        let before = files(copy.path());
        let rows = read(&left, &wanted()).unwrap();
        assert_eq!(rows["avtr_abc"]["updated"], "newer");
        assert_eq!(files(copy.path()), before);
    }

    #[test]
    fn candidates_in_order() {
        let (dir, install) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let config = |location: Value| {
            let raw = json!({"VRCX_DatabaseLocation":location}).to_string();
            fs::write(dir.path().join("VRCX.json"), format!("\u{feff}{raw}")).unwrap();
        };
        let file = |name: &str| {
            let path = dir.path().join(name);
            make(&path, name);
            path
        };
        let updated = |settings: &Value| {
            let s = status(settings, dir.path(), Some(install.path()), &wanted());
            let problem = s["problem"].as_str().unwrap().to_owned();
            (s["rows"]["avtr_abc"]["updated"].clone(), problem)
        };
        let auto = settings("");
        let none = status(&auto, dir.path(), None, &wanted());
        assert_eq!(
            none,
            json!({"path":null,"rows":{},"installed":true,"problem":""})
        );

        let mine = file("mine");
        file("VRCX.sqlite3");
        assert_eq!(updated(&auto), (json!("VRCX.sqlite3"), String::new()));
        config(json!(file("moved")));
        assert_eq!(updated(&auto), (json!("moved"), String::new()));
        assert_eq!(updated(&settings(&mine)), (json!("mine"), String::new()));

        // Relative to where VRCX is installed
        config(json!("near.db"));
        assert_eq!(updated(&auto).0, "VRCX.sqlite3");
        make(&install.path().join("near.db"), "near");
        assert_eq!(updated(&auto).0, "near");

        for bad in [
            json!(""),
            json!(dir.path()),
            json!(dir.path().join("gone")),
            json!(r"\\server\share\VRCX.sqlite3"),
            json!(r"\VRCX.sqlite3"),
            json!(["odd"]),
        ] {
            config(bad);
            assert_eq!(updated(&auto), (json!("VRCX.sqlite3"), String::new()));
        }
        for bad in ["{", "", "[]", "null"] {
            fs::write(dir.path().join("VRCX.json"), bad).unwrap();
            assert_eq!(updated(&auto), (json!("VRCX.sqlite3"), String::new()));
        }

        // A bad choice is mentioned, whether or not another one works.
        fs::remove_file(&mine).unwrap();
        let (value, problem) = updated(&settings(&mine));
        assert_eq!(value, "VRCX.sqlite3");
        assert_eq!(
            problem,
            "The file you chose is gone. Using the one V2OSC found instead."
        );
        fs::write(&mine, "text").unwrap();
        fs::remove_file(dir.path().join("VRCX.sqlite3")).unwrap();
        assert_eq!(
            updated(&settings(&mine)).1,
            "The file you chose isn't a database."
        );
        fs::write(dir.path().join("VRCX.sqlite3"), "text").unwrap();
        assert_eq!(updated(&auto).1, "VRCX's database isn't a database.");
    }

    #[test]
    fn installed_needs_no_permission_and_opens_nothing() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("VRCX");
        let look = |settings: Value| status(&settings, &dir, None, &wanted());
        assert_eq!(look(json!({}))["installed"], false);
        assert_eq!(look(Value::Null)["installed"], false);
        let elsewhere = root.path().join("mine");
        make(&elsewhere, "last");
        assert_eq!(look(json!({"vrcx_path":elsewhere}))["installed"], true);
        fs::create_dir(&dir).unwrap();
        make(&dir.join("VRCX.sqlite3"), "last");
        assert_eq!(
            look(json!({"use_vrcx":false,"vrcx_path":"gone"})),
            json!({"path":null,"rows":{},"installed":true,"problem":""})
        );
    }

    #[test]
    fn only_a_working_pick_is_returned() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mine");
        assert_eq!(picked(None), Ok(Value::Null));
        fs::write(&path, "text").unwrap();
        assert_eq!(
            picked(Some(path.clone())).unwrap_err(),
            "That file isn't a database. Nothing was changed."
        );
        fs::remove_file(&path).unwrap();
        make(&path, "last");
        assert_eq!(picked(Some(path.clone())), Ok(json!(path)));
    }

    #[test]
    fn a_large_database_is_quick() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("VRCX.sqlite3");
        make(&path, "last");
        Connection::open(&path).unwrap().execute_batch("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<100000) INSERT INTO cache_avatar SELECT 'avtr_'||i,'a','b','c' FROM n;").unwrap();
        let all: HashSet<_> = (1..=100000).map(|i| format!("avtr_{i}")).collect();
        let start = std::time::Instant::now();
        assert_eq!(read(&path, &all).unwrap().len(), 100000);
        // Generous for a busy machine, and far below what quadratic work would take.
        assert!(start.elapsed() < Duration::from_secs(20));
    }
}
