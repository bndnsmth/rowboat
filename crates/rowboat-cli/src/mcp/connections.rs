//! Offline saved-profile discovery. Never resolve credentials or open a target.
use super::{operations::page, tools::Page};
use anyhow::{Result, ensure};
use rowboat_services::Store;
use serde_json::{Value, json};
use std::collections::HashSet;

pub(super) async fn list(paging: Page) -> Result<Value> {
    tokio::task::spawn_blocking(move || {
        let mut profiles = Store::open()?.load()?.connections;
        let mut ids = HashSet::new();
        for profile in &profiles {
            ensure!(!profile.id.is_empty() && profile.id.len() <= 1024 && !profile.id.contains('\0'), "Saved connection has an invalid ID");
            ensure!(ids.insert(profile.id.as_str()), "Saved connection IDs are ambiguous");
        }
        profiles.sort_by(|a, b| (&a.group, &a.name, &a.id).cmp(&(&b.group, &b.name, &b.id)));
        // Deliberate projection: do not serialize full profiles, SSH/key paths,
        // stored SQL/history, preferences or any credential lookup output.
        let items = profiles.into_iter().map(|profile| {
            json!({
                "id": profile.id,
                "name": profile.name,
                "group": profile.group,
                "engine": profile.engine,
                "host": profile.file.is_none().then_some(profile.host),
                "port": profile.file.is_none().then_some(profile.port),
                "database": profile.file.as_ref().map_or_else(|| profile.database.clone(), |file| file.path.to_string_lossy().into_owned()),
                "username": profile.file.is_none().then_some(profile.username),
                "read_only": true,
            })
        }).collect::<Vec<_>>();
        page(items, paging)
    }).await?
}
