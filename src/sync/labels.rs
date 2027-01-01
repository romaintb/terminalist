use crate::entities::label;
use crate::repositories::LabelRepository;
use crate::sync::SyncService;
use anyhow::Result;
use log::{info, warn};
use sea_orm::{ActiveValue, EntityTrait, IntoActiveModel};
use uuid::Uuid;

impl SyncService {
    /// Get all labels from local storage (fast)
    pub async fn get_labels(&self) -> Result<Vec<label::Model>> {
        let storage = self.storage.lock().await;
        LabelRepository::get_all(&storage.conn).await
    }

    /// Creates a new label via the remote backend and stores it locally.
    ///
    /// This method creates a label remotely and immediately stores it in local storage
    /// for instant UI updates. The label will be available in the UI without requiring
    /// a full sync operation.
    ///
    /// # Arguments
    /// * `name` - The name of the new label
    ///
    /// # Errors
    /// Returns an error if the backend call fails or local storage update fails
    pub async fn create_label(&self, name: &str) -> Result<()> {
        info!("Backend: Creating label '{}'", name);

        // Create label via backend using the CreateLabelArgs structure
        let label_args = crate::backend::CreateLabelArgs {
            name: name.to_string(),
            is_favorite: None,
        };
        let api_label = self.get_backend().await?.create_label(label_args).await?;

        // Store the created label in local database immediately for UI refresh
        info!("Storage: Storing new label locally with ID {}", api_label.remote_id);
        let storage = self.storage.lock().await;

        let local_label = label::ActiveModel {
            uuid: ActiveValue::Set(Uuid::new_v4()),
            backend_uuid: ActiveValue::Set(self.backend_uuid),
            remote_id: ActiveValue::Set(api_label.remote_id),
            name: ActiveValue::Set(api_label.name),
            order_index: ActiveValue::Set(api_label.order_index),
            is_favorite: ActiveValue::Set(api_label.is_favorite),
        };

        use sea_orm::sea_query::OnConflict;
        let mut insert = label::Entity::insert(local_label);
        insert = insert.on_conflict(
            OnConflict::columns([label::Column::BackendUuid, label::Column::RemoteId])
                .update_columns([label::Column::Name, label::Column::OrderIndex, label::Column::IsFavorite])
                .to_owned(),
        );
        insert.exec(&storage.conn).await?;

        Ok(())
    }

    /// Update label content (name only for now)
    pub async fn update_label_content(&self, label_uuid: &Uuid, name: &str) -> Result<()> {
        info!("Backend: Updating label name for UUID {} to '{}'", label_uuid, name);

        // Look up the label's remote_id for backend call
        let remote_id = self.get_label_remote_id(label_uuid).await?;

        // Update label via backend using the UpdateLabelArgs structure
        let label_args = crate::backend::UpdateLabelArgs {
            name: Some(name.to_string()),
            is_favorite: None,
        };
        let _label = self.get_backend().await?.update_label(&remote_id, label_args).await?;

        // Update local storage immediately after successful backend call
        info!(
            "Storage: Updating local label name for UUID {} to '{}'",
            label_uuid, name
        );
        let storage = self.storage.lock().await;

        if let Some(label) = LabelRepository::get_by_id(&storage.conn, label_uuid).await? {
            let mut active_model: label::ActiveModel = label.into_active_model();
            active_model.name = ActiveValue::Set(name.to_string());
            LabelRepository::update(&storage.conn, active_model).await?;
        }

        Ok(())
    }

    /// Delete a label
    pub async fn delete_label(&self, label_uuid: &Uuid) -> Result<()> {
        // Look up the label's remote_id for backend call
        let remote_id = self.get_label_remote_id(label_uuid).await?;

        // Delete label via backend
        self.get_backend().await?.delete_label(&remote_id).await?;

        // Remove from local storage immediately so the UI refreshes without waiting for a sync
        let storage = self.storage.lock().await;

        if let Some(label) = LabelRepository::get_by_id(&storage.conn, label_uuid).await? {
            LabelRepository::delete(&storage.conn, label).await?;
        } else {
            warn!(
                "Local label with UUID {} not found after successful backend deletion.",
                label_uuid
            );
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{
        Backend, BackendError, BackendLabel, BackendProject, BackendSection, BackendTask, CreateLabelArgs,
        CreateProjectArgs, CreateTaskArgs, UpdateLabelArgs, UpdateProjectArgs, UpdateTaskArgs,
    };
    use crate::entities::{backend, label};
    use crate::storage::LocalStorage;
    use sea_orm::{EntityTrait, Set};
    use std::sync::Arc;
    use tokio::sync::Mutex;

    struct FakeBackend;

    #[async_trait::async_trait]
    impl Backend for FakeBackend {
        async fn fetch_projects(&self) -> Result<Vec<BackendProject>, BackendError> {
            unimplemented!()
        }

        async fn fetch_tasks(&self) -> Result<Vec<BackendTask>, BackendError> {
            unimplemented!()
        }

        async fn fetch_labels(&self) -> Result<Vec<BackendLabel>, BackendError> {
            unimplemented!()
        }

        async fn fetch_sections(&self) -> Result<Vec<BackendSection>, BackendError> {
            unimplemented!()
        }

        async fn create_project(&self, _args: CreateProjectArgs) -> Result<BackendProject, BackendError> {
            unimplemented!()
        }

        async fn update_project(
            &self,
            _remote_id: &str,
            _args: UpdateProjectArgs,
        ) -> Result<BackendProject, BackendError> {
            unimplemented!()
        }

        async fn delete_project(&self, _remote_id: &str) -> Result<(), BackendError> {
            unimplemented!()
        }

        async fn create_task(&self, _args: CreateTaskArgs) -> Result<BackendTask, BackendError> {
            unimplemented!()
        }

        async fn update_task(&self, _remote_id: &str, _args: UpdateTaskArgs) -> Result<BackendTask, BackendError> {
            unimplemented!()
        }

        async fn move_task(&self, _remote_id: &str, _project_remote_id: &str) -> Result<(), BackendError> {
            unimplemented!()
        }

        async fn delete_task(&self, _remote_id: &str) -> Result<(), BackendError> {
            unimplemented!()
        }

        async fn complete_task(&self, _remote_id: &str) -> Result<(), BackendError> {
            unimplemented!()
        }

        async fn reopen_task(&self, _remote_id: &str) -> Result<(), BackendError> {
            unimplemented!()
        }

        async fn create_label(&self, _args: CreateLabelArgs) -> Result<BackendLabel, BackendError> {
            unimplemented!()
        }

        async fn update_label(&self, _remote_id: &str, _args: UpdateLabelArgs) -> Result<BackendLabel, BackendError> {
            unimplemented!()
        }

        async fn delete_label(&self, _remote_id: &str) -> Result<(), BackendError> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn deleting_a_label_removes_it_from_local_storage() {
        let db_path = std::env::temp_dir().join(format!("terminalist-delete-label-{}.db", Uuid::new_v4()));
        let storage = LocalStorage::new_at(db_path.clone()).await.unwrap();
        let backend_uuid = Uuid::new_v4();
        let label_uuid = Uuid::new_v4();

        backend::Entity::insert(backend::ActiveModel {
            uuid: Set(backend_uuid),
            backend_type: Set("test".to_string()),
            name: Set("Test".to_string()),
            credentials: Set("{}".to_string()),
        })
        .exec(&storage.conn)
        .await
        .unwrap();

        label::Entity::insert(label::ActiveModel {
            uuid: Set(label_uuid),
            backend_uuid: Set(backend_uuid),
            remote_id: Set("l1".to_string()),
            name: Set("Errand".to_string()),
            order_index: Set(0),
            is_favorite: Set(false),
        })
        .exec(&storage.conn)
        .await
        .unwrap();

        let storage = Arc::new(Mutex::new(storage));
        let service =
            SyncService::new_for_test_with_backend(storage.clone(), backend_uuid, Box::new(FakeBackend)).await;

        service.delete_label(&label_uuid).await.unwrap();

        let cached = LabelRepository::get_by_id(&storage.lock().await.conn, &label_uuid)
            .await
            .unwrap();
        storage.lock().await.conn.clone().close().await.unwrap();
        let _ = std::fs::remove_file(db_path);

        assert!(cached.is_none(), "a deleted label must not stay cached in the sidebar");
    }
}
