use super::*;
use forensic_locale::tr;
use rusqlite::params_from_iter;
use sha2::{Digest, Sha256};

pub fn tracker_display(kind: &str, value: &str) -> String {
    if value.is_empty() {
        return match kind {
            "BLOB" => tr("0바이트", "0 bytes"),
            "NULL" => tr("값 없음", "No value"),
            _ => tr("빈 문자열", "Empty string"),
        }
        .to_owned();
    }
    value.replace("\r\n", " ↵ ").replace(['\r', '\n'], " ↵ ")
}

pub struct TrackerTable {
    pub name: String,
    pub labels: Vec<String>,
    headers: Vec<String>,
    view: String,
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

fn read_only(path: &Path) -> Result<Connection> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;")?;
    Ok(db)
}
fn import_text(
    input: &mut &File,
    path: &Path,
    delimiter: u8,
    cancel: &Cancel,
) -> Result<Vec<String>> {
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .from_reader(input);
    let names = reader
        .headers()?
        .iter()
        .map(String::from)
        .collect::<Vec<_>>();
    ensure!(
        !names.is_empty(),
        tr(
            "첫 행에 열 이름이 없습니다.",
            "No column names in the first row."
        )
    );
    let mut db = Connection::open(path)?;
    let defs = (0..names.len())
        .map(|i| format!("f{i} TEXT"))
        .collect::<Vec<_>>();
    db.execute_batch(&format!("CREATE TABLE Results({})", defs.join(",")))?;
    let tx = db.transaction()?;
    {
        let mut insert = tx.prepare(&format!(
            "INSERT INTO Results VALUES({})",
            vec!["?"; names.len()].join(",")
        ))?;
        for row in reader.records() {
            cancel.check()?;
            let row = row.context(tr(
                "UTF-8 텍스트와 각 행의 열 수를 확인하세요.",
                "Check UTF-8 encoding and column counts.",
            ))?;
            insert.execute(params_from_iter(row.iter()))?;
        }
    }
    tx.commit()?;
    Ok(names)
}

fn tables(db: &Connection, text: Option<Vec<String>>) -> Result<Vec<TrackerTable>> {
    let mut tables = vec![];
    let mut query=db.prepare("SELECT name,wr FROM pragma_table_list WHERE schema='main' AND type='table' AND name NOT GLOB 'sqlite_*' ORDER BY CASE lower(name) WHEN 'usnjrnl' THEN 0 WHEN 'logfile' THEN 1 ELSE 2 END,name")?;
    let mut rows = query.query([])?;
    while let Some(r) = rows.next()? {
        let name: String = r.get(0)?;
        let row_id = !r.get::<_, bool>(1)?;
        let mut info = db.prepare("SELECT name,pk FROM pragma_table_info(?1) ORDER BY cid")?;
        let mut cols = vec![];
        let mut keys = vec![];
        let mut fields = info.query([&name])?;
        while let Some(f) = fields.next()? {
            let col: String = f.get(0)?;
            let key: usize = f.get(1)?;
            if key > 0 {
                keys.push((key, quote(&col)));
            }
            cols.push(col);
        }
        if cols.is_empty() {
            continue;
        }
        keys.sort_unstable();
        let mut order = keys.into_iter().map(|(_, s)| s).collect::<Vec<_>>();
        if row_id
            && let Some(id) = ["rowid", "_rowid_", "oid"]
                .into_iter()
                .find(|id| !cols.iter().any(|c| c.eq_ignore_ascii_case(id)))
        {
            order.push(id.into());
        }
        if order.is_empty() {
            order.extend(cols.iter().map(|c| quote(c)));
        }
        let projection = cols
            .iter()
            .enumerate()
            .map(|(i, c)| format!("{} AS f{i}", quote(c)))
            .collect::<Vec<_>>()
            .join(",");
        let view = format!(
            "SELECT row_number() OVER (ORDER BY {}) AS seq, {projection} FROM {}",
            order.join(","),
            quote(&name)
        );
        let headers = text.clone().unwrap_or(cols);
        let labels = headers
            .iter()
            .enumerate()
            .map(|(i, h)| {
                if h.trim().is_empty() {
                    forensic_locale::ui_format!("열 {} (이름 없음)", "Column {} (unnamed)", i + 1)
                } else if headers.iter().filter(|n| *n == h).count() > 1 {
                    forensic_locale::ui_format!("{h} (열 {})", "{h} (column {})", i + 1)
                } else {
                    h.clone()
                }
            })
            .collect();
        tables.push(TrackerTable {
            name,
            labels,
            headers,
            view,
        });
    }
    ensure!(
        !tables.is_empty()
            && !(tables.len() == 1 && tables[0].name.eq_ignore_ascii_case("SignatureTable")),
        tr(
            "Tracker 결과 테이블이 없습니다.",
            "No Tracker results table."
        )
    );
    Ok(tables)
}
pub(super) fn open(
    source: File,
    path: &Path,
    scratch: tempfile::TempDir,
    cancel: &Cancel,
) -> Result<LogIndex> {
    let db_path = scratch.path().join("results.sqlite");
    let length = source.metadata()?.len();
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let text = matches!(ext.as_str(), "csv" | "tsv");
    // SQLite can create sidecars during a read. Inspect an isolated snapshot and reject pending journals.
    if !text {
        for ext in ["-wal", "-journal"] {
            let mut sidecar = path.as_os_str().to_owned();
            sidecar.push(ext);
            let sidecar = PathBuf::from(sidecar);
            ensure!(
                !sidecar.try_exists()? || sidecar.metadata()?.len() == 0,
                tr(
                    "별도 저널이 남아 있습니다. 쓰기가 끝난 단일 결과 DB를 선택하세요.",
                    "A separate journal exists. Select a finalized standalone database."
                )
            );
        }
    }
    let mut snapshot = if text {
        None
    } else {
        Some(File::create_new(&db_path)?)
    };
    let mut input = &source;
    let mut buf = vec![0u8; 65536];
    let mut hash = Sha256::new();
    loop {
        cancel.check()?;
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        if let Some(out) = snapshot.as_mut() {
            out.write_all(&buf[..n])?;
        }
    }
    drop(snapshot);
    let names = if text {
        input.rewind()?;
        Some(import_text(
            &mut input,
            &db_path,
            if ext == "tsv" { b'\t' } else { b',' },
            cancel,
        )?)
    } else {
        None
    };
    let db = read_only(&db_path)?;
    let tables = tables(&db, names).context(tr(
        "읽을 수 있는 Tracker DB 또는 UTF-8 CSV·TSV를 선택하세요.",
        "Select a readable Tracker database or UTF-8 CSV or TSV file.",
    ))?;
    let total = db.query_row(
        &format!("SELECT count(*) FROM {}", quote(&tables[0].name)),
        [],
        |r| r.get(0),
    )?;
    Ok(LogIndex {
        tables,
        source,
        db_path,
        _scratch: scratch,
        path: path.into(),
        kind: Analysis::Tracker,
        hash: format!("{:x}", hash.finalize()),
        length,
        version: 0,
        engine: if text {
            format!("{} · UTF-8", ext.to_ascii_uppercase())
        } else {
            "SQLite".into()
        },
        warnings: vec![],
        issues: 0,
        header_count: 0,
        total,
    })
}

struct Selection<'a> {
    table: &'a TrackerTable,
    db: Connection,
    query: String,
    order: String,
}
impl LogIndex {
    fn tracker_query(&self, q: &LogQuery) -> Result<Selection<'_>> {
        let table = self
            .tables
            .get(q.table)
            .context(tr("선택한 테이블이 없습니다.", "No table selected."))?;
        ensure!(
            q.column < table.headers.len(),
            tr("표시할 열이 없습니다.", "No columns to display.")
        );
        let mut query = format!("SELECT * FROM ({}) WHERE ?1=''", table.view);
        if !q.text.is_empty() {
            for i in 0..table.headers.len() {
                query.push_str(&format!(" OR instr(lower(CASE typeof(f{i}) WHEN 'blob' THEN hex(f{i}) ELSE CAST(f{i} AS TEXT) END),lower(?1))>0"));
            }
        }
        let order = match (q.by_value, q.order) {
            (true, 1) => format!("f{} ASC, seq", q.column),
            (true, -1) => format!("f{} DESC, seq", q.column),
            (false, -1) => "seq DESC".into(),
            _ => "seq".into(),
        };
        Ok(Selection {
            table,
            query,
            order,
            db: read_only(&self.db_path)?,
        })
    }
    pub fn locate_tracker(&self, q: &mut LogQuery, ordinal: u64) -> Result<()> {
        let Selection {
            db, query, order, ..
        } = self.tracker_query(q)?;
        let sql = format!(
            "SELECT place FROM (SELECT seq,row_number() OVER (ORDER BY {order}) AS place FROM ({query})) WHERE seq=?2"
        );
        let place: usize = db.query_row(&sql, params![q.text, ordinal], |r| r.get(0))?;
        q.start = (place - 1) / LOG_LIMIT * LOG_LIMIT;
        Ok(())
    }
    pub(super) fn tracker_page(&self, q: &LogQuery) -> Result<LogPage> {
        let Selection {
            db,
            query,
            order,
            table,
        } = self.tracker_query(q)?;
        let total = db.query_row(&format!("SELECT count(*) FROM ({query})"), [&q.text], |r| {
            r.get(0)
        })?;
        let mut stmt = db.prepare(&format!("{query} ORDER BY {order} LIMIT ?2 OFFSET ?3"))?;
        let mut data = stmt.query(params![q.text, LOG_LIMIT, q.start])?;
        let mut rows = vec![];
        while let Some(row) = data.next()? {
            let mut fields = vec![];
            let mut types = vec![];
            for (i, name) in table.labels.iter().enumerate() {
                let v = row.get_ref(i + 1)?;
                let (ty, s) = match v {
                    ValueRef::Null => ("NULL", String::new()),
                    ValueRef::Blob(_) => ("BLOB", value(v)),
                    ValueRef::Integer(_) => ("INTEGER", value(v)),
                    ValueRef::Real(_) => ("REAL", value(v)),
                    ValueRef::Text(b) => ("TEXT", std::str::from_utf8(b)?.to_owned()),
                };
                types.push(ty);
                fields.push((name.clone(), s));
            }
            rows.push(LogEntry {
                at: row.get(0)?,
                size: 0,
                times: None,
                directory: (types[q.column] == "TEXT"
                    && table.headers[q.column].eq_ignore_ascii_case("FileName")
                    && !fields[q.column].1.trim().is_empty())
                .then_some(false),
                title: tracker_display(types[q.column], &fields[q.column].1),
                key: types[q.column].into(),
                fields,
                types,
            });
        }
        Ok(LogPage { rows, total })
    }
    pub(super) fn tracker_csv(&self, q: &LogQuery, dest: &Path, cancel: &Cancel) -> Result<usize> {
        let Selection {
            db,
            query,
            order,
            table,
        } = self.tracker_query(q)?;
        let mut count = 0;
        save_new(dest, |file| {
            file.write_all(&[0xef, 0xbb, 0xbf])?;
            let mut writer = csv::Writer::from_writer(file);
            writer.write_record(&table.headers)?;
            let mut stmt = db.prepare(&format!("{query} ORDER BY {order}"))?;
            let mut rows = stmt.query([&q.text])?;
            while let Some(row) = rows.next()? {
                cancel.check()?;
                let values = (1..=table.headers.len())
                    .map(|i| -> Result<String> {
                        let v = row.get_ref(i)?;
                        if let ValueRef::Text(text) = v {
                            std::str::from_utf8(text)?;
                        }
                        Ok(value(v))
                    })
                    .collect::<Result<Vec<_>>>()?;
                writer.write_record(values)?;
                count += 1;
            }
            writer.flush()?;
            cancel.check()
        })?;
        Ok(count)
    }
}
