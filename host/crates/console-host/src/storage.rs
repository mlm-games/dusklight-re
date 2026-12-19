use serde_json::{Map, Value};
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::sync::Mutex;
use tempfile::NamedTempFile;

pub type Values = Map<String, Value>;

pub fn read_json(path: &Path) -> io::Result<Values> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Values::new()),
        Err(err) => Err(err),
    }
}

pub fn write_json(path: &Path, values: &Values) -> io::Result<()> {
    let dir = path.parent().ok_or_else(|| io::Error::other("Missing parent directory"))?;
    fs::create_dir_all(dir)?;
    let mut file = NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(&mut file, values)?;
    file.write_all(b"\n")?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|err| err.error)?;
    if let Ok(dir) = fs::File::open(dir) {
        let _ = dir.sync_all();
    }
    Ok(())
}

pub fn update_json(path: &Path, changes: &Values, valid: impl Fn(&str, &Value) -> bool) -> io::Result<()> {
    static WRITER: Mutex<()> = Mutex::new(());
    let _lock = WRITER.lock().unwrap();
    let mut values = read_json(path)?;
    for (key, value) in changes {
        if !valid(key, value) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("Invalid setting: {key}")));
        }
        values.insert(key.clone(), value.clone());
    }
    write_json(path, &values)
}

fn identical(source: &Path, target: &Path) -> io::Result<bool> {
    let mut a = BufReader::new(fs::File::open(source)?);
    let mut b = BufReader::new(fs::File::open(target)?);
    loop {
        let left = a.fill_buf()?;
        let right = b.fill_buf()?;
        let n = left.len().min(right.len());
        if n == 0 { return Ok(left.len() == right.len()); }
        if left[..n] != right[..n] { return Ok(false); }
        a.consume(n);
        b.consume(n);
    }
}

fn move_item(source: &Path, target: &Path) -> io::Result<()> {
    let src = source.symlink_metadata()?;
    let dst = match target.symlink_metadata() {
        Ok(meta) => Some(meta),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    if src.is_dir() && dst.as_ref().is_none_or(fs::Metadata::is_dir) {
        if dst.is_none() { fs::create_dir(target)?; }
        move_contents(source, target, |_, _| true)?;
        return fs::remove_dir(source);
    }
    if src.is_file() {
        if dst.is_none() {
            let mut temp = NamedTempFile::new_in(target.parent().unwrap())?;
            let mut input = fs::File::open(source)?;
            io::copy(&mut input, &mut temp)?;
            temp.as_file().set_permissions(src.permissions())?;
            temp.as_file().sync_all()?;
            temp.persist_noclobber(target).map_err(|e| e.error)?;
        }
        if dst.as_ref().is_none_or(fs::Metadata::is_file) && identical(source, target)? {
            return fs::remove_file(source);
        }
    }
    Err(io::Error::other(format!("Preserved conflicting file: {}", source.display())))
}

fn move_contents(from: &Path, to: &Path, include: impl Fn(&Path, bool) -> bool) -> io::Result<()> {
    let mut error = None;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        if include(&entry.path(), entry.file_type()?.is_dir())
            && let Err(err) = move_item(&entry.path(), &to.join(entry.file_name()))
        {
            error.get_or_insert(err);
        }
    }
    error.map_or(Ok(()), Err)
}

pub fn validate_move(from: &Path, to: &Path) -> io::Result<()> {
    if from != to && (from.starts_with(to) || to.starts_with(from)) {
        return Err(io::Error::other("Data folders must not be nested."));
    }
    Ok(())
}

pub fn migrate(from: &Path, to: &Path, include: impl Fn(&Path, bool) -> bool) -> io::Result<()> {
    if !from.try_exists()? { return Ok(()); }
    let from = from.canonicalize()?;
    fs::create_dir_all(to)?;
    let to = to.canonicalize()?;
    if from == to { return Ok(()); }
    validate_move(&from, &to)?;
    move_contents(&from, &to, include)
}
