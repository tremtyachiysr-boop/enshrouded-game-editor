//! Параллельный проход по ресурсам архива: каждый поток держит свой читатель и состояние.
//! Общий для консольной `ens` и программы (выгрузка в память при первом запуске).

use std::sync::atomic::{AtomicUsize, Ordering};

use ens_kfc::{Archive, Reader, ResourceInfo};

/// Сколько ресурсов подряд (по смещению) берёт поток за раз: соседние ресурсы лежат в одних
/// и тех же чанках, поэтому распаковка почти не повторяется.
const BATCH: usize = 256;
/// Стек потока: разбор значений рекурсивен.
const STACK: usize = 64 << 20;

pub fn default_threads() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get()).min(16)
}

/// Обходит `items` (уже в порядке смещений) в `threads` потоках. Возвращает состояния потоков.
/// `progress` вызывается примерно раз в 10 000 ресурсов с числом обработанных.
pub fn run<S, M, W>(
    archive: &Archive,
    items: &[&ResourceInfo],
    threads: usize,
    make: M,
    work: W,
    progress: impl Fn(usize) + Sync,
) -> Vec<S>
where
    S: Send,
    M: Fn() -> S + Sync,
    W: Fn(&mut S, &mut Reader<'_>, &ResourceInfo) + Sync,
{
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let threads = threads.clamp(1, 64);
    let mut states = Vec::new();
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for _ in 0..threads {
            let h = std::thread::Builder::new()
                .stack_size(STACK)
                .spawn_scoped(scope, || {
                    let mut state = make();
                    let mut reader = archive.reader();
                    loop {
                        let from = next.fetch_add(BATCH, Ordering::Relaxed);
                        if from >= items.len() {
                            break;
                        }
                        let to = (from + BATCH).min(items.len());
                        for info in &items[from..to] {
                            work(&mut state, &mut reader, info);
                        }
                        let before = done.fetch_add(to - from, Ordering::Relaxed);
                        if before / 10_000 != (before + to - from) / 10_000 {
                            progress(before + to - from);
                        }
                    }
                    state
                })
                .expect("не удалось запустить поток");
            handles.push(h);
        }
        for h in handles {
            match h.join() {
                Ok(s) => states.push(s),
                Err(e) => std::panic::resume_unwind(e),
            }
        }
    });
    states
}

/// Обходит произвольный список заданий в `threads` потоках; у каждого потока свой читатель
/// и своё состояние. Порядок обработки не определён. Возвращает состояния потоков.
pub fn run_items<T, S, M, W>(archive: &Archive, items: &[T], threads: usize, make: M, work: W) -> Vec<S>
where
    T: Sync,
    S: Send,
    M: Fn() -> S + Sync,
    W: Fn(&mut S, &mut Reader<'_>, &T) + Sync,
{
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads.clamp(1, 64))
            .map(|_| {
                scope.spawn(|| {
                    let mut state = make();
                    let mut reader = archive.reader();
                    while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                        work(&mut state, &mut reader, item);
                    }
                    state
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| match h.join() {
                Ok(s) => s,
                Err(e) => std::panic::resume_unwind(e),
            })
            .collect()
    })
}
