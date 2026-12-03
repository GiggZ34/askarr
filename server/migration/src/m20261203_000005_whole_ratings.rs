//! Ratings become whole numbers from 1 to 10 (docs/conception/04-donnees.md, "Fiches").
//!
//! They were stored doubled, to allow half points: 15 for 7.5.

use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        // The scale now starts at 1: a rating of 0 becomes "not rated".
        db.execute_unprepared("UPDATE fiches SET rating_half = NULL WHERE rating_half = 0")
            .await?;
        // A half point goes up: 7.5 (15) becomes 8. The sum is always even, so that the
        // division is exact on every database.
        db.execute_unprepared(
            "UPDATE fiches SET rating_half = (rating_half + (rating_half % 2)) / 2 \
             WHERE rating_half IS NOT NULL",
        )
        .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(Fiches::Table)
                    .rename_column(Fiches::RatingHalf, Fiches::Rating)
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(Fiches::Table)
                    .rename_column(Fiches::Rating, Fiches::RatingHalf)
                    .to_owned(),
            )
            .await?;
        manager
            .get_connection()
            .execute_unprepared(
                "UPDATE fiches SET rating_half = rating_half * 2 WHERE rating_half IS NOT NULL",
            )
            .await?;
        Ok(())
    }
}

#[derive(DeriveIden)]
enum Fiches {
    Table,
    RatingHalf,
    Rating,
}
