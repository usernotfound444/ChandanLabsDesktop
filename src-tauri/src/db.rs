use anyhow::Result;
use rusqlite::{params, Connection};
use serde::{de::DeserializeOwned, Serialize};
use std::{path::Path, sync::Mutex};

pub struct Db(pub Mutex<Connection>);
impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let mut c = Connection::open(path)?;
        c.pragma_update(None, "journal_mode", "WAL")?;
        c.pragma_update(None, "foreign_keys", "ON")?;
        let tx = c.transaction()?;
        let version: i64 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > 1 {
            anyhow::bail!("Database was created by a newer launcher");
        }
        if version < 1 {
            for table in [
                "catalog",
                "installed",
                "downloads",
                "favorites",
                "settings",
                "launches",
            ] {
                tx.execute_batch(&format!("CREATE TABLE IF NOT EXISTS {table} (id TEXT PRIMARY KEY, data TEXT NOT NULL, modified TEXT NOT NULL); CREATE INDEX IF NOT EXISTS idx_{table}_modified ON {table}(modified);"))?;
            }
            tx.pragma_update(None, "user_version", 1)?;
        }
        tx.commit()?;
        Ok(Self(Mutex::new(c)))
    }
    fn table(t: &str) -> Result<&str> {
        if [
            "catalog",
            "installed",
            "downloads",
            "favorites",
            "settings",
            "launches",
        ]
        .contains(&t)
        {
            Ok(t)
        } else {
            anyhow::bail!("Invalid table")
        }
    }
    pub fn put<T: Serialize>(&self, table: &str, id: &str, value: &T) -> Result<()> {
        let t = Self::table(table)?;
        let data = serde_json::to_string(value)?;
        self.0.lock().unwrap().execute(&format!("INSERT INTO {t}(id,data,modified) VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET data=excluded.data,modified=excluded.modified"), params![id,data,crate::catalog::now()])?;
        Ok(())
    }
    pub fn get<T: DeserializeOwned>(&self, table: &str, id: &str) -> Result<Option<T>> {
        use rusqlite::OptionalExtension;
        let t = Self::table(table)?;
        let s: Option<String> = self
            .0
            .lock()
            .unwrap()
            .query_row(&format!("SELECT data FROM {t} WHERE id=?1"), [id], |r| {
                r.get(0)
            })
            .optional()?;
        s.map(|v| serde_json::from_str(&v).map_err(Into::into))
            .transpose()
    }
    pub fn all<T: DeserializeOwned>(&self, table: &str) -> Result<Vec<T>> {
        let t = Self::table(table)?;
        let c = self.0.lock().unwrap();
        let mut s = c.prepare(&format!("SELECT data FROM {t} ORDER BY modified DESC"))?;
        let rows = s.query_map([], |r| r.get::<_, String>(0))?;
        rows.map(|r| Ok(serde_json::from_str(&r?)?)).collect()
    }
    pub fn delete(&self, table: &str, id: &str) -> Result<()> {
        let t = Self::table(table)?;
        self.0
            .lock()
            .unwrap()
            .execute(&format!("DELETE FROM {t} WHERE id=?1"), [id])?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migration_and_reopen() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("db");
        {
            let db = Db::open(&p).unwrap();
            db.put("settings", "x", &42).unwrap();
        }
        let db = Db::open(&p).unwrap();
        assert_eq!(db.get::<u32>("settings", "x").unwrap(), Some(42));
        assert!(db.delete("bad", "x").is_err());
    }
}
