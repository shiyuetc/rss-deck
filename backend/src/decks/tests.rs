use super::*;
use tauri::async_runtime::block_on;

async fn stored_fields(db: &Database, id: i64) -> (i64, String, String) {
    db.with_connection(move |connection| {
        Ok(connection.query_row(
            "SELECT sort_order, created_at, updated_at FROM decks WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?)
    })
    .await
    .unwrap()
}

#[test]
fn crud_order_and_persistence() {
    let directory = tempfile::tempdir().unwrap();
    block_on(async {
        let db = Database::open(directory.path().into()).await.unwrap();
        assert!(list(&db).await.unwrap().is_empty());
        create(&db, "  ニュース  ".into()).await.unwrap();
        create(&db, "技術".into()).await.unwrap();
        let decks = list(&db).await.unwrap();
        let (first, second) = (decks[0].id, decks[1].id);
        assert_eq!(decks[0].name, "ニュース");
        let (first_order, created_at, _) = stored_fields(&db, first).await;
        assert_eq!((first_order, stored_fields(&db, second).await.0), (0, 1));
        assert!(created_at.ends_with('Z'));
        let renamed = "'); DELETE FROM d;--";
        rename(&db, first, renamed.into())
            .await
            .unwrap();
        reorder(&db, vec![second, first]).await.unwrap();
        drop(db);
        let db = Database::open(directory.path().into()).await.unwrap();
        let restored = list(&db).await.unwrap();
        assert_eq!((restored[0].id, restored[1].id), (second, first));
        assert_eq!(restored[1].name, renamed);
        let (_, restored_created_at, updated_at) = stored_fields(&db, first).await;
        assert_eq!(restored_created_at, created_at);
        assert!(updated_at >= created_at);
        delete(&db, second).await.unwrap();
        create(&db, "追加".into()).await.unwrap();
        let remaining = list(&db).await.unwrap();
        assert_eq!(remaining.len(), 2);
        assert_eq!(remaining[0].id, first);
        assert!(remaining[1].id > second);
        assert!(stored_fields(&db, remaining[1].id).await.0 > stored_fields(&db, first).await.0);
    });
}

#[test]
fn deck_limit_blocks_creation_until_a_deck_is_deleted() {
    let directory = tempfile::tempdir().unwrap();
    block_on(async {
        let db = Database::open(directory.path().into()).await.unwrap();
        for number in 1..=6 {
            create(&db, format!("デック{number}")).await.unwrap();
        }
        assert!(matches!(
            create(&db, "追加".into()).await,
            Err(DeckError::LimitReached)
        ));
        let decks = list(&db).await.unwrap();
        assert_eq!(decks.len(), 6);

        delete(&db, decks[0].id).await.unwrap();
        create(&db, "追加".into()).await.unwrap();
        let decks = list(&db).await.unwrap();
        assert_eq!(decks.len(), 6);
        assert_eq!(decks[5].name, "追加");
    });
}

#[test]
fn invalid_input_and_stale_order_leave_data_unchanged() {
    let directory = tempfile::tempdir().unwrap();
    block_on(async {
        let db = Database::open(directory.path().into()).await.unwrap();
        for name in [" ".to_string(), "あ".repeat(21), "a\0b".into()] {
            assert!(matches!(
                create(&db, name).await,
                Err(DeckError::InvalidName)
            ));
        }
        let max_length_name = "あ".repeat(20);
        create(&db, max_length_name.clone()).await.unwrap();
        create(&db, "B".into()).await.unwrap();
        let original = list(&db).await.unwrap();
        let ids: Vec<_> = original.iter().map(|deck| deck.id).collect();
        for order in [
            vec![],
            vec![ids[0]],
            vec![ids[0], ids[0]],
            vec![ids[0], 999],
        ] {
            assert!(matches!(
                reorder(&db, order).await,
                Err(DeckError::InvalidOrder)
            ));
            assert_eq!(
                list(&db)
                    .await
                    .unwrap()
                    .iter()
                    .map(|deck| deck.id)
                    .collect::<Vec<_>>(),
                ids
            );
        }
        assert!(matches!(
            rename(&db, ids[0], "あ".repeat(21)).await,
            Err(DeckError::InvalidName)
        ));
        assert!(matches!(
            rename(&db, 999, "X".into()).await,
            Err(DeckError::NotFound)
        ));
        assert!(matches!(delete(&db, 999).await, Err(DeckError::NotFound)));
        assert_eq!(list(&db).await.unwrap()[0].name, max_length_name);
    });
}
