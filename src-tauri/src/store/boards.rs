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

    /// Adds an item to a board at the end; no-op if already there.
    pub fn add_to_board(&self, item_id: i64, board_id: i64) -> Result<(), StoreError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO board_items(board_id, item_id, position)
             VALUES (?1, ?2, (SELECT COALESCE(MAX(position) + 1, 0) FROM board_items WHERE board_id = ?1))",
            [board_id, item_id],
        )?;
        Ok(())
    }
}
