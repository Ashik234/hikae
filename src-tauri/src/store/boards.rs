use super::{Store, StoreError};
use crate::model::Board;

impl Store {
    pub fn list_boards(&self) -> Result<Vec<Board>, StoreError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT b.id, b.name, b.position, b.is_system,
                    (SELECT count(*) FROM board_items bi WHERE bi.board_id = b.id)
             FROM boards b ORDER BY b.position, b.id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Board {
                id: r.get(0)?,
                name: r.get(1)?,
                position: r.get(2)?,
                is_system: r.get::<_, i64>(3)? != 0,
                item_count: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}
