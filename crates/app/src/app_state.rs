use anyhow::Result;
use db_runtime::DbRuntime;
use gpui::{App, Global};
use storage::Store;

pub struct AppStore(pub Store);

impl Global for AppStore {}

pub fn init(cx: &mut App) -> Result<()> {
    DbRuntime::new()?.install(cx);
    let path = paths::database_file();
    let store = db_runtime::block_on(cx, Store::open(&path))?;
    tracing::info!("app database ready at {}", path.display());
    cx.set_global(AppStore(store));
    Ok(())
}

pub fn store(cx: &App) -> Store {
    cx.global::<AppStore>().0.clone()
}

pub fn load_value(cx: &App, key: &str) -> Option<String> {
    let store = store(cx);
    db_runtime::block_on(cx, store.get_value(key)).unwrap_or_else(|error| {
        tracing::warn!("could not read {key}: {error:#}");
        None
    })
}

pub fn save_value_now(cx: &App, key: &str, value: &str) {
    let store = store(cx);
    if let Err(error) = db_runtime::block_on(cx, store.set_value(key, value)) {
        tracing::warn!("could not save {key}: {error:#}");
    }
}

pub fn save_value(cx: &App, key: &'static str, value: String) {
    let store = store(cx);
    let task = db_runtime::spawn(cx, async move { store.set_value(key, &value).await });
    cx.background_executor()
        .spawn(async move {
            if let Err(error) = task.await {
                tracing::warn!("could not save {key}: {error:#}");
            }
        })
        .detach();
}
