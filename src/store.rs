//! The clipboard history on disk.

use std::fmt;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

use crate::classify::Kind;
use crate::crypto::Vault;

#[derive(Debug)]
pub enum Error {
    Database(rusqlite::Error),
    /// The history was saved with a different key.
    WrongKey,
    /// An item could not be decrypted.
    Damaged,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Database(error) => write!(f, "history database error: {error}"),
            Error::WrongKey => f.write_str("the history was saved with a different key"),
            Error::Damaged => f.write_str("a saved item is damaged"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Error::Database(error)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Where something was copied from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub app: String,
    /// Windows doesn't always say who copied. When false, this is a guess.
    pub certain: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub png: Vec<u8>,
    pub thumbnail_png: Vec<u8>,
}

/// Something that was just copied.
#[derive(Clone, Debug)]
pub struct NewClip {
    pub kind: Kind,
    /// The text, or file paths one per line. Empty for images.
    pub text: String,
    /// Extra clipboard formats (such as HTML) that keep formatting when pasting.
    pub formats: Vec<(String, Vec<u8>)>,
    pub image: Option<Image>,
    pub source: Option<Source>,
    /// Milliseconds since 1970.
    pub copied_at: i64,
}

impl Default for NewClip {
    fn default() -> Self {
        NewClip {
            kind: Kind::Text,
            text: String::new(),
            formats: Vec::new(),
            image: None,
            source: None,
            copied_at: 0,
        }
    }
}

/// An item in the history, without its image or formatting data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clip {
    pub id: i64,
    pub kind: Kind,
    pub text: String,
    pub source: Option<Source>,
    pub copied_at: i64,
    pub pinned: bool,
    pub dimensions: Option<(u32, u32)>,
}

const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS clip (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        fingerprint BLOB NOT NULL UNIQUE,
        kind INTEGER NOT NULL,
        copied_at INTEGER NOT NULL,
        pinned INTEGER NOT NULL DEFAULT 0,
        width INTEGER,
        height INTEGER,
        text BLOB NOT NULL,
        app BLOB,
        app_certain INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX IF NOT EXISTS clip_newest ON clip (copied_at DESC, id DESC);
    CREATE TABLE IF NOT EXISTS format (
        id INTEGER PRIMARY KEY,
        clip_id INTEGER NOT NULL REFERENCES clip (id) ON DELETE CASCADE,
        name BLOB NOT NULL,
        content BLOB NOT NULL
    );
    CREATE INDEX IF NOT EXISTS format_clip ON format (clip_id);
    CREATE TABLE IF NOT EXISTS picture (
        clip_id INTEGER PRIMARY KEY REFERENCES clip (id) ON DELETE CASCADE,
        png BLOB NOT NULL,
        thumbnail BLOB NOT NULL
    );
    CREATE TABLE IF NOT EXISTS setting (
        name TEXT PRIMARY KEY,
        value BLOB NOT NULL
    );
";

/// A setting that only opens with the right key.
const KEY_CHECK: &str = "key-check";

/// Everything that says something about the user is encrypted. Only times,
/// kinds, pins and image sizes are readable in the file.
pub struct Store {
    db: Connection,
    vault: Vault,
}

impl Store {
    /// Opens the history, creating it if it doesn't exist yet.
    pub fn open(path: &Path, vault: Vault) -> Result<Self> {
        let db = Connection::open(path)?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        // Has to come before the first table is created.
        db.pragma_update(None, "auto_vacuum", "INCREMENTAL")?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        // A copy that was saved stays saved, even if the power goes out.
        db.pragma_update(None, "synchronous", "FULL")?;
        db.pragma_update(None, "foreign_keys", true)?;
        db.execute_batch(SCHEMA)?;

        let store = Store { db, vault };
        match store.setting(KEY_CHECK) {
            Ok(Some(_)) => {}
            Ok(None) => store.set_setting(KEY_CHECK, "ok")?,
            Err(Error::Damaged) => return Err(Error::WrongKey),
            Err(error) => return Err(error),
        }
        Ok(store)
    }

    /// Saves a copied item. Copying the same content again moves the existing
    /// item to the top instead of adding a second one.
    pub fn add(&self, clip: &NewClip) -> Result<i64> {
        let content = match &clip.image {
            Some(image) => &image.png,
            None => clip.text.as_bytes(),
        };
        let fingerprint = self.vault.fingerprint(clip.kind, content);
        let source = clip.source.as_ref();
        let app = source.map(|source| self.vault.seal(source.app.as_bytes()));
        let app_certain = source.is_some_and(|source| source.certain);

        let transaction = self.db.unchecked_transaction()?;
        let id: i64 = transaction.query_row(
            "INSERT INTO clip
                (fingerprint, kind, copied_at, width, height, text, app, app_certain)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT (fingerprint) DO UPDATE SET
                copied_at = excluded.copied_at,
                app = excluded.app,
                app_certain = excluded.app_certain
             RETURNING id",
            params![
                fingerprint,
                clip.kind as u8,
                clip.copied_at,
                clip.image.as_ref().map(|image| image.width),
                clip.image.as_ref().map(|image| image.height),
                self.vault.seal(clip.text.as_bytes()),
                app,
                app_certain,
            ],
            |row| row.get(0),
        )?;
        // The newest copy decides the formatting.
        transaction.execute("DELETE FROM format WHERE clip_id = ?1", [id])?;
        for (name, content) in &clip.formats {
            transaction.execute(
                "INSERT INTO format (clip_id, name, content) VALUES (?1, ?2, ?3)",
                params![
                    id,
                    self.vault.seal(name.as_bytes()),
                    self.vault.seal(content)
                ],
            )?;
        }
        if let Some(image) = &clip.image {
            transaction.execute(
                "INSERT OR IGNORE INTO picture (clip_id, png, thumbnail) VALUES (?1, ?2, ?3)",
                params![
                    id,
                    self.vault.seal(&image.png),
                    self.vault.seal(&image.thumbnail_png)
                ],
            )?;
        }
        transaction.commit()?;
        Ok(id)
    }

    /// The most recently copied items, newest first.
    pub fn recent(&self, limit: usize) -> Result<Vec<Clip>> {
        let mut statement = self.db.prepare_cached(
            "SELECT id, kind, copied_at, pinned, width, height, text, app, app_certain
             FROM clip ORDER BY copied_at DESC, id DESC LIMIT ?1",
        )?;
        let mut rows = statement.query([i64::try_from(limit).unwrap_or(i64::MAX)])?;
        let mut clips = Vec::new();
        while let Some(row) = rows.next()? {
            match self.read_clip(row) {
                Ok(clip) => clips.push(clip),
                // It stays on disk, but it must not hide the rest.
                Err(Error::Damaged) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(clips)
    }

    fn read_clip(&self, row: &rusqlite::Row) -> Result<Clip> {
        let app: Option<Vec<u8>> = row.get("app")?;
        let certain = row.get("app_certain")?;
        let source = app
            .map(|app| self.open_text(&app).map(|app| Source { app, certain }))
            .transpose()?;
        let text: Vec<u8> = row.get("text")?;
        let width: Option<u32> = row.get("width")?;
        let height: Option<u32> = row.get("height")?;
        Ok(Clip {
            id: row.get("id")?,
            kind: Kind::from_number(row.get("kind")?).ok_or(Error::Damaged)?,
            text: self.open_text(&text)?,
            source,
            copied_at: row.get("copied_at")?,
            pinned: row.get("pinned")?,
            dimensions: width.zip(height),
        })
    }

    pub fn formats(&self, id: i64) -> Result<Vec<(String, Vec<u8>)>> {
        let mut statement = self
            .db
            .prepare_cached("SELECT name, content FROM format WHERE clip_id = ?1 ORDER BY id")?;
        let mut rows = statement.query([id])?;
        let mut formats = Vec::new();
        while let Some(row) = rows.next()? {
            let name: Vec<u8> = row.get(0)?;
            let content: Vec<u8> = row.get(1)?;
            formats.push((self.open_text(&name)?, self.open_bytes(&content)?));
        }
        Ok(formats)
    }

    pub fn image_png(&self, id: i64) -> Result<Option<Vec<u8>>> {
        self.sealed_value("SELECT png FROM picture WHERE clip_id = ?1", id)
    }

    pub fn thumbnail_png(&self, id: i64) -> Result<Option<Vec<u8>>> {
        self.sealed_value("SELECT thumbnail FROM picture WHERE clip_id = ?1", id)
    }

    pub fn set_pinned(&self, id: i64, pinned: bool) -> Result<()> {
        self.db.execute(
            "UPDATE clip SET pinned = ?2 WHERE id = ?1",
            params![id, pinned],
        )?;
        Ok(())
    }

    /// Deletes an item, unless it was copied again after `copied_at`.
    pub fn delete(&self, id: i64, copied_at: i64) -> Result<()> {
        self.db.execute(
            "DELETE FROM clip WHERE id = ?1 AND copied_at = ?2",
            [id, copied_at],
        )?;
        self.release_space()
    }

    pub fn clear(&self, keep_pinned: bool) -> Result<()> {
        self.db
            .execute("DELETE FROM clip WHERE pinned = 0 OR ?1 = 0", [keep_pinned])?;
        self.release_space()
    }

    /// Removes unpinned items copied before `time` and returns how many.
    pub fn remove_older_than(&self, time: i64) -> Result<usize> {
        let removed = self.db.execute(
            "DELETE FROM clip WHERE pinned = 0 AND copied_at < ?1",
            [time],
        )?;
        if removed > 0 {
            self.release_space()?;
        }
        Ok(removed)
    }

    pub fn setting(&self, name: &str) -> Result<Option<String>> {
        let value = self.sealed_value("SELECT value FROM setting WHERE name = ?1", name)?;
        value
            .map(|bytes| String::from_utf8(bytes).map_err(|_| Error::Damaged))
            .transpose()
    }

    pub fn set_setting(&self, name: &str, value: &str) -> Result<()> {
        self.db.execute(
            "INSERT INTO setting (name, value) VALUES (?1, ?2)
             ON CONFLICT (name) DO UPDATE SET value = excluded.value",
            params![name, self.vault.seal(value.as_bytes())],
        )?;
        Ok(())
    }

    fn sealed_value(&self, sql: &str, key: impl rusqlite::ToSql) -> Result<Option<Vec<u8>>> {
        let sealed: Option<Vec<u8>> = self
            .db
            .prepare_cached(sql)?
            .query_row([key], |row| row.get(0))
            .optional()?;
        sealed.map(|sealed| self.open_bytes(&sealed)).transpose()
    }

    fn open_bytes(&self, sealed: &[u8]) -> Result<Vec<u8>> {
        self.vault.open(sealed).ok_or(Error::Damaged)
    }

    fn open_text(&self, sealed: &[u8]) -> Result<String> {
        String::from_utf8(self.open_bytes(sealed)?).map_err(|_| Error::Damaged)
    }

    /// Gives the space of deleted items back to Windows.
    fn release_space(&self) -> Result<()> {
        self.db.execute_batch("PRAGMA incremental_vacuum")?;
        Ok(())
    }
}
