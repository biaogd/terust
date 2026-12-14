use super::*;
use anyhow::Context;
use oo7::dbus::Service;
use std::{collections::HashMap, time::Duration};

// Vault calls are synchronous, including from Tokio workers. Use the async-io
// backend shared with GPUI, without starting a nested Tokio runtime.
fn bounded<T>(operation: impl Future<Output = Result<T>>) -> Result<T> {
    async_io::block_on(futures_lite::future::or(operation, async {
        async_io::Timer::after(Duration::from_secs(10)).await;
        anyhow::bail!("Secret Service timed out")
    }))
}

async fn collection() -> Result<oo7::dbus::Collection<'static>> {
    let service = Service::encrypted()
        .await
        .context("Cannot connect to the desktop Secret Service")?;
    let collection = service
        .with_alias(Service::DEFAULT_COLLECTION)
        .await?
        .context("No default Secret Service collection")?;
    ensure!(
        !collection.is_locked().await?,
        "Unlock the desktop keyring before using the vault"
    );
    Ok(collection)
}

fn attributes(account: &str) -> HashMap<&str, &str> {
    HashMap::from([("service", SERVICE), ("account", account)])
}

pub(super) fn store(account: &str, key: &[u8; 32]) -> Result<String> {
    bounded(async {
        let collection = collection().await?;
        let attrs = attributes(account);
        ensure!(
            collection.search_items(&attrs).await?.is_empty(),
            "Vault key account already exists"
        );
        collection
            .create_item("Terust Vault", &attrs, oo7::Secret::blob(key), false, None)
            .await
            .context("Cannot save the vault key in Secret Service")?;
        Ok(account.to_owned())
    })
}

pub(super) fn load(account: &str) -> Result<Zeroizing<Vec<u8>>> {
    bounded(async {
        let items = collection()
            .await?
            .search_items(&attributes(account))
            .await?;
        let [item] = items.as_slice() else {
            anyhow::bail!("Missing or ambiguous Terust key in Secret Service")
        };
        ensure!(!item.is_locked().await?, "The Terust key is locked");
        let secret = item
            .secret()
            .await
            .context("Cannot unlock the Terust key")?;
        Ok(Zeroizing::new(secret.as_bytes().to_vec()))
    })
}
