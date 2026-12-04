//! Journal of what Askarr added to Radarr and Sonarr, and of the attempts that failed
//! there (docs/conception/04-donnees.md, "Propositions et ajouts").

use std::collections::HashMap;

use sea_orm::{
    ActiveModelTrait, ColumnTrait, DbErr, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, Set,
};

use crate::{
    connectors::Service,
    store::{
        self, Db,
        entities::{addition, title},
    },
};

/// Entries per page of the journal.
pub const PAGE_SIZE: u64 = 20;

pub const OUTCOME_ADDED: &str = "added";
pub const OUTCOME_FAILED: &str = "failed";

#[derive(Clone)]
pub struct Additions {
    db: Db,
}

impl Additions {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    /// Writes one entry. `outcome` is the id of the title in the service, or the code of
    /// the error the service failed with.
    pub async fn record(
        &self,
        profile_id: &str,
        title_id: &str,
        proposal_id: Option<&str>,
        service: Service,
        outcome: Result<i32, &str>,
    ) -> Result<addition::Model, DbErr> {
        addition::ActiveModel {
            id: Set(store::new_id()),
            profile_id: Set(profile_id.to_owned()),
            title_id: Set(title_id.to_owned()),
            proposal_id: Set(proposal_id.map(str::to_owned)),
            service: Set(service.as_str().to_owned()),
            service_id: Set(outcome.ok()),
            outcome: Set(if outcome.is_ok() {
                OUTCOME_ADDED
            } else {
                OUTCOME_FAILED
            }
            .to_owned()),
            error_code: Set(outcome.err().map(str::to_owned)),
            created_at: Set(store::now()),
        }
        .insert(&self.db)
        .await
    }

    /// One page of the journal, newest first, with the title of each entry, and the
    /// number of pages. `page` starts at 1.
    pub async fn page(&self, page: u64) -> Result<(Vec<(addition::Model, title::Model)>, u64), DbErr> {
        let pages = addition::Entity::find()
            // Ids are UUID v7: they sort entries written in the same instant.
            .order_by_desc(addition::Column::CreatedAt)
            .order_by_desc(addition::Column::Id)
            .paginate(&self.db, PAGE_SIZE);
        let total_pages = pages.num_pages().await?;
        let entries = pages.fetch_page(store::page_index(page)).await?;

        let title_ids: Vec<String> = entries.iter().map(|e| e.title_id.clone()).collect();
        let titles: HashMap<String, title::Model> = title::Entity::find()
            .filter(title::Column::Id.is_in(title_ids))
            .all(&self.db)
            .await?
            .into_iter()
            .map(|t| (t.id.clone(), t))
            .collect();
        let entries = entries
            .into_iter()
            .filter_map(|entry| {
                let title = titles.get(&entry.title_id)?.clone();
                Some((entry, title))
            })
            .collect();
        Ok((entries, total_pages))
    }
}
