use super::*;
use tauri::async_runtime::block_on;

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
        assert_eq!((decks[0].sort_order, decks[1].sort_order), (0, 1));
        assert!(decks[0].created_at.ends_with('Z'));
        rename(&db, first, "'); DROP TABLE decks; --".into())
            .await
            .unwrap();
        reorder(&db, vec![second, first]).await.unwrap();
        drop(db);
        let db = Database::open(directory.path().into()).await.unwrap();
        let restored = list(&db).await.unwrap();
        assert_eq!((restored[0].id, restored[1].id), (second, first));
        assert_eq!(restored[1].name, "'); DROP TABLE decks; --");
        assert_eq!(restored[1].created_at, decks[0].created_at);
        assert!(restored[1].updated_at >= restored[1].created_at);
        delete(&db, second).await.unwrap();
        create(&db, "追加".into()).await.unwrap();
        let remaining = list(&db).await.unwrap();
        assert_eq!(remaining.len(), 2);
        assert_eq!(remaining[0].id, first);
        assert!(remaining[1].id > second);
        assert!(remaining[1].sort_order > remaining[0].sort_order);
    });
}

#[test]
fn invalid_input_and_stale_order_leave_data_unchanged() {
    let directory = tempfile::tempdir().unwrap();
    block_on(async {
        let db = Database::open(directory.path().into()).await.unwrap();
        for name in [" ".to_string(), "a".repeat(101), "a\0b".into()] {
            assert!(matches!(
                create(&db, name).await,
                Err(DeckError::InvalidName)
            ));
        }
        create(&db, "A".into()).await.unwrap();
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
            rename(&db, ids[0], " ".into()).await,
            Err(DeckError::InvalidName)
        ));
        assert!(matches!(
            rename(&db, 999, "X".into()).await,
            Err(DeckError::NotFound)
        ));
        assert!(matches!(delete(&db, 999).await, Err(DeckError::NotFound)));
        assert_eq!(list(&db).await.unwrap()[0].name, "A");
    });
}
