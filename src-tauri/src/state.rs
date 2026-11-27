use std::collections::HashMap;

use tokio::sync::Mutex;

use crate::db::driver::{SharedDriver, create_driver};
use crate::error::{AppError, AppResult};
use crate::storage::{self, ConnectionStore};

pub struct AppState {
    pub store: Mutex<ConnectionStore>,
    pub drivers: Mutex<HashMap<String, SharedDriver>>,
    pub keyring_service: String,
}

impl AppState {
    pub fn new(store: ConnectionStore, keyring_service: String) -> Self {
        Self {
            store: Mutex::new(store),
            drivers: Mutex::new(HashMap::new()),
            keyring_service,
        }
    }

    pub async fn driver(&self, id: &str) -> AppResult<SharedDriver> {
        let mut drivers = self.drivers.lock().await;
        if let Some(driver) = drivers.get(id) {
            return Ok(driver.clone());
        }
        let found = self.store.lock().await.get(id)?;
        let mut config = found.ok_or_else(|| AppError::not_found(format!("connection {id}")))?;
        config.password = storage::get_password(&self.keyring_service, id)?;
        let driver = create_driver(config)?;
        drivers.insert(id.to_string(), driver.clone());
        Ok(driver)
    }

    pub async fn evict(&self, id: &str) {
        let removed = self.drivers.lock().await.remove(id);
        if let Some(driver) = removed {
            driver.close().await;
        }
    }
}
