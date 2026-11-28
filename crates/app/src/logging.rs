use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, fmt};

const DEFAULT_FILTER: &str = "info,strata=debug,storage=debug,settings=debug,db_core=debug";
const LOG_FILE_PREFIX: &str = "strata.log";

pub fn init() -> Option<WorkerGuard> {
    let filter = EnvFilter::try_from_env("STRATA_LOG").unwrap_or_else(|_| EnvFilter::new(DEFAULT_FILTER));
    let stderr_layer = fmt::layer().with_target(true).with_writer(std::io::stderr);

    let logs_dir = paths::logs_dir();
    let file = std::fs::create_dir_all(logs_dir)
        .ok()
        .map(|_| tracing_appender::rolling::daily(logs_dir, LOG_FILE_PREFIX))
        .map(tracing_appender::non_blocking);

    let (file_layer, guard) = match file {
        Some((writer, guard)) => (Some(fmt::layer().with_ansi(false).with_writer(writer)), Some(guard)),
        None => (None, None),
    };

    let installed = tracing_subscriber::registry()
        .with(filter)
        .with(stderr_layer)
        .with(file_layer)
        .try_init()
        .is_ok();

    if installed {
        install_panic_hook();
    }
    guard
}

fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("panic: {info}");
        crate::crashes::write_report(&info.to_string());
        default_hook(info);
    }));
}
