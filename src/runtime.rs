// src/runtime.rs

use std::future::Future;
use std::sync::OnceLock;
use tokio::runtime::{Builder, Runtime};

static MODBUS_RUNTIME: OnceLock<Runtime> = OnceLock::new();

/// Возвращает общий многопоточный Tokio runtime для всех Modbus-сессий, очередей и поллинга.
pub fn runtime() -> &'static Runtime {
    MODBUS_RUNTIME.get_or_init(|| {
        Builder::new_multi_thread()
            .enable_all()
            .thread_name("nsh-modbus-worker")
            .build()
            .expect("Failed to initialize nsh-modbus Tokio runtime")
    })
}

/// Запускает future на Tokio runtime и асинхронно ожидает результат без блокировки вызывающего потока NSH.
pub async fn run_on_tokio<F, T>(future: F) -> T
where
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    let handle = runtime().spawn(future);
    handle.await.expect("Modbus Tokio task panicked")
}