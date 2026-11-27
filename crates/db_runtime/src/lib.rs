use std::future::Future;

use anyhow::{Result, anyhow};
use gpui::{App, Global, Task};

const WORKER_THREADS: usize = 4;

pub struct DbRuntime {
    runtime: tokio::runtime::Runtime,
}

impl Global for DbRuntime {}

impl DbRuntime {
    pub fn new() -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(WORKER_THREADS)
            .thread_name("strata-db")
            .enable_all()
            .build()?;
        Ok(Self { runtime })
    }

    pub fn install(self, cx: &mut App) {
        cx.set_global(self);
    }

    pub fn handle(&self) -> &tokio::runtime::Handle {
        self.runtime.handle()
    }
}

pub fn spawn<F, T>(cx: &App, future: F) -> Task<Result<T>>
where
    F: Future<Output = Result<T>> + Send + 'static,
    T: Send + 'static,
{
    let join = cx.global::<DbRuntime>().handle().spawn(future);
    cx.background_executor().spawn(async move {
        join.await.map_err(|error| anyhow!("database task failed: {error}"))?
    })
}

pub struct AbortHandle(tokio::task::AbortHandle);

impl AbortHandle {
    pub fn abort(&self) {
        self.0.abort();
    }
}

pub fn spawn_abortable<F, T>(cx: &App, future: F) -> (Task<Result<T>>, AbortHandle)
where
    F: Future<Output = Result<T>> + Send + 'static,
    T: Send + 'static,
{
    let join = cx.global::<DbRuntime>().handle().spawn(future);
    let abort = AbortHandle(join.abort_handle());
    let task = cx.background_executor().spawn(async move {
        match join.await {
            Ok(result) => result,
            Err(error) if error.is_cancelled() => Err(anyhow!("cancelled")),
            Err(error) => Err(anyhow!("database task failed: {error}")),
        }
    });
    (task, abort)
}

pub fn spawn_blocking<F, T>(cx: &App, work: F) -> Task<Result<T>>
where
    F: FnOnce() -> Result<T> + Send + 'static,
    T: Send + 'static,
{
    let join = cx.global::<DbRuntime>().handle().spawn_blocking(work);
    cx.background_executor().spawn(async move {
        join.await.map_err(|error| anyhow!("background task failed: {error}"))?
    })
}

pub fn block_on<F: Future>(cx: &App, future: F) -> F::Output {
    cx.global::<DbRuntime>().handle().block_on(future)
}
